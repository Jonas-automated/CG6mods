//! `bindings.ini`: which keys and mouse buttons press which pad buttons.
//!
//! The format and the key names are skuza-oss/vodka's (GPL-3.0; its
//! `gameinput/mnk.rs`, from Darner's `mnk.rs` v2026.12.04.01): one
//! `Target = Key, Key, ...` per line, `#` starts a comment, `none` unbinds.
//!
//! - Pad buttons: `A B X Y LB RB LS RS Menu View DpadUp DpadDown DpadLeft
//!   DpadRight`; triggers `LT RT`; the left stick's ways `MoveLeft MoveRight
//!   MoveDown MoveUp`; the right stick's `LookLeft LookRight LookDown LookUp`.
//! - Keys: letters, digits, `Shift Ctrl Alt Space Enter Esc Tab ...`, `F1`..`F12`,
//!   `Num0`..`Num9`, `0x..` for any virtual key, the mouse's `Mouse1` (left) to
//!   `Mouse5`, and `WheelUp` / `WheelDown`.
//! - `Sprint` (keys) with `SprintMode` (`tap`, `holda`, `click`, `hold`):
//!   while moving with one held, the pad sprints the way a pad would.
//! - `Sensitivity` (the stick look's), `AimSensitivity` (radians per mouse
//!   count of the 1:1 aim), `NativeAim` and `InvertY` (0 or 1),
//!   `RightStickMouse` (the key that makes the mouse a steady right stick, Alt).
//!
//! A line that does not read is skipped with a warning; the rest still count.
//! Settings only vodka has (its control-system bridge, key-cap prompts, vehicle
//! options) are noted once and ignored.

use std::path::Path;

use larp_mod_api::buttons::{
    A, B, DOWN, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, RIGHT, RIGHT_SHOULDER, RIGHT_STICK, UP, VIEW, X, Y,
};

/// The wheel as two pseudo virtual keys (0x0E and 0x0F are unassigned).
pub const WHEEL_UP: u8 = 0x0E;
pub const WHEEL_DOWN: u8 = 0x0F;

/// The file's name, in the mod's folder.
pub const FILE: &str = "bindings.ini";

pub const BUTTONS: &[(&str, u32)] = &[
    ("A", A),
    ("B", B),
    ("X", X),
    ("Y", Y),
    ("LB", LEFT_SHOULDER),
    ("RB", RIGHT_SHOULDER),
    ("LS", LEFT_STICK),
    ("RS", RIGHT_STICK),
    ("Menu", MENU),
    ("View", VIEW),
    ("DpadUp", UP),
    ("DpadDown", DOWN),
    ("DpadLeft", LEFT),
    ("DpadRight", RIGHT),
];

/// The triggers, the left stick's four ways and the right stick's.
pub const AXES: [&str; 10] =
    ["LT", "RT", "MoveLeft", "MoveRight", "MoveDown", "MoveUp", "LookLeft", "LookRight", "LookDown", "LookUp"];
pub const AXIS_LT: usize = 0;
pub const AXIS_RT: usize = 1;
/// `MoveLeft`, `MoveRight`, `MoveDown`, `MoveUp` are `AXIS_MOVE..AXIS_MOVE + 4`.
pub const AXIS_MOVE: usize = 2;

/// Settings of vodka's that belong to what this mod leaves out (its
/// control-system bridge, prompts, vehicles and aircraft, the menu pointer).
/// They are accepted and ignored.
const VODKA_ONLY: &[&str] = &[
    "Enabled",
    "MenuMouse",
    "Prompts",
    "AutoPadLayout",
    "KeyboardDriving",
    "VehicleAutoCenter",
    "NativeActions",
    "WheelWeaponSwitch",
    "Headlights",
    "QuickThrow",
    "SwitchShoulder",
    "Dive",
    "VehicleAim",
    "Focus",
    "Horn",
    "Handbrake",
    "AircraftYawLeft",
    "AircraftYawRight",
    "AircraftPitchForward",
    "AircraftPitchBack",
    "AircraftGear",
];

/// The layout written when there is no `bindings.ini`: vodka's default PC
/// layout, less the settings this mod does not have.
pub const DEFAULT_INI: &str = "\
# Keyboard and mouse bindings (the format is skuza-oss/vodka's).
# One `Target = Key, Key` per line; `none` unbinds. Keys: letters, digits, Shift, Ctrl,
# Alt, Space, Enter, Esc, Tab, Backspace, arrows, F1-F12, Num0-Num9, Mouse1-Mouse5,
# WheelUp, WheelDown, or 0x.. for any virtual key. Restart the game to apply changes.
# F6 in game frees the mouse (and takes it back); F10 is larp's own menu.
Sensitivity = 0.135
NativeAim = 1
AimSensitivity = 0.0015
InvertY = 0
SprintMode = tap
Sprint = none
RightStickMouse = Alt
MoveUp = W
MoveDown = S
MoveLeft = A
MoveRight = D
RT = Mouse1
LT = Mouse2
A = Shift, Enter
B = R, Backspace
X = Space, X
Y = F
LB = Tab
RB = Q, Mouse5
LS = Ctrl
RS = C, Mouse3
Menu = Esc
View = V
DpadUp = Up
DpadDown = Down
DpadLeft = Left
DpadRight = E, Right
LookUp = I
LookDown = K
LookLeft = J
LookRight = L
";

/// How the pad sprints for a `Sprint` key (`SprintMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SprintMode {
    /// A tapped over and over while moving (GTA's own way).
    #[default]
    TapA,
    /// A held while moving.
    HoldA,
    /// The left stick clicked once as the player starts moving.
    Click,
    /// The left stick held in while moving.
    HoldLs,
}

impl SprintMode {
    fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "click" => Self::Click,
            "hold" | "holdls" => Self::HoldLs,
            "tap" | "tapa" => Self::TapA,
            "holda" => Self::HoldA,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bindings {
    /// (virtual key, pad button bit) pairs.
    pub buttons: Vec<(u8, u32)>,
    /// Keys of each of [`AXES`].
    pub axes: [Vec<u8>; 10],
    /// The stick look's sensitivity (`Sensitivity`).
    pub sensitivity: f32,
    pub sprint: Vec<u8>,
    pub sprint_mode: SprintMode,
    /// Radians per count of the 1:1 aim; `None`: the default.
    pub aim_sensitivity: Option<f32>,
    pub native_aim: bool,
    pub invert_y: bool,
    /// The key that makes the mouse a steady right stick; 0: none.
    pub right_stick_mouse: u8,
}

impl Default for Bindings {
    fn default() -> Self {
        Bindings {
            buttons: Vec::new(),
            axes: Default::default(),
            sensitivity: 0.045,
            sprint: Vec::new(),
            sprint_mode: SprintMode::default(),
            aim_sensitivity: None,
            native_aim: true,
            invert_y: false,
            right_stick_mouse: 0x12,
        }
    }
}

impl Bindings {
    /// Whether any pad button, trigger or stick direction is bound.
    pub fn has_actions(&self) -> bool {
        !self.buttons.is_empty() || self.axes.iter().any(|a| !a.is_empty())
    }

    /// Every virtual key the bindings read, once each.
    pub fn used_keys(&self) -> Vec<u8> {
        let mut seen = [false; 256];
        let mut keys = Vec::new();
        let all = self
            .buttons
            .iter()
            .map(|&(vk, _)| vk)
            .chain(self.axes.iter().flatten().copied())
            .chain(self.sprint.iter().copied())
            .chain((self.right_stick_mouse != 0).then_some(self.right_stick_mouse));
        for vk in all {
            if vk != 0 && !std::mem::replace(&mut seen[usize::from(vk)], true) {
                keys.push(vk);
            }
        }
        keys
    }
}

/// What reading a file gave.
#[derive(Debug)]
pub struct Parsed {
    pub bindings: Bindings,
    /// One for each line that did not read.
    pub warnings: Vec<String>,
    /// The vodka-only settings that were there, for one line in the log.
    pub ignored: Vec<String>,
}

fn flag(input: &str) -> Option<bool> {
    match input.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

fn is_unbound(input: &str) -> bool {
    matches!(input.trim().to_ascii_lowercase().as_str(), "" | "none" | "unbound" | "off")
}

fn positive(input: &str) -> Option<f32> {
    input.trim().parse::<f32>().ok().filter(|s| s.is_finite() && *s > 0.0)
}

/// A key's name as a virtual key code (the mouse's buttons are 1, 2, 4, 5
/// and 6, as `GetAsyncKeyState` has them; the wheel is two pseudo keys).
pub fn key(name: &str) -> Option<u8> {
    let name = name.trim().to_ascii_uppercase();
    if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(name.as_bytes()[0]);
    }
    if let Some(hex) = name.strip_prefix("0X") {
        return u8::from_str_radix(hex, 16).ok().filter(|v| *v > 0 && *v < 255);
    }
    Some(match name.as_str() {
        "MOUSE1" | "LMB" | "LEFTMOUSE" => 1,
        "MOUSE2" | "RMB" | "RIGHTMOUSE" => 2,
        "MOUSE3" | "MMB" => 4,
        "MOUSE4" | "XBUTTON1" => 5,
        "MOUSE5" | "XBUTTON2" => 6,
        "WHEELUP" => WHEEL_UP,
        "WHEELDOWN" => WHEEL_DOWN,
        "BACKSPACE" | "BACK" => 8,
        "TAB" => 9,
        "ENTER" | "RETURN" => 13,
        "SHIFT" => 16,
        "LSHIFT" | "LEFT_SHIFT" | "LEFTSHIFT" => 0xA0,
        "RSHIFT" | "RIGHT_SHIFT" | "RIGHTSHIFT" => 0xA1,
        "CTRL" | "CONTROL" => 17,
        "LCTRL" | "LCONTROL" | "LEFT_CTRL" | "LEFTCTRL" => 0xA2,
        "RCTRL" | "RCONTROL" | "RIGHT_CTRL" | "RIGHTCTRL" => 0xA3,
        "ALT" | "MENU" => 18,
        "LALT" | "LMENU" | "LEFT_ALT" | "LEFTALT" => 0xA4,
        "RALT" | "RMENU" | "RIGHT_ALT" | "RIGHTALT" => 0xA5,
        "CAPSLOCK" | "CAPS" => 0x14,
        "ESC" | "ESCAPE" => 27,
        "SPACE" | "SPACEBAR" => 32,
        "PAGEUP" | "PGUP" => 0x21,
        "PAGEDOWN" | "PGDN" => 0x22,
        "END" => 0x23,
        "HOME" => 0x24,
        "LEFT" | "ARROW_LEFT" => 37,
        "UP" | "ARROW_UP" => 38,
        "RIGHT" | "ARROW_RIGHT" => 39,
        "DOWN" | "ARROW_DOWN" => 40,
        "INSERT" | "INS" => 0x2D,
        "DELETE" | "DEL" => 0x2E,
        "NUM0" | "NUMPAD0" => 0x60,
        "NUM1" | "NUMPAD1" => 0x61,
        "NUM2" | "NUMPAD2" => 0x62,
        "NUM3" | "NUMPAD3" => 0x63,
        "NUM4" | "NUMPAD4" => 0x64,
        "NUM5" | "NUMPAD5" => 0x65,
        "NUM6" | "NUMPAD6" => 0x66,
        "NUM7" | "NUMPAD7" => 0x67,
        "NUM8" | "NUMPAD8" => 0x68,
        "NUM9" | "NUMPAD9" => 0x69,
        "F1" => 0x70,
        "F2" => 0x71,
        "F3" => 0x72,
        "F4" => 0x73,
        "F5" => 0x74,
        "F6" => 0x75,
        "F7" => 0x76,
        "F8" => 0x77,
        "F9" => 0x78,
        "F10" => 0x79,
        "F11" => 0x7A,
        "F12" => 0x7B,
        "SEMICOLON" => 0xBA,
        "EQUALS" | "PLUS" => 0xBB,
        "COMMA" => 0xBC,
        "MINUS" => 0xBD,
        "PERIOD" | "DOT" => 0xBE,
        "SLASH" => 0xBF,
        "GRAVE" | "TILDE" => 0xC0,
        "LBRACKET" => 0xDB,
        "BACKSLASH" => 0xDC,
        "RBRACKET" => 0xDD,
        "QUOTE" | "APOSTROPHE" => 0xDE,
        _ => return None,
    })
}

/// Whether `vk` is one of the mouse's buttons (`Mouse1`..`Mouse5`).
pub fn is_mouse_button(vk: u8) -> bool {
    matches!(vk, 1 | 2 | 4..=6)
}

/// A comma-separated list of keys; `Err` names the first that is not one.
fn keys(input: &str) -> Result<Vec<u8>, String> {
    if is_unbound(input) {
        return Ok(Vec::new());
    }
    input.split(',').map(|k| key(k).ok_or_else(|| format!("{:?} is not a key", k.trim()))).collect()
}

/// Reads a file's text. Never fails: a line that does not read is a warning.
pub fn parse(text: &str) -> Parsed {
    let mut b = Bindings::default();
    let mut warnings = Vec::new();
    let mut ignored: Vec<String> = Vec::new();
    for (i, line) in text.trim_start_matches('\u{FEFF}').lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || (line.starts_with('[') && line.ends_with(']')) {
            continue;
        }
        let n = i + 1;
        let Some((out, input)) = line.split_once('=') else {
            warnings.push(format!("line {n}: {line:?} is not `Name = Keys`, skipped"));
            continue;
        };
        let (out, input) = (out.trim(), input.trim());
        let bad = |why: &str| format!("line {n}: {line:?}: {why}, skipped");
        let result: Result<(), String> = (|| {
            if out.eq_ignore_ascii_case("Sensitivity") {
                b.sensitivity = positive(input).ok_or_else(|| bad("not a positive number"))?;
            } else if out.eq_ignore_ascii_case("AimSensitivity") || out.eq_ignore_ascii_case("MouseSensitivity") {
                b.aim_sensitivity = Some(positive(input).ok_or_else(|| bad("not a positive number"))?);
            } else if out.eq_ignore_ascii_case("NativeAim") {
                b.native_aim = flag(input).ok_or_else(|| bad("not 0 or 1"))?;
            } else if out.eq_ignore_ascii_case("InvertY") {
                b.invert_y = flag(input).ok_or_else(|| bad("not 0 or 1"))?;
            } else if out.eq_ignore_ascii_case("SprintMode") {
                b.sprint_mode = SprintMode::parse(input).ok_or_else(|| bad("not tap, holda, click or hold"))?;
            } else if out.eq_ignore_ascii_case("Sprint") {
                b.sprint.extend(keys(input).map_err(|e| bad(&e))?);
            } else if out.eq_ignore_ascii_case("RightStickMouse") || out.eq_ignore_ascii_case("right_stick_mouse") {
                // One key; a list takes its first, as vodka does for single-key actions.
                b.right_stick_mouse = keys(input).map_err(|e| bad(&e))?.first().copied().unwrap_or(0);
            } else if let Some((_, bit)) = BUTTONS.iter().find(|(name, _)| name.eq_ignore_ascii_case(out)) {
                let list = keys(input).map_err(|e| bad(&e))?;
                b.buttons.extend(list.into_iter().map(|k| (k, *bit)));
            } else if let Some(axis) = AXES.iter().position(|s| s.eq_ignore_ascii_case(out)) {
                let list = keys(input).map_err(|e| bad(&e))?;
                b.axes[axis].extend(list);
            } else if VODKA_ONLY.iter().any(|s| s.eq_ignore_ascii_case(out)) {
                ignored.push(out.to_owned());
            } else {
                return Err(format!("line {n}: {out:?} is not a setting or pad control, skipped"));
            }
            Ok(())
        })();
        if let Err(w) = result {
            warnings.push(w);
        }
    }
    Parsed { bindings: b, warnings, ignored }
}

/// What reading the mod's file gave, and what to say about it.
#[derive(Debug)]
pub struct Loaded {
    pub bindings: Bindings,
    pub warnings: Vec<String>,
    pub ignored: Vec<String>,
    /// The default file was written (there was none).
    pub created: bool,
    /// The bindings are the default ones, because the file could not be read
    /// or binds nothing.
    pub fell_back: Option<String>,
}

/// Reads `<dir>/bindings.ini`, writing the default one first if there is
/// none. A file that cannot be read, or binds no action, gives the default
/// bindings (and says why in `fell_back`).
pub fn load_or_create(dir: &Path) -> Loaded {
    let path = dir.join(FILE);
    let mut created = false;
    let mut fell_back = None;
    let mut text = None;
    match std::fs::read(&path) {
        Ok(bytes) => text = Some(String::from_utf8_lossy(&bytes).into_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match std::fs::write(&path, DEFAULT_INI) {
            Ok(()) => {
                created = true;
                text = Some(DEFAULT_INI.to_owned());
            }
            Err(e) => fell_back = Some(format!("{} could not be written ({e}): the default bindings", path.display())),
        },
        Err(e) => fell_back = Some(format!("{} could not be read ({e}): the default bindings", path.display())),
    }
    let mut parsed = parse(text.as_deref().unwrap_or(DEFAULT_INI));
    if text.is_some() && !parsed.bindings.has_actions() {
        fell_back = Some(format!("{} binds no action: the default bindings", path.display()));
    }
    if fell_back.is_some() {
        // Keep the file's own preferences; only the keys come from the default.
        let default = parse(DEFAULT_INI).bindings;
        let prefs = parsed.bindings;
        parsed.bindings = Bindings {
            buttons: default.buttons,
            axes: default.axes,
            sprint: default.sprint,
            ..prefs
        };
    }
    Loaded {
        bindings: parsed.bindings,
        warnings: parsed.warnings,
        ignored: parsed.ignored,
        created,
        fell_back,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_file_reads_without_a_warning() {
        let p = parse(DEFAULT_INI);
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
        assert!(p.ignored.is_empty());
        let b = p.bindings;
        assert_eq!(b.axes[AXIS_RT], vec![1]);
        assert_eq!(b.axes[AXIS_LT], vec![2]);
        assert_eq!(b.axes[AXIS_MOVE + 3], vec![b'W']);
        assert_eq!(b.axes[AXIS_MOVE + 2], vec![b'S']);
        assert!(b.buttons.contains(&(16, A)) && b.buttons.contains(&(13, A)));
        assert!(b.buttons.contains(&(32, X)));
        assert!(b.buttons.contains(&(9, LEFT_SHOULDER)));
        assert!(b.buttons.contains(&(6, RIGHT_SHOULDER)) && b.buttons.contains(&(b'Q', RIGHT_SHOULDER)));
        assert!(b.buttons.contains(&(27, MENU)));
        assert_eq!(b.sensitivity, 0.135);
        assert_eq!(b.aim_sensitivity, Some(0.0015));
        assert!(b.native_aim && !b.invert_y);
        assert!(b.sprint.is_empty());
        assert_eq!(b.sprint_mode, SprintMode::TapA);
        assert_eq!(b.right_stick_mouse, 0x12);
    }

    #[test]
    fn a_missing_file_is_written_and_reads_back() {
        let dir = std::env::temp_dir().join(format!("km-bindings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let _ = std::fs::remove_file(dir.join(FILE));
        let first = load_or_create(&dir);
        assert!(first.created && first.fell_back.is_none() && first.warnings.is_empty());
        assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), DEFAULT_INI);
        let second = load_or_create(&dir);
        assert!(!second.created);
        assert_eq!(second.bindings, first.bindings);
        assert_eq!(second.bindings, parse(DEFAULT_INI).bindings);
        // A file of the user's is left alone.
        std::fs::write(dir.join(FILE), "RT = Mouse2\n").unwrap();
        let mine = load_or_create(&dir);
        assert_eq!(mine.bindings.axes[AXIS_RT], vec![2]);
        assert!(mine.bindings.axes[AXIS_LT].is_empty());
        assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), "RT = Mouse2\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_that_binds_nothing_gets_the_default_keys_and_keeps_its_preferences() {
        let dir = std::env::temp_dir().join(format!("km-bindings-empty-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE), "InvertY = 1\n").unwrap();
        let l = load_or_create(&dir);
        assert!(l.fell_back.is_some());
        assert!(l.bindings.invert_y);
        assert_eq!(l.bindings.axes[AXIS_RT], vec![1]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bad_lines_warn_one_each_and_the_rest_still_count() {
        let p = parse(
            "A = Space\nB = Nonsense\nthis line is wrong\nFoo = X\nSensitivity = -1\n\
             InvertY = maybe\nX = Q, Mouse4 # fine\n",
        );
        assert_eq!(p.warnings.len(), 5, "{:?}", p.warnings);
        assert!(p.warnings[0].starts_with("line 2"));
        assert!(p.warnings[1].starts_with("line 3"));
        assert!(p.warnings[2].starts_with("line 4"));
        assert_eq!(p.bindings.buttons, vec![(32, A), (b'Q', X), (5, X)]);
        assert_eq!(p.bindings.sensitivity, 0.045);
        assert!(!p.bindings.invert_y);
    }

    #[test]
    fn vodka_only_settings_are_noted_not_warned() {
        let p = parse("Headlights = H\nNativeActions = 1\nAircraftGear = G\nA = Space\n");
        assert!(p.warnings.is_empty());
        assert_eq!(p.ignored, vec!["Headlights", "NativeActions", "AircraftGear"]);
        assert_eq!(p.bindings.buttons.len(), 1);
    }

    #[test]
    fn key_names() {
        assert_eq!(key("w"), Some(b'W'));
        assert_eq!(key(" 7 "), Some(b'7'));
        assert_eq!(key("Mouse1"), Some(1));
        assert_eq!(key("lmb"), Some(1));
        assert_eq!(key("Mouse3"), Some(4));
        assert_eq!(key("Mouse5"), Some(6));
        assert_eq!(key("WheelUp"), Some(WHEEL_UP));
        assert_eq!(key("wheeldown"), Some(WHEEL_DOWN));
        assert_eq!(key("0x41"), Some(0x41));
        assert_eq!(key("0x00"), None);
        assert_eq!(key("0xFF"), None);
        assert_eq!(key("Shift"), Some(16));
        assert_eq!(key("F12"), Some(0x7B));
        assert_eq!(key("Num5"), Some(0x65));
        assert_eq!(key("nope"), None);
        assert!(is_mouse_button(key("Mouse4").unwrap()) && !is_mouse_button(WHEEL_UP) && !is_mouse_button(3));
    }

    #[test]
    fn unbinding_and_comments() {
        let p = parse(
            "# nothing\n[section]\nRT = none\nLT = Mouse2, WheelDown # two\nSprint = Shift\nSprintMode = holda\n",
        );
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
        assert!(p.bindings.axes[AXIS_RT].is_empty());
        assert_eq!(p.bindings.axes[AXIS_LT], vec![2, WHEEL_DOWN]);
        assert_eq!(p.bindings.sprint, vec![16]);
        assert_eq!(p.bindings.sprint_mode, SprintMode::HoldA);
        assert_eq!(p.bindings.used_keys(), vec![2, WHEEL_DOWN, 16, 0x12]);
    }
}
