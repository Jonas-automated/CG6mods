//! The 1:1 mouse look, for game build 1.0.2.1 only. Ported from
//! skuza-oss/vodka's `mouselook.rs` (GPL-3.0, from Darner's `mousehook.rs`
//! v2026.12.04.01).
//!
//! `look_pull` (title+0xe4e3d0) fills the `LookInputBlock` both cameras read
//! with their heading and pitch deltas in radians. Its entry is hooked to take
//! its return; when it returns, the raw mouse counts gathered since are scaled
//! by the sensitivity and the camera's own zoom scale (+0x30, +0x34) and added
//! to its heading (+0x00) and pitch (+0x04).
//!
//! Everything here runs on the title's threads, once or more a frame, and so
//! takes no lock it could wait on: atomics, `try_lock`, and a fixed stack of
//! open calls on each thread. Nothing in it panics.

use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use larp_mod_api::{Mod, Regs};

use crate::mouse::{AtomicPair, DEFAULT_SENS, LookMotion, MINIGAME_LOCK_US, clamp_sens, look_delta, zoom_scale};
use crate::title::{self, ENGINE_TIME_MS, LOOK_CHECKS, LOOK_PULL, LOOK_PULL_PROLOGUE, ptr_ok};

/// The title's image where the hook is placed; 0: no hook.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The stub the hooked function returns through.
static AFTER: AtomicUsize = AtomicUsize::new(0);
static SENS_BITS: AtomicU32 = AtomicU32::new(0);
static INVERT_Y: AtomicBool = AtomicBool::new(false);

/// The mouse is captured for the look (set by the pad's poll): counts are
/// gathered, and the look takes them.
pub static CAPTURED: AtomicBool = AtomicBool::new(false);
/// While captured, the counts go to the right stick, not the look (the weapon
/// wheel, lock picking, `RightStickMouse`, other builds, `native_aim` off).
pub static ROUTE_STICK: AtomicBool = AtomicBool::new(false);
/// Only a tick in which every camera block disabled look counts as locked.
static LOOK_LOCKED_BY_BLOCK: AtomicBool = AtomicBool::new(false);
/// Counts for the 1:1 look.
pub static RAW_DELTA: LookMotion = LookMotion::new();
/// Counts for the stick.
pub static STICK_DELTA: AtomicPair = AtomicPair::new();
/// When the look last ran (µs since start).
static LAST_LOOK_US: AtomicU64 = AtomicU64::new(0);

/// The block, engine tick (ms) and counts a camera took, so that a second
/// camera blending in during the same tick gets the same counts.
#[derive(Clone, Copy, Default)]
struct Latch {
    block: usize,
    us: u64,
    ms: u32,
    dx: i32,
    dy: i32,
}

static LATCH: Mutex<Latch> = Mutex::new(Latch { block: 0, us: 0, ms: 0, dx: 0, dy: 0 });

/// Microseconds since the first call (made from `init`).
pub fn now_us() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64 + 1
}

/// The look hook is in: the mouse can aim 1:1.
pub fn installed() -> bool {
    BASE.load(Ordering::Acquire) != 0
}

/// Sets the sensitivity (radians per count) and the inversion.
pub fn configure(sens: f32, invert_y: bool) {
    SENS_BITS.store(clamp_sens(sens, DEFAULT_SENS).to_bits(), Ordering::Relaxed);
    INVERT_Y.store(invert_y, Ordering::Relaxed);
}

/// Places the hook on `look_pull`: `Ok` if it is in, `Err` with why not
/// (nothing is changed then). Only from `init`.
///
/// # Safety
/// Called from `init`, before any title thread runs.
pub unsafe fn install(m: Mod) -> Result<(), String> {
    if !m.build().eq_ignore_ascii_case(title::RETAIL_BUILD) {
        return Err("not game build 1.0.2.1".to_owned());
    }
    // SAFETY: `init`: nothing writes the title's code yet.
    let bytes = |at, len| unsafe { m.image_bytes(at, len) };
    title::verify(bytes, m.image_size(), LOOK_CHECKS, true)?;
    let Some(stub) = m.after_stub(look_returned) else {
        return Err("the return stub could not be made".to_owned());
    };
    now_us();
    AFTER.store(stub, Ordering::Relaxed);
    BASE.store(m.image_base(), Ordering::Release);
    // SAFETY: the caller's promise; the prologue was compared above, whole
    // instructions that do not depend on their place.
    if unsafe { m.hook_entry(m.image_base() + LOOK_PULL, &LOOK_PULL_PROLOGUE, look_entered) } {
        Ok(())
    } else {
        BASE.store(0, Ordering::Release);
        Err("larp refused the hook (it has said why)".to_owned())
    }
}

/// The open `look_pull` calls of a thread: (real return, block).
const MAX_CALLS: usize = 8;

thread_local! {
    static CALLS: Cell<([(u64, u64); MAX_CALLS], usize)> = const { Cell::new(([(0, 0); MAX_CALLS], 0)) };
}

fn push_call(ret: u64, block: u64) -> bool {
    CALLS
        .try_with(|c| {
            let (mut calls, n) = c.get();
            if n >= MAX_CALLS {
                return false;
            }
            calls[n] = (ret, block);
            c.set((calls, n + 1));
            true
        })
        .unwrap_or(false)
}

fn pop_call() -> Option<(u64, u64)> {
    CALLS
        .try_with(|c| {
            let (calls, n) = c.get();
            let n = n.checked_sub(1)?;
            c.set((calls, n));
            Some(calls[n])
        })
        .ok()
        .flatten()
}

unsafe extern "C" fn look_entered(regs: *mut Regs) {
    // SAFETY: larp's saved registers; the return slot is ours to replace.
    let regs = unsafe { &mut *regs };
    let block = regs.rcx;
    if !ptr_ok(block) || !push_call(regs.ret, block) {
        return;
    }
    regs.ret = AFTER.load(Ordering::Relaxed) as u64;
}

unsafe extern "C" fn look_returned(_rax: u64, slot: *mut u64) {
    let Some((ret, block)) = pop_call() else {
        // The real return address is lost: there is nowhere to go back to.
        std::process::abort();
    };
    // SAFETY: the stub's return-address slot.
    unsafe { *slot = ret };
    // SAFETY: `block` is the live `LookInputBlock` the look just filled.
    unsafe { inject(block as usize) };
}

/// Adds the mouse's counts to the block `look_pull` just filled.
///
/// # Safety
/// `block` is the live `LookInputBlock` (checked with [`ptr_ok`]) of the
/// build the hook was verified for.
unsafe fn inject(block: usize) {
    let f32_at = |at: usize| -> f32 {
        // SAFETY: an offset into the live block (this function's contract),
        // as the title's own instructions use it (`LOOK_CHECKS`).
        unsafe { (block as *const u8).add(at).cast::<f32>().read_unaligned() }
    };
    // SAFETY: as above: the input count (+0x34c) of the live block.
    let count = unsafe { (block as *const u8).add(0x34c).cast::<u32>().read_unaligned() };
    let block_locked = count == 0
        || (f32_at(0x20) == 0.0 && f32_at(0x24) == 0.0)
        || (f32_at(0x30) == 0.0 && f32_at(0x34) == 0.0);
    let base = BASE.load(Ordering::Relaxed);
    let now_ms = if base != 0 {
        // SAFETY: `ENGINE_TIME_MS` lies inside the image (checked in `install`).
        unsafe { ((base + ENGINE_TIME_MS) as *const u32).read_unaligned() }
    } else {
        0
    };
    // A secondary camera can be idle while the live camera still needs this
    // tick's counts: only a tick in which every block is locked is locked.
    if let Ok(mut tick) = TICK_LOCK.try_lock() {
        let locked = tick.record(now_us(), now_ms, block_locked);
        LOOK_LOCKED_BY_BLOCK.store(locked, Ordering::Relaxed);
        drop(tick);
        if block_locked && locked {
            discard();
        }
    }
    if block_locked {
        return;
    }
    let sens = f32::from_bits(SENS_BITS.load(Ordering::Relaxed));
    let zoom = [zoom_scale(f32_at(0x30)), zoom_scale(f32_at(0x34))];
    let invert_y = INVERT_Y.load(Ordering::Relaxed);
    let (dx, dy) = take_delta(block, now_ms);
    if dx == 0 && dy == 0 {
        return;
    }
    let (dh, dp) = look_delta(dx, dy, sens, zoom, invert_y);
    // SAFETY: as above; the block is writable title memory it just filled.
    unsafe {
        let heading = (block as *mut u8).cast::<f32>();
        let pitch = (block as *mut u8).add(0x04).cast::<f32>();
        let (h, p) = (heading.read_unaligned(), pitch.read_unaligned());
        heading.write_unaligned(if h.is_finite() { h + dh } else { dh });
        pitch.write_unaligned(if p.is_finite() { p + dp } else { dp });
        // As a pad's look would leave it: the input fresh, now.
        (block as *mut u8).add(0x8c).cast::<f32>().write_unaligned(1.0);
        (block as *mut u8).add(0x90).cast::<u32>().write_unaligned(now_ms);
        (block as *mut u8).add(0x94).write(1);
    }
}

/// Whether a second camera block reuses the counts latched in the same engine
/// tick (or within 1.5 ms if the clock is not there).
fn share_latched(last_block: usize, block: usize, last_us: u64, now: u64, last_ms: u32, engine_ms: u32) -> bool {
    last_block != 0 && block != last_block && same_tick(last_us, now, last_ms, engine_ms)
}

fn same_tick(last_us: u64, now: u64, last_ms: u32, engine_ms: u32) -> bool {
    let dt = now.saturating_sub(last_us);
    dt < 1_500 || (engine_ms != 0 && engine_ms == last_ms && dt < 50_000)
}

/// Whether every block in the current tick has disabled camera look. The
/// first block of the next tick confirms a lock; any live block cancels it.
struct TickLock {
    start_us: u64,
    start_ms: u32,
    all_locked: bool,
    locked: bool,
}

static TICK_LOCK: Mutex<TickLock> = Mutex::new(TickLock { start_us: 0, start_ms: 0, all_locked: false, locked: false });

impl TickLock {
    fn record(&mut self, now: u64, engine_ms: u32, block_locked: bool) -> bool {
        if self.start_us == 0 || !same_tick(self.start_us, now, self.start_ms, engine_ms) {
            self.locked = self.all_locked;
            self.start_us = now;
            self.start_ms = engine_ms;
            self.all_locked = true;
        }
        self.all_locked &= block_locked;
        self.locked &= block_locked;
        self.locked
    }
}

/// The counts for one run of the look on `block`.
fn take_delta(block: usize, engine_ms: u32) -> (i32, i32) {
    let now = now_us();
    let last = LAST_LOOK_US.swap(now, Ordering::Relaxed);
    if !CAPTURED.load(Ordering::Relaxed) || ROUTE_STICK.load(Ordering::Relaxed) {
        discard();
        return (0, 0);
    }
    // Contended (another title thread is in here): this run takes nothing,
    // and the counts stay for the next.
    let Ok(mut latch) = LATCH.try_lock() else { return (0, 0) };
    if share_latched(latch.block, block, latch.us, now, latch.ms, engine_ms) {
        return (latch.dx, latch.dy);
    }
    let Some((dx, dy)) = RAW_DELTA.take(last, now) else {
        *latch = Latch::default();
        return (0, 0);
    };
    // Only a fresh drain advances the latch: a second camera reuses it while
    // new packets are already queued for the next tick.
    *latch = Latch { block, us: now, ms: engine_ms, dx, dy };
    (dx, dy)
}

fn discard() {
    if let Ok(mut latch) = LATCH.try_lock() {
        *latch = Latch::default();
    }
    RAW_DELTA.clear();
}

/// Drops the counts gathered so far, so a change of camera or of who has
/// the mouse does not jump.
pub fn clear_motion() {
    discard();
    STICK_DELTA.clear();
}

/// The counts for the right stick (since the last call).
pub fn take_stick_delta() -> [i32; 2] {
    let (dx, dy) = STICK_DELTA.take();
    [dx, dy]
}

/// The gameplay camera has gone idle (the look has not run for a while) or
/// every camera block disabled look, while the mouse is captured in the world:
/// a locked-camera minigame (hotwiring, lock picking, fishing).
pub fn camera_locked_for_minigame() -> bool {
    if !installed() || !CAPTURED.load(Ordering::Relaxed) {
        return false;
    }
    if LOOK_LOCKED_BY_BLOCK.load(Ordering::Relaxed) {
        return true;
    }
    let last = LAST_LOOK_US.load(Ordering::Relaxed);
    last != 0 && now_us().saturating_sub(last) >= MINIGAME_LOCK_US
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_camera_in_the_same_tick_shares_the_counts() {
        // Another block, within 1.5 ms: shared.
        assert!(share_latched(0x1000, 0x2000, 10_000, 10_500, 7, 7));
        // The same block again: a fresh drain.
        assert!(!share_latched(0x1000, 0x1000, 10_000, 10_500, 7, 7));
        // Nothing latched yet.
        assert!(!share_latched(0, 0x2000, 10_000, 10_500, 7, 7));
        // Same engine tick but late (under 50 ms): shared; another tick, late: not.
        assert!(share_latched(0x1000, 0x2000, 10_000, 40_000, 7, 7));
        assert!(!share_latched(0x1000, 0x2000, 10_000, 40_000, 7, 8));
        assert!(!share_latched(0x1000, 0x2000, 10_000, 70_000, 7, 7));
        // No clock: only the 1.5 ms.
        assert!(!share_latched(0x1000, 0x2000, 10_000, 40_000, 0, 0));
    }

    #[test]
    fn a_lock_needs_every_block_of_a_tick_and_a_next_tick() {
        let mut t = TickLock { start_us: 0, start_ms: 0, all_locked: false, locked: false };
        // A tick of two locked blocks is not yet a lock...
        assert!(!t.record(1_000, 1, true));
        assert!(!t.record(1_200, 1, true));
        // ...the next tick's first block confirms it.
        assert!(t.record(20_000, 2, true));
        // A live block cancels it at once.
        assert!(!t.record(20_100, 2, false));
        assert!(!t.record(40_000, 3, true));
    }

    #[test]
    fn the_call_stack_nests_and_is_bounded() {
        assert_eq!(pop_call(), None);
        for i in 0..MAX_CALLS as u64 {
            assert!(push_call(i + 1, i + 100));
        }
        assert!(!push_call(99, 99));
        for i in (0..MAX_CALLS as u64).rev() {
            assert_eq!(pop_call(), Some((i + 1, i + 100)));
        }
        assert_eq!(pop_call(), None);
    }

    #[test]
    fn the_hook_adds_the_scaled_counts_to_the_block() {
        // A block laid out as the title's: heading +0, pitch +4, scales +0x20/+0x30,
        // the input count +0x34c. Only this test uses the shared statics.
        #[repr(C, align(16))]
        struct Block([u8; 0x400]);
        let mut block = Block([0; 0x400]);
        let at = |b: &mut Block, off: usize, v: f32| b.0[off..off + 4].copy_from_slice(&v.to_le_bytes());
        let get = |b: &Block, off: usize| f32::from_le_bytes(b.0[off..off + 4].try_into().unwrap());
        for off in [0x20, 0x24, 0x30, 0x34] {
            at(&mut block, off, 1.0);
        }
        at(&mut block, 0x30, 0.5);
        block.0[0x34c] = 2;
        at(&mut block, 0, 0.25);
        configure(0.002, false);
        CAPTURED.store(true, Ordering::Relaxed);
        ROUTE_STICK.store(false, Ordering::Relaxed);
        let addr = block.0.as_mut_ptr() as usize;
        LAST_LOOK_US.store(now_us(), Ordering::Relaxed);
        RAW_DELTA.add(100, -50, now_us());
        // SAFETY: a block laid out as `inject` reads it.
        unsafe { inject(addr) };
        // Heading: 0.25 + (-100 * 0.002 * 0.5); pitch: +50 * 0.002 * 1.
        assert!((get(&block, 0) - (0.25 - 0.1)).abs() < 1e-6, "{}", get(&block, 0));
        assert!((get(&block, 4) - 0.1).abs() < 1e-6, "{}", get(&block, 4));
        assert_eq!(get(&block, 0x8c), 1.0);
        assert_eq!(block.0[0x94], 1);
        // Routed to the stick: the block is left alone.
        std::thread::sleep(std::time::Duration::from_millis(3));
        ROUTE_STICK.store(true, Ordering::Relaxed);
        RAW_DELTA.add(100, 100, now_us());
        let (h, p) = (get(&block, 0), get(&block, 4));
        // SAFETY: as above.
        unsafe { inject(addr) };
        assert_eq!((get(&block, 0), get(&block, 4)), (h, p));
        // A camera that disabled look (no inputs) is left alone too.
        ROUTE_STICK.store(false, Ordering::Relaxed);
        block.0[0x34c] = 0;
        RAW_DELTA.add(100, 100, now_us());
        // SAFETY: as above.
        unsafe { inject(addr) };
        assert_eq!((get(&block, 0), get(&block, 4)), (h, p));
        CAPTURED.store(false, Ordering::Relaxed);
        clear_motion();
    }
}
