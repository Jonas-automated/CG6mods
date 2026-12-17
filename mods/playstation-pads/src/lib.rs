//! PlayStation controllers, a larp mod: PS4 DualShock 4 (both revisions and
//! Sony's wireless adapter) and PS5 DualSense / DualSense Edge pads, read
//! straight from HID over USB or Bluetooth, with rumble and a light bar
//! colour. They are not XInput devices, so without Steam Input or DS4Windows
//! the game never sees them; this mod hands them to larp as a source of pads
//! ([`larp_mod_api::Pads`]), which fill the slots larp's own pads leave free.
//!
//! It hooks no game code, so it works on any game build.
//!
//! Ported from upstream larp's native HID reader (`gameinput/playstation.rs`,
//! GPL-3.0), whose DualShock 4 reading and rumble reports come from
//! FrancescoGelosoEterea/VIscosity (`hid.rs`, by marquezini). Left out: the
//! adaptive triggers, the touchpad as a mouse, button prompts, USB audio
//! haptics and everything tied to larp's internals.
//!
//! Threads: one scan thread (new pads every second), one reader per pad.
//! `poll` copies the latest snapshot and `rumble` hands the speeds to the
//! pad's reader; neither touches a device. No thread may panic (the release
//! profile aborts).

#[cfg(windows)]
mod hid;
pub mod report;

use larp_mod_api::{Mod, Pad, Pads, Str};

#[cfg(windows)]
use crate::report::{LIGHTBAR_BLUE, LIGHTBAR_OFF};

/// The light bar colour a `lightbar` setting value stands for; `None` for a
/// value that is not one of the manifest's.
pub fn parse_lightbar(value: Option<&str>) -> Option<[u8; 3]> {
    match value? {
        "blue" => Some(report::LIGHTBAR_BLUE),
        "off" => Some(report::LIGHTBAR_OFF),
        _ => None,
    }
}

/// Whether a `rumble` setting value turns rumble on (`"1"`); unset counts as on.
pub fn parse_rumble(value: Option<&str>) -> bool {
    value != Some("0")
}

static PADS: Pads = Pads {
    name: Str::of("PlayStation controllers (HID)"),
    poll,
    rumble,
};

/// The pads' latest states. Called from larp's input thread: copies a
/// snapshot and returns.
unsafe extern "C" fn poll(out: *mut Pad, max: usize) -> usize {
    #[cfg(windows)]
    if !out.is_null() && max > 0 {
        // SAFETY: larp gives `max` writable pads at `out`.
        let out = unsafe { std::slice::from_raw_parts_mut(out, max) };
        return hid::poll_into(out);
    }
    let _ = (out, max);
    0
}

/// Hands the motor speeds to the pad's reader thread.
unsafe extern "C" fn rumble(id: u64, low: u16, high: u16) {
    #[cfg(windows)]
    hid::set_rumble(id, low, high);
    let _ = (id, low, high);
}

fn init(m: Mod) -> bool {
    #[cfg(windows)]
    {
        let lightbar = match parse_lightbar(m.setting("lightbar")) {
            Some(colour) => Some(colour),
            None if m.setting("lightbar").is_none() => Some(LIGHTBAR_BLUE),
            None => {
                m.warn("unknown light bar setting: the light bar is left alone");
                None
            }
        };
        let config = hid::Config {
            rumble: parse_rumble(m.setting("rumble")),
            lightbar,
        };
        m.info(&format!(
            "rumble {}, light bar {}",
            if config.rumble { "on" } else { "off" },
            match lightbar {
                Some(c) if c == LIGHTBAR_OFF => "off",
                Some(_) => "blue",
                None => "untouched",
            }
        ));
        if !m.add_pads(&PADS) {
            m.error("larp refused the pad source: it needs a larp with mod controller support");
            return false;
        }
        if !hid::start(m, config) {
            m.error("could not start the PlayStation pad scan");
            return false;
        }
        true
    }
    #[cfg(not(windows))]
    {
        m.error("PlayStation pads are read through Windows HID only");
        false
    }
}

larp_mod_api::larp_mod!(init);

#[cfg(test)]
mod tests {
    use super::*;
    use larp_mod_api::manifest::Manifest;

    #[test]
    fn manifest_matches_the_crate() {
        let m = Manifest::parse(include_str!("../mod.toml")).expect("mod.toml parses");
        assert_eq!(m.api, larp_mod_api::API_VERSION);
        assert_eq!(m.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(m.dll, format!("{}.dll", env!("CARGO_PKG_NAME").replace('-', "_")));
        assert!(m.builds.is_empty(), "hooks no game code: any build");
        assert!(m.settings.iter().any(|s| s.key == "rumble" && s.default == "1"));
        assert!(m.settings.iter().any(|s| s.key == "lightbar" && s.default == "blue"));
    }

    #[test]
    fn every_light_bar_choice_is_understood() {
        let m = Manifest::parse(include_str!("../mod.toml")).unwrap();
        let bar = m.settings.iter().find(|s| s.key == "lightbar").unwrap();
        for choice in &bar.choices {
            assert!(parse_lightbar(Some(&choice.value)).is_some(), "{}", choice.value);
        }
        assert_eq!(parse_lightbar(Some("blue")), Some(report::LIGHTBAR_BLUE));
        assert_eq!(parse_lightbar(Some("off")), Some(report::LIGHTBAR_OFF));
        assert_eq!(parse_lightbar(Some("green")), None);
        assert_eq!(parse_lightbar(None), None);
    }

    #[test]
    fn rumble_is_on_unless_turned_off() {
        assert!(parse_rumble(Some("1")));
        assert!(parse_rumble(None));
        assert!(!parse_rumble(Some("0")));
    }

    #[test]
    fn polling_with_no_pads_returns_nothing_and_does_not_panic() {
        let mut out = [Pad::default(); 4];
        // SAFETY: four writable pads.
        assert_eq!(unsafe { poll(out.as_mut_ptr(), out.len()) }, 0);
        // SAFETY: null and zero are handled.
        assert_eq!(unsafe { poll(std::ptr::null_mut(), 4) }, 0);
        assert_eq!(unsafe { poll(out.as_mut_ptr(), 0) }, 0);
        // A pad that is not open is ignored.
        // SAFETY: plain call.
        unsafe { rumble(1, 100, 100) };
    }
}
