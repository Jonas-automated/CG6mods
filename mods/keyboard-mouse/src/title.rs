//! What the mod knows of game build 1.0.2.1 (RVAs of the retail executable),
//! and how it checks them.
//!
//! The addresses are from skuza-oss/vodka's `mouselook.rs` (GPL-3.0, from
//! Darner's `mousehook.rs` v2026.12.04.01). Before anything is hooked or read,
//! each instruction of the title that uses one of them is compared, whole,
//! with the bytes it has in 1.0.2.1: the look's, the instructions that read
//! the pause, frontend and modal flags, the player and the HUD, and the
//! functions that walk the HUD's component table. One difference and the mod
//! hooks and reads nothing of the title. Globals are only data: they are
//! checked to lie inside the image, and read with `ReadProcessMemory` on our
//! own process, which fails instead of faulting when a pointer is stale.

/// The retail build these offsets are for (1.0.2.1, the BLAKE3 of the exe).
pub const RETAIL_BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// `look_pull(block: *mut LookInputBlock, ..)`: fills the block both cameras
/// read with their heading and pitch deltas in radians.
pub const LOOK_PULL: usize = 0x00e4_e3d0;
/// push r15 ; push r14 ; push rsi ; push rdi ; push rbp ; push rbx.
pub const LOOK_PULL_PROLOGUE: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53];
/// The engine's millisecond clock (`u32`), as `look_pull` reads it.
pub const ENGINE_TIME_MS: usize = 0x0abb_ef40;

const UI_FRONTEND_ACTIVE: usize = 0x0984_8c01;
const USER_PAUSE: usize = 0x0abb_e2e0;
const MENU_PAUSE: usize = 0x0abb_e2e1;
const SYS_PAUSE: usize = 0x0744_6278;
const EXTRA_PAUSE: usize = 0x0745_3ed0;
const UI_MODAL_MGR: usize = 0x09e2_4df8;
const LOCAL_PLAYER: usize = 0x0ab5_6e38;
const UI_HUD_MGR: usize = 0x0999_abd8;
/// The function that gives a HUD component its state (`lea rax, [rcx+0x18]`).
const HUD_STD_STATE_VFN: usize = 0x04df_8430;
/// `joaat` hashes of HUD components.
const HUD_QUICK_SELECT: u32 = 0x2c79_0e9c;
const HUD_PAUSE_MENU: u32 = 0x01c4_6ad2;
const HUD_SHOP_MENU: u32 = 0x4ce0_2008;

/// A piece of the title's code, whole instructions: where, its bytes, and
/// what it is. Each shows that an address or a field offset used here is the
/// one the title uses.
pub type Check = (usize, &'static [u8], &'static str);

/// What the 1:1 look depends on.
pub const LOOK_CHECKS: &[Check] = &[
    (LOOK_PULL, &LOOK_PULL_PROLOGUE, "the look's entry"),
    // vmovss [rsi+0x8c], xmm0: the block's input-freshness value.
    (0xe4e4d5, &[0xc5, 0xfa, 0x11, 0x86, 0x8c, 0x00, 0x00, 0x00], "the look's freshness store (+0x8c)"),
    // The sub-block at +0x340 is walked by its count at +0xc (the block's +0x34c).
    (0xe4e4fa, &[0xe8, 0x81, 0x01, 0x00, 0x00], "the look's call that walks its inputs"),
    (0xe4e68f, &[0x8b, 0x59, 0x0c, 0x48, 0x89, 0xce, 0x48, 0x85, 0xdb], "the input walk's count (+0x34c)"),
    // The heading and pitch (+0, +4) are scaled by +0x20 and +0x30 (+0x24, +0x34).
    (0xe4e50d, &[0xc5, 0xf8, 0x28, 0x06], "the look's heading and pitch read"),
    (0xe4e51a, &[0xc5, 0xf8, 0x59, 0x46, 0x20], "the look's first scale (+0x20, +0x24)"),
    (0xe4e528, &[0xc5, 0xf8, 0x28, 0x06], "the look's heading and pitch read, again"),
    (0xe4e52c, &[0xc5, 0xf8, 0x59, 0x46, 0x30], "the look's zoom scale (+0x30, +0x34)"),
    (0xe4e531, &[0xc5, 0xf8, 0x29, 0x06], "the look's heading and pitch store"),
    // mov eax, [engine time] ; mov [rsi+0x90], eax: the input's time.
    (
        0xe4e5fb,
        &[0x8b, 0x05, 0x3f, 0x09, 0xd7, 0x09, 0x89, 0x86, 0x90, 0x00, 0x00, 0x00],
        "the look's engine time read and +0x90 store",
    ),
    // seta [rsi+0x94]: the input's fresh flag.
    (0xe4e56d, &[0x0f, 0x97, 0x86, 0x94, 0x00, 0x00, 0x00], "the look's +0x94 store"),
];

/// What the screen check depends on: instructions that read each global, and
/// the HUD component walk.
pub const SCREEN_CHECKS: &[Check] = &[
    (0x1af4c2, &[0x38, 0x05, 0x39, 0x97, 0x69, 0x09], "a read of the frontend flag"),
    (0xa059, &[0x80, 0x3d, 0x80, 0x42, 0xbb, 0x0a, 0x00], "a read of the user pause flag"),
    (0xa0a8, &[0x80, 0x3d, 0x32, 0x42, 0xbb, 0x0a, 0x01], "a read of the menu pause flag"),
    (0x48ebc0, &[0x8a, 0x05, 0xb2, 0x76, 0xfb, 0x06], "a read of the system pause flag"),
    (0x11f752, &[0x8b, 0x05, 0x78, 0x47, 0x33, 0x07], "a read of the extra pause value"),
    (0x86551c, &[0x48, 0x8b, 0x05, 0xd5, 0xf8, 0x5b, 0x09], "a read of the modal manager"),
    (0x86553b, &[0x8b, 0x48, 0x14], "the modal manager's state (+0x14)"),
    (0x3c912, &[0x48, 0x8b, 0x1d, 0x1f, 0xa5, 0xb1, 0x0a], "a read of the local player"),
    (0x12ac20, &[0x48, 0x8b, 0x05, 0xb1, 0xff, 0x86, 0x09], "a read of the HUD manager"),
    (
        0x12ac27,
        &[0x0f, 0xb7, 0x50, 0x28, 0x41, 0xb8, 0x9c, 0x0e, 0x79, 0x2c, 0x48, 0x8b, 0x48, 0x20],
        "the HUD table's count (+0x28) and entries (+0x20)",
    ),
    (0xe87b0, &[0x56, 0x66, 0x85, 0xd2, 0x74, 0x57, 0x0f, 0xb7], "the HUD table's search"),
    (0xe87fe, &[0x48, 0x8b, 0x48, 0x08, 0x48, 0x85, 0xc9, 0x74], "the HUD table's component (+8 of a 16-byte entry)"),
    (HUD_STD_STATE_VFN, &[0x48, 0x8d, 0x41, 0x18, 0xc3], "the HUD component state function"),
    (
        0x522_9570,
        &[
            0x48, 0x83, 0xec, 0x28, 0x48, 0x8b, 0x01, 0x48, 0x8d, 0x15, 0xb2, 0xee, 0xbc, 0xff, 0x48, 0x8b, 0x40,
            0x28, 0x48, 0x39, 0xd0, 0x75, 0x0d, 0x48, 0x83, 0xc1, 0x18, 0x48, 0x83, 0xc4, 0x28, 0xe9, 0x0c, 0x00,
            0x00, 0x00, 0xff, 0xd0, 0x48, 0x89, 0xc1, 0xeb, 0xf0,
        ],
        "the HUD component's state lookup",
    ),
    (
        0x522_95a0,
        &[
            0x56, 0x53, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xce, 0x0f, 0xb6, 0x49, 0x22, 0xe8, 0x4e, 0x00, 0x00,
            0x00, 0x0f, 0xb7, 0x4e, 0x20, 0x89, 0xc3, 0xe8, 0x33, 0x00, 0x00, 0x00, 0x89, 0xc1, 0x31, 0xc0, 0x84,
            0xc9, 0x75, 0x1b, 0x84, 0xdb, 0x74, 0x17, 0x8b, 0x76, 0x1c, 0x89, 0xf1, 0xe8, 0x2d, 0x6e, 0xe6, 0xff,
            0x89, 0xf1, 0x89, 0xc3, 0xe8, 0x94, 0xad, 0xb7, 0xff, 0x34, 0x01, 0x08, 0xd8, 0x48, 0x83, 0xc4, 0x28,
            0x5b, 0x5e, 0xc3,
        ],
        "the HUD component's visibility (+0x34, +0x38, +0x3a)",
    ),
];

/// The globals the screen check and the look read: where, and how many bytes.
pub const GLOBALS: &[(usize, usize)] = &[
    (UI_FRONTEND_ACTIVE, 1),
    (USER_PAUSE, 1),
    (MENU_PAUSE, 1),
    (SYS_PAUSE, 1),
    (EXTRA_PAUSE, 4),
    (UI_MODAL_MGR, 8),
    (LOCAL_PLAYER, 8),
    (UI_HUD_MGR, 8),
    (ENGINE_TIME_MS, 4),
];

/// Compares every [`Check`] of `list` with the bytes `bytes(rva, len)` gives,
/// and that every global is inside an image of `image_size` bytes. `Err`
/// says the first thing that is not as expected.
pub fn verify<'a>(
    bytes: impl Fn(usize, usize) -> Option<&'a [u8]>,
    image_size: usize,
    list: &[Check],
    globals: bool,
) -> Result<(), String> {
    for &(at, code, what) in list {
        if bytes(at, code.len()) != Some(code) {
            return Err(format!("{what} at title+{at:#x} is not as expected"));
        }
    }
    if globals {
        for &(rva, size) in GLOBALS {
            if rva.checked_add(size).is_none_or(|end| end > image_size) {
                return Err(format!("the global at title+{rva:#x} is outside the image"));
            }
        }
    }
    Ok(())
}

/// `ptr_ok` of vodka's: a pointer worth reading through.
pub fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 3) == 0
}

/// Reads a `T` at `addr` of this process; `None` if it cannot be read.
/// (`ReadProcessMemory` on ourselves fails on an address that is not mapped,
/// where a plain read would fault.)
pub fn read<T: Copy>(addr: u64) -> Option<T> {
    if addr < 0x1_0000 || (addr >> 47) != 0 {
        return None;
    }
    #[cfg(windows)]
    {
        use std::mem::MaybeUninit;
        use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let mut value = MaybeUninit::<T>::uninit();
        let mut got = 0usize;
        // SAFETY: the buffer is `size_of::<T>()` writable bytes; the call
        // reports unreadable memory instead of touching it.
        let ok = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                addr as usize as *const _,
                value.as_mut_ptr().cast(),
                size_of::<T>(),
                &mut got,
            )
        };
        // SAFETY: all `size_of::<T>()` bytes were written (checked), and `T`
        // is only ever an integer here.
        (ok != 0 && got == size_of::<T>()).then(|| unsafe { value.assume_init() })
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn byte(base: usize, rva: usize) -> Option<u8> {
    read::<u8>((base + rva) as u64)
}

/// Whether a HUD component of `hash` shows, in the HUD manager's sorted table
/// (`entries`, `count` 16-byte entries: hash at +0, component at +8), as the
/// title's component state function judges it. `None`: missing or not a
/// component this check knows.
fn hud_comp_visible(base: usize, entries: u64, count: usize, hash: u32) -> Option<bool> {
    let (mut lo, mut hi) = (0usize, count);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let entry = entries + (mid * 16) as u64;
        match read::<u32>(entry)?.cmp(&hash) {
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
            std::cmp::Ordering::Equal => {
                let comp = read::<u64>(entry + 8)?;
                if !ptr_ok(comp) {
                    return None;
                }
                let vtbl = read::<u64>(comp)?;
                if !ptr_ok(vtbl) || read::<u64>(vtbl + 0x28)? != (base + HUD_STD_STATE_VFN) as u64 {
                    return None;
                }
                if read::<u8>(comp + 0x3a)? != 2 || read::<u16>(comp + 0x38)? != 0 {
                    return Some(false);
                }
                let vis = read::<u32>(comp + 0x34)?;
                return Some((vis & 2) != 0 || (vis & 1) == 0);
            }
        }
    }
    None
}

/// The HUD manager's table: (entries, count).
fn hud_table(base: usize) -> Option<(u64, usize)> {
    let mgr = read::<u64>((base + UI_HUD_MGR) as u64)?;
    if !ptr_ok(mgr) {
        return None;
    }
    let entries = read::<u64>(mgr + 0x20)?;
    let count = read::<u16>(mgr + 0x28)? as usize;
    ((1..=4096).contains(&count) && ptr_ok(entries)).then_some((entries, count))
}

/// The weapon / equipment / radio wheel shows (and no pause or shop menu).
pub fn radial_wheel_active(base: usize) -> bool {
    let flags = [UI_FRONTEND_ACTIVE, USER_PAUSE, MENU_PAUSE, SYS_PAUSE];
    for rva in flags {
        if byte(base, rva) != Some(0) {
            return false;
        }
    }
    if read::<u64>((base + LOCAL_PLAYER) as u64).is_none_or(|p| p == 0) {
        return false;
    }
    let Some((entries, count)) = hud_table(base) else { return false };
    let visible = |hash| hud_comp_visible(base, entries, count, hash).unwrap_or(false);
    !visible(HUD_PAUSE_MENU) && !visible(HUD_SHOP_MENU) && visible(HUD_QUICK_SELECT)
}

/// Why the mouse is not the look's now, of the title's screens: frontend,
/// pause, no player yet, the pause or shop menu, a modal; `None` in the world
/// (the weapon wheel included). A value that cannot be read is not a screen.
pub fn screen_shown(base: usize) -> Option<&'static str> {
    for (rva, why) in [
        (UI_FRONTEND_ACTIVE, "frontend"),
        (USER_PAUSE, "user pause"),
        (MENU_PAUSE, "menu pause"),
        (SYS_PAUSE, "system pause"),
    ] {
        if byte(base, rva).is_some_and(|b| b != 0) {
            return Some(why);
        }
    }
    if read::<u64>((base + LOCAL_PLAYER) as u64) == Some(0) {
        return Some("no local player");
    }
    if let Some((entries, count)) = hud_table(base) {
        let shown = |hash| hud_comp_visible(base, entries, count, hash).unwrap_or(false);
        if shown(HUD_PAUSE_MENU) {
            return Some("pause menu");
        }
        if shown(HUD_SHOP_MENU) {
            return Some("shop menu");
        }
    }
    if read::<u32>((base + EXTRA_PAUSE) as u64).is_some_and(|v| v != 0) {
        return Some("extra pause");
    }
    let modal = read::<u64>((base + UI_MODAL_MGR) as u64)?;
    if ptr_ok(modal) && read::<u32>(modal + 0x14).is_some_and(|v| v != 0) {
        return Some("modal");
    }
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn verify_finds_the_one_byte_that_differs() {
        let image: Vec<u8> = (0..=255u8).cycle().take(0x400).collect();
        let list: &[Check] = &[(0x10, &[0x10, 0x11, 0x12], "a"), (0x100, &[0x00, 0x01], "b")];
        let ok = |at: usize, len: usize| image.get(at..at + len);
        assert!(verify(ok, 0x400, list, false).is_ok());
        let bad = |at: usize, len: usize| image.get(at..at + len).map(|_| &[0u8; 1][..]);
        assert!(verify(bad, 0x400, list, false).unwrap_err().contains("title+0x10"));
        let past = |at: usize, len: usize| image.get(at..at + len);
        assert!(verify(past, 0x400, &[(0x3ff, &[0xff, 0x00], "c")], false).is_err());
        // Globals have to be inside the image.
        assert!(verify(ok, 0x400, &[], true).unwrap_err().contains("outside"));
        assert!(verify(ok, 0x1_0000_0000, &[], true).is_ok());
    }

    #[test]
    fn every_check_is_a_whole_unique_place() {
        for list in [LOOK_CHECKS, SCREEN_CHECKS] {
            for (i, (at, code, what)) in list.iter().enumerate() {
                assert!(!code.is_empty(), "{what}");
                assert!(!list[..i].iter().any(|(o, ..)| o == at), "{what} twice");
            }
        }
        assert!(LOOK_CHECKS[0].1 == LOOK_PULL_PROLOGUE);
    }

    #[test]
    fn screens_follow_the_flags_the_hud_and_the_modal() {
        // A stand-in image as large as the globals reach (zeroed pages are only
        // committed when touched); the HUD table, its vtable and components
        // are local to the test.
        let size = GLOBALS.iter().map(|(rva, size)| rva + size).max().unwrap() + 16;
        let image = reserve(size);
        let image_base = image as usize;
        let put = |rva: usize, bytes: &[u8]| {
            for (i, b) in bytes.iter().enumerate() {
                // SAFETY: inside the committed pages of `image` (see `reserve`).
                unsafe { *image.add(rva + i) = *b };
            }
        };
        let vtable: [Cell<u64>; 6] = Default::default();
        vtable[5].set((image_base + HUD_STD_STATE_VFN) as u64);
        let components: [[Cell<u64>; 8]; 3] = Default::default();
        let entries: [[Cell<u64>; 2]; 3] = Default::default();
        let mut hashes = [HUD_PAUSE_MENU, HUD_QUICK_SELECT, HUD_SHOP_MENU];
        hashes.sort_unstable();
        for (i, hash) in hashes.into_iter().enumerate() {
            components[i][0].set(vtable.as_ptr() as u64);
            entries[i][0].set(u64::from(hash));
            entries[i][1].set(components[i].as_ptr() as u64);
        }
        let hud: [Cell<u64>; 6] = Default::default();
        hud[4].set(entries.as_ptr() as u64);
        hud[5].set(entries.len() as u64);
        let modal: [Cell<u32>; 6] = Default::default();
        // The component of a hash, by its place in the sorted table.
        let comp_of = |hash: u32| hashes.iter().position(|h| *h == hash).unwrap();
        let world = || screen_shown(image_base);

        // No player yet.
        assert_eq!(world(), Some("no local player"));
        put(LOCAL_PLAYER, &(image_base as u64).to_le_bytes());
        put(UI_HUD_MGR, &(hud.as_ptr() as u64).to_le_bytes());
        put(UI_MODAL_MGR, &(modal.as_ptr() as u64).to_le_bytes());
        assert_eq!(world(), None);
        assert!(!radial_wheel_active(image_base));
        for (rva, why) in [
            (UI_FRONTEND_ACTIVE, "frontend"),
            (USER_PAUSE, "user pause"),
            (MENU_PAUSE, "menu pause"),
            (SYS_PAUSE, "system pause"),
        ] {
            put(rva, &[1]);
            assert_eq!(world(), Some(why));
            put(rva, &[0]);
            assert_eq!(world(), None);
        }
        put(EXTRA_PAUSE, &1u32.to_le_bytes());
        assert_eq!(world(), Some("extra pause"));
        put(EXTRA_PAUSE, &0u32.to_le_bytes());
        // A component shows when its state byte (+0x3a) is 2 and its flags (+0x34) say so.
        let show = |hash: u32, on: bool| components[comp_of(hash)][7].set(if on { 2 << 16 } else { 0 });
        show(HUD_PAUSE_MENU, true);
        assert_eq!(world(), Some("pause menu"));
        show(HUD_PAUSE_MENU, false);
        show(HUD_SHOP_MENU, true);
        assert_eq!(world(), Some("shop menu"));
        show(HUD_SHOP_MENU, false);
        // The weapon wheel is the world, and is told apart.
        show(HUD_QUICK_SELECT, true);
        assert_eq!(world(), None);
        assert!(radial_wheel_active(image_base));
        show(HUD_PAUSE_MENU, true);
        assert!(!radial_wheel_active(image_base));
        show(HUD_PAUSE_MENU, false);
        show(HUD_QUICK_SELECT, false);
        assert!(!radial_wheel_active(image_base));
        // A modal.
        modal[5].set(1);
        assert_eq!(world(), Some("modal"));
        modal[5].set(0);
        assert_eq!(world(), None);
        // A table whose component is not the title's kind is no screen.
        vtable[5].set(0);
        show(HUD_PAUSE_MENU, true);
        assert_eq!(world(), None);
        // An unreadable pointer is no screen either, and does not fault.
        put(UI_MODAL_MGR, &0x7fff_dead_0000u64.to_le_bytes());
        assert_eq!(world(), None);
        release(image, size);
    }

    /// `size` bytes of zeroed, committed memory, for a stand-in image.
    fn reserve(size: usize) -> *mut u8 {
        let v = vec![0u8; size].into_boxed_slice();
        Box::leak(v).as_mut_ptr()
    }

    fn release(ptr: *mut u8, size: usize) {
        // SAFETY: made by `reserve` with this size.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, size)) });
    }
}
