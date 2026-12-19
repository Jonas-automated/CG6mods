//! Keyboard and mouse, a larp mod. On game build 1.0.2.1 it runs truekeys
//! (FiveNine/truekeys 0.6.2, GPL-3.0, vendored in `vendor/truekeys`): the
//! game's own control actions per player state, the mouse in the cameras,
//! menus and map, keycap prompts ([`truekeys`]). Elsewhere, or with the
//! `controls` setting on `pad`, everything below:
//!
//! The keys, mouse buttons and wheel press the
//! pad's buttons as `bindings.ini` says, and the mouse looks around: 1:1,
//! straight into the camera's own look, on game build 1.0.2.1, and as the
//! right stick everywhere else (and on the weapon wheel and in lock-picking
//! and hotwiring there). larp calls [`KEYS_PAD`]'s `poll` about every 8 ms
//! ([`larp_mod_api::KeysPad`]); what it writes is pressed on every pad the
//! title sees.
//!
//! Ported from skuza-oss/vodka (GPL-3.0; `crates/larp-hle/src/mouselook.rs`
//! and `gameinput/mnk.rs`), which itself ported Darner's `mnk.rs` and
//! `mousehook.rs` v2026.12.04.01. Left out: the menu and map mouse pointer
//! (Darner's map and fwui hooks), vodka's control-system bridge (wheel weapon
//! switching, headlights, quick throw, dive, vehicle and aircraft keys),
//! PC key-cap prompts, vehicle auto-centre and the F10 rebinding screen.
//!
//! Threads. larp's input thread runs `poll`, which reads the keys, decides who
//! has the mouse and hides and clips the cursor. A raw-input thread of ours
//! counts the mouse's motion, button downs and wheel into atomics. The title's
//! threads run the look hook, which only takes those atomics. The cursor is
//! hidden by a window procedure we put on the title's window, which runs on its
//! thread and only reads one atomic. Nothing here panics (the release profile
//! aborts on a panic), and `poll` is also wrapped.

mod bindings;
mod look;
mod mouse;
mod title;
mod truekeys;
#[cfg(windows)]
mod win;

use std::sync::OnceLock;

use larp_mod_api::{KeysPad, Level, Mod, PadState, Str};

use crate::bindings::Bindings;
use crate::mouse::DEFAULT_SENS;

/// The mod's view of larp, for the log lines of other threads.
static MOD: OnceLock<Mod> = OnceLock::new();

/// Logs from any thread; nothing if `init` did not store the mod.
pub(crate) fn say(level: Level, message: &str) {
    if let Some(m) = MOD.get() {
        m.log(level, message);
    }
}

/// The `sensitivity` setting: a multiple of the default; `None` if it is not
/// a number from 0.1 to 10.
pub fn parse_sensitivity(value: Option<&str>) -> Option<f32> {
    value?.trim().parse::<f32>().ok().filter(|v| v.is_finite() && (0.1..=10.0).contains(v))
}

/// A toggle setting's value (`"0"`, `"1"`); `None` if it is neither.
pub fn parse_toggle(value: Option<&str>) -> Option<bool> {
    match value? {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

/// What the settings and the file say, together.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuning {
    /// Radians per count of the 1:1 look.
    pub aim_sens: f32,
    /// The stick look's sensitivity.
    pub stick_sens: f32,
    pub invert_y: bool,
    /// Whether the 1:1 look is wanted (the setting and the file both).
    pub native_aim: bool,
}

/// The file's values scaled by the `sensitivity` multiple; the setting's
/// `invert_y` or the file's turns the look upside down, and `native_aim` needs
/// both the setting and the file.
pub fn tune(b: &Bindings, multiple: f32, invert_y: bool, native_aim: bool) -> Tuning {
    Tuning {
        aim_sens: mouse::clamp_sens(b.aim_sensitivity.unwrap_or(DEFAULT_SENS) * multiple, DEFAULT_SENS),
        stick_sens: b.sensitivity * multiple,
        invert_y: invert_y || b.invert_y,
        native_aim: native_aim && b.native_aim,
    }
}

static KEYS_PAD: KeysPad = KeysPad { name: Str::of("Keyboard and mouse"), poll };

/// larp's poll: what the keyboard and mouse press now. Never panics, never
/// waits for anything but the poll's own lock.
unsafe extern "C" fn poll(flags: u32, out: *mut PadState) {
    if out.is_null() {
        return;
    }
    let state = std::panic::catch_unwind(|| step(flags)).unwrap_or_default();
    // SAFETY: larp gives a writable `PadState`.
    unsafe { *out = state };
}

#[cfg(windows)]
fn step(flags: u32) -> PadState {
    use std::sync::Mutex;
    static RUNTIME: Mutex<Option<runtime::Runtime>> = Mutex::new(None);
    let Some(config) = runtime::CONFIG.get() else { return PadState::default() };
    let mut guard = RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    guard.get_or_insert_with(runtime::Runtime::new).step(config, flags)
}

#[cfg(not(windows))]
fn step(_flags: u32) -> PadState {
    PadState::default()
}

#[cfg(windows)]
mod runtime {
    use std::sync::OnceLock;
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    use larp_mod_api::{PadState, keys_pad};

    use crate::bindings::{AXIS_LT, Bindings, WHEEL_DOWN, WHEEL_UP, is_mouse_button};
    use crate::mouse::{MouseStick, PositionalStick, Sprint, Wheel, compose, moving};
    use crate::{Tuning, look, title, win};

    /// What `init` decided; read by `poll`.
    pub struct Config {
        pub bindings: Bindings,
        pub tuning: Tuning,
        /// The title's image if its screens could be checked (build 1.0.2.1,
        /// every check passed); 0: no way to tell menus from the world.
        pub screens: usize,
        /// The raw-input thread runs: without it the mouse is left alone.
        pub mouse: bool,
        /// Keys the poll reads each time.
        pub keys: Vec<u8>,
    }

    pub static CONFIG: OnceLock<Config> = OnceLock::new();

    /// The Enter and Tab keys: with Alt they are the window's own shortcuts,
    /// not `RightStickMouse`.
    const VK_RETURN: u8 = 0x0D;
    const VK_TAB: u8 = 0x09;
    const VK_F6: u8 = 0x75;
    /// Shorter than this since the last stick update: not yet.
    const MIN_STEP_S: f32 = 0.006;

    pub struct Runtime {
        start: Instant,
        captured: bool,
        /// F6 freed the mouse.
        unlocked: bool,
        f6_down: bool,
        /// Mouse buttons held since the mouse was last given back: not presses.
        swallowed: u32,
        swallow_pending: bool,
        stick: MouseStick,
        positional: PositionalStick,
        positional_on: bool,
        /// The right stick as of the last update.
        right: [f32; 2],
        last_update: Option<Instant>,
        wheel: Wheel,
        sprint: Sprint,
        cursor: win::Cursor,
        was_routed: bool,
    }

    impl Runtime {
        pub fn new() -> Self {
            Runtime {
                start: Instant::now(),
                captured: false,
                unlocked: false,
                f6_down: false,
                swallowed: 0,
                swallow_pending: true,
                stick: MouseStick::default(),
                positional: PositionalStick::default(),
                positional_on: false,
                right: [0.0; 2],
                last_update: None,
                wheel: Wheel::default(),
                sprint: Sprint::default(),
                cursor: win::Cursor::default(),
                was_routed: false,
            }
        }

        /// The mouse is nobody's: the cursor is the user's, nothing is pressed.
        fn release(&mut self) {
            if self.captured {
                self.captured = false;
                look::CAPTURED.store(false, Ordering::Relaxed);
                look::ROUTE_STICK.store(false, Ordering::Relaxed);
                win::reset_motion();
            }
            self.cursor.release();
            self.stick.reset();
            self.positional.reset();
            self.positional_on = false;
            self.right = [0.0; 2];
            self.last_update = None;
            self.wheel.reset();
            self.sprint = Sprint::default();
            self.swallow_pending = true;
            self.was_routed = false;
        }

        pub fn step(&mut self, config: &Config, flags: u32) -> PadState {
            if flags & keys_pad::FOCUSED == 0 || flags & keys_pad::MENU != 0 {
                self.release();
                self.f6_down = false;
                return PadState::default();
            }
            let now = Instant::now();
            let ms = now.duration_since(self.start).as_millis() as u64;
            let b = &config.bindings;

            // F6 frees the mouse (and takes it back).
            let f6 = win::key_down(VK_F6);
            if f6 && !self.f6_down {
                self.unlocked = !self.unlocked;
                crate::say(
                    larp_mod_api::Level::Info,
                    if self.unlocked { "the mouse is free (F6)" } else { "the mouse is the game's again (F6)" },
                );
            }
            self.f6_down = f6;

            // Who has the mouse: the game's look, in the world, with the window focused.
            let window = win::our_foreground_window();
            let in_world = config.screens == 0 || title::screen_shown(config.screens).is_none();
            let want = config.mouse && window.is_some() && !self.unlocked && in_world;
            if want != self.captured {
                self.captured = want;
                look::CAPTURED.store(want, Ordering::Relaxed);
                win::reset_motion();
                self.stick.reset();
                self.positional.reset();
                self.right = [0.0; 2];
                self.last_update = None;
                self.wheel.reset();
                self.swallow_pending = true;
            }
            self.cursor.apply(window, self.captured);

            // The mouse's buttons and wheel, only while it is the game's.
            let mut buttons = 0;
            let mut wheel_key = None;
            if self.captured {
                let physical = win::physical_buttons();
                if std::mem::take(&mut self.swallow_pending) {
                    // Whatever is down as the mouse comes back (the click that
                    // focused the window) is not a press.
                    self.swallowed = physical;
                    win::LATCH.clear();
                } else {
                    self.swallowed &= physical;
                }
                buttons = win::LATCH.take(physical, look::now_us()) & !self.swallowed;
                let notches = win::take_wheel();
                if notches != 0 {
                    self.wheel.scroll(notches);
                }
                wheel_key = self.wheel.poll(ms);
            }
            let mut down = [false; 256];
            for &vk in &config.keys {
                down[usize::from(vk)] = match vk {
                    _ if is_mouse_button(vk) => buttons & (1 << vk) != 0,
                    WHEEL_UP | WHEEL_DOWN => wheel_key == Some(vk),
                    _ => win::key_down(vk),
                };
            }
            let held = |vk: u8| down[usize::from(vk)];

            // Mouse look: 1:1 through the title's look, or the right stick.
            let radial = self.captured && config.screens != 0 && title::radial_wheel_active(config.screens);
            let rs_key = b.right_stick_mouse != 0
                && held(b.right_stick_mouse)
                && !win::key_down(VK_RETURN)
                && !win::key_down(VK_TAB);
            let aiming = b.axes[AXIS_LT].iter().copied().any(held);
            let native_ready = look::installed() && config.tuning.native_aim;
            let camera_locked =
                native_ready && self.captured && !radial && !aiming && !rs_key && look::camera_locked_for_minigame();
            let positional = self.captured && (radial || rs_key || camera_locked);
            let native = self.captured && native_ready && !positional;
            let routed = self.captured && !native;
            look::ROUTE_STICK.store(routed, Ordering::Relaxed);
            if routed != self.was_routed || positional != self.positional_on {
                // A change of who takes the counts: none of the old ones are the new one's.
                look::clear_motion();
                self.stick.reset();
                self.positional.reset();
                self.right = [0.0; 2];
                self.last_update = None;
                self.was_routed = routed;
                self.positional_on = positional;
            }
            if routed {
                let seconds = self.last_update.map_or(0.008, |t| now.duration_since(t).as_secs_f32());
                if seconds >= MIN_STEP_S {
                    let delta = look::take_stick_delta();
                    if positional {
                        self.positional.update(delta, config.tuning.stick_sens);
                        self.right = self.positional.stick;
                    } else {
                        self.stick.update(delta, seconds, config.tuning.stick_sens);
                        self.right = self.stick.stick;
                    }
                    self.last_update = Some(now);
                }
            } else {
                self.right = [0.0; 2];
            }

            // Sprint as a pad does it, while moving with a sprint key held.
            let wanted = !b.sprint.is_empty() && b.sprint.iter().copied().any(held) && moving(b, held);
            let sprint = self.sprint.step(wanted, ms, b.sprint_mode);
            compose(b, held, self.right, sprint)
        }
    }
}

/// larp's call, once, before any title code runs.
fn init(m: Mod) -> bool {
    let _ = MOD.set(m);
    #[cfg(windows)]
    {
        init_windows(m)
    }
    #[cfg(not(windows))]
    {
        m.error("keyboard and mouse are read through Windows only");
        false
    }
}

#[cfg(windows)]
fn init_windows(m: Mod) -> bool {
    use crate::truekeys::Controls;

    let controls = parse_controls_setting(m);
    if controls == Controls::Truekeys {
        match truekeys::refusal(m) {
            None => {
                // larp's own table of keys would press the pad too: our keys pad
                // takes its place and presses nothing (no CONFIG is ever set).
                if !m.set_keys_pad(&KEYS_PAD) {
                    m.error("larp refused the keyboard and mouse pad (another mod has one, or this larp is too old)");
                    return false;
                }
                truekeys::start(m);
                m.info("truekeys controls on: bindings in truekeys.ini in the mod's folder (log = on there for its logs)");
                return true;
            }
            Some(why) if why.starts_with("not game build") => {
                m.info(&format!("truekeys controls need game build 1.0.2.1 ({why}): the keys press the pad (bindings.ini)"));
            }
            Some(why) => m.warn(&format!("truekeys controls not started: {why}; the keys press the pad (bindings.ini)")),
        }
    }

    let multiple = match parse_sensitivity(m.setting("sensitivity")) {
        Some(v) => v,
        None => {
            if let Some(v) = m.setting("sensitivity") {
                m.warn(&format!("the sensitivity setting {v:?} is not a number from 0.1 to 10: 1x"));
            }
            1.0
        }
    };
    let invert_y = parse_toggle(m.setting("invert_y")).unwrap_or(false);
    let native_wanted = parse_toggle(m.setting("native_aim")).unwrap_or(true);

    let loaded = bindings::load_or_create(std::path::Path::new(m.dir()));
    if loaded.created {
        m.info(&format!("wrote the default {} in the mod's folder", bindings::FILE));
    }
    if let Some(why) = &loaded.fell_back {
        m.warn(why);
    }
    for w in &loaded.warnings {
        m.warn(&format!("{}: {w}", bindings::FILE));
    }
    if !loaded.ignored.is_empty() {
        m.info(&format!(
            "{}: ignoring settings this mod does not have: {}",
            bindings::FILE,
            loaded.ignored.join(", ")
        ));
    }
    let bindings = loaded.bindings;
    let tuning = tune(&bindings, multiple, invert_y, native_wanted);

    // The pad first: the hooks below cannot be taken back.
    if !m.set_keys_pad(&KEYS_PAD) {
        m.error("larp refused the keyboard and mouse pad (another mod has one, or this larp is too old)");
        return false;
    }

    let retail = m.build().eq_ignore_ascii_case(title::RETAIL_BUILD);
    let mut screens = 0;
    if retail {
        // SAFETY: `init`: nothing writes the title's code yet.
        let bytes = |at, len| unsafe { m.image_bytes(at, len) };
        match title::verify(bytes, m.image_size(), title::SCREEN_CHECKS, true) {
            Ok(()) => screens = m.image_base(),
            Err(why) => m.warn(&format!(
                "the title's menus cannot be told from the world: the mouse is taken whenever the window is focused: {why}"
            )),
        }
    } else {
        m.info("not game build 1.0.2.1: the mouse is the right stick, and is taken whenever the window is focused");
    }
    look::configure(tuning.aim_sens, tuning.invert_y);
    if !tuning.native_aim {
        m.info("1:1 mouse aim is off: the mouse is the right stick");
    } else if retail {
        // SAFETY: `init`, before any title thread runs.
        match unsafe { look::install(m) } {
            Ok(()) => m.info(&format!(
                "1:1 mouse aim on (look at title+{:#x}), sensitivity {:.5} rad/count{}",
                title::LOOK_PULL,
                tuning.aim_sens,
                if tuning.invert_y { ", Y inverted" } else { "" }
            )),
            Err(why) => m.warn(&format!("1:1 mouse aim not placed, the mouse is the right stick: {why}")),
        }
    }

    let mouse = match win::start_raw_input() {
        Ok(()) => true,
        Err(why) => {
            m.warn(&format!("the mouse is not read, only the keyboard: {why}"));
            false
        }
    };
    let keys = {
        let mut keys = bindings.used_keys();
        for extra in [0x0D, 0x09] {
            if !keys.contains(&extra) {
                keys.push(extra);
            }
        }
        keys
    };
    let _ = runtime::CONFIG.set(runtime::Config { bindings, tuning, screens, mouse, keys });
    m.info("keyboard and mouse on (F6 frees the mouse, F10 is larp's menu)");
    true
}

/// The `controls` setting, truekeys if it is not one we know.
#[cfg(windows)]
fn parse_controls_setting(m: Mod) -> truekeys::Controls {
    match truekeys::parse_controls(m.setting("controls")) {
        Some(c) => c,
        None => {
            if let Some(v) = m.setting("controls") {
                m.warn(&format!("the controls setting {v:?} is neither truekeys nor pad: truekeys"));
            }
            truekeys::Controls::Truekeys
        }
    }
}

larp_mod_api::larp_mod!(init);

#[cfg(test)]
mod tests {
    use super::*;
    use larp_mod_api::manifest::{Kind, Manifest};

    #[test]
    fn manifest_matches_the_crate() {
        let m = Manifest::parse(include_str!("../mod.toml")).expect("mod.toml parses");
        assert_eq!(m.id, "keyboard-mouse");
        assert_eq!(m.api, larp_mod_api::API_VERSION);
        assert_eq!(m.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(m.dll, format!("{}.dll", env!("CARGO_PKG_NAME").replace('-', "_")));
        assert!(m.builds.is_empty(), "the pad works on any build");
        let kind = |key: &str| m.settings.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("{key}"));
        assert_eq!((kind("invert_y").kind, kind("invert_y").default.as_str()), (Kind::Toggle, "0"));
        assert_eq!((kind("native_aim").kind, kind("native_aim").default.as_str()), (Kind::Toggle, "1"));
        let sens = kind("sensitivity");
        assert_eq!(sens.kind, Kind::Choice);
        assert_eq!(sens.default, "1");
        assert!(sens.choices.iter().any(|c| c.value == sens.default));
        for c in &sens.choices {
            assert!(parse_sensitivity(Some(&c.value)).is_some(), "{}", c.value);
        }
        let controls = kind("controls");
        assert_eq!((controls.kind, controls.default.as_str()), (Kind::Choice, "truekeys"));
        for c in &controls.choices {
            assert!(truekeys::parse_controls(Some(&c.value)).is_some(), "{}", c.value);
        }
        assert_eq!(m.settings.len(), 4);
    }

    #[test]
    fn settings_parse() {
        assert_eq!(parse_sensitivity(Some("1.5")), Some(1.5));
        assert_eq!(parse_sensitivity(Some("0.5")), Some(0.5));
        assert_eq!(parse_sensitivity(Some("0")), None);
        assert_eq!(parse_sensitivity(Some("99")), None);
        assert_eq!(parse_sensitivity(Some("nan")), None);
        assert_eq!(parse_sensitivity(Some("fast")), None);
        assert_eq!(parse_sensitivity(None), None);
        assert_eq!(parse_toggle(Some("1")), Some(true));
        assert_eq!(parse_toggle(Some("0")), Some(false));
        assert_eq!(parse_toggle(Some("yes")), None);
        assert_eq!(parse_toggle(None), None);
    }

    #[test]
    fn the_settings_scale_the_files_values() {
        let b = bindings::parse(bindings::DEFAULT_INI).bindings;
        let t = tune(&b, 1.0, false, true);
        assert_eq!(t, Tuning { aim_sens: 0.0015, stick_sens: 0.135, invert_y: false, native_aim: true });
        let t = tune(&b, 2.0, true, true);
        assert!((t.aim_sens - 0.003).abs() < 1e-7 && (t.stick_sens - 0.27).abs() < 1e-6 && t.invert_y);
        // Both the setting and the file must want the 1:1 aim; either may invert.
        let off = bindings::parse("NativeAim = 0\nInvertY = 1\nRT = Mouse1\n").bindings;
        let t = tune(&off, 1.0, false, true);
        assert!(!t.native_aim && t.invert_y);
        assert!(!tune(&b, 1.0, false, false).native_aim);
        // No AimSensitivity in the file: the default, scaled; never out of range.
        let none = bindings::parse("RT = Mouse1\n").bindings;
        assert!((tune(&none, 3.0, false, true).aim_sens - 0.0045).abs() < 1e-7);
        let huge = bindings::parse("AimSensitivity = 4\nRT = Mouse1\n").bindings;
        assert_eq!(tune(&huge, 3.0, false, true).aim_sens, mouse::SENS_RANGE.1);
    }

    #[test]
    fn polling_before_init_or_unfocused_presses_nothing_and_does_not_panic() {
        let mut out = PadState { buttons: 0xFFFF, left_trigger: 1.0, ..Default::default() };
        // SAFETY: a writable pad state.
        unsafe { poll(0, &mut out) };
        assert_eq!(out, PadState::default());
        out.buttons = 7;
        // SAFETY: as above.
        unsafe { poll(larp_mod_api::keys_pad::FOCUSED | larp_mod_api::keys_pad::MENU, &mut out) };
        assert_eq!(out, PadState::default());
        // SAFETY: null is handled.
        unsafe { poll(1, std::ptr::null_mut()) };
    }
}
