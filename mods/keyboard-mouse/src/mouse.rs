//! What the mouse and keys become, with no Windows in it: the wheel's
//! presses, the mouse as a right stick, the mouse's buttons, sprint, and the
//! scaling of the 1:1 look. Ported from skuza-oss/vodka (GPL-3.0; its
//! `mouselook.rs` and `gameinput/mnk.rs`, from Darner's `mousehook.rs` and
//! `mnk.rs` v2026.12.04.01).

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use larp_mod_api::PadState;
use larp_mod_api::buttons::{A, LEFT_STICK};

use crate::bindings::{AXIS_LT, AXIS_MOVE, AXIS_RT, Bindings, SprintMode, WHEEL_DOWN, WHEEL_UP};

// ---- Mouse counts ----

/// Radians per mouse count at a zoom scale of 1 (Darner's default).
pub const DEFAULT_SENS: f32 = 0.0015;
/// The range a sensitivity is held to, radians per count.
pub const SENS_RANGE: (f32, f32) = (0.00005, 0.05);
/// Discard an inactive burst of mouse motion after 100 ms. This is an input
/// freshness limit, not a minimum camera frame rate.
pub const STALE_US: u64 = 100_000;
/// If the look has not run for this long while the mouse is captured, the
/// title has locked the gameplay camera (hotwiring, lock picking, fishing).
pub const MINIGAME_LOCK_US: u64 = 250_000;

/// Two `i32` counters packed into one `AtomicU64`, so `(dx, dy)` are always
/// added and drained as a pair, without diagonal tearing.
pub struct AtomicPair(AtomicU64);

impl AtomicPair {
    pub const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    fn pack(dx: i32, dy: i32) -> u64 {
        u64::from(dx as u32) | (u64::from(dy as u32) << 32)
    }

    fn unpack(bits: u64) -> (i32, i32) {
        (bits as u32 as i32, (bits >> 32) as u32 as i32)
    }

    pub fn add(&self, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        let mut cur = self.0.load(Ordering::Relaxed);
        loop {
            let (cx, cy) = Self::unpack(cur);
            let next = Self::pack(cx.wrapping_add(dx), cy.wrapping_add(dy));
            match self.0.compare_exchange_weak(cur, next, Ordering::Release, Ordering::Relaxed) {
                Ok(_) => return,
                Err(actual) => cur = actual,
            }
        }
    }

    pub fn take(&self) -> (i32, i32) {
        Self::unpack(self.0.swap(0, Ordering::AcqRel))
    }

    pub fn clear(&self) {
        self.0.store(0, Ordering::Relaxed);
    }
}

impl Default for AtomicPair {
    fn default() -> Self {
        Self::new()
    }
}

/// The counts the look takes, and when the last motion came: a slow render
/// frame can outlast [`STALE_US`] even with the mouse moving, so a packet's
/// time tells that from an idle mouse.
pub struct LookMotion {
    counts: AtomicPair,
    last_motion_us: AtomicU64,
}

impl LookMotion {
    pub const fn new() -> Self {
        Self { counts: AtomicPair::new(), last_motion_us: AtomicU64::new(0) }
    }

    pub fn add(&self, dx: i32, dy: i32, now: u64) {
        if dx != 0 || dy != 0 {
            // Publish before the release on the counts: a drain that takes
            // this packet sees a time at least as recent as the packet.
            self.last_motion_us.store(now, Ordering::Relaxed);
            self.counts.add(dx, dy);
        }
    }

    /// The counts since the last take, or `None` (and they are dropped) if
    /// the camera was away for good (`MINIGAME_LOCK_US`) or the motion is stale.
    pub fn take(&self, last_look: u64, now: u64) -> Option<(i32, i32)> {
        let counts = self.counts.take();
        let gap = now.saturating_sub(last_look);
        if gap >= MINIGAME_LOCK_US
            || (gap > STALE_US && now.saturating_sub(self.last_motion_us.load(Ordering::Relaxed)) > STALE_US)
        {
            return None;
        }
        Some(counts)
    }

    pub fn clear(&self) {
        // A time without counts cannot move the camera.
        self.counts.clear();
    }
}

impl Default for LookMotion {
    fn default() -> Self {
        Self::new()
    }
}

/// A sensitivity held to [`SENS_RANGE`]; not a positive number: `fallback`.
pub fn clamp_sens(sens: f32, fallback: f32) -> f32 {
    if sens.is_finite() && sens > 0.0 { sens } else { fallback }.clamp(SENS_RANGE.0, SENS_RANGE.1)
}

/// A look block's zoom scale (+0x30, +0x34): itself if it is a sane one, else 1.
pub fn zoom_scale(z: f32) -> f32 {
    if z.is_finite() && (0.02..=2.0).contains(&z) { z } else { 1.0 }
}

/// The heading and pitch (radians, as RAGE has the axes: the mouse to the
/// right turns clockwise, so the heading goes down; the mouse up raises the
/// pitch) for `(dx, dy)` counts at `sens` radians per count and the camera's
/// zoom scales.
pub fn look_delta(dx: i32, dy: i32, sens: f32, zoom: [f32; 2], invert_y: bool) -> (f32, f32) {
    let dh = -(dx as f32) * sens * zoom[0];
    let dp = if invert_y { dy as f32 } else { -(dy as f32) } * sens * zoom[1];
    (dh, dp)
}

// ---- The mouse as a right stick ----

/// A burst of the mouse as a stick, filtered: `update` every poll.
#[derive(Default)]
pub struct MouseStick {
    velocity: [f32; 2],
    pub stick: [f32; 2],
    /// Seconds since the mouse last moved, as of the last update.
    idle: Option<f32>,
}

/// The mouse stops being a stick this long after its last count.
const STICK_HOLD_S: f32 = 0.040;

impl MouseStick {
    /// `delta` the counts since the last update, `seconds` since then,
    /// `sensitivity` the file's `Sensitivity` times the setting.
    pub fn update(&mut self, delta: [i32; 2], seconds: f32, sensitivity: f32) {
        if delta != [0, 0] {
            self.idle = Some(0.0);
        } else if let Some(t) = self.idle {
            self.idle = Some(t + seconds);
        }
        if self.idle.is_none_or(|t| t >= STICK_HOLD_S) {
            self.velocity = [0.0; 2];
            self.stick = [0.0; 2];
            return;
        }
        let seconds = seconds.max(0.001);
        let weight = 1.0 - (-seconds / 0.020).exp();
        // The velocity is filtered before it is limited: clamping bursts
        // first loses motion at low frame rates.
        for (v, d) in self.velocity.iter_mut().zip([delta[0] as f32, -(delta[1] as f32)]) {
            let target = d * sensitivity * 0.008 / seconds;
            *v += weight * (target - *v);
        }
        let length = self.velocity[0].hypot(self.velocity[1]);
        if length <= 0.001 {
            self.stick = [0.0; 2];
        } else {
            // Small movements past the controller's dead zone, direction kept.
            let gain = (0.24 + 0.76 * length.min(1.0)) / length;
            self.stick = self.velocity.map(|v| v * gain);
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// A steady 360-degree stick for the weapon wheel, lock picking and the
/// `RightStickMouse` key: the counts move a point inside the unit circle,
/// which stays where it is when the mouse stops.
#[derive(Default)]
pub struct PositionalStick {
    pub stick: [f32; 2],
}

impl PositionalStick {
    pub fn update(&mut self, delta: [i32; 2], sensitivity: f32) {
        let scale = sensitivity * 0.06;
        let mut x = self.stick[0] + delta[0] as f32 * scale;
        let mut y = self.stick[1] - delta[1] as f32 * scale;
        let r = x.hypot(y);
        if r > 1.0 {
            x /= r;
            y /= r;
        }
        self.stick = [x, y];
    }

    pub fn reset(&mut self) {
        self.stick = [0.0; 2];
    }
}

// ---- The wheel ----

/// One notch, as the wheel's own counts.
pub const WHEEL_DELTA: i32 = 120;
/// A notch presses its key this long, then lets go this long.
pub const WHEEL_PULSE_MS: u64 = 70;
pub const WHEEL_GAP_MS: u64 = 40;
/// Notches waiting, at most.
pub const WHEEL_QUEUE_MAX: usize = 16;

/// Wheel deltas as presses: each whole notch one short press, one after
/// another, of the pseudo key [`WHEEL_UP`] or [`WHEEL_DOWN`].
#[derive(Default)]
pub struct Wheel {
    /// Delta short of a whole notch.
    rest: i32,
    queue: std::collections::VecDeque<u8>,
    /// The key being pressed, and until when (ms).
    now: Option<(u8, u64)>,
    /// No new press before this (ms).
    free_at: u64,
}

impl Wheel {
    /// A delta (positive: up); a turn the other way drops what was left.
    pub fn scroll(&mut self, delta: i32) {
        if delta != 0 && self.rest != 0 && (delta < 0) != (self.rest < 0) {
            self.rest = 0;
        }
        self.rest = self.rest.saturating_add(delta);
        let key = if self.rest > 0 { WHEEL_UP } else { WHEEL_DOWN };
        let n = (self.rest / WHEEL_DELTA).unsigned_abs() as usize;
        self.rest %= WHEEL_DELTA;
        for _ in 0..n {
            if self.queue.len() < WHEEL_QUEUE_MAX {
                self.queue.push_back(key);
            }
        }
    }

    /// The pseudo key pressed at `ms`, if any.
    pub fn poll(&mut self, ms: u64) -> Option<u8> {
        if let Some((key, until)) = self.now {
            if ms < until {
                return Some(key);
            }
            self.now = None;
            self.free_at = until + WHEEL_GAP_MS;
        }
        if ms >= self.free_at
            && let Some(key) = self.queue.pop_front()
        {
            self.now = Some((key, ms + WHEEL_PULSE_MS));
            return Some(key);
        }
        None
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

// ---- The mouse's buttons ----

/// A click is kept this long, for a poll that comes late (a hitch).
pub const TAP_KEEP_US: u64 = 500_000;

/// The mouse's button downs, from raw input, so a click shorter than one
/// poll is still seen. Bits are virtual keys (1, 2, 4, 5, 6).
pub struct ButtonLatch {
    pending: AtomicU32,
    pressed_at: [AtomicU64; 7],
}

impl ButtonLatch {
    pub const fn new() -> Self {
        Self { pending: AtomicU32::new(0), pressed_at: [const { AtomicU64::new(0) }; 7] }
    }

    /// A button went down (`vk` 1..=6) at `now` (µs).
    pub fn note_down(&self, vk: u8, now: u64) {
        if let Some(at) = self.pressed_at.get(usize::from(vk)) {
            at.store(now, Ordering::Relaxed);
            self.pending.fetch_or(1 << vk, Ordering::Release);
        }
    }

    /// The buttons held now: the ones down (`physical`, a bit per virtual
    /// key) and the presses since the last take that were let go again,
    /// if recent.
    pub fn take(&self, physical: u32, now: u64) -> u32 {
        let mut pending = self.pending.swap(0, Ordering::Acquire) & !physical;
        let mut held = physical;
        while pending != 0 {
            let vk = pending.trailing_zeros() as usize;
            if let Some(at) = self.pressed_at.get(vk)
                && now.saturating_sub(at.load(Ordering::Relaxed)) <= TAP_KEEP_US
            {
                held |= 1 << vk;
            }
            pending &= pending - 1;
        }
        held
    }

    pub fn clear(&self) {
        self.pending.store(0, Ordering::Relaxed);
    }
}

impl Default for ButtonLatch {
    fn default() -> Self {
        Self::new()
    }
}

// ---- Sprint ----

/// A sprint click starts this long after the player starts moving (the stick
/// already pushed when the game sees it in), and holds this long.
pub const SPRINT_DELAY_MS: u64 = 60;
pub const SPRINT_CLICK_MS: u64 = 120;
/// `tap`: A pressed this long, then let go this long, over and over.
pub const SPRINT_TAP_ON_MS: u64 = 70;
pub const SPRINT_TAP_OFF_MS: u64 = 90;

/// Sprint as the pad does it, while the player moves with a sprint key held
/// (never standing still, where the stick's click is another action).
#[derive(Default)]
pub struct Sprint {
    /// Since when (ms) sprint has been wanted.
    since: Option<u64>,
}

impl Sprint {
    /// The pad buttons sprint presses at `ms`.
    pub fn step(&mut self, wanted: bool, ms: u64, mode: SprintMode) -> u32 {
        if !wanted {
            self.since = None;
            return 0;
        }
        let t = ms.saturating_sub(*self.since.get_or_insert(ms));
        match mode {
            SprintMode::Click => {
                if (SPRINT_DELAY_MS..SPRINT_DELAY_MS + SPRINT_CLICK_MS).contains(&t) {
                    LEFT_STICK
                } else {
                    0
                }
            }
            SprintMode::HoldLs => LEFT_STICK,
            SprintMode::HoldA => A,
            SprintMode::TapA => {
                if t % (SPRINT_TAP_ON_MS + SPRINT_TAP_OFF_MS) < SPRINT_TAP_ON_MS {
                    A
                } else {
                    0
                }
            }
        }
    }
}

// ---- The pad ----

/// The pad the keys, mouse buttons and wheel make: `held` says whether a
/// virtual key (or pseudo key) is down, `right` is the mouse's stick,
/// `sprint` the buttons sprint presses. The look keys win over the mouse.
pub fn compose(b: &Bindings, held: impl Fn(u8) -> bool, right: [f32; 2], sprint: u32) -> PadState {
    let axes = b.axes.each_ref().map(|keys| f32::from(u8::from(keys.iter().copied().any(&held))));
    let buttons = b.buttons.iter().filter(|(vk, _)| held(*vk)).fold(sprint, |v, (_, bit)| v | bit);
    let look_x = axes[7] - axes[6];
    let look_y = axes[9] - axes[8];
    PadState {
        buttons,
        left_trigger: axes[AXIS_LT],
        right_trigger: axes[AXIS_RT],
        left_x: axes[AXIS_MOVE + 1] - axes[AXIS_MOVE],
        left_y: axes[AXIS_MOVE + 3] - axes[AXIS_MOVE + 2],
        right_x: if look_x != 0.0 { look_x } else { right[0] },
        right_y: if look_y != 0.0 { look_y } else { right[1] },
    }
}

/// Whether the player is moving by a key (any of the left stick's ways).
pub fn moving(b: &Bindings, held: impl Fn(u8) -> bool) -> bool {
    b.axes[AXIS_MOVE..AXIS_MOVE + 4].iter().any(|keys| keys.iter().copied().any(&held))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::parse;
    use larp_mod_api::buttons::{RIGHT_SHOULDER, X};

    #[test]
    fn counts_become_a_stick_with_a_dead_zone_lift_and_a_limit() {
        let mut s = MouseStick::default();
        // No motion: no stick.
        s.update([0, 0], 0.008, 0.135);
        assert_eq!(s.stick, [0.0; 2]);
        // A small nudge to the right is lifted past the controller's dead zone (0.24).
        s.update([1, 0], 0.008, 0.135);
        assert!(s.stick[0] > 0.24 && s.stick[0] < 0.5, "{:?}", s.stick);
        assert_eq!(s.stick[1], 0.0);
        // A hard flick up (the counts' y is down: up is negative) saturates at the unit.
        let mut s = MouseStick::default();
        for _ in 0..6 {
            s.update([0, -40], 0.008, 0.135);
        }
        assert!(s.stick[1] > 0.99 && s.stick[1] <= 1.0 + 1e-4, "{:?}", s.stick);
        assert!(s.stick[0].abs() < 1e-6);
        // It keeps the direction.
        let mut s = MouseStick::default();
        s.update([6, -6], 0.008, 0.135);
        assert!((s.stick[0] - s.stick[1]).abs() < 1e-5 && s.stick[0] > 0.0);
        // Then the mouse stops: it lets go after 40 ms, not before.
        s.update([0, 0], 0.008, 0.135);
        assert!(s.stick[0] > 0.0);
        for _ in 0..5 {
            s.update([0, 0], 0.008, 0.135);
        }
        assert_eq!(s.stick, [0.0; 2]);
        // Twice the sensitivity: more stick for the same nudge.
        let (mut a, mut b) = (MouseStick::default(), MouseStick::default());
        a.update([1, 0], 0.008, 0.135);
        b.update([1, 0], 0.008, 0.27);
        assert!(b.stick[0] > a.stick[0]);
    }

    #[test]
    fn the_positional_stick_holds_its_place_inside_the_circle() {
        let mut p = PositionalStick::default();
        p.update([10, 0], 0.135);
        let x = p.stick[0];
        assert!(x > 0.0 && x < 1.0);
        p.update([0, 0], 0.135);
        assert_eq!(p.stick[0], x);
        p.update([500, 500], 0.135);
        assert!((p.stick[0].hypot(p.stick[1]) - 1.0).abs() < 1e-5);
        p.update([0, 100], 0.135);
        assert!(p.stick[1] < 0.0 || p.stick[0] > 0.0);
        p.reset();
        assert_eq!(p.stick, [0.0; 2]);
    }

    #[test]
    fn a_wheel_notch_is_one_short_press() {
        let mut w = Wheel::default();
        assert_eq!(w.poll(0), None);
        w.scroll(WHEEL_DELTA);
        // The press starts at once, lasts 70 ms, lets go, and nothing follows.
        assert_eq!(w.poll(1000), Some(WHEEL_UP));
        assert_eq!(w.poll(1008), Some(WHEEL_UP));
        assert_eq!(w.poll(1000 + WHEEL_PULSE_MS - 1), Some(WHEEL_UP));
        assert_eq!(w.poll(1000 + WHEEL_PULSE_MS), None);
        assert_eq!(w.poll(2000), None);
        // Two notches down: pressed one after another with a gap, never overlapping.
        w.scroll(-2 * WHEEL_DELTA);
        assert_eq!(w.poll(3000), Some(WHEEL_DOWN));
        assert_eq!(w.poll(3000 + WHEEL_PULSE_MS), None);
        assert_eq!(w.poll(3000 + WHEEL_PULSE_MS + WHEEL_GAP_MS - 1), None);
        assert_eq!(w.poll(3000 + WHEEL_PULSE_MS + WHEEL_GAP_MS), Some(WHEEL_DOWN));
        assert_eq!(w.poll(3000 + 2 * WHEEL_PULSE_MS + WHEEL_GAP_MS), None);
        assert_eq!(w.poll(9000), None);
    }

    #[test]
    fn small_wheel_deltas_add_up_and_a_turn_drops_the_rest() {
        let mut w = Wheel::default();
        w.scroll(60);
        assert_eq!(w.poll(0), None);
        w.scroll(60);
        assert_eq!(w.poll(10), Some(WHEEL_UP));
        let mut w = Wheel::default();
        w.scroll(100);
        w.scroll(-100);
        assert_eq!(w.poll(0), None);
        // A flood is bounded.
        let mut w = Wheel::default();
        w.scroll(WHEEL_DELTA * 100);
        let mut presses = 0;
        let mut was = false;
        for ms in 0..10_000 {
            let now = w.poll(ms).is_some();
            presses += usize::from(now && !was);
            was = now;
        }
        assert_eq!(presses, WHEEL_QUEUE_MAX);
    }

    #[test]
    fn the_look_delta_scales_with_sensitivity_zoom_and_inversion() {
        let (dh, dp) = look_delta(100, 0, 0.0015, [1.0, 1.0], false);
        assert!((dh + 0.15).abs() < 1e-6 && dp == 0.0);
        // Mouse up (negative y) raises the pitch; inverted, it lowers it.
        let (_, up) = look_delta(0, -10, 0.0015, [1.0, 1.0], false);
        let (_, inv) = look_delta(0, -10, 0.0015, [1.0, 1.0], true);
        assert!((up - 0.015).abs() < 1e-6 && (inv + 0.015).abs() < 1e-6);
        // Zoomed in (a scale under 1) turns slower, per axis.
        let (dh, dp) = look_delta(10, 10, 0.0015, [0.5, 0.25], false);
        assert!((dh + 0.0075).abs() < 1e-6 && (dp + 0.00375).abs() < 1e-6);
        assert_eq!(zoom_scale(0.5), 0.5);
        assert_eq!(zoom_scale(0.0), 1.0);
        assert_eq!(zoom_scale(f32::NAN), 1.0);
        assert_eq!(zoom_scale(7.0), 1.0);
        assert_eq!(clamp_sens(0.0015, DEFAULT_SENS), 0.0015);
        assert_eq!(clamp_sens(-1.0, DEFAULT_SENS), DEFAULT_SENS);
        assert_eq!(clamp_sens(9.0, DEFAULT_SENS), SENS_RANGE.1);
        assert_eq!(clamp_sens(f32::NAN, DEFAULT_SENS), DEFAULT_SENS);
    }

    #[test]
    fn counts_are_taken_as_a_pair_and_stale_ones_are_dropped() {
        let motion = LookMotion::new();
        motion.add(2, -3, 1_000);
        motion.add(-7, 9, 2_000);
        assert_eq!(motion.take(500, 3_000), Some((-5, 6)));
        assert_eq!(motion.take(3_000, 4_000), Some((0, 0)));
        // A slow frame with the mouse still moving keeps its motion.
        motion.add(4, 4, 200_000);
        assert_eq!(motion.take(50_000, 200_500), Some((4, 4)));
        // Motion from before a long idle is dropped.
        motion.add(10, 30, 1_000);
        assert_eq!(motion.take(500, 120_000), None);
        // And so is motion during a camera that was away.
        motion.add(30, -7, 400_000);
        assert_eq!(motion.take(100_000, 100_000 + MINIGAME_LOCK_US), None);
        motion.add(5, 6, 500_000);
        motion.clear();
        assert_eq!(motion.take(499_000, 500_000), Some((0, 0)));
    }

    #[test]
    fn a_click_shorter_than_a_poll_is_still_a_press() {
        let l = ButtonLatch::new();
        l.note_down(1, 1_000);
        // Down and up again before the poll: not held now, but pressed.
        assert_eq!(l.take(0, 5_000), 1 << 1);
        // Seen once.
        assert_eq!(l.take(0, 13_000), 0);
        // A held button is the physical state's.
        l.note_down(2, 20_000);
        assert_eq!(l.take(1 << 2, 21_000), 1 << 2);
        assert_eq!(l.take(1 << 2, 29_000), 1 << 2);
        assert_eq!(l.take(0, 37_000), 0);
        // A click the poll never saw before a hitch is forgotten once old.
        l.note_down(5, 1_000_000);
        assert_eq!(l.take(0, 1_000_000 + TAP_KEEP_US + 1), 0);
        // An unknown button is ignored.
        l.note_down(9, 1);
        assert_eq!(l.take(0, 2), 0);
        l.note_down(6, 3);
        l.clear();
        assert_eq!(l.take(0, 4), 0);
    }

    #[test]
    fn sprint_taps_clicks_and_holds() {
        let mut s = Sprint::default();
        assert_eq!(s.step(false, 0, SprintMode::TapA), 0);
        assert_eq!(s.step(true, 1000, SprintMode::TapA), A);
        assert_eq!(s.step(true, 1000 + SPRINT_TAP_ON_MS, SprintMode::TapA), 0);
        assert_eq!(s.step(true, 1000 + SPRINT_TAP_ON_MS + SPRINT_TAP_OFF_MS, SprintMode::TapA), A);
        assert_eq!(s.step(true, 1100, SprintMode::HoldA), A);
        assert_eq!(s.step(true, 1100, SprintMode::HoldLs), LEFT_STICK);
        // Click: nothing, then the stick for 120 ms, then nothing.
        let mut c = Sprint::default();
        assert_eq!(c.step(true, 0, SprintMode::Click), 0);
        assert_eq!(c.step(true, SPRINT_DELAY_MS, SprintMode::Click), LEFT_STICK);
        assert_eq!(c.step(true, SPRINT_DELAY_MS + SPRINT_CLICK_MS, SprintMode::Click), 0);
        // Let go and start over.
        assert_eq!(c.step(false, 500, SprintMode::Click), 0);
        assert_eq!(c.step(true, 600, SprintMode::Click), 0);
    }

    #[test]
    fn the_pad_follows_the_keys() {
        let b = parse("MoveUp = W\nMoveLeft = A\nRT = Mouse1\nLT = Mouse2\nX = Space\nRB = WheelUp\nLookRight = L\n");
        let b = b.bindings;
        let down = |keys: &'static [u8]| move |vk: u8| keys.contains(&vk);
        let rest = compose(&b, down(&[]), [0.0; 2], 0);
        assert_eq!(rest, PadState::default());
        let p = compose(&b, down(&[b'W', b'A', 1, 32, WHEEL_UP]), [0.3, -0.2], 0);
        assert_eq!(p.left_x, -1.0);
        assert_eq!(p.left_y, 1.0);
        assert_eq!(p.right_trigger, 1.0);
        assert_eq!(p.left_trigger, 0.0);
        assert_eq!(p.buttons, X | RIGHT_SHOULDER);
        // The mouse's stick, until a look key is held.
        assert_eq!((p.right_x, p.right_y), (0.3, -0.2));
        let p = compose(&b, down(b"L"), [0.3, -0.2], A);
        assert_eq!((p.right_x, p.right_y), (1.0, -0.2));
        assert_eq!(p.buttons, A);
        assert!(moving(&b, down(b"A")));
        assert!(!moving(&b, down(&[b'L', 1])));
    }
}
