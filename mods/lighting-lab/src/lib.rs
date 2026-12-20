//! Lighting lab, a larp mod for GTA VI build 1.0.2.1 only: holds the time
//! of day and the weather still, so that lighting and ray-tracing problems
//! can be looked at, and pictures compared, under the same sun.
//!
//! The in-game clock (title+0xab5cdc0: eight `i32`, the hour at +0x10, the
//! minute at +0x14, the second at +0x18) is moved on once a frame by the
//! title's clock tick (title+0x15120b0), which leaves it where it is while
//! the title's "clock paused" byte (title+0x92e0031, read through
//! title+0x3013890) is set. The `time` setting has three kinds of value:
//!
//! - the game's own: nothing is done;
//! - stopped: the paused byte is set for the tick's own run and put back
//!   when it returns, so the clock stands still and nothing else sees a
//!   change (scripts that pause the clock themselves keep theirs);
//! - a time: the same, and after the tick, whenever the clock is not at
//!   that time (a save loaded, a script set it), the title's own
//!   `SET_CLOCK_TIME` implementation (title+0x3cde5e0) puts it there.
//!
//! The `weather` setting names a weather type, found through the title's
//! own lookup by name hash (title+0x1cd5210). After the tick, whenever the
//! forced weather type (title+0xab461cc) is not that one, the title's own
//! `SET_WEATHER_TYPE` implementation (title+0x3e950f0) is asked for it now
//! and persistently, as a script does; when the setting goes back to the
//! game's own, a type this mod forced is let go through the title's own
//! release (title+0x2370e70). larp's weather fix (`LARP_WEATHER_FIX`) looks
//! at the same forced type and may let go of it after an in-game day: this
//! mod then asks again.
//!
//! One hook, at the clock tick's entry, on the title's thread; its return is
//! taken while anything is to be done. A thread of the mod's own reads the
//! hotkeys (Ctrl+Shift with Insert, Page Up, Page Down, Home, End, Delete)
//! and only changes what the hook reads.
//!
//! Before the hook is placed every address is compared with the operand of
//! an instruction of the title that uses it, and the functions hooked and
//! called with their first bytes; one difference, or another build, places
//! nothing.
//!
//! Credits. The clock natives, the paused byte and the weather natives'
//! implementations were found in VISE's research of build 1.0.2.1
//! (github.com/letilav0/VISE, MIT: docs/re-deep/weather-time-water-1.0.2.1.md
//! and docs/natives-verified-1.0.2.1.md). The clock and weather layouts
//! follow larp's `weather.rs`. The hook and the code are this repository's
//! own; no code is taken from them.

use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering::Relaxed};

use larp_mod_api::{Mod, Regs};

mod scene;
pub use scene::{SCENE_DRIVE, SCENE_LIGHTS, SCENE_OFF, parse_scene};

/// The retail build these offsets are for (1.0.2.1, the BLAKE3 of the exe).
const RETAIL_BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The clock tick, once a frame: push rsi ; push rdi ; push rbp ; push rbx ;
/// sub rsp, 0x58.
const TICK: usize = 0x151_20b0;
const TICK_PROLOGUE: [u8; 8] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x58];
/// `is_paused() -> bool`: the paused byte, or'd with another.
const IS_PAUSED: usize = 0x301_3890;
const IS_PAUSED_ENTRY: [u8; 2] = [0x8a, 0x05];
/// The clock paused byte, and the "time was set" byte the tick clears.
const PAUSED: usize = 0x92e_0031;
const TIME_SET: usize = 0x92e_0030;
/// The in-game clock and its fields.
const CLOCK: usize = 0xab5_cdc0;
const HOUR: usize = CLOCK + 0x10;
const MINUTE: usize = CLOCK + 0x14;
const SECOND: usize = CLOCK + 0x18;
/// `SET_CLOCK_TIME`'s implementation: `(hour, minute, second, skip_event:
/// bool)`. push rsi ; push rdi ; push rbx ; sub rsp, 0x20 ; test r9b, r9b.
const SET_TIME: usize = 0x3cd_e5e0;
const SET_TIME_ENTRY: [u8; 10] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x45, 0x84, 0xc9];
/// The clock's set, which `SET_TIME` calls (a jump to the real one).
const CLOCK_SET: usize = 0x301_3920;

/// `SET_WEATHER_TYPE`'s implementation: `(hash, now, persist, transition,
/// seconds: f32, lock, clear_wetness)`. push rsi ; push rdi ; push rbp ;
/// push rbx ; sub rsp, 0x28 ; mov ebp, ecx.
const SET_WEATHER: usize = 0x3e9_50f0;
const SET_WEATHER_ENTRY: [u8; 10] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x89, 0xcd];
/// `weather_index(hash) -> u32`: a type's index, -1 if there is none. mov
/// eax, [alias count].
const WEATHER_INDEX: usize = 0x1cd_5210;
const WEATHER_INDEX_ENTRY: [u8; 2] = [0x8b, 0x05];
/// The "now and persistently" path `SET_WEATHER` takes: push rsi ; push
/// rdi ; sub rsp, 0x28.
const SET_NOW_PERSIST: usize = 0x237_1e60;
const SET_NOW_PERSIST_ENTRY: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28];
/// `clear_forced_weather()`, the title's release (larp's weather fix uses it).
const CLEAR_FORCED: usize = 0x237_0e70;
const CLEAR_FORCED_ENTRY: [u8; 18] = [
    0x48, 0x83, 0xec, 0x28, 0xc5, 0xf0, 0x57, 0xc9, 0xb9, 0xff, 0xff, 0xff, 0xff, 0x41, 0xb0, 0x01, 0xc7, 0x05,
];
/// The weather type forced, -1 none; the types' count and table (0x38 bytes
/// each, the name hash first).
const FORCED_TYPE: usize = 0xab4_61cc;
const TYPE_COUNT: usize = 0xab4_5e80;
const TYPES: usize = 0xab4_5eb8;
const TYPE_BYTES: usize = 0x38;
/// The most types looked at for the log (build 1.0.2.1 has 168), a cap
/// against a count read wrong.
const MOST_TYPES: u32 = 1024;

/// An instruction of the title that reaches one of the addresses above:
/// where it is, its length, where its 32-bit displacement starts, its first
/// bytes, what the displacement must reach, and what it is.
type Use = (usize, usize, usize, &'static [u8], usize, &'static str);

const USES: [Use; 14] = [
    (
        0x151_20c4,
        7,
        2,
        &[0xc6, 0x05],
        TIME_SET,
        "the tick's clear of the time-set byte",
    ),
    (0x151_2138, 5, 1, &[0xe8], IS_PAUSED, "the tick's paused test"),
    (0x301_3890, 6, 2, &[0x8a, 0x05], PAUSED, "the paused byte's read"),
    (0x151_2206, 6, 2, &[0x8b, 0x15], HOUR, "the tick's hour read"),
    (0x151_21ff, 7, 3, &[0x44, 0x8b, 0x05], MINUTE, "the tick's minute read"),
    (0x151_220c, 7, 3, &[0x48, 0x8d, 0x0d], HOUR, "the tick's time write"),
    (0x3cd_e5ff, 5, 1, &[0xe8], CLOCK_SET, "the set time's clock set"),
    (
        0x3cd_e604,
        7,
        2,
        &[0xc6, 0x05],
        TIME_SET,
        "the set time's time-set byte",
    ),
    (0x301_3944, 7, 3, &[0x48, 0x8d, 0x3d], CLOCK, "the clock set's clock"),
    (0x3e9_510b, 5, 1, &[0xe8], WEATHER_INDEX, "the set weather's lookup"),
    (
        0x3e9_5175,
        5,
        1,
        &[0xe8],
        SET_NOW_PERSIST,
        "the set weather's now and persistently",
    ),
    (0x237_1ea7, 6, 2, &[0x89, 0x3d], FORCED_TYPE, "the forced type's store"),
    (0x1cd_5238, 6, 2, &[0x8b, 0x15], TYPE_COUNT, "the lookup's type count"),
    (0x1cd_5248, 7, 3, &[0x4c, 0x8b, 0x0d], TYPES, "the lookup's type table"),
];

/// The first bytes of the functions hooked or called.
const ENTRIES: [(usize, &[u8], &str); 7] = [
    (TICK, &TICK_PROLOGUE, "the clock tick"),
    (IS_PAUSED, &IS_PAUSED_ENTRY, "the paused test"),
    (SET_TIME, &SET_TIME_ENTRY, "the set time"),
    (SET_WEATHER, &SET_WEATHER_ENTRY, "the set weather"),
    (WEATHER_INDEX, &WEATHER_INDEX_ENTRY, "the weather lookup"),
    (
        SET_NOW_PERSIST,
        &SET_NOW_PERSIST_ENTRY,
        "the weather now and persistently",
    ),
    (CLEAR_FORCED, &CLEAR_FORCED_ENTRY, "the weather release"),
];

/// The weathers the setting and the hotkey offer, by the names their
/// hashes are made of.
pub const WEATHERS: [&str; 9] = [
    "EXTRASUNNY",
    "CLEAR",
    "CLOUDS",
    "SMOG",
    "FOGGY",
    "OVERCAST",
    "CLEARING",
    "RAIN",
    "THUNDER",
];

/// `TIME`: the game's own clock.
pub const TIME_GAME: u32 = u32::MAX;
/// `TIME`: the clock stopped where it is.
pub const TIME_STOPPED: u32 = u32::MAX - 1;
/// Minutes in a day: a `TIME` below it is the minute of the day to hold.
pub const DAY: u32 = 24 * 60;

/// The time wanted: `TIME_GAME`, `TIME_STOPPED` or a minute of the day.
static TIME: AtomicU32 = AtomicU32::new(TIME_GAME);
/// The weather wanted: 0 the game's own, else `WEATHERS[n - 1]`.
static WEATHER: AtomicU32 = AtomicU32::new(0);
/// The weather type index this mod forced, -1 none.
static OURS: AtomicI32 = AtomicI32::new(-1);
/// The weather last said to be missing, for the log (0 none).
static MISSING_SAID: AtomicU32 = AtomicU32::new(0);
/// Whether the game's weather types have been logged.
static TYPES_SAID: AtomicBool = AtomicBool::new(false);

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The stub the clock tick returns through.
static AFTER: AtomicUsize = AtomicUsize::new(0);
/// The mod's view of larp, for the log lines of the hook and the hotkeys.
static MOD: OnceLock<Mod> = OnceLock::new();

fn info(message: &str) {
    if let Some(m) = MOD.get() {
        m.info(message);
    }
}

fn warn(message: &str) {
    if let Some(m) = MOD.get() {
        m.warn(message);
    }
}

/// The hash the title names its weather types by (Jenkins one-at-a-time of
/// the lower-case name).
pub const fn joaat(name: &str) -> u32 {
    let b = name.as_bytes();
    let mut h: u32 = 0;
    let mut i = 0;
    while i < b.len() {
        h = h.wrapping_add(b[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// The `time` setting's value as a `TIME`; `None` if it is none of "game",
/// "freeze" and a time "HHMM".
pub fn parse_time(value: &str) -> Option<u32> {
    match value {
        "game" => Some(TIME_GAME),
        "freeze" => Some(TIME_STOPPED),
        v if v.len() == 4 && v.bytes().all(|b| b.is_ascii_digit()) => {
            let (h, m) = (v[..2].parse::<u32>().ok()?, v[2..].parse::<u32>().ok()?);
            (h < 24 && m < 60).then_some(h * 60 + m)
        }
        _ => None,
    }
}

/// The `weather` setting's value as a `WEATHER`; `None` if it is neither
/// "game" nor one of `WEATHERS`.
pub fn parse_weather(value: &str) -> Option<u32> {
    if value == "game" {
        return Some(0);
    }
    WEATHERS.iter().position(|w| *w == value).map(|i| i as u32 + 1)
}

/// A `WEATHER`'s name, for the log.
pub fn weather_name(weather: u32) -> &'static str {
    match weather {
        0 => "the game's own",
        n => WEATHERS.get(n as usize - 1).copied().unwrap_or("?"),
    }
}

/// The `WEATHER` after `weather`: the game's own after the last one.
pub fn next_weather(weather: u32) -> u32 {
    (weather + 1) % (WEATHERS.len() as u32 + 1)
}

/// The time held after moving `time` by `delta` minutes, `now` being the
/// clock's minute of the day (where a running or stopped clock moves from).
pub fn moved(time: u32, now: u32, delta: i32) -> u32 {
    let from = if time < DAY { time } else { now % DAY };
    (from as i32 + delta).rem_euclid(DAY as i32) as u32
}

/// A `TIME`, for the log.
pub fn time_name(time: u32) -> String {
    match time {
        TIME_GAME => "the game's own clock".into(),
        TIME_STOPPED => "the clock stopped".into(),
        t => format!("{:02}:{:02}", t / 60, t % 60),
    }
}

/// An `i32` of the title's data.
///
/// # Safety
/// `base + at` is inside the title's mapped image.
unsafe fn read(base: usize, at: usize) -> i32 {
    // SAFETY: the caller's promise; 4-byte aligned in the title's data.
    unsafe { std::ptr::read_volatile((base + at) as *const i32) }
}

/// The clock's minute of the day, read from any thread (a torn read only
/// moves a hotkey's start by a minute).
fn clock_now() -> u32 {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return 0;
    }
    // SAFETY: the title's clock, inside its image (checked in `init`).
    let (h, m) = unsafe { (read(base, HOUR), read(base, MINUTE)) };
    (h.clamp(0, 23) * 60 + m.clamp(0, 59)) as u32
}

/// larp's call, once, before any title code runs.
fn init(m: Mod) -> bool {
    let setting = |key: &str| m.setting(key).unwrap_or("");
    let Some(time) = parse_time(setting("time")) else {
        m.error(&format!(
            "the time setting is {:?}, which is not one of its values: nothing placed",
            setting("time")
        ));
        return false;
    };
    let Some(weather) = parse_weather(setting("weather")) else {
        m.error(&format!(
            "the weather setting is {:?}, which is not one of its values: nothing placed",
            setting("weather")
        ));
        return false;
    };
    let Some(scene) = parse_scene(setting("scene")) else {
        m.error(&format!(
            "the scene setting is {:?}, which is not one of its values: nothing placed",
            setting("scene")
        ));
        return false;
    };
    let keys = setting("keys") != "0";
    if time == TIME_GAME && weather == 0 && !keys && scene == SCENE_OFF {
        m.info("the game's own time and weather, no hotkeys: nothing placed");
        return true;
    }
    if !m.build().eq_ignore_ascii_case(RETAIL_BUILD) {
        m.warn("not for this game build (1.0.2.1 only): nothing placed");
        return false;
    }
    let (base, size) = (m.image_base(), m.image_size());
    // SAFETY: larp maps `size` bytes of the title's image at `base`, readable.
    if let Err(why) = unsafe { checks(base, size) } {
        m.warn(&format!("the game's code is not as expected, nothing placed: {why}"));
        return false;
    }
    let Some(stub) = m.after_stub(tick_returned) else {
        m.error("left out, nothing placed: the return stub could not be made");
        return false;
    };
    TIME.store(time, Relaxed);
    WEATHER.store(weather, Relaxed);
    scene::SCENE.store(scene, Relaxed);
    BASE.store(base, Relaxed);
    AFTER.store(stub, Relaxed);
    let _ = MOD.set(m);

    // SAFETY: the title's mapped code, its first bytes compared in `checks`
    // (whole instructions, position independent); called from init, so no
    // title thread runs yet.
    if !unsafe { m.hook_entry(base + TICK, &TICK_PROLOGUE, on_tick) } {
        m.error("the clock tick was not hooked (larp has said why): nothing placed");
        return false;
    }
    if keys {
        keys::start();
    }
    m.info(&format!(
        "placed for build 1.0.2.1: {}, weather {}{}{}",
        time_name(time),
        weather_name(weather),
        match scene {
            SCENE_DRIVE => "; scene: a night drive",
            SCENE_LIGHTS => "; scene: a car's lights",
            _ => "",
        },
        if keys {
            "; hotkeys Ctrl+Shift+Insert/PgUp/PgDn/Home/End/Delete"
        } else {
            ""
        }
    ));
    true
}

larp_mod_api::larp_mod!(init);

/// Every address above, checked against the instructions of the title that
/// use it, and the functions against their first bytes.
///
/// # Safety
/// `size` bytes are mapped and readable at `base`.
unsafe fn checks(base: usize, size: usize) -> Result<(), String> {
    let bytes = |at: usize, len: usize| -> Option<&[u8]> {
        // SAFETY: inside the mapped image (checked against its size).
        (at.checked_add(len)? <= size).then(|| unsafe { std::slice::from_raw_parts((base + at) as *const u8, len) })
    };
    for (at, len, disp, op, want, what) in USES {
        let got = bytes(at, len).filter(|b| b.starts_with(op)).map(|b| {
            let d = i32::from_le_bytes([b[disp], b[disp + 1], b[disp + 2], b[disp + 3]]);
            (at as i64 + len as i64 + i64::from(d)) as usize
        });
        if got != Some(want) {
            return Err(format!(
                "{what} at title+{at:#x} does not reach title+{want:#x} ({got:x?})"
            ));
        }
    }
    for (at, entry, what) in ENTRIES {
        if bytes(at, entry.len()) != Some(entry) {
            return Err(format!("{what} at title+{at:#x} does not start as expected"));
        }
    }
    if bytes(scene::SUBMIT, scene::SUBMIT_ENTRY.len()) != Some(&scene::SUBMIT_ENTRY[..]) {
        return Err(format!(
            "the vehicle create submit at title+{:#x} does not start as expected",
            scene::SUBMIT
        ));
    }
    for n in scene::NATIVES {
        if !bytes(n.rva, scene::HASH_WITHIN).is_some_and(|code| scene::embeds(code, n.hash)) {
            return Err(format!(
                "{} at title+{:#x} does not embed its hash {:#x}",
                n.name, n.rva, n.hash
            ));
        }
    }
    for at in [FORCED_TYPE, TYPE_COUNT, TYPES, HOUR, SECOND, PAUSED] {
        if at + 8 > size {
            return Err(format!("title+{at:#x} is past the image"));
        }
    }
    Ok(())
}

/// What the tick was entered with, kept until it returns.
struct Taken {
    /// The real return address.
    ret: u64,
    /// The paused byte as it was, when the tick was made to see it set.
    paused: Option<u8>,
}

thread_local! {
    /// The ticks whose return was taken, innermost last.
    static TAKEN: RefCell<Vec<Taken>> = const { RefCell::new(Vec::new()) };
}

/// The clock tick is entered: if anything is wanted, its return is taken,
/// and if the clock is to stand still the paused byte is set for its run.
unsafe extern "C" fn on_tick(regs: *mut Regs) {
    let (time, weather) = (TIME.load(Relaxed), WEATHER.load(Relaxed));
    if time == TIME_GAME && weather == 0 && OURS.load(Relaxed) < 0 && scene::SCENE.load(Relaxed) == SCENE_OFF {
        return;
    }
    let (base, stub) = (BASE.load(Relaxed), AFTER.load(Relaxed));
    if base == 0 || stub == 0 {
        return;
    }
    // SAFETY: the thunk's saved registers.
    let regs = unsafe { &mut *regs };
    let paused = (time != TIME_GAME).then(|| {
        let at = (base + PAUSED) as *mut u8;
        // SAFETY: the title's paused byte (its use checked in `init`), on the
        // thread that runs the tick.
        unsafe {
            let old = std::ptr::read_volatile(at);
            std::ptr::write_volatile(at, 1);
            old
        }
    });
    let taken = TAKEN.try_with(|t| match t.try_borrow_mut() {
        Ok(mut t) => {
            t.push(Taken { ret: regs.ret, paused });
            true
        }
        Err(_) => false,
    });
    if taken == Ok(true) {
        regs.ret = stub as u64;
    } else if let Some(old) = paused {
        // SAFETY: as above.
        unsafe { std::ptr::write_volatile((base + PAUSED) as *mut u8, old) };
    }
}

/// The tick returns: the real return address goes into the slot, the paused
/// byte is put back, and the time and weather are set if they are not as
/// wanted.
unsafe extern "C" fn tick_returned(_rax: u64, slot: *mut u64) {
    let Some(taken) = TAKEN
        .try_with(|t| t.try_borrow_mut().ok().and_then(|mut t| t.pop()))
        .ok()
        .flatten()
    else {
        // The real return address is lost: nothing can go on.
        std::process::abort();
    };
    // SAFETY: the stub's slot for the return address.
    unsafe { *slot = taken.ret };
    let base = BASE.load(Relaxed);
    if let Some(old) = taken.paused {
        let at = (base + PAUSED) as *mut u8;
        // SAFETY: the title's paused byte; left alone if something else
        // changed it meanwhile.
        unsafe {
            if std::ptr::read_volatile(at) == 1 {
                std::ptr::write_volatile(at, old);
            }
        }
    }
    // SAFETY: on the title's thread that ran the tick, after it returned, as a
    // script's call of these natives runs; the functions were checked.
    unsafe {
        hold_time(base);
        hold_weather(base);
        scene::tick(base);
    }
}

/// Puts the clock at the time wanted, if one is and it is not there.
///
/// # Safety
/// On the title's thread, outside the tick; `base` is the title's image.
unsafe fn hold_time(base: usize) {
    let time = TIME.load(Relaxed);
    if time >= DAY {
        return;
    }
    let (h, m) = ((time / 60) as i32, (time % 60) as i32);
    // SAFETY: the caller's promise.
    let now = unsafe { (read(base, HOUR), read(base, MINUTE), read(base, SECOND)) };
    if now == (h, m, 0) {
        return;
    }
    // SAFETY: `SET_CLOCK_TIME`'s implementation (first bytes checked), called
    // as the native calls it.
    unsafe {
        let set: unsafe extern "system" fn(i32, i32, i32, bool) = std::mem::transmute(base + SET_TIME);
        set(h, m, 0, false);
    }
}

/// Holds the weather wanted, or lets go of one this mod held.
///
/// # Safety
/// As `hold_time`.
unsafe fn hold_weather(base: usize) {
    let weather = WEATHER.load(Relaxed);
    // SAFETY: the caller's promise.
    let forced = unsafe { read(base, FORCED_TYPE) };
    if weather == 0 {
        let ours = OURS.swap(-1, Relaxed);
        if ours >= 0 && forced == ours {
            // SAFETY: the title's release (first bytes checked); it takes no
            // arguments.
            unsafe {
                let clear: unsafe extern "system" fn() = std::mem::transmute(base + CLEAR_FORCED);
                clear();
            }
        }
        return;
    }
    // SAFETY: the caller's promise.
    let count = unsafe { read(base, TYPE_COUNT) } as u32;
    if count == 0 {
        return; // the types are not loaded yet
    }
    // SAFETY: as above.
    unsafe { say_types(base, count) };
    let hash = joaat(weather_name(weather));
    // SAFETY: the title's lookup (first bytes checked); it only reads.
    let index = unsafe {
        let find: unsafe extern "system" fn(u32) -> u32 = std::mem::transmute(base + WEATHER_INDEX);
        find(hash)
    };
    if index >= count {
        if MISSING_SAID.swap(weather, Relaxed) != weather {
            warn(&format!(
                "the game has no weather {}: left as it is",
                weather_name(weather)
            ));
        }
        return;
    }
    if forced == index as i32 {
        return;
    }
    // SAFETY: `SET_WEATHER_TYPE`'s implementation (first bytes checked),
    // called as the native calls it: now, persistently, no transition.
    unsafe {
        let set: unsafe extern "system" fn(u32, bool, bool, bool, f32, bool, bool) =
            std::mem::transmute(base + SET_WEATHER);
        set(hash, true, true, false, 0.0, false, false);
    }
    OURS.store(index as i32, Relaxed);
}

/// Logs, once, which of `WEATHERS` the game has.
///
/// # Safety
/// As `hold_time`; `count` is the title's type count.
unsafe fn say_types(base: usize, count: u32) {
    if TYPES_SAID.swap(true, Relaxed) {
        return;
    }
    // SAFETY: the title's table pointer; entries are `TYPE_BYTES` long with
    // the hash first, `count` of them (capped).
    let table = unsafe { std::ptr::read_volatile((base + TYPES) as *const usize) };
    if table == 0 {
        return;
    }
    let hashes: Vec<u32> = (0..count.min(MOST_TYPES))
        // SAFETY: as above.
        .map(|i| unsafe { std::ptr::read_volatile((table + i as usize * TYPE_BYTES) as *const u32) })
        .collect();
    let known: Vec<&str> = WEATHERS
        .iter()
        .copied()
        .filter(|w| hashes.contains(&joaat(w)))
        .collect();
    info(&format!(
        "the game has {count} weather types; of this mod's: {}{}",
        if known.is_empty() {
            "none".into()
        } else {
            known.join(", ")
        },
        match hashes.len() - known.len() {
            0 => String::new(),
            n => format!(" (and {n} others)"),
        }
    ));
}

/// The hotkeys, read by a thread of the mod's own while the game's window
/// has the focus. They only change `TIME` and `WEATHER`.
#[cfg(windows)]
mod keys {
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::Duration;

    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_DELETE, VK_END, VK_HOME, VK_INSERT, VK_NEXT, VK_PRIOR, VK_SHIFT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    use super::{
        TIME, TIME_GAME, TIME_STOPPED, WEATHER, clock_now, info, moved, next_weather, time_name, weather_name,
    };

    /// How often the keys are read.
    const POLL: Duration = Duration::from_millis(25);

    #[derive(Clone, Copy)]
    enum Action {
        StopStart,
        Move(i32),
        NextWeather,
    }

    const KEYS: [(u16, Action); 6] = [
        (VK_INSERT, Action::StopStart),
        (VK_PRIOR, Action::Move(60)),
        (VK_NEXT, Action::Move(-60)),
        (VK_HOME, Action::Move(10)),
        (VK_END, Action::Move(-10)),
        (VK_DELETE, Action::NextWeather),
    ];

    pub(super) fn start() {
        let _ = std::thread::Builder::new().name("lighting-lab keys".into()).spawn(run);
    }

    fn down(vk: u16) -> bool {
        // SAFETY: a plain query of the key's state.
        unsafe { GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000 != 0 }
    }

    /// Whether a window of this process has the focus.
    fn focused() -> bool {
        // SAFETY: plain queries; the id is written to a local.
        unsafe {
            let window = GetForegroundWindow();
            if window.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, &mut pid);
            pid == GetCurrentProcessId()
        }
    }

    fn run() {
        let mut was = [false; KEYS.len()];
        loop {
            std::thread::sleep(POLL);
            let held = focused() && down(VK_CONTROL) && down(VK_SHIFT);
            for (i, (vk, action)) in KEYS.into_iter().enumerate() {
                let now = held && down(vk);
                if now && !was[i] {
                    act(action);
                }
                was[i] = now;
            }
        }
    }

    fn act(action: Action) {
        match action {
            Action::StopStart => {
                let time = if TIME.load(Relaxed) == TIME_GAME {
                    TIME_STOPPED
                } else {
                    TIME_GAME
                };
                TIME.store(time, Relaxed);
                info(&format!("hotkey: {}", time_name(time)));
            }
            Action::Move(delta) => {
                let time = moved(TIME.load(Relaxed), clock_now(), delta);
                TIME.store(time, Relaxed);
                info(&format!("hotkey: the clock held at {}", time_name(time)));
            }
            Action::NextWeather => {
                let weather = next_weather(WEATHER.load(Relaxed));
                WEATHER.store(weather, Relaxed);
                info(&format!("hotkey: weather {}", weather_name(weather)));
            }
        }
    }
}

#[cfg(not(windows))]
mod keys {
    pub(super) fn start() {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_mod_api::manifest::{Kind, Manifest};

    #[test]
    fn manifest_matches_the_crate() {
        let m = Manifest::parse(include_str!("../mod.toml")).expect("mod.toml parses");
        assert_eq!(m.api, larp_mod_api::API_VERSION);
        assert_eq!(m.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(m.dll, format!("{}.dll", env!("CARGO_PKG_NAME").replace('-', "_")));
        assert!(m.supports(RETAIL_BUILD));
    }

    #[test]
    fn every_setting_value_parses() {
        let m = Manifest::parse(include_str!("../mod.toml")).unwrap();
        let time = m.setting("time").unwrap();
        for c in &time.choices {
            assert!(parse_time(&c.value).is_some(), "time {:?}", c.value);
        }
        let weather = m.setting("weather").unwrap();
        assert_eq!(weather.choices.len(), WEATHERS.len() + 1);
        for c in &weather.choices {
            assert!(parse_weather(&c.value).is_some(), "weather {:?}", c.value);
        }
        assert_eq!(m.setting("keys").unwrap().kind, Kind::Toggle);
        for c in &m.setting("scene").unwrap().choices {
            assert!(parse_scene(&c.value).is_some(), "scene {:?}", c.value);
        }
    }

    #[test]
    fn times_parse() {
        assert_eq!(parse_time("game"), Some(TIME_GAME));
        assert_eq!(parse_time("freeze"), Some(TIME_STOPPED));
        assert_eq!(parse_time("0000"), Some(0));
        assert_eq!(parse_time("1930"), Some(19 * 60 + 30));
        assert_eq!(parse_time("2400"), None);
        assert_eq!(parse_time("1260"), None);
        assert_eq!(parse_time("930"), None);
        assert_eq!(parse_time(""), None);
    }

    #[test]
    fn weather_hashes_are_the_titles() {
        // Hashes the title's own code compares with (VISE's research).
        assert_eq!(joaat("RAIN"), 0x54a6_9840);
        assert_eq!(joaat("THUNDER"), 0xb677_829f);
        assert_eq!(joaat("thunder"), joaat("THUNDER"));
    }

    #[test]
    fn weather_cycles_back_to_the_games_own() {
        let mut w = 0;
        for _ in 0..WEATHERS.len() {
            w = next_weather(w);
            assert_ne!(w, 0);
        }
        assert_eq!(next_weather(w), 0);
        assert_eq!(weather_name(0), "the game's own");
        assert_eq!(weather_name(parse_weather("CLEAR").unwrap()), "CLEAR");
    }

    /// The game's image as the loader maps it (sections at their addresses),
    /// from the exe `LARP_TITLE_EXE` names; `None` without one.
    fn mapped_title() -> Option<Vec<u8>> {
        let path = std::env::var_os("LARP_TITLE_EXE")?;
        let file = std::fs::read(path).ok()?;
        let u16at = |o: usize| u16::from_le_bytes([file[o], file[o + 1]]) as usize;
        let u32at = |o: usize| u32::from_le_bytes(file[o..o + 4].try_into().unwrap()) as usize;
        let pe = u32at(0x3c);
        let (sections, optional) = (u16at(pe + 6), u16at(pe + 20));
        let image_size = u32at(pe + 24 + 56);
        let mut image = vec![0u8; image_size];
        for i in 0..sections {
            let s = pe + 24 + optional + 40 * i;
            let (va, raw, len) = (u32at(s + 12), u32at(s + 20), u32at(s + 16).min(u32at(s + 8)));
            image[va..va + len].copy_from_slice(&file[raw..raw + len]);
        }
        Some(image)
    }

    #[test]
    fn addresses_match_the_retail_exe() {
        let Some(image) = mapped_title() else {
            eprintln!("LARP_TITLE_EXE not set: skipped");
            return;
        };
        // SAFETY: `image` is the whole mapped image, alive for the call.
        unsafe { checks(image.as_ptr() as usize, image.len()) }.expect("1.0.2.1's code");
    }

    #[test]
    fn moving_wraps_round_the_day() {
        assert_eq!(moved(TIME_GAME, 21 * 60 + 5, 60), 22 * 60 + 5);
        assert_eq!(moved(TIME_STOPPED, 23 * 60 + 30, 60), 30);
        assert_eq!(moved(0, 999, -10), DAY - 10);
        assert_eq!(moved(12 * 60, 0, -60), 11 * 60);
        assert_eq!(time_name(19 * 60 + 30), "19:30");
    }
}
