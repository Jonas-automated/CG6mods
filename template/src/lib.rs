//! __NAME__, a larp mod.
//!
//! `init` runs once, after the game's image is mapped and before any of its
//! code runs: the only time hooks may be placed. Check every byte you hook or
//! rely on first (see `criminal-profile` for the pattern) and place nothing if
//! one differs. Hook routines run on the game's threads: never panic in them.

use larp_mod_api::{Mod, Regs};

/// The game build the addresses below are for (1.0.2.1).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

fn init(m: Mod) -> bool {
    if m.setting("enabled") != Some("1") {
        m.info("off: nothing placed");
        return true;
    }
    if !m.build().eq_ignore_ascii_case(BUILD) {
        m.warn("not for this game build: nothing placed");
        return false;
    }
    // Check the game's bytes, then place hooks, for example:
    //
    // const TARGET: usize = 0x123_4560; // an offset into the game's image
    // const PROLOGUE: [u8; 5] = [0x48, 0x89, 0x5c, 0x24, 0x08];
    // if unsafe { m.image_bytes(TARGET, PROLOGUE.len()) } != Some(&PROLOGUE[..]) {
    //     m.warn("the game's code is not as expected: nothing placed");
    //     return false;
    // }
    // // SAFETY: inside init (no game thread runs); the prologue was checked.
    // if !unsafe { m.hook_entry(m.image_base() + TARGET, &PROLOGUE, on_target) } {
    //     return false;
    // }
    m.info("placed");
    true
}

larp_mod_api::larp_mod!(init);

/// Runs before the hooked function, with its registers (changes apply).
#[allow(dead_code)]
unsafe extern "C" fn on_target(regs: *mut Regs) {
    // SAFETY: the thunk's saved registers.
    let _regs = unsafe { &mut *regs };
}

#[cfg(test)]
mod tests {
    use larp_mod_api::manifest::Manifest;

    #[test]
    fn manifest_matches_the_crate() {
        let m = Manifest::parse(include_str!("../mod.toml")).expect("mod.toml parses");
        assert_eq!(m.api, larp_mod_api::API_VERSION);
        assert_eq!(m.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(m.dll, format!("{}.dll", env!("CARGO_PKG_NAME").replace('-', "_")));
    }
}
