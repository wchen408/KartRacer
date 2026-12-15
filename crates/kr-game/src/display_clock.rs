//! Measured display refresh clock and whole-refresh frame divider for browser `rAF` pacing.
//!
//! Replaces hard-coded standard-rate lookup tables and time-deadline frame caps with:
//! 1. [`DisplayClock`]: measures the panel's true refresh period (including non-standard rates such
//!    as `59.94 Hz`, `72 Hz`, `100 Hz`, `175 Hz`, `180 Hz`, `360 Hz`, 1 ms quantized timers, and
//!    GPU-bound multi-refresh callbacks), counts whole display refreshes with wakeup-jitter
//!    hysteresis, and gently phase/period-locks to the real display oscillator via a critically
//!    damped 2nd-order PLL (`Kp = 0.05`, `Ki = 0.00125`, damping ratio `zeta = 0.707`).
//! 2. [`FrameDivider`]: turns an FPS cap into an exact integer refresh divisor (render every N-th
//!    refresh) and hands out the exact game time accumulated across those N refreshes, eliminating
//!    3:2 pulldown judder on non-multiple refresh rates (`72/75/90/100/144/165 Hz`).

/// Result of feeding one `requestAnimationFrame` callback timestamp into [`DisplayClock::tick`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockTick {
    /// Whole display refreshes spanned by this callback (`0` for duplicate/non-monotonic redraws).
    pub refreshes: u32,
    /// Exact game-time step in microseconds corresponding to `refreshes`.
    pub elapsed_us: u64,
}

/// Minimum supported display refresh period (`360 Hz`, ~2.778 ms).
const MIN_PERIOD_MS: f64 = 1000.0 / 360.0;
/// Maximum supported display refresh period (`24 Hz`, ~41.667 ms).
const MAX_PERIOD_MS: f64 = 1000.0 / 24.0;
/// Single unified hitch/stall threshold in milliseconds (`100 ms`).
/// Gaps or clock-behind offsets above this threshold re-anchor cleanly at every refresh rate
/// without dropping game time on 2–4 refresh hitches (e.g. a 66.7 ms 4-refresh frame at 60 Hz).
const STALL_GAP_MS: f64 = 100.0;
/// Callbacks separated by less than this raw interval (or `< 0.25 * period`) are duplicates.
const MIN_VALID_DT_MS: f64 = 0.25;
/// Rolling window size for refresh-period estimation and monitor-switch detection.
const WINDOW_LEN: usize = 32;
/// How often (in valid callbacks) to check whether the monitor refresh rate has changed.
const RECHECK_INTERVAL: u32 = 16;
/// Phase steering gain (`Kp`) for the 2nd-order display PLL.
const PLL_PHASE_GAIN: f64 = 0.05;
/// Period steering gain (`Ki = Kp^2 / 2`, Butterworth damping `zeta = 1 / sqrt(2) = 0.707`).
const PLL_PERIOD_GAIN: f64 = 0.00125;
/// Hysteresis threshold for treating a delayed single-refresh wakeup as `1` refresh.
const SINGLE_REFRESH_HYST: f64 = 1.80;
/// Default warm-up step when no prior interval is available yet (60 Hz).
const FALLBACK_PERIOD_MS: f64 = 1000.0 / 60.0;
/// Safety ceiling on a single `ClockTick` duration in microseconds (`100 ms`).
const MAX_TICK_US: u64 = 100_000;

/// Cumulative diagnostic counters tracked by [`DisplayClock`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisplayClockStats {
    pub stalls: u32,
    pub reanchors: u32,
    pub monitor_switches: u32,
    pub dup_ticks: u32,
    pub multi_refresh_ticks: u32,
}

/// Tracks the browser display's actual refresh period and quantizes `rAF` timestamps into
/// whole display refreshes with gentle phase and frequency tracking.
#[derive(Clone, Debug)]
pub struct DisplayClock {
    intervals: [f64; WINDOW_LEN],
    intervals_len: usize,
    intervals_pos: usize,
    since_recheck: u32,
    /// Measured refresh period in milliseconds (`0.0` while warming up before initial lock).
    period_ms: f64,
    /// Virtual game clock timestamp anchored in the `ts_ms` domain.
    game_clock_ms: f64,
    /// Last accepted monotonic `ts_ms`.
    last_ts_ms: f64,
    anchored: bool,
    /// Sub-microsecond carry to prevent rounding drift over long sessions.
    frac_us: f64,
    stats: DisplayClockStats,
}

impl DisplayClock {
    pub fn new() -> Self {
        Self {
            intervals: [0.0; WINDOW_LEN],
            intervals_len: 0,
            intervals_pos: 0,
            since_recheck: 0,
            period_ms: 0.0,
            game_clock_ms: 0.0,
            last_ts_ms: 0.0,
            anchored: false,
            frac_us: 0.0,
            stats: DisplayClockStats::default(),
        }
    }

    /// Creates a [`DisplayClock`] pre-seeded with a known monitor refresh period in milliseconds
    /// (e.g. from `winit`'s `MonitorHandle::refresh_rate_millihertz()` or `CVDisplayLink`) so
    /// pacing is locked from frame 0 while the PLL still refines fractional rates (e.g. 59.94 Hz)
    /// and detects monitor switches automatically.
    pub fn with_hint_period_ms(hint_period_ms: f64) -> Self {
        let mut clock = Self::new();
        clock.seed_period_ms(hint_period_ms);
        clock
    }

    /// Seeds or updates the locked period from an OS monitor hint (if valid within 24..360 Hz).
    /// Clears the rolling interval history so monitor-switch detection starts clean on the new rate.
    pub fn seed_period_ms(&mut self, hint_period_ms: f64) {
        if hint_period_ms.is_finite() && (MIN_PERIOD_MS..=MAX_PERIOD_MS).contains(&hint_period_ms) {
            self.period_ms = hint_period_ms;
            self.intervals_len = 0;
            self.intervals_pos = 0;
            self.since_recheck = 0;
        }
    }

    /// Re-anchors the phase on the next frame (e.g. after a blocking track load or menu transition)
    /// while preserving the already-measured display refresh period.
    pub fn reanchor(&mut self) {
        self.anchored = false;
        self.frac_us = 0.0;
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Measured display refresh period in milliseconds, if locked.
    pub fn period_ms(&self) -> Option<f64> {
        (self.period_ms > 0.0).then_some(self.period_ms)
    }

    /// Measured display refresh rate in Hz (rounded), or `0` during warm-up.
    pub fn display_hz(&self) -> u32 {
        if self.period_ms > 0.0 {
            (1000.0 / self.period_ms).round() as u32
        } else {
            0
        }
    }

    /// Cumulative diagnostic counters for stalls, re-anchors, monitor switches, and dropped refreshes.
    pub fn stats(&self) -> DisplayClockStats {
        self.stats
    }

    /// Target rendered frame rate in Hz given an active integer refresh divisor.
    pub fn target_hz(&self, refreshes_per_frame: u32) -> u32 {
        if self.period_ms > 0.0 {
            let denom = self.period_ms * refreshes_per_frame.max(1) as f64;
            (1000.0 / denom).round() as u32
        } else {
            0
        }
    }

    /// Converts an FPS cap period (`cap_period_ms`, e.g. `16.667` for 60 FPS) into the nearest
    /// whole-refresh divider (`render every N-th refresh`, at least `1`).
    ///
    /// For a 60 FPS cap:
    /// - `60/72/75/90 Hz` -> `1` (native refresh, zero judder)
    /// - `100/120/144 Hz` -> `2` (`50/60/72 FPS`)
    /// - `165/175/180 Hz` -> `3` (`55/58/60 FPS`)
    /// - `240 Hz` -> `4` (`60 FPS`)
    pub fn refreshes_per_frame(&self, cap_period_ms: f64) -> u32 {
        if self.period_ms <= 0.0 || cap_period_ms <= 0.0 || !cap_period_ms.is_finite() {
            return 1;
        }
        ((cap_period_ms / self.period_ms) + 0.45).floor().max(1.0) as u32
    }

    /// Advances the display clock for one `requestAnimationFrame(ts_ms)` callback.
    pub fn tick(&mut self, ts_ms: f64) -> ClockTick {
        if !ts_ms.is_finite() {
            return ClockTick {
                refreshes: 0,
                elapsed_us: 0,
            };
        }

        // First callback: establish anchor and emit one nominal refresh.
        if !self.anchored {
            self.anchored = true;
            self.last_ts_ms = ts_ms;
            self.game_clock_ms = ts_ms;
            self.frac_us = 0.0;
            let init_ms = if self.period_ms > 0.0 {
                self.period_ms
            } else {
                FALLBACK_PERIOD_MS
            };
            return ClockTick {
                refreshes: 1,
                elapsed_us: self.quantize_step_us(init_ms),
            };
        }

        // Non-monotonic or duplicate timestamp: ignore without advancing game time.
        if ts_ms < self.last_ts_ms {
            self.stats.dup_ticks = self.stats.dup_ticks.saturating_add(1);
            return ClockTick {
                refreshes: 0,
                elapsed_us: 0,
            };
        }
        let raw_dt = ts_ms - self.last_ts_ms;

        // Long gap (> 100 ms): tab backgrounded, load stall, or OS sleep -> re-anchor cleanly
        // without replaying stalled time or polluting the interval history.
        if raw_dt > STALL_GAP_MS {
            self.stats.stalls = self.stats.stalls.saturating_add(1);
            self.last_ts_ms = ts_ms;
            self.game_clock_ms = ts_ms;
            self.frac_us = 0.0;
            let step_ms = if self.period_ms > 0.0 {
                self.period_ms
            } else {
                FALLBACK_PERIOD_MS
            };
            return ClockTick {
                refreshes: 1,
                elapsed_us: self.quantize_step_us(step_ms),
            };
        }

        // Duplicate same-frame redraw (< 0.25 ms raw delta).
        if raw_dt < MIN_VALID_DT_MS {
            self.stats.dup_ticks = self.stats.dup_ticks.saturating_add(1);
            return ClockTick {
                refreshes: 0,
                elapsed_us: 0,
            };
        }

        self.last_ts_ms = ts_ms;
        self.push_interval(raw_dt);

        // Warm-up phase: pass clamped raw interval until 32 intervals are collected, then lock.
        if self.period_ms <= 0.0 {
            self.game_clock_ms = ts_ms;
            self.frac_us = 0.0;
            if self.intervals_len >= WINDOW_LEN {
                if let Some(est) = estimate_period(&self.intervals[..WINDOW_LEN]) {
                    self.period_ms = est;
                    self.since_recheck = 0;
                }
            }
            let step_ms = raw_dt.clamp(MIN_PERIOD_MS, 50.0);
            return ClockTick {
                refreshes: 1,
                elapsed_us: (step_ms * 1000.0).round() as u64,
            };
        }

        // Periodically check whether the window contradicts the locked period (e.g., window moved
        // to another monitor with a different refresh rate). If so, forget the old period and
        // measure a clean 32-interval window on the new monitor.
        self.since_recheck += 1;
        if self.intervals_len >= WINDOW_LEN && self.since_recheck >= RECHECK_INTERVAL {
            self.since_recheck = 0;
            if contradicts_period(&self.intervals[..WINDOW_LEN], self.period_ms) {
                self.stats.monitor_switches = self.stats.monitor_switches.saturating_add(1);
                self.period_ms = 0.0;
                self.intervals_len = 0;
                self.intervals_pos = 0;
                self.game_clock_ms = ts_ms;
                self.frac_us = 0.0;
                let step_ms = raw_dt.clamp(MIN_PERIOD_MS, 50.0);
                return ClockTick {
                    refreshes: 1,
                    elapsed_us: (step_ms * 1000.0).round() as u64,
                };
            }
        }

        let behind = ts_ms - self.game_clock_ms;

        // Duplicate/early timestamp within 25% of a refresh: skip advancing game time.
        if behind < 0.25 * self.period_ms {
            self.stats.dup_ticks = self.stats.dup_ticks.saturating_add(1);
            return ClockTick {
                refreshes: 0,
                elapsed_us: 0,
            };
        }

        // Far out of lock (> STALL_GAP_MS away): re-anchor cleanly using the single millisecond
        // hitch threshold across all refresh rates (60/120/144/240 Hz).
        if behind.abs() > STALL_GAP_MS {
            self.stats.reanchors = self.stats.reanchors.saturating_add(1);
            self.game_clock_ms = ts_ms;
            self.frac_us = 0.0;
            return ClockTick {
                refreshes: 1,
                elapsed_us: self.quantize_step_us(self.period_ms),
            };
        }

        // Whole-refresh step count with 1.80x hysteresis on single refreshes so transient
        // callback scheduling delays never falsely jump to 2 refreshes.
        let max_refreshes = (STALL_GAP_MS / self.period_ms).ceil().max(1.0);
        let refreshes: u32 = if behind < SINGLE_REFRESH_HYST * self.period_ms {
            1
        } else {
            (behind / self.period_ms).round().clamp(1.0, max_refreshes) as u32
        };
        if refreshes > 1 {
            self.stats.multi_refresh_ticks = self.stats.multi_refresh_ticks.saturating_add(1);
        }

        let ref_f = refreshes as f64;
        let leftover = behind - ref_f * self.period_ms;
        let step_ms = (ref_f * self.period_ms + PLL_PHASE_GAIN * leftover).max(MIN_PERIOD_MS * 0.5);
        self.game_clock_ms += step_ms;

        // Gently track the true crystal period per refresh so fractional rates (e.g. 59.94 Hz)
        // converge to 0% speed error without double-stepping or ringing under multi-refresh load.
        let per_refresh_err = leftover / ref_f;
        self.period_ms = (self.period_ms + PLL_PERIOD_GAIN * per_refresh_err)
            .clamp(MIN_PERIOD_MS, MAX_PERIOD_MS);

        ClockTick {
            refreshes,
            elapsed_us: self.quantize_step_us(step_ms),
        }
    }

    fn push_interval(&mut self, dt_ms: f64) {
        self.intervals[self.intervals_pos] = dt_ms;
        self.intervals_pos = (self.intervals_pos + 1) % WINDOW_LEN;
        if self.intervals_len < WINDOW_LEN {
            self.intervals_len += 1;
        }
    }

    fn quantize_step_us(&mut self, step_ms: f64) -> u64 {
        let exact_us = step_ms * 1000.0 + self.frac_us;
        let step_us = exact_us.floor();
        self.frac_us = exact_us - step_us;
        (step_us.max(500.0) as u64).min(MAX_TICK_US)
    }
}

/// Divides whole display refreshes so capped modes render strictly every N-th refresh and advance
/// game time by the exact refreshes spanned since the previous rendered frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameDivider {
    pending_refreshes: u32,
    pending_us: u64,
}

impl FrameDivider {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.pending_refreshes = 0;
        self.pending_us = 0;
    }

    /// Accumulates a [`ClockTick`] and returns `Some(elapsed_us)` when at least
    /// `refreshes_per_frame` refreshes have elapsed since the last rendered frame.
    pub fn frame_due(&mut self, tick: ClockTick, refreshes_per_frame: u32) -> Option<u64> {
        self.frame_due_span(tick, refreshes_per_frame).map(|(us, _)| us)
    }

    /// Like [`Self::frame_due`], but also returns how many refreshes the frame spans
    /// (accumulated since the previous rendered frame).
    pub fn frame_due_span(&mut self, tick: ClockTick, refreshes_per_frame: u32) -> Option<(u64, u32)> {
        let target = refreshes_per_frame.max(1);
        if tick.refreshes == 0 {
            return None;
        }
        self.pending_refreshes = self.pending_refreshes.saturating_add(tick.refreshes);
        self.pending_us = self.pending_us.saturating_add(tick.elapsed_us);
        if self.pending_refreshes < target {
            return None;
        }
        let span = self.pending_refreshes;
        self.pending_refreshes = 0;
        let out = self.pending_us;
        self.pending_us = 0;
        Some((out, span))
    }
}

/// Outcome of [`DrawableWait::observe`] worth logging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawableWaitEvent {
    None,
    /// A stale queued frame was detected; the next due vblank is skipped to drain it.
    DrainScheduled,
    /// The queue refilled right after a drain, so the wait is not a stale frame (WindowServer or
    /// the GPU is holding the drawable). No more vblanks are skipped until the wait goes away.
    DrainIneffective,
    /// The wait went away; stale-queue draining is armed again.
    Rearmed,
}

/// Latency-trap recovery for display-link pacing (macOS).
///
/// After a hitch the swapchain can stay one frame too full for the rest of the session: every
/// drawable acquire then waits ~10-15 ms after the vblank for the next flip, the picture lags
/// input by an extra refresh, and key events that arrive during that wait queue behind the frame.
/// Rendering one frame per vblank never shrinks the queue again, so this detects the state
/// (`STREAK` consecutive frames whose drawable acquire waited longer than `BLOCKED_FRACTION` of
/// a refresh) and skips exactly one vblank to drain it. That vblank's game time is carried into the
/// next frame, so motion stays continuous. If the queue refills straight away the wait has
/// another cause, and draining stops until the wait has been gone for `REARM_FRAMES` frames, so
/// it can never turn into periodic stutter.
#[derive(Clone, Copy, Debug)]
pub struct DrawableWait {
    block_streak: u32,
    drain_pending: bool,
    carry_us: u64,
    carry_span: u32,
    drains: u32,
    frames_since_drain: u32,
    drain_blocked: bool,
    clear_frames: u32,
}

impl Default for DrawableWait {
    fn default() -> Self {
        Self::new()
    }
}

impl DrawableWait {
    /// Fraction of a refresh beyond which a drawable acquire counts as held back.
    pub const BLOCKED_FRACTION: f64 = 0.35;
    /// Consecutive held-back frames before acting.
    pub const STREAK: u32 = 6;
    /// A wait that returns within this many frames of a drain was not a stale frame.
    pub const REFILL_FRAMES: u32 = 240;
    /// Frames without any hold-back before draining is armed again.
    pub const REARM_FRAMES: u32 = 600;

    pub fn new() -> Self {
        Self {
            block_streak: 0,
            drain_pending: false,
            carry_us: 0,
            carry_span: 0,
            drains: 0,
            frames_since_drain: u32::MAX / 2,
            drain_blocked: false,
            clear_frames: 0,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn drains(&self) -> u32 {
        self.drains
    }

    /// Call for every vblank on which a frame is due with its `(elapsed_us, refreshes)`.
    /// Returns `None` when this vblank is skipped to drain the queue, otherwise the frame's
    /// step including any carried time.
    pub fn frame_due(&mut self, elapsed_us: u64, refreshes: u32) -> Option<(u64, u32)> {
        self.frames_since_drain = self.frames_since_drain.saturating_add(1);
        if self.drain_pending {
            self.drain_pending = false;
            self.drains = self.drains.saturating_add(1);
            self.frames_since_drain = 0;
            self.carry_us = self.carry_us.saturating_add(elapsed_us);
            self.carry_span = self.carry_span.saturating_add(refreshes);
            return None;
        }
        Some((
            elapsed_us.saturating_add(std::mem::take(&mut self.carry_us)),
            refreshes.saturating_add(std::mem::take(&mut self.carry_span)),
        ))
    }

    /// Feeds how long the drawable acquire of a rendered vblank-driven frame waited.
    pub fn observe(&mut self, acquire_wait_us: u64, period_us: f64) -> DrawableWaitEvent {
        if !(period_us > 1_000.0) {
            return DrawableWaitEvent::None;
        }
        let wait = acquire_wait_us as f64;
        // A single acquire longer than a refresh is a stall (GPU hitch, window drag), not the
        // steady state this recovers from.
        let stall = wait > 1.05 * period_us;
        let held = wait > Self::BLOCKED_FRACTION * period_us;
        if held && !stall {
            self.block_streak += 1;
        } else if !stall {
            self.block_streak = 0;
        }
        if self.drain_blocked {
            if held {
                self.clear_frames = 0;
            } else {
                self.clear_frames += 1;
                if self.clear_frames >= Self::REARM_FRAMES {
                    self.drain_blocked = false;
                    self.block_streak = 0;
                    return DrawableWaitEvent::Rearmed;
                }
            }
            return DrawableWaitEvent::None;
        }
        if self.block_streak >= Self::STREAK && !self.drain_pending {
            self.block_streak = 0;
            if self.drains > 0 && self.frames_since_drain < Self::REFILL_FRAMES {
                self.drain_blocked = true;
                self.clear_frames = 0;
                return DrawableWaitEvent::DrainIneffective;
            }
            self.drain_pending = true;
            return DrawableWaitEvent::DrainScheduled;
        }
        DrawableWaitEvent::None
    }
}

/// Parameters fed into `KartRiderSession::step_frame_paced` for one rendered frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PacedStep {
    /// Whole multiple of `2 ms` (`500 Hz`) physics ticks to step this frame (`0..=100`).
    pub sim_dt_ms: u32,
    /// Exact continuous render delta in seconds (`elapsed_us * 1e-6`) for smooth camera slerp.
    pub render_dt_s: f32,
    /// Sub-step interpolation factor in `[0.0, 1.0]` between the last two `2 ms` physics poses.
    pub interp_alpha: f32,
}

/// Accumulates microsecond frame steps into exact `2 ms` (`500 Hz`) physics ticks plus a smooth
/// sub-tick interpolation factor so `60/75/90/120/144 Hz` frames never suffer `16/17 ms` sawtooth.
#[derive(Clone, Copy, Debug, Default)]
pub struct SubstepAccumulator {
    accum_us: u64,
}

impl SubstepAccumulator {
    pub fn new() -> Self {
        Self { accum_us: 0 }
    }

    pub fn reset(&mut self) {
        self.accum_us = 0;
    }

    pub fn advance(&mut self, elapsed_us: u64) -> PacedStep {
        let clamped_us = elapsed_us.min(MAX_TICK_US);
        self.accum_us = self.accum_us.saturating_add(clamped_us);
        let ticks_2ms = (self.accum_us / 2_000) as u32;
        let sim_dt_ms = (ticks_2ms * 2).min(100);
        self.accum_us %= 2_000;
        let interp_alpha = (self.accum_us as f32 / 2_000.0).clamp(0.0, 1.0);
        let render_dt_s = (clamped_us as f32 * 1e-6).clamp(0.0002, 0.1);
        PacedStep {
            sim_dt_ms,
            render_dt_s,
            interp_alpha,
        }
    }
}

/// `auto` FPS mode on high-refresh panels (ProMotion 120 Hz, 144 Hz, ...): when the GPU cannot
/// finish every frame inside one refresh, rendering alternates between 1- and 2-refresh frames,
/// which reads as judder. This governor watches missed vblanks and locks rendering to every 2nd
/// refresh (a steady 60 on 120 Hz) instead, then periodically re-probes the full rate with an
/// exponential back-off (10 s .. 80 s).
#[derive(Clone, Debug)]
pub struct RefreshGovernor {
    divisor: u32,
    window: [bool; Self::WINDOW],
    pos: usize,
    filled: usize,
    late: usize,
    next_probe_ms: Option<f64>,
    backoff_ms: f64,
    switches: u32,
}

impl Default for RefreshGovernor {
    fn default() -> Self {
        Self::new()
    }
}

impl RefreshGovernor {
    /// Rendered frames per observation window.
    pub const WINDOW: usize = 120;
    /// Missed vblanks per window that trigger the half-rate lock (~6.7 %).
    pub const LATE_LIMIT: usize = 8;
    /// Panels below this rate are never divided (60 Hz stays 60).
    pub const MIN_HZ: f64 = 90.0;
    const BACKOFF_MIN_MS: f64 = 10_000.0;
    const BACKOFF_MAX_MS: f64 = 80_000.0;

    pub fn new() -> Self {
        Self {
            divisor: 1,
            window: [false; Self::WINDOW],
            pos: 0,
            filled: 0,
            late: 0,
            next_probe_ms: None,
            backoff_ms: Self::BACKOFF_MIN_MS,
            switches: 0,
        }
    }

    /// Current whole-refresh divisor (`1` = every vblank, `2` = every other vblank).
    pub fn divisor(&self) -> u32 {
        self.divisor.max(1)
    }

    /// Number of times the governor changed the divisor.
    pub fn switches(&self) -> u32 {
        self.switches
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    fn clear_window(&mut self) {
        self.window = [false; Self::WINDOW];
        self.pos = 0;
        self.filled = 0;
        self.late = 0;
    }

    /// Feeds one rendered frame: `refreshes` spanned vs the `expected` divisor, the measured
    /// display rate and a monotonic timestamp. Returns `Some(new_divisor)` when it switches.
    pub fn observe(&mut self, refreshes: u32, expected: u32, display_hz: f64, now_ms: f64) -> Option<u32> {
        if display_hz < Self::MIN_HZ {
            if self.divisor != 1 {
                self.reset();
                return Some(1);
            }
            return None;
        }
        // Loading hitches and window drags are not GPU-budget misses.
        if refreshes == 0 || refreshes > expected + 4 {
            return None;
        }
        let late = refreshes > expected;
        if self.window[self.pos] {
            self.late -= 1;
        }
        self.window[self.pos] = late;
        if late {
            self.late += 1;
        }
        self.pos = (self.pos + 1) % Self::WINDOW;
        self.filled = (self.filled + 1).min(Self::WINDOW);
        if self.divisor == 1 {
            if self.late >= Self::LATE_LIMIT {
                self.divisor = 2;
                self.switches += 1;
                self.next_probe_ms = Some(now_ms + self.backoff_ms);
                self.backoff_ms = (self.backoff_ms * 2.0).min(Self::BACKOFF_MAX_MS);
                self.clear_window();
                return Some(2);
            }
            if self.filled == Self::WINDOW && self.late <= 2 {
                self.backoff_ms = Self::BACKOFF_MIN_MS;
            }
        } else if self.next_probe_ms.is_some_and(|t| now_ms >= t) {
            self.divisor = 1;
            self.switches += 1;
            self.next_probe_ms = None;
            self.clear_window();
            return Some(1);
        }
        None
    }
}

/// Fit summary for a candidate fundamental refresh period over an interval window.
struct GridFit {
    refined_period: f64,
    mean_frac_err: f64,
    inlier_ratio: f64,
    distinct_multiples: usize,
}

fn evaluate_grid_fit(intervals: &[f64], cand_period: f64, use_single_hyst: bool) -> Option<GridFit> {
    if !(MIN_PERIOD_MS..=MAX_PERIOD_MS).contains(&cand_period) {
        return None;
    }
    let mut sum_dt = 0.0;
    let mut sum_m = 0.0;
    for &dt in intervals {
        let q = dt / cand_period;
        let m = if use_single_hyst && q < SINGLE_REFRESH_HYST {
            1.0
        } else {
            q.round().max(1.0)
        };
        sum_dt += dt;
        sum_m += m;
    }
    if sum_m < 1.0 {
        return None;
    }
    let refined = (sum_dt / sum_m).clamp(MIN_PERIOD_MS, MAX_PERIOD_MS);

    let mut total_err = 0.0;
    let mut inliers = 0usize;
    let mut bucket_mask: u32 = 0;
    for &dt in intervals {
        let q = dt / refined;
        let m = q.round().max(1.0);
        let err = (q - m).abs();
        total_err += err;
        if err <= 0.18 {
            inliers += 1;
        }
        let mi = m as u32;
        if (1..=31).contains(&mi) {
            bucket_mask |= 1u32 << mi;
        }
    }
    let n = intervals.len().max(1) as f64;
    Some(GridFit {
        refined_period: refined,
        mean_frac_err: total_err / n,
        inlier_ratio: inliers as f64 / n,
        distinct_multiples: bucket_mask.count_ones() as usize,
    })
}

/// Estimates the panel's fundamental refresh period from a window of inter-callback intervals.
///
/// - Uses total elapsed time divided by total whole refreshes (`sum(dt) / sum(m)`), which recovers
///   the exact refresh period even under 1 ms browser timer quantization and zero-mean timestamp noise.
/// - Under GPU-bound starts where callbacks span mixed integer refreshes (e.g. `1P/2P` or `2P/3P`
///   causing the median to sit at `2P` or `3P`), detects a clean sub-multiple `med / 2` or `med / 3`
///   that explains the grid cleanly without over-dividing clean or noisy single-refresh streams.
fn estimate_period(intervals: &[f64]) -> Option<f64> {
    if intervals.is_empty() {
        return None;
    }
    let mut sorted = [0.0f64; WINDOW_LEN];
    let n = intervals.len().min(WINDOW_LEN);
    sorted[..n].copy_from_slice(&intervals[..n]);
    sorted[..n].sort_by(|a, b| a.total_cmp(b));
    let med = sorted[n / 2];

    // Evaluate k = 1 using the same single-refresh hysteresis (`< 1.80x -> 1 refresh`) so high
    // zero-mean timestamp noise (`±40%`) never miscounts noisy single-refresh intervals as 0 or 2
    // refreshes, keeping `sum(dt) / sum(m)` centered on the true panel period.
    let fit1 = evaluate_grid_fit(&intervals[..n], med.clamp(MIN_PERIOD_MS, MAX_PERIOD_MS), true)?;

    // If k = 1 already explains the grid cleanly, keep it immediately (never split 60 Hz into 120 Hz).
    if fit1.mean_frac_err <= 0.10 && fit1.inlier_ratio >= 0.85 {
        return Some(fit1.refined_period);
    }

    // Otherwise check whether a sub-multiple k = 2 or k = 3 gives a sharp multi-bucket grid lock
    // (GPU-bound 1P/2P, 2P/3P, or 3P/4P on Chrome's exact refresh grid).
    for k in [2.0f64, 3.0f64] {
        let cand = med / k;
        if cand < MIN_PERIOD_MS {
            continue;
        }
        if let Some(fit_k) = evaluate_grid_fit(&intervals[..n], cand, false) {
            if fit_k.distinct_multiples >= 2
                && fit_k.inlier_ratio >= 0.85
                && fit_k.mean_frac_err <= 0.08
                && fit_k.mean_frac_err < fit1.mean_frac_err * 0.45
            {
                return Some(fit_k.refined_period);
            }
        }
    }

    Some(fit1.refined_period)
}

/// Returns `true` when the rolling 32-interval window consistently contradicts `locked_period_ms`
/// (indicating the window moved to a monitor with a different refresh rate).
///
/// Requires at least 28 of 32 intervals (~88%) to be biased on the SAME side of an integer
/// refresh multiple by more than 8%. Symmetric zero-mean timestamp noise (even ±40%) splits
/// evenly between positive and negative residuals and never triggers a false unlock, while
/// genuine monitor changes (`60<->75`, `60<->120`, `60<->144`, `120<->144`, `144<->165`, etc.)
/// bias every interval identically and trigger re-measurement immediately.
fn contradicts_period(intervals: &[f64], locked_period_ms: f64) -> bool {
    if intervals.len() < WINDOW_LEN || locked_period_ms <= 0.0 {
        return false;
    }
    let mut neg = 0usize;
    let mut pos = 0usize;
    for &dt in intervals {
        let q = dt / locked_period_ms;
        let m = q.round().max(1.0);
        let err = q - m;
        if err < -0.08 {
            neg += 1;
        } else if err > 0.08 {
            pos += 1;
        }
    }
    neg >= 28 || pos >= 28
}

#[cfg(test)]
mod tests {
    use super::{
        ClockTick, DisplayClock, DrawableWait, DrawableWaitEvent, FrameDivider, SubstepAccumulator,
    };

    /// Simple deterministic PRNG (xorshift64*) for reproducible noise simulations.
    struct Rng(u64);
    impl Rng {
        fn new(seed: u64) -> Self {
            Self(seed.max(1))
        }
        fn next_f64(&mut self) -> f64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            let v = x.wrapping_mul(0x2545_f491_4f6c_dd1d);
            (v >> 11) as f64 / ((1u64 << 53) as f64)
        }
        fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
            lo + (hi - lo) * self.next_f64()
        }
    }

    /// Simulates a display at `hz` under VSync or `cap_ms` after lock, returning
    /// `(speed_err_pct, max_mismatch_ms, hitches, rendered_count, reported_target_hz)`.
    fn simulate_display(
        hz: f64,
        cap_ms: Option<f64>,
        quantize_1ms: bool,
        noise_frac: f64,
        warmup_ticks: usize,
        measure_ticks: usize,
    ) -> (f64, f64, usize, usize, u32) {
        let mut clock = DisplayClock::new();
        let mut divider = FrameDivider::new();
        let period = 1000.0 / hz;
        let mut rng = Rng::new((hz * 1000.0) as u64 ^ 0x9e37_79b9_7f4a_7c15);

        let mut last_render_true_ts = 0.0;
        let mut total_game_ms = 0.0;
        let mut total_real_ms = 0.0;
        let mut max_mismatch_ms = 0.0f64;
        let mut hitches = 0usize;
        let mut rendered = 0usize;
        let mut last_target_hz = 0u32;

        for i in 0..(warmup_ticks + measure_ticks) {
            let true_ts = 1000.0 + i as f64 * period;
            let noisy = if noise_frac > 0.0 {
                true_ts + rng.uniform(-noise_frac * period, noise_frac * period)
            } else {
                true_ts
            };
            let ts = if quantize_1ms { noisy.round() } else { noisy };

            let tick = clock.tick(ts);
            let rpf = cap_ms
                .map(|c| clock.refreshes_per_frame(c))
                .unwrap_or(1);
            let Some(elapsed_us) = divider.frame_due(tick, rpf) else {
                continue;
            };
            last_target_hz = clock.target_hz(rpf);
            if i >= warmup_ticks && last_render_true_ts > 0.0 {
                let real_dt = true_ts - last_render_true_ts;
                let game_dt = elapsed_us as f64 / 1000.0;
                total_real_ms += real_dt;
                total_game_ms += game_dt;
                let mismatch = (game_dt - real_dt).abs();
                max_mismatch_ms = max_mismatch_ms.max(mismatch);
                if mismatch > 0.5 * period {
                    hitches += 1;
                }
                rendered += 1;
            }
            last_render_true_ts = true_ts;
        }

        let speed_err_pct = if total_real_ms > 0.0 {
            ((total_game_ms - total_real_ms) / total_real_ms) * 100.0
        } else {
            0.0
        };
        (speed_err_pct, max_mismatch_ms, hitches, rendered, last_target_hz)
    }

    #[test]
    fn zero_hitches_and_zero_speed_error_across_20_refresh_rates_vsync_and_cap60() {
        let rates = [
            24.0, 30.0, 48.0, 50.0, 59.94, 60.0, 60.15, 72.0, 75.0, 90.0, 100.0, 119.88, 120.0,
            144.0, 165.0, 175.0, 180.0, 240.0, 300.0, 360.0,
        ];
        for &hz in &rates {
            // VSync mode: 0 hitches, < 0.05% speed error on every display (including 59.94, 100, 175, 180 Hz!)
            let (err_pct, max_mm, hitches, rendered, target_hz) =
                simulate_display(hz, None, false, 0.0, 64, 600);
            assert_eq!(hitches, 0, "VSync hitches at {hz} Hz (max_mm={max_mm:.3}ms)");
            assert!(
                err_pct.abs() < 0.05,
                "VSync speed error at {hz} Hz: {err_pct:+.4}%"
            );
            assert!(rendered >= 590, "VSync dropped frames at {hz} Hz: {rendered}");
            assert_eq!(target_hz, hz.round() as u32, "VSync target_hz at {hz} Hz");

            // Cap60 mode: 0 hitches, < 0.05% speed error on every display!
            let (err_pct, max_mm, hitches, rendered, _) =
                simulate_display(hz, Some(1000.0 / 60.0), false, 0.0, 64, 600);
            assert_eq!(hitches, 0, "Cap60 hitches at {hz} Hz (max_mm={max_mm:.3}ms)");
            assert!(
                err_pct.abs() < 0.05,
                "Cap60 speed error at {hz} Hz: {err_pct:+.4}%"
            );
            assert!(rendered > 0);
        }
    }

    #[test]
    fn cap60_whole_refresh_divider_table_matches_expected_targets() {
        let cases: &[(f64, u32, u32)] = &[
            (60.0, 1, 60),
            (72.0, 1, 72),
            (75.0, 1, 75),
            (90.0, 1, 90),
            (100.0, 2, 50),
            (120.0, 2, 60),
            (144.0, 2, 72),
            (165.0, 3, 55),
            (175.0, 3, 58),
            (180.0, 3, 60),
            (240.0, 4, 60),
            (360.0, 6, 60),
        ];
        for &(hz, expected_div, expected_target) in cases {
            let mut clock = DisplayClock::new();
            let p = 1000.0 / hz;
            for i in 0..40 {
                clock.tick(1000.0 + i as f64 * p);
            }
            let div = clock.refreshes_per_frame(1000.0 / 60.0);
            assert_eq!(div, expected_div, "divider at {hz} Hz");
            assert_eq!(clock.target_hz(div), expected_target, "target_hz at {hz} Hz");
        }
    }

    #[test]
    fn fractional_59_94_hz_runs_for_two_minutes_with_zero_double_steps() {
        let mut clock = DisplayClock::new();
        let p = 1000.0 / (60000.0 / 1001.0); // 16.683333... ms
        let mut double_steps = 0usize;
        let mut total_us = 0u64;
        let warmup = 64usize;
        let frames = 7200usize; // 2 full minutes!
        for i in 0..(warmup + frames) {
            let tick = clock.tick(1000.0 + i as f64 * p);
            if i >= warmup {
                if tick.refreshes != 1 {
                    double_steps += 1;
                }
                total_us += tick.elapsed_us;
            }
        }
        assert_eq!(double_steps, 0, "59.94 Hz must never double-step over 2 minutes");
        let real_ms = frames as f64 * p;
        let game_ms = total_us as f64 / 1000.0;
        let err_pct = ((game_ms - real_ms) / real_ms) * 100.0;
        assert!(err_pct.abs() < 0.01, "59.94 Hz drift: {err_pct:+.5}%");
    }

    #[test]
    fn gpu_bound_1p_2p_and_2p_3p_locks_to_true_panel_period_without_overstepping() {
        // Scenario 1: 120 Hz panel where GPU load causes 55% 2-refresh (16.67ms) and 45% 1-refresh (8.33ms).
        let mut clock = DisplayClock::new();
        let p120 = 1000.0 / 120.0;
        let mut ts = 1000.0;
        let pattern = [2u32, 1, 2, 2, 1, 2, 1, 2, 2, 1, 1]; // 6 twos (55%), 5 ones (45%)
        let mut hitches = 0usize;
        let mut total_real = 0.0;
        let mut total_game = 0.0;
        for i in 0..400 {
            let mult = pattern[i % pattern.len()];
            let dt = mult as f64 * p120;
            ts += dt;
            let tick = clock.tick(ts);
            if i >= 40 {
                assert_eq!(tick.refreshes, mult, "callback {i} mult={mult}");
                let game_dt = tick.elapsed_us as f64 / 1000.0;
                total_real += dt;
                total_game += game_dt;
                if (game_dt - dt).abs() > 0.5 * p120 {
                    hitches += 1;
                }
            }
        }
        assert_eq!(clock.display_hz(), 120);
        assert_eq!(hitches, 0);
        assert!(((total_game - total_real) / total_real).abs() < 0.001);

        // Scenario 2: 144 Hz panel GPU-bound strictly at 2P (13.89ms) and 3P (20.83ms) from boot!
        let mut clock144 = DisplayClock::new();
        let p144 = 1000.0 / 144.0;
        ts = 1000.0;
        let pattern23 = [2u32, 3, 2, 2, 3, 2, 3, 2, 3, 2];
        for i in 0..200 {
            let mult = pattern23[i % pattern23.len()];
            ts += mult as f64 * p144;
            let tick = clock144.tick(ts);
            if i >= 40 {
                assert_eq!(tick.refreshes, mult, "144Hz 2P/3P callback {i}");
            }
        }
        assert_eq!(clock144.display_hz(), 144);
    }

    #[test]
    fn heavy_timestamp_noise_40pct_at_120hz_cap60_has_zero_hitches() {
        let (err_pct, max_mm, hitches, rendered, target_hz) =
            simulate_display(120.0, Some(1000.0 / 60.0), false, 0.40, 120, 1200);
        assert_eq!(
            hitches, 0,
            "120 Hz ±40% noise Cap60 must have 0 hitches (max_mm={max_mm:.3}ms rendered={rendered} target_hz={target_hz} err={err_pct:+.3}%)"
        );
        assert!(err_pct.abs() < 0.25, "speed err={err_pct:+.3}%");
        assert_eq!(rendered, 600, "must keep exact 2:1 cadence (600/1200)");
        assert_eq!(target_hz, 60);
    }

    #[test]
    fn firefox_1ms_quantized_120hz_and_144hz_cap60_divide_cleanly() {
        let (err120, _, hitches120, rendered120, target120) =
            simulate_display(120.0, Some(1000.0 / 60.0), true, 0.0, 64, 480);
        assert_eq!(hitches120, 0);
        assert_eq!(rendered120, 240);
        assert_eq!(target120, 60);
        assert!(err120.abs() < 0.1, "err120={err120:+.4}%");

        let (err144, _, hitches144, rendered144, target144) =
            simulate_display(144.0, Some(1000.0 / 60.0), true, 0.0, 64, 480);
        assert_eq!(hitches144, 0);
        assert_eq!(rendered144, 240);
        assert_eq!(target144, 72);
        assert!(err144.abs() < 0.1, "err144={err144:+.4}%");
    }

    #[test]
    fn promotion_120hz_burst_and_5ms_wakeup_jitter_stay_whole_slot_and_locked() {
        let mut clock = DisplayClock::new();
        let slot_ms = 1000.0 / 120.0;
        let mut ts = 1000.0;
        for _ in 0..40 {
            ts += slot_ms;
            let _ = clock.tick(ts);
        }
        assert_eq!(clock.display_hz(), 120);

        // 5 ms delayed wakeup followed by early recovery tick: both must remain 1 refresh!
        for &dt in &[slot_ms + 5.0, slot_ms - 5.0, slot_ms, slot_ms] {
            ts += dt;
            let tick = clock.tick(ts);
            assert_eq!(tick.refreshes, 1, "5ms wakeup jitter falsely double-stepped (dt={dt:.2})");
            let step_ms = tick.elapsed_us as f64 / 1000.0;
            assert!(
                (step_ms - slot_ms).abs() < 0.5,
                "step drifted too far under jitter: {step_ms:.3}ms"
            );
        }

        // M1 Pro ProMotion burst sequence: total game time tracks real time cleanly.
        let burst_dts = [20.0, 16.6, 3.3, 13.2, 0.7, 11.4, 8.33, 8.34, 8.33];
        let mut total_game = 0.0;
        let mut total_real = 0.0;
        for &dt in &burst_dts {
            ts += dt;
            total_real += dt;
            let tick = clock.tick(ts);
            total_game += tick.elapsed_us as f64 / 1000.0;
        }
        assert!(
            (total_game - total_real).abs() <= slot_ms,
            "burst drift: game={total_game:.2}ms vs real={total_real:.2}ms"
        );
    }

    #[test]
    fn stall_and_duplicate_timestamp_and_monitor_switch_handled_cleanly() {
        let mut clock = DisplayClock::new();
        let p60 = 1000.0 / 60.0;
        let mut ts = 500.0;
        for _ in 0..40 {
            ts += p60;
            let _ = clock.tick(ts);
        }
        assert_eq!(clock.display_hz(), 60);

        // Duplicate same-timestamp callback -> 0 refreshes, 0 us.
        assert_eq!(clock.tick(ts), ClockTick { refreshes: 0, elapsed_us: 0 });
        // Backwards timestamp -> 0 refreshes, 0 us.
        assert_eq!(clock.tick(ts - 1.0), ClockTick { refreshes: 0, elapsed_us: 0 });

        // 2-second tab-switch stall -> re-anchors and emits 1 single refresh (not 120!).
        ts += 2000.0;
        let post_stall = clock.tick(ts);
        assert_eq!(post_stall.refreshes, 1);
        assert!((post_stall.elapsed_us as f64 - 16_667.0).abs() <= 5.0);

        // Window dragged from 60 Hz monitor to 144 Hz monitor -> detects & re-locks to exact 144 Hz.
        let p144 = 1000.0 / 144.0;
        for _ in 0..80 {
            ts += p144;
            let _ = clock.tick(ts);
        }
        assert_eq!(clock.display_hz(), 144);

        // Window dragged from 144 Hz to 120 Hz -> detects & re-locks to exact 120 Hz.
        let p120 = 1000.0 / 120.0;
        for _ in 0..80 {
            ts += p120;
            let _ = clock.tick(ts);
        }
        assert_eq!(clock.display_hz(), 120);

        // Window dragged from 120 Hz back to 144 Hz -> detects & re-locks to exact 144 Hz.
        for _ in 0..80 {
            ts += p144;
            let _ = clock.tick(ts);
        }
        assert_eq!(clock.display_hz(), 144);

        // Window dragged back from 144 Hz to 60 Hz -> detects & re-locks cleanly.
        for _ in 0..80 {
            ts += p60;
            let _ = clock.tick(ts);
        }
        assert_eq!(clock.display_hz(), 60);

        // Window dragged from 60 Hz to 120 Hz -> detects & re-locks cleanly.
        for _ in 0..80 {
            ts += p120;
            let _ = clock.tick(ts);
        }
        assert_eq!(clock.display_hz(), 120);
    }

    #[test]
    fn sustained_multi_refresh_load_keeps_pll_critically_damped() {
        // Start locked at 144.00 Hz, then run under heavy GPU load (every callback = 4 refreshes)
        // on a slightly slower 143.2 Hz crystal. Dividing `leftover / refreshes` keeps period
        // convergence smooth without overshoot/ringing.
        let mut clock = DisplayClock::new();
        let p_init = 1000.0 / 144.0;
        let p_true = 1000.0 / 143.2;
        let mut ts = 1000.0;
        for _ in 0..40 {
            ts += p_init;
            clock.tick(ts);
        }
        let mut max_overshoot = 0.0f64;
        for _ in 0..400 {
            ts += 4.0 * p_true;
            let tick = clock.tick(ts);
            assert_eq!(tick.refreshes, 4);
            let cur_p = clock.period_ms().unwrap();
            if cur_p > p_true {
                max_overshoot = max_overshoot.max(cur_p - p_true);
            }
        }
        let final_p = clock.period_ms().unwrap();
        assert!(
            (final_p - p_true).abs() < 0.002,
            "expected convergence to {p_true:.4}ms, got {final_p:.4}ms"
        );
        // Critically/Butterworth damped overshoot stays small (< 15% of initial step).
        let init_step = (p_true - p_init).abs();
        assert!(
            max_overshoot < init_step * 0.15,
            "PLL underdamped overshoot {max_overshoot:.5}ms vs step {init_step:.5}ms"
        );
    }

    #[test]
    fn frame_divider_resyncs_cleanly_after_multi_refresh_stall() {
        let mut div = FrameDivider::new();
        let tick1 = ClockTick {
            refreshes: 1,
            elapsed_us: 6_944,
        };
        let tick3 = ClockTick {
            refreshes: 3,
            elapsed_us: 20_833,
        };
        // Normal 2-refresh cadence at 144 Hz -> 72 FPS.
        assert_eq!(div.frame_due(tick1, 2), None);
        assert_eq!(div.frame_due(tick1, 2), Some(13_888));
        // 3-refresh stall renders immediately with exact 3-refresh time, then resets phase to 0.
        assert_eq!(div.frame_due(tick3, 2), Some(20_833));
        // Next render occurs 2 refreshes later (not 1 refresh later!).
        assert_eq!(div.frame_due(tick1, 2), None);
        assert_eq!(div.frame_due(tick1, 2), Some(13_888));
        // Zero-refresh duplicate tick never triggers or alters state.
        assert_eq!(
            div.frame_due(ClockTick { refreshes: 0, elapsed_us: 0 }, 2),
            None
        );
        assert_eq!(div.frame_due(tick1, 2), None);
        assert_eq!(div.frame_due(tick1, 2), Some(13_888));
    }

    #[test]
    fn cap30_and_cap120_zero_hitches_across_refresh_rates() {
        let rates = [30.0, 60.0, 75.0, 90.0, 100.0, 120.0, 144.0, 165.0, 180.0, 240.0, 360.0];
        for &hz in &rates {
            let (err30, mm30, h30, r30, _) =
                simulate_display(hz, Some(1000.0 / 30.0), false, 0.0, 64, 600);
            assert_eq!(h30, 0, "Cap30 hitches at {hz} Hz (max_mm={mm30:.3}ms)");
            assert!(err30.abs() < 0.05, "Cap30 err at {hz} Hz: {err30:+.4}%");
            assert!(r30 > 0);

            let (err120, mm120, h120, r120, _) =
                simulate_display(hz, Some(1000.0 / 120.0), false, 0.0, 64, 600);
            assert_eq!(h120, 0, "Cap120 hitches at {hz} Hz (max_mm={mm120:.3}ms)");
            assert!(err120.abs() < 0.05, "Cap120 err at {hz} Hz: {err120:+.4}%");
            assert!(r120 > 0);
        }
    }

    #[test]
    fn gpu_bound_3p_4p_and_majority_3p_locks_with_k3_and_steady_2p_never_unlocks() {
        // 144 Hz panel where 60% of callbacks take 3 refreshes (20.83ms) and 40% take 2 refreshes (13.89ms),
        // so the median sits at 3P and k=3 recovery is required.
        let mut clock = DisplayClock::new();
        let p144 = 1000.0 / 144.0;
        let mut ts = 1000.0;
        let pat_maj3 = [3u32, 3, 2, 3, 2, 3, 3, 2, 3, 2];
        for i in 0..160 {
            let mult = pat_maj3[i % pat_maj3.len()];
            ts += mult as f64 * p144;
            let tick = clock.tick(ts);
            if i >= 40 {
                assert_eq!(tick.refreshes, mult, "majority-3P callback {i}");
            }
        }
        assert_eq!(clock.display_hz(), 144);

        // Now run steady 2P (72 FPS) GPU-bound for 128 callbacks: must stay locked at 144 Hz!
        for _ in 0..128 {
            ts += 2.0 * p144;
            let tick = clock.tick(ts);
            assert_eq!(tick.refreshes, 2);
        }
        assert_eq!(clock.display_hz(), 144);

        // 144 Hz panel starting strictly at 3P/4P mix (20.83ms / 27.78ms): k=3 recovers 144 Hz!
        let mut clock34 = DisplayClock::new();
        ts = 1000.0;
        let pat34 = [3u32, 4, 3, 3, 4, 3, 4, 3, 4, 3];
        for i in 0..160 {
            let mult = pat34[i % pat34.len()];
            ts += mult as f64 * p144;
            let tick = clock34.tick(ts);
            if i >= 40 {
                assert_eq!(tick.refreshes, mult, "3P/4P callback {i}");
            }
        }
        assert_eq!(clock34.display_hz(), 144);
    }

    #[test]
    fn multi_seed_40pct_timestamp_noise_stays_hitch_free_across_rates() {
        for &hz in &[60.0, 120.0, 144.0, 240.0] {
            let period = 1000.0 / hz;
            for seed in 1u64..=10 {
                let mut clock = DisplayClock::new();
                let mut divider = FrameDivider::new();
                let mut rng = Rng::new(seed.wrapping_mul(0x517c_c1b7_2722_0a95) ^ (hz as u64));
                let mut last_render_true = 0.0;
                let mut hitches = 0usize;
                for i in 0..800 {
                    let true_ts = 1000.0 + i as f64 * period;
                    let ts = true_ts + rng.uniform(-0.40 * period, 0.40 * period);
                    let tick = clock.tick(ts);
                    let rpf = clock.refreshes_per_frame(1000.0 / 60.0);
                    let Some(elapsed_us) = divider.frame_due(tick, rpf) else {
                        continue;
                    };
                    if i >= 120 && last_render_true > 0.0 {
                        let real_dt = true_ts - last_render_true;
                        let game_dt = elapsed_us as f64 / 1000.0;
                        if (game_dt - real_dt).abs() > 0.5 * period {
                            hitches += 1;
                        }
                    }
                    last_render_true = true_ts;
                }
                assert_eq!(
                    hitches, 0,
                    "40% noise produced {hitches} hitches at {hz} Hz (seed={seed})"
                );
            }
        }
    }

    #[test]
    fn firefox_1ms_quantized_240hz_and_crystal_drift_60hz_stay_exact() {
        let (err240, _, h240, r240, target240) =
            simulate_display(240.0, Some(1000.0 / 60.0), true, 0.0, 64, 480);
        assert_eq!(h240, 0);
        assert_eq!(r240, 120, "240 Hz Cap60 must divide 4:1 (120/480)");
        assert_eq!(target240, 60);
        assert!(err240.abs() < 0.1, "err240={err240:+.4}%");

        for &hz in &[59.85, 60.15] {
            let (err, _, hitches, rendered, target) =
                simulate_display(hz, Some(1000.0 / 60.0), false, 0.0, 64, 500);
            assert_eq!(hitches, 0, "crystal drift {hz} Hz hitched");
            assert_eq!(rendered, 500, "crystal drift {hz} Hz skipped a refresh");
            assert_eq!(target, 60);
            assert!(err.abs() < 0.05, "crystal drift {hz} Hz err={err:+.4}%");
        }
    }

    #[test]
    fn non_finite_timestamps_and_reset_are_safe() {
        let mut clock = DisplayClock::new();
        assert_eq!(clock.tick(f64::NAN), ClockTick { refreshes: 0, elapsed_us: 0 });
        assert_eq!(clock.tick(f64::INFINITY), ClockTick { refreshes: 0, elapsed_us: 0 });
        assert_eq!(clock.display_hz(), 0);
        assert_eq!(clock.target_hz(2), 0);
        assert_eq!(clock.refreshes_per_frame(16.667), 1);

        for i in 0..40 {
            clock.tick(1000.0 + i as f64 * (1000.0 / 144.0));
        }
        assert_eq!(clock.display_hz(), 144);
        assert_eq!(clock.tick(f64::NAN), ClockTick { refreshes: 0, elapsed_us: 0 });
        assert_eq!(clock.display_hz(), 144);

        clock.reset();
        assert_eq!(clock.display_hz(), 0);
        assert!(clock.period_ms().is_none());
    }

    #[test]
    fn unified_ms_hitch_threshold_preserves_game_time_on_long_frames() {
        // 1) At 60 Hz, a 4-refresh hitch (66.67 ms < 100 ms) hands out all 4 refreshes (no lost 16.7 ms).
        let mut c60 = DisplayClock::new();
        let p60 = 1000.0 / 60.0;
        let mut ts = 1000.0;
        for _ in 0..40 {
            ts += p60;
            c60.tick(ts);
        }
        ts += 4.0 * p60;
        let t4 = c60.tick(ts);
        assert_eq!(t4.refreshes, 4);
        assert!((t4.elapsed_us as f64 - 4.0 * p60 * 1000.0).abs() < 50.0);
        assert_eq!(c60.stats().reanchors, 0);

        // 2) At 144 Hz, an 8-refresh hitch (55.56 ms < 100 ms) preserves all 8 refreshes instead of
        //    re-anchoring at the old 6-refresh limit (41.7 ms).
        let mut c144 = DisplayClock::new();
        let p144 = 1000.0 / 144.0;
        ts = 1000.0;
        for _ in 0..40 {
            ts += p144;
            c144.tick(ts);
        }
        ts += 8.0 * p144;
        let t8 = c144.tick(ts);
        assert_eq!(t8.refreshes, 8);
        assert!((t8.elapsed_us as f64 - 8.0 * p144 * 1000.0).abs() < 50.0);
        assert_eq!(c144.stats().reanchors, 0);

        // 3) At 240 Hz, a 10-refresh hitch (41.67 ms < 100 ms) preserves all 10 refreshes.
        let mut c240 = DisplayClock::new();
        let p240 = 1000.0 / 240.0;
        ts = 1000.0;
        for _ in 0..40 {
            ts += p240;
            c240.tick(ts);
        }
        ts += 10.0 * p240;
        let t10 = c240.tick(ts);
        assert_eq!(t10.refreshes, 10);
        assert!((t10.elapsed_us as f64 - 10.0 * p240 * 1000.0).abs() < 50.0);
        assert_eq!(c240.stats().reanchors, 0);

        // 4) True stalls (> 100 ms) still re-anchor cleanly to 1 refresh across all rates.
        ts += 120.0;
        let stall = c240.tick(ts);
        assert_eq!(stall.refreshes, 1);
        assert_eq!(c240.stats().stalls, 1);
    }

    #[test]
    fn seeded_60hz_with_next_drawable_jitter_eliminates_sawtooth_from_frame_one() {
        let mut clock = DisplayClock::with_hint_period_ms(1000.0 / 60.0);
        let mut sub = SubstepAccumulator::new();
        let period = 1000.0 / 60.0;
        let jitter_pattern = [-1.8, 1.4, -0.7, 2.1, -1.5, 0.9, -2.0, 1.6];

        let mut sim_total_ms = 0u64;
        let mut prev_render_t_ms: Option<f64> = None;
        let mut max_step_err_ms = 0.0f64;

        for i in 0..300usize {
            let ts = 100.0 + i as f64 * period + jitter_pattern[i % jitter_pattern.len()];
            let tick = clock.tick(ts);
            assert_eq!(tick.refreshes, 1, "frame {i} miscounted refresh under ±2ms jitter");
            let step = sub.advance(tick.elapsed_us);
            assert_eq!(step.sim_dt_ms % 2, 0, "physics step must always be an even 2 ms multiple");
            sim_total_ms += step.sim_dt_ms as u64;
            // Exact rendered pose timestamp matches `stage_flow.rs`: `now_ms - (1 - alpha) * 2.0`.
            let render_t_ms = sim_total_ms as f64 - (1.0 - step.interp_alpha as f64) * 2.0;
            if let Some(prev) = prev_render_t_ms {
                let dt = render_t_ms - prev;
                max_step_err_ms = max_step_err_ms.max((dt - period).abs());
            }
            prev_render_t_ms = Some(render_t_ms);
        }

        // With Kp = 0.05, a 3.9 ms peak-to-peak nextDrawable wakeup swing is attenuated ~20x to < 0.25 ms
        // (vs ~3.9 ms raw wall-clock error and 0.67 ms integer-ms sawtooth in the old loop).
        assert!(
            max_step_err_ms < 0.25,
            "expected < 0.25 ms continuous render-time deviation under ±2ms wakeup jitter, got {max_step_err_ms:.4} ms"
        );
    }

    #[test]
    fn seeded_monitor_auto_detects_switch_to_144hz_and_reanchors_cleanly() {
        let mut clock = DisplayClock::with_hint_period_ms(1000.0 / 60.0);
        let p60 = 1000.0 / 60.0;
        let mut ts = 1000.0;
        for _ in 0..40 {
            ts += p60;
            assert_eq!(clock.tick(ts).refreshes, 1);
        }
        assert_eq!(clock.display_hz(), 60);

        // Simulate blocking track load -> reanchor preserves locked 60 Hz immediately.
        clock.reanchor();
        ts += 850.0;
        let t0 = clock.tick(ts);
        assert_eq!(t0.refreshes, 1);
        assert!((t0.elapsed_us as f64 - 16_667.0).abs() <= 10.0);

        // Drag window onto 144 Hz external display -> detects contradiction and locks to 144 Hz.
        let p144 = 1000.0 / 144.0;
        for _ in 0..80 {
            ts += p144;
            let _ = clock.tick(ts);
        }
        assert_eq!(clock.display_hz(), 144);
    }

    #[test]
    fn substep_accumulator_keeps_exact_continuity_across_fractional_60hz_frames() {
        let mut sub = SubstepAccumulator::new();
        let mut sim_ms = 0u64;
        let mut prev_t: Option<f64> = None;
        for i in 0..180 {
            // Exact 60 Hz cycle: 16667, 16667, 16666 us (averages 16666.667 us).
            let us = if i % 3 == 2 { 16_666 } else { 16_667 };
            let step = sub.advance(us);
            sim_ms += step.sim_dt_ms as u64;
            let t = sim_ms as f64 - (1.0 - step.interp_alpha as f64) * 2.0;
            if let Some(p) = prev_t {
                assert!(
                    ((t - p) - (us as f64 * 0.001)).abs() < 0.002,
                    "substep pose jump at frame {i}: dt={:.5}ms vs {:.5}ms",
                    t - p,
                    us as f64 * 0.001
                );
            }
            prev_t = Some(t);
        }
    }

    #[test]
    fn governor_keeps_full_rate_when_frames_fit_and_on_60hz() {
        use super::RefreshGovernor;
        let mut g = RefreshGovernor::new();
        let mut t = 0.0;
        for i in 0..5_000u32 {
            t += 8.333;
            // a stray miss every 200 frames is tolerated
            let r = if i % 200 == 7 { 2 } else { 1 };
            assert_eq!(g.observe(r, 1, 120.0, t), None);
        }
        assert_eq!(g.divisor(), 1);
        // 60 Hz panels are never divided, even when every frame misses.
        let mut g60 = RefreshGovernor::new();
        for _ in 0..1_000 {
            t += 16.7;
            assert_eq!(g60.observe(2, 1, 60.0, t), None);
        }
        assert_eq!(g60.divisor(), 1);
    }

    #[test]
    fn governor_locks_half_rate_on_judder_then_reprobes_with_backoff() {
        use super::RefreshGovernor;
        let mut g = RefreshGovernor::new();
        let mut t = 0.0;
        // GPU slightly over an 8.33 ms budget: every 5th frame spans 2 refreshes (judder).
        let mut switched_at = None;
        for i in 0..400u32 {
            t += 8.333;
            let r = if i % 5 == 0 { 2 } else { 1 };
            if let Some(d) = g.observe(r, 1, 120.0, t) {
                assert_eq!(d, 2);
                switched_at = Some(t);
                break;
            }
        }
        let t_sw = switched_at.expect("governor should lock to half rate");
        assert_eq!(g.divisor(), 2);
        // Steady at 60: frames span exactly 2 refreshes; no change until the 10 s probe.
        while t < t_sw + 9_900.0 {
            t += 16.667;
            assert_eq!(g.observe(2, 2, 120.0, t), None);
        }
        let mut probed = false;
        while t < t_sw + 10_200.0 {
            t += 16.667;
            if g.observe(2, 2, 120.0, t) == Some(1) {
                probed = true;
                break;
            }
        }
        assert!(probed, "governor must re-probe full rate after the back-off");
        // Probe fails again -> back to half rate with a doubled (20 s) back-off.
        let t_probe = t;
        let mut relocked = None;
        for i in 0..400u32 {
            t += 8.333;
            let r = if i % 4 == 0 { 2 } else { 1 };
            if g.observe(r, 1, 120.0, t) == Some(2) {
                relocked = Some(t);
                break;
            }
        }
        let t_re = relocked.expect("re-lock after failed probe");
        assert!(t_re - t_probe < 3_000.0);
        while t < t_re + 19_000.0 {
            t += 16.667;
            assert_eq!(g.observe(2, 2, 120.0, t), None, "second back-off should be ~20 s");
        }
        assert_eq!(g.switches(), 3);
    }

    #[test]
    fn divider_renders_60_on_120hz_promotion_without_judder() {
        // cap60 on a 120 Hz panel with +-1.5 ms callback jitter: every rendered frame must span
        // exactly 2 refreshes and advance game time by ~16.67 ms.
        let mut clock = DisplayClock::with_hint_period_ms(1000.0 / 120.0);
        let mut div = FrameDivider::new();
        let mut rng = Rng::new(42);
        let period = 1000.0 / 120.0;
        let mut rendered = 0;
        let mut max_err: f64 = 0.0;
        for i in 0..2_400u32 {
            let ts = 1000.0 + i as f64 * period + rng.uniform(-1.5, 1.5);
            let tick = clock.tick(ts);
            let rpf = clock.refreshes_per_frame(1000.0 / 60.0);
            assert_eq!(rpf, 2);
            if let Some(us) = div.frame_due(tick, rpf) {
                if i > 64 {
                    max_err = max_err.max((us as f64 / 1000.0 - 2.0 * period).abs());
                    rendered += 1;
                }
            }
        }
        assert!(rendered > 1_150 && rendered < 1_170, "rendered {rendered}");
        assert!(max_err < 0.6, "game-time step error {max_err:.3} ms");
    }

    #[test]
    fn divider_reports_accumulated_span() {
        let mut d = FrameDivider::new();
        let t = |r: u32| ClockTick { refreshes: r, elapsed_us: 16_667 * r as u64 };
        assert_eq!(d.frame_due_span(t(1), 2), None);
        assert_eq!(d.frame_due_span(t(1), 2), Some((33_334, 2)));
        assert_eq!(d.frame_due_span(t(3), 2), Some((50_001, 3)));
        assert_eq!(d.frame_due_span(t(0), 1), None);
        assert_eq!(d.frame_due_span(t(1), 1), Some((16_667, 1)));
    }

    /// Drives `DrawableWait` against a model where the drawable comes back `release(frame, drains)`
    /// µs after the vblank. Returns (acquire waits of rendered frames, events, skipped vblanks).
    fn run_wait(
        w: &mut DrawableWait,
        frames: usize,
        period_us: f64,
        mut release: impl FnMut(usize, u32) -> f64,
    ) -> (Vec<u64>, Vec<DrawableWaitEvent>, usize) {
        let (mut waits, mut events, mut skipped) = (Vec::new(), Vec::new(), 0);
        for i in 0..frames {
            if w.frame_due(period_us as u64, 1).is_none() {
                skipped += 1;
                continue;
            }
            let wait = release(i, w.drains()).max(60.0) as u64;
            let ev = w.observe(wait, period_us);
            if ev != DrawableWaitEvent::None {
                events.push(ev);
            }
            waits.push(wait);
        }
        (waits, events, skipped)
    }

    #[test]
    fn drawable_wait_drains_a_stale_queue_once() {
        let p = 16_667.0;
        let mut w = DrawableWait::new();
        // Stale extra frame from frame 100 until a drain removes it.
        let (waits, events, skipped) =
            run_wait(&mut w, 1_000, p, |i, drains| if i >= 100 && drains == 0 { 9_000.0 } else { 100.0 });
        assert_eq!(events, vec![DrawableWaitEvent::DrainScheduled]);
        assert_eq!(skipped, 1);
        assert_eq!(w.drains(), 1);
        assert!(waits[110..].iter().all(|&x| x < 500));
        // A later, separate trap is drained again.
        let (_, events, skipped) =
            run_wait(&mut w, 600, p, |i, drains| if i >= 300 && drains == 1 { 15_000.0 } else { 100.0 });
        assert_eq!((events, skipped), (vec![DrawableWaitEvent::DrainScheduled], 1));
        // The skipped vblank's time is carried into the next frame.
        let mut w = DrawableWait::new();
        for _ in 0..6 {
            w.frame_due(16_667, 1);
            w.observe(9_000, p);
        }
        assert_eq!(w.frame_due(16_667, 1), None);
        assert_eq!(w.frame_due(16_667, 1), Some((33_334, 2)));
        assert_eq!(w.frame_due(16_667, 1), Some((16_667, 1)));
    }

    #[test]
    fn drawable_wait_never_skips_more_than_once_when_draining_does_not_help() {
        let p = 16_667.0;
        let mut w = DrawableWait::new();
        let (_, events, skipped) = run_wait(&mut w, 5_000, p, |i, _| if i >= 50 { 10_500.0 } else { 100.0 });
        assert_eq!(events, vec![DrawableWaitEvent::DrainScheduled, DrawableWaitEvent::DrainIneffective]);
        assert_eq!(skipped, 1, "only one vblank is ever skipped");
        // The wait goes away: draining re-arms after REARM_FRAMES clean frames.
        let (_, events, skipped) = run_wait(&mut w, 700, p, |_, _| 100.0);
        assert_eq!((events, skipped), (vec![DrawableWaitEvent::Rearmed], 0));
        // Single stalls (> 1 refresh) never trigger a drain.
        let mut w = DrawableWait::new();
        let (_, events, skipped) = run_wait(&mut w, 600, p, |i, _| if i % 50 == 0 { 40_000.0 } else { 100.0 });
        assert_eq!((events.len(), skipped), (0, 0));
        // ProMotion 120 Hz: a 4 ms hand-back (48 % of 8.33 ms) counts as held back.
        let mut w = DrawableWait::new();
        let (_, events, _) = run_wait(&mut w, 100, 8_333.0, |i, d| if i >= 10 && d == 0 { 4_000.0 } else { 100.0 });
        assert_eq!(events, vec![DrawableWaitEvent::DrainScheduled]);
    }
}
