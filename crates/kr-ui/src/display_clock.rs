//! Measured display refresh clock and 2 ms fixed-substep accumulator for tear-free native pacing.
//!
//! Eliminates the 20 Hz (`16 / 17 / 17 ms`) camera pan sawtooth and `CAMetalLayer::nextDrawable()`
//! wakeup-phase jitter by:
//! 1. [`DisplayClock`]: locks to the display's true refresh period (optionally seeded on frame 0
//!    from the OS monitor refresh rate / `CVDisplayLink`, then continuously phase- and period-
//!    tracked with a critically damped 2nd-order Butterworth PLL `Kp = 0.05`, `Ki = 0.00125`),
//!    quantizing noisy CPU wakeups into exact whole-refresh steps while auto-detecting monitor
//!    switches (e.g. dragging between a 60 Hz laptop LCD and a 120/144 Hz external display).
//! 2. [`SubstepAccumulator`]: splits each paced frame duration into exact 2 ms (`500 Hz`) physics
//!    substeps plus a continuous sub-step interpolation factor `alpha in [0, 1]` for
//!    `KartRiderSession::step_frame_paced`, keeping both physics and `DriveCameraman` smooth to
//!    sub-pixel precision during aggressive drifts and rapid steering sweeps.

/// Result of feeding one monotonic frame timestamp (ms) into [`DisplayClock::tick`].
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
/// Default warm-up step when no OS refresh hint or prior interval is available yet (60 Hz).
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

/// Tracks the active display's true refresh period and quantizes frame timestamps into whole
/// display refreshes with gentle Butterworth PLL phase and frequency tracking.
#[derive(Clone, Debug)]
pub struct DisplayClock {
    intervals: [f64; WINDOW_LEN],
    intervals_len: usize,
    intervals_pos: usize,
    since_recheck: u32,
    /// Measured (or OS-seeded) refresh period in milliseconds (`0.0` while warming up).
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

impl Default for DisplayClock {
    fn default() -> Self {
        Self::new()
    }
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

    /// Resets all clock state including measured refresh period.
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

    /// Advances the display clock for one VSync-paced frame timestamp `ts_ms`.
    pub fn tick(&mut self, ts_ms: f64) -> ClockTick {
        if !ts_ms.is_finite() {
            return ClockTick {
                refreshes: 0,
                elapsed_us: 0,
            };
        }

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

        if ts_ms < self.last_ts_ms {
            self.stats.dup_ticks = self.stats.dup_ticks.saturating_add(1);
            return ClockTick {
                refreshes: 0,
                elapsed_us: 0,
            };
        }
        let raw_dt = ts_ms - self.last_ts_ms;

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

        if raw_dt < MIN_VALID_DT_MS {
            self.stats.dup_ticks = self.stats.dup_ticks.saturating_add(1);
            return ClockTick {
                refreshes: 0,
                elapsed_us: 0,
            };
        }

        self.last_ts_ms = ts_ms;
        self.push_interval(raw_dt);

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

        if behind < 0.25 * self.period_ms {
            self.stats.dup_ticks = self.stats.dup_ticks.saturating_add(1);
            return ClockTick {
                refreshes: 0,
                elapsed_us: 0,
            };
        }

        if behind.abs() > STALL_GAP_MS {
            self.stats.reanchors = self.stats.reanchors.saturating_add(1);
            self.game_clock_ms = ts_ms;
            self.frac_us = 0.0;
            return ClockTick {
                refreshes: 1,
                elapsed_us: self.quantize_step_us(self.period_ms),
            };
        }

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

fn estimate_period(intervals: &[f64]) -> Option<f64> {
    if intervals.is_empty() {
        return None;
    }
    let mut sorted = [0.0f64; WINDOW_LEN];
    let n = intervals.len().min(WINDOW_LEN);
    sorted[..n].copy_from_slice(&intervals[..n]);
    sorted[..n].sort_by(|a, b| a.total_cmp(b));
    let med = sorted[n / 2];

    let fit1 = evaluate_grid_fit(&intervals[..n], med.clamp(MIN_PERIOD_MS, MAX_PERIOD_MS), true)?;
    if fit1.mean_frac_err <= 0.10 && fit1.inlier_ratio >= 0.85 {
        return Some(fit1.refined_period);
    }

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
    use super::{DisplayClock, SubstepAccumulator};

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
}
