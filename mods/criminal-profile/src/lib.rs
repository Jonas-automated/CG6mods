//! Criminal profile, a larp mod for GTA VI build 1.0.2.1 only.
//!
//! The title keeps a "temperament" entry for each player character (Jason
//! 0x257E5BAC, Lucia 0x2FE5AF54): a score from -100 to +10 (+0x144, an
//! `f32`; the title names its bands Professional, Hardened, Violent and
//! Psycho) and a condition (+0x148, an `i32`: 0 normal, 1 and 2 "cracked",
//! 3 Irredeemable). Crimes lower the score and can set the condition. The
//! `mode` setting has three values:
//!
//! - 0, the game's own: nothing is placed.
//! - 1, crimes don't count: the score may rise (good behaviour counts) but
//!   never drops.
//! - 2, frozen: the score never changes through a crime event or a script.
//!
//! Both 1 and 2 also stop the title making a character cracked or
//! Irredeemable: a change of the condition to a value other than 0 is
//! refused (clearing it is allowed).
//!
//! Three hooks, at the entries of:
//!
//! - the function that applies a crime or temperament event to an entry
//!   (title+0x2848910; entry pointer in `rcx`, event hash in `edx`, amount
//!   in `xmm2`). Its return is taken: when it returns, the score is put
//!   back where it was before if the mode says the change is not wanted;
//! - the script native's implementation that sets a score
//!   (title+0x450fb70; key in `ecx`, score in `xmm1`), the same way, the
//!   entry found through the title's own lookup (title+0x1b36c20);
//! - the script native's implementation that sets the condition
//!   (title+0x450fbe0; key in `ecx`, condition in `edx`): a refused value
//!   is replaced, in `rdx`, by the current one before the title's code runs.
//!
//! The hooks are placed once, from `init`, and only when the mode is not the
//! game's own. Loading or resetting a save writes the entry directly
//! (title+0x2852cbb) and is left alone: a save's own values come back as
//! they were saved. No title code is changed but the three jumps; no file is
//! written.
//!
//! Before any hook is placed every instruction of the title that reaches the
//! functions hooked and called, each hooked function's first bytes, and the
//! instructions that store and read the score and the condition are compared
//! with build 1.0.2.1's; one difference, or another build, places nothing.
//!
//! Credits. The addresses of the temperament entry, its fields and the
//! script natives come from the Kerosene mod menu's research
//! (github.com/ACDevkit/Kerosene, MIT): research/temperament by
//! lixiangwuxian (PR #35), research/criminal by Gamen0ut (PR #55, after
//! oakboat/gta6master, MIT). The crime-event function and the hooks are
//! this repository's own; no code is taken from them.

use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicUsize, Ordering::Relaxed};

use larp_mod_api::{Before, Mod, Regs};

/// The game's own: nothing is changed.
pub const MODE_OFF: u8 = 0;
/// Crimes don't count: the score never drops.
pub const MODE_NO_DROP: u8 = 1;
/// Frozen: the score never changes through crimes or scripts.
pub const MODE_FROZEN: u8 = 2;

/// The retail build these offsets are for (1.0.2.1, the BLAKE3 of the exe).
const RETAIL_BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// `find(key: u32) -> *mut u8`: a character's temperament entry, null if
/// there is none. push rsi ; push rdi ; mov rdx, [rip+disp32].
const FIND: usize = 0x1b3_6c20;
const FIND_ENTRY: [u8; 5] = [0x56, 0x57, 0x48, 0x8b, 0x15];
/// The manager global `find` reads, by the `mov` at +0x1b36c22.
const MANAGER: usize = 0xa94_b7a8;

/// The crime or temperament event: `event(entry: *mut u8, hash: u32,
/// amount: f32)`. push r15 ; push r14 ; push r13.
const EVENT: usize = 0x284_8910;
const EVENT_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// The script native that sets a score: `(key: u32, score: f32)`. sub rsp,
/// 0x38 ; vmovaps [rsp+0x20], xmm6.
const SET_SCORE: usize = 0x450_fb70;
const SET_SCORE_PROLOGUE: [u8; 10] = [0x48, 0x83, 0xec, 0x38, 0xc5, 0xf8, 0x29, 0x74, 0x24, 0x20];
/// The script native that sets a condition: `(key: u32, condition: i32)`.
/// push rsi ; sub rsp, 0x20.
const SET_CONDITION: usize = 0x450_fbe0;
const SET_CONDITION_PROLOGUE: [u8; 5] = [0x56, 0x48, 0x83, 0xec, 0x20];

/// An entry's score (`f32`, the title clamps it to -100 to +10) and
/// condition (`i32`).
const SCORE_AT: usize = 0x144;
const CONDITION_AT: usize = 0x148;

/// The keys of the two player characters, for the tests.
#[cfg(test)]
const JASON: u32 = 0x257e_5bac;
#[cfg(test)]
const LUCIA: u32 = 0x2fe5_af54;

/// An instruction of the title that reaches one of the addresses above:
/// where it is, its length, where its 32-bit displacement starts, its first
/// bytes, what the displacement must reach, and what it is.
type Use = (usize, usize, usize, &'static [u8], usize, &'static str);

const USES: [Use; 7] = [
    (
        0x1b3_6c22,
        7,
        3,
        &[0x48, 0x8b, 0x15],
        MANAGER,
        "the entry lookup's manager read",
    ),
    (0x284_9e3d, 5, 1, &[0xe8], EVENT, "the event's call"),
    (0x284_862b, 5, 1, &[0xe9], EVENT, "the event's tail jump"),
    (0x450_fb7e, 5, 1, &[0xe8], FIND, "the score native's entry lookup"),
    (0x450_fbe7, 5, 1, &[0xe8], FIND, "the condition native's entry lookup"),
    (0x451_6294, 5, 1, &[0xe8], FIND, "the score getter's entry lookup"),
    (0x451_62f4, 5, 1, &[0xe8], FIND, "the condition getter's entry lookup"),
];

/// The first bytes of the functions hooked or called.
const ENTRIES: [(usize, &[u8], &str); 4] = [
    (FIND, &FIND_ENTRY, "the entry lookup"),
    (EVENT, &EVENT_PROLOGUE, "the crime event"),
    (SET_SCORE, &SET_SCORE_PROLOGUE, "the score native"),
    (SET_CONDITION, &SET_CONDITION_PROLOGUE, "the condition native"),
];

/// The instructions that store or read the score and the condition, whole:
/// where, the bytes, and what they are. They say the offsets above are the
/// fields the hooks read and write.
const STORES: [(usize, &[u8], &str); 6] = [
    (
        0x284_8c04,
        &[0xc5, 0xfa, 0x11, 0x8f, 0x44, 0x01, 0x00, 0x00],
        "the event's score store",
    ),
    (
        0x284_8a8b,
        &[0x83, 0xbf, 0x48, 0x01, 0x00, 0x00, 0x03],
        "the event's Irredeemable test",
    ),
    (
        0x450_fb88,
        &[0xc5, 0xfa, 0x11, 0xb0, 0x44, 0x01, 0x00, 0x00],
        "the score native's store",
    ),
    (
        0x450_fbf1,
        &[0x89, 0xb0, 0x48, 0x01, 0x00, 0x00],
        "the condition native's store",
    ),
    (
        0x451_629e,
        &[0xc5, 0xfa, 0x10, 0x80, 0x44, 0x01, 0x00, 0x00],
        "the score getter's read",
    ),
    (
        0x451_62fe,
        &[0x8b, 0x80, 0x48, 0x01, 0x00, 0x00],
        "the condition getter's read",
    ),
];

/// The setting's value: one of the `MODE_*`, set once in `init`.
static MODE: AtomicU8 = AtomicU8::new(MODE_OFF);
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The stub the hooked functions return through.
static AFTER: AtomicUsize = AtomicUsize::new(0);

/// Changes undone so far in this run, for the log.
static UNDONE: AtomicU32 = AtomicU32::new(0);
/// Whether a refused condition has been logged.
static REFUSED_SAID: AtomicU8 = AtomicU8::new(0);

/// The mod's view of larp, for the log lines of the hook routines.
static MOD: OnceLock<Mod> = OnceLock::new();

/// Logs from a hook routine (a game thread): nothing if `init` did not store
/// the mod.
fn say(level: larp_mod_api::Level, message: &str) {
    if let Some(m) = MOD.get() {
        m.log(level, message);
    }
}

/// The mode now: one of the `MODE_*`.
fn mode() -> u8 {
    MODE.load(Relaxed)
}

/// The `mode` setting's value; `None` if it is none of "0", "1" and "2".
fn parse_mode(value: Option<&str>) -> Option<u8> {
    match value? {
        "0" => Some(MODE_OFF),
        "1" => Some(MODE_NO_DROP),
        "2" => Some(MODE_FROZEN),
        _ => None,
    }
}

/// larp's call, once, before any title code runs.
fn init(m: Mod) -> bool {
    let setting = m.setting("mode");
    let Some(wanted) = parse_mode(setting) else {
        m.error(&format!(
            "the mode setting is {setting:?}, not 0, 1 or 2: nothing placed"
        ));
        return false;
    };
    if wanted == MODE_OFF {
        m.info("the game's own (mode 0): nothing placed");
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
    let Some(stub) = m.after_stub(event_returned) else {
        m.error("left out, nothing placed: the return stub could not be made");
        return false;
    };
    MODE.store(wanted, Relaxed);
    BASE.store(base, Relaxed);
    AFTER.store(stub, Relaxed);
    let _ = MOD.set(m);

    let hooks: [(usize, &[u8], Before, &str); 3] = [
        (EVENT, &EVENT_PROLOGUE, on_event, "the crime event"),
        (SET_SCORE, &SET_SCORE_PROLOGUE, on_set_score, "the score native"),
        (
            SET_CONDITION,
            &SET_CONDITION_PROLOGUE,
            on_set_condition,
            "the condition native",
        ),
    ];
    let mut done = 0;
    for (at, prologue, before, what) in hooks {
        // SAFETY: the title's mapped code, its first bytes compared in
        // `checks` (whole instructions, position independent); called from
        // init, so no title thread runs yet.
        if unsafe { m.hook_entry(base + at, prologue, before) } {
            done += 1;
        } else {
            m.error(&format!("{what} was not hooked (larp has said why)"));
            break;
        }
    }
    match done {
        3 => {
            m.info(&format!(
                "{} for build 1.0.2.1 (crimes no longer lower the score, nothing makes a character Irredeemable)",
                if wanted == MODE_FROZEN {
                    "frozen"
                } else {
                    "crimes don't count"
                }
            ));
            true
        }
        0 => {
            m.error("left out: no hook could be made, nothing placed");
            false
        }
        n => {
            m.error(&format!(
                "only {n} of 3 hooks placed; they cannot be taken back and keep to the mode"
            ));
            false
        }
    }
}

larp_mod_api::larp_mod!(init);

/// Every address above, checked against the instructions of the title that
/// use it, the functions against their first bytes, and the instructions
/// that touch the score and the condition against their bytes.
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
    for (at, code, what) in STORES {
        if bytes(at, code.len()) != Some(code) {
            return Err(format!("{what} at title+{at:#x} is not as expected"));
        }
    }
    Ok(())
}

/// Whether the title's change of a score from `old` to `new` is to be
/// undone in `mode`: mode 1 undoes a drop (and a value that is no number),
/// mode 2 any change.
fn undo(mode: u8, old: f32, new: f32) -> bool {
    match mode {
        MODE_NO_DROP => new.is_nan() || new < old,
        MODE_FROZEN => new.to_bits() != old.to_bits(),
        _ => false,
    }
}

/// The condition to leave a character in when the title asks for `new`
/// over `cur`: `Some(cur)` to refuse the change; clearing it (0) is
/// allowed, and so is no change.
fn condition_to_keep(mode: u8, cur: i32, new: i32) -> Option<i32> {
    (mode != MODE_OFF && new != 0 && new != cur).then_some(cur)
}

/// A score read from the entry at `entry`.
///
/// # Safety
/// `entry` is a temperament entry of the title (or memory at least as large).
unsafe fn read_score(entry: *const u8) -> f32 {
    // SAFETY: the caller's entry; the field is 4-byte aligned in the title's
    // entry, and unaligned reads are fine on x86 in any case.
    f32::from_bits(unsafe { std::ptr::read_volatile(entry.add(SCORE_AT).cast::<u32>()) })
}

/// The title's own lookup of a character's entry; null if it has none.
fn find(key: u32) -> *mut u8 {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return std::ptr::null_mut();
    }
    // SAFETY: the title's lookup (its first bytes checked), called as its
    // own callers do, on a title thread; it only reads its manager.
    unsafe {
        let f: unsafe extern "system" fn(u32) -> *mut u8 = std::mem::transmute(base + FIND);
        f(key)
    }
}

/// What the hooked function was called with, kept until it returns.
struct Taken {
    /// The real return address.
    ret: u64,
    entry: *mut u8,
    old: f32,
    mode: u8,
    /// For the log.
    who: &'static str,
}

thread_local! {
    /// The calls whose return was taken, innermost last (the event can be
    /// reached from a script native that is itself hooked).
    static TAKEN: RefCell<Vec<Taken>> = const { RefCell::new(Vec::new()) };
}

/// Takes the return of the function being entered, to put the entry's score
/// back at its return if the mode says so.
fn take(regs: &mut Regs, entry: *mut u8, mode: u8, who: &'static str) {
    if entry.is_null() {
        return;
    }
    let stub = AFTER.load(Relaxed);
    if stub == 0 {
        return;
    }
    // SAFETY: an entry the title gave or found, held by the title.
    let old = unsafe { read_score(entry) };
    let taken = TAKEN.try_with(|t| match t.try_borrow_mut() {
        Ok(mut t) => {
            t.push(Taken {
                ret: regs.ret,
                entry,
                old,
                mode,
                who,
            });
            true
        }
        Err(_) => false,
    });
    if taken == Ok(true) {
        regs.ret = stub as u64;
    }
}

/// The crime event is entered: `rcx` is the entry.
unsafe extern "C" fn on_event(regs: *mut Regs) {
    let mode = mode();
    if mode == MODE_OFF {
        return;
    }
    // SAFETY: the thunk's saved registers.
    let regs = unsafe { &mut *regs };
    take(regs, regs.rcx as *mut u8, mode, "a crime event");
}

/// The score native is entered: `ecx` is the character's key.
unsafe extern "C" fn on_set_score(regs: *mut Regs) {
    let mode = mode();
    if mode == MODE_OFF {
        return;
    }
    // SAFETY: the thunk's saved registers.
    let regs = unsafe { &mut *regs };
    // The thunk saved the volatile registers and xmm0-5 and restores them
    // after this routine, so calling the title's lookup is safe here.
    let entry = find(regs.rcx as u32);
    take(regs, entry, mode, "a script");
}

/// A function whose return was taken returns: the real return address goes
/// into the slot and the score is put back if the mode wants it.
unsafe extern "C" fn event_returned(_rax: u64, slot: *mut u64) {
    let Some(taken) = TAKEN
        .try_with(|t| t.try_borrow_mut().ok().and_then(|mut t| t.pop()))
        .ok()
        .flatten()
    else {
        // The real return address is lost: nothing can go on.
        std::process::abort();
    };
    // SAFETY: the after stub's slot.
    unsafe { *slot = taken.ret };
    // SAFETY: the entry the title gave or found when it was entered.
    unsafe { restore(&taken) };
}

/// Puts the score of `taken.entry` back to `taken.old` if the mode says the
/// change since is not wanted.
///
/// # Safety
/// `taken.entry` is a temperament entry of the title (or memory at least as
/// large).
unsafe fn restore(taken: &Taken) {
    // SAFETY: the caller's entry.
    let new = unsafe { read_score(taken.entry) };
    if !undo(taken.mode, taken.old, new) {
        return;
    }
    // SAFETY: the caller's entry; the score is the title's own field, the
    // title's thread is the one that changed it.
    unsafe { std::ptr::write_volatile(taken.entry.add(SCORE_AT).cast::<u32>(), taken.old.to_bits()) };
    let n = UNDONE.fetch_add(1, Relaxed);
    if n == 0 {
        say(
            larp_mod_api::Level::Info,
            &format!(
                "{} moved a score from {} to {}: put back (more of them are logged at debug level)",
                taken.who, taken.old, new
            ),
        );
    } else if n < 32 || n.is_multiple_of(256) {
        say(
            larp_mod_api::Level::Debug,
            &format!(
                "{} moved a score from {} to {}: put back ({} so far)",
                taken.who,
                taken.old,
                new,
                n + 1
            ),
        );
    }
}

/// The condition native is entered: `ecx` is the key, `edx` the condition.
unsafe extern "C" fn on_set_condition(regs: *mut Regs) {
    let mode = mode();
    if mode == MODE_OFF {
        return;
    }
    // SAFETY: the thunk's saved registers.
    let regs = unsafe { &mut *regs };
    let new = regs.rdx as u32 as i32;
    if new == 0 {
        return;
    }
    let entry = find(regs.rcx as u32);
    if entry.is_null() {
        return;
    }
    // SAFETY: an entry the title's lookup found.
    let cur = unsafe { std::ptr::read_volatile(entry.add(CONDITION_AT).cast::<i32>()) };
    if let Some(keep) = condition_to_keep(mode, cur, new) {
        // The thunk restores `rdx` from here: the title is asked for what
        // the entry already holds.
        regs.rdx = u64::from(keep as u32);
        if REFUSED_SAID.swap(1, Relaxed) == 0 {
            say(
                larp_mod_api::Level::Info,
                &format!("kept {keep}, refused condition {new} (3 is Irredeemable)"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake entry: zeroes with the score and condition set.
    fn entry(score: f32, condition: i32) -> Vec<u8> {
        let mut e = vec![0u8; 0x200];
        e[SCORE_AT..SCORE_AT + 4].copy_from_slice(&score.to_le_bytes());
        e[CONDITION_AT..CONDITION_AT + 4].copy_from_slice(&condition.to_le_bytes());
        e
    }

    fn score_of(e: &[u8]) -> f32 {
        f32::from_le_bytes(e[SCORE_AT..SCORE_AT + 4].try_into().unwrap())
    }

    #[test]
    fn the_mode_is_the_settings_value() {
        assert_eq!(parse_mode(Some("0")), Some(MODE_OFF));
        assert_eq!(parse_mode(Some("1")), Some(MODE_NO_DROP));
        assert_eq!(parse_mode(Some("2")), Some(MODE_FROZEN));
        assert_eq!(parse_mode(Some("3")), None);
        assert_eq!(parse_mode(Some("")), None);
        assert_eq!(parse_mode(None), None);
    }

    #[test]
    fn a_score_change_is_undone_as_the_mode_says() {
        // Crimes don't count: a drop goes back, a rise stays, no change is no change.
        assert!(undo(MODE_NO_DROP, -5.0, -6.0));
        assert!(!undo(MODE_NO_DROP, -5.0, -4.0));
        assert!(!undo(MODE_NO_DROP, -5.0, -5.0));
        assert!(undo(MODE_NO_DROP, -5.0, f32::NAN));
        // Frozen: any change goes back.
        assert!(undo(MODE_FROZEN, -5.0, -4.0));
        assert!(undo(MODE_FROZEN, -5.0, -6.0));
        assert!(!undo(MODE_FROZEN, -5.0, -5.0));
        assert!(undo(MODE_FROZEN, -5.0, f32::NAN));
        assert!(!undo(MODE_FROZEN, f32::NAN, f32::NAN));
        // The game's own: never.
        assert!(!undo(MODE_OFF, -5.0, -50.0));
    }

    #[test]
    fn the_score_is_put_back_in_the_entry() {
        let mut e = entry(-5.0, 0);
        let at = e.as_mut_ptr();
        let taken = |mode| Taken {
            ret: 0,
            entry: at,
            old: -5.0,
            mode,
            who: "a crime event",
        };
        // The title lowered it.
        e[SCORE_AT..SCORE_AT + 4].copy_from_slice(&(-9.0f32).to_le_bytes());
        // SAFETY: the vector's bytes, at least as large as an entry's fields.
        unsafe { restore(&taken(MODE_NO_DROP)) };
        assert_eq!(score_of(&e), -5.0);
        // It rose: crimes-don't-count keeps it, frozen puts it back.
        e[SCORE_AT..SCORE_AT + 4].copy_from_slice(&(-2.0f32).to_le_bytes());
        // SAFETY: as above.
        unsafe { restore(&taken(MODE_NO_DROP)) };
        assert_eq!(score_of(&e), -2.0);
        // SAFETY: as above.
        unsafe { restore(&taken(MODE_FROZEN)) };
        assert_eq!(score_of(&e), -5.0);
        // The game's own leaves anything.
        e[SCORE_AT..SCORE_AT + 4].copy_from_slice(&(-50.0f32).to_le_bytes());
        // SAFETY: as above.
        unsafe { restore(&taken(MODE_OFF)) };
        assert_eq!(score_of(&e), -50.0);
        // Nothing else of the entry is touched.
        assert!(e[..SCORE_AT].iter().all(|&b| b == 0) && e[SCORE_AT + 4..CONDITION_AT].iter().all(|&b| b == 0));
    }

    #[test]
    fn a_condition_is_refused_unless_it_clears() {
        // Irredeemable (3) and cracked (1, 2) are refused over a normal one.
        assert_eq!(condition_to_keep(MODE_NO_DROP, 0, 3), Some(0));
        assert_eq!(condition_to_keep(MODE_FROZEN, 0, 1), Some(0));
        assert_eq!(condition_to_keep(MODE_FROZEN, 1, 2), Some(1));
        // Clearing it is allowed, and so is no change.
        assert_eq!(condition_to_keep(MODE_NO_DROP, 3, 0), None);
        assert_eq!(condition_to_keep(MODE_NO_DROP, 3, 3), None);
        // The game's own: nothing.
        assert_eq!(condition_to_keep(MODE_OFF, 0, 3), None);
        // As the hook reads it from the register.
        assert_eq!(u64::from(3u32) as u32 as i32, 3);
    }

    #[test]
    fn other_bytes_are_left_alone() {
        // Zeroes where the title's code would be: the first check fails.
        let image = vec![0u8; 0x451_7000];
        // SAFETY: the vector's bytes.
        unsafe {
            assert!(checks(image.as_ptr() as usize, image.len()).is_err());
            // An image too small to hold the code is not read past its end.
            assert!(checks(image.as_ptr() as usize, 16).is_err());
        }
        // Nothing was placed.
        assert_eq!(BASE.load(Relaxed), 0);
        assert_eq!(AFTER.load(Relaxed), 0);
    }

    /// A stale table fails here, not at install: each displacement lies
    /// inside its instruction after its first bytes, the sites are
    /// distinct, and every address hooked or called is reached by a check.
    #[test]
    fn the_checked_sites_are_consistent() {
        let mut sites: Vec<usize> = USES.iter().map(|u| u.0).collect();
        for &(at, len, disp, op, want, what) in &USES {
            assert!(disp >= op.len() && disp + 4 <= len, "{what}");
            assert!(at != 0 && want != 0, "{what}");
        }
        sites.sort_unstable();
        sites.dedup();
        assert_eq!(sites.len(), USES.len(), "two uses at one place");
        let reached = |target: usize| USES.iter().any(|u| u.4 == target);
        for target in [FIND, EVENT, MANAGER] {
            assert!(reached(target), "title+{target:#x} is used unchecked");
        }
        for hooked in [EVENT, SET_SCORE, SET_CONDITION] {
            assert!(
                ENTRIES.iter().any(|e| e.0 == hooked),
                "title+{hooked:#x} is hooked unchecked"
            );
        }
        // Each hooked prologue has room for the jump.
        for (_, prologue, _) in ENTRIES.iter().filter(|e| e.0 != FIND) {
            assert!(prologue.len() >= 5);
        }
        // The stores and reads name the fields the hooks use.
        let at = |code: &[u8]| {
            u32::from_le_bytes([
                code[code.len() - 4],
                code[code.len() - 3],
                code[code.len() - 2],
                code[code.len() - 1],
            ])
        };
        for (_, code, what) in STORES.iter().filter(|s| !s.1.ends_with(&[0x03])) {
            let field = at(code) as usize;
            assert!(field == SCORE_AT || field == CONDITION_AT, "{what}");
        }
        assert_ne!(JASON, LUCIA);
    }

    /// The manifest parses, names this crate's DLL, and its build and default
    /// agree with the code.
    #[test]
    fn the_manifest_matches_the_crate() {
        use larp_mod_api::manifest::{Kind, Manifest};
        let m = Manifest::parse(include_str!("../mod.toml")).unwrap();
        assert_eq!(m.id, env!("CARGO_PKG_NAME"));
        assert_eq!(m.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(m.api, larp_mod_api::API_VERSION);
        // The cdylib is named after the package, with '-' as '_'.
        assert_eq!(m.dll, format!("{}.dll", env!("CARGO_PKG_NAME").replace('-', "_")));
        assert_eq!(m.builds, [RETAIL_BUILD]);
        assert!(m.supports(RETAIL_BUILD));
        let mode = m.setting("mode").expect("a mode setting");
        assert_eq!(mode.kind, Kind::Choice);
        assert_eq!(mode.default, "1");
        let values: Vec<&str> = mode.choices.iter().map(|c| c.value.as_str()).collect();
        assert_eq!(values, ["0", "1", "2"]);
        for c in &mode.choices {
            assert!(parse_mode(Some(&c.value)).is_some());
        }
    }
}
