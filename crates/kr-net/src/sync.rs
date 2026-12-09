//! UDP clock synchronization (`PqUdpTimeSync`/`PrUdpTimeSync`) & `GoNetKart` (`0x79e200`)
//! fixed-timestep dead-reckoning and quaternion orientation slerp.

use glam::{Mat3, Quat, Vec3};

use crate::packets::GameKartPacket;

/// Matches `0x79e200`: `5000 < now_ms - last_pkt_ms` (`0x1389` threshold) marks peer inactive.
pub const NET_STALE_TIMEOUT_MS: u32 = 5000;
/// Matches `0x79e200`: max per-frame catchup window (`local_bc = 200 ms`).
pub const NET_MAX_CATCHUP_MS: u32 = 200;
/// Matches `0x79e200`: fixed `10 ms` (`100 Hz`, `local_c0 = 10`) dead-reckoning integration step.
pub const NET_SUBSTEP_MS: u32 = 10;
/// Matches `0x79e200`: orientation slerp gain (`local_80 = 3.0`) per second.
pub const NET_ORIENTATION_SLERP_RATE: f32 = 3.0;

/// NTP minimum-RTT sliding-window clock discipline at 1 us (0.001 ms) resolution.
///
/// Retains the most recent 16 round-trip probes and computes `offset_us` from the lowest-RTT
/// quartile so transient Wi-Fi queues, HTTP asset fetches, or browser GC stalls never skew
/// the synchronized race start epoch.
#[derive(Debug, Clone)]
pub struct ClockSync {
    pub rtt_ms: u32,
    pub best_rtt_ms: u32,
    pub offset_ms: i64,
    pub rtt_us: u64,
    pub best_rtt_us: u64,
    pub offset_us: f64,
    pub samples: u32,
    /// Preserved clean clock offset from prior Waiting Room / Lobby probes so high-latency
    /// networks never fall back to uncalibrated snapshot timestamps if post-load calibration
    /// probes are still in flight.
    baseline_offset_us: Option<f64>,
    window: [(u64, f64); 16],
    window_len: usize,
    window_head: usize,
}

impl Default for ClockSync {
    fn default() -> Self {
        Self {
            rtt_ms: 0,
            best_rtt_ms: 0,
            offset_ms: 0,
            rtt_us: 0,
            best_rtt_us: 0,
            offset_us: 0.0,
            samples: 0,
            baseline_offset_us: None,
            window: [(0, 0.0); 16],
            window_len: 0,
            window_head: 0,
        }
    }
}

impl ClockSync {
    /// Clears noisy samples captured during heavy asset downloads before running a clean
    /// post-load idle calibration burst, while preserving the prior clean offset as a fallback
    /// baseline if the link has high latency.
    pub fn reset_for_calibration(&mut self) {
        if self.samples > 0 {
            self.baseline_offset_us = Some(self.offset_us);
        }
        self.window_len = 0;
        self.window_head = 0;
        self.samples = 0;
        self.rtt_us = 0;
        self.best_rtt_us = 0;
        self.rtt_ms = 0;
        self.best_rtt_ms = 0;
    }

    /// True whenever we have either fresh calibration samples OR a preserved clean baseline
    /// offset from earlier in the session.
    pub fn has_offset(&self) -> bool {
        self.samples > 0 || self.baseline_offset_us.is_some()
    }

    /// Adaptive post-load calibration probe spacing (ms): fast on LAN (30 ms), gentler on
    /// high-latency WAN links (up to 140 ms) so probes never self-congest TCP queues.
    pub fn calibration_probe_gap_ms(&self) -> u64 {
        if self.best_rtt_ms == 0 {
            45
        } else {
            (self.best_rtt_ms as u64 / 3).clamp(30, 140)
        }
    }

    /// Record a high-precision microsecond (1 us = 0.001 ms) round-trip time sync reply.
    pub fn record_reply_us(
        &mut self,
        client_send_us: u64,
        server_time_us: u64,
        client_recv_us: u64,
    ) {
        if client_recv_us < client_send_us {
            return;
        }
        let rtt_us = client_recv_us - client_send_us;
        // Ignore obviously stalled/paused-tab replies (> 10 s RTT) when we already have samples.
        if rtt_us > 10_000_000 && self.has_offset() {
            return;
        }
        let measured_offset_us =
            (server_time_us as f64) + (rtt_us as f64) * 0.5 - (client_recv_us as f64);

        self.window[self.window_head] = (rtt_us, measured_offset_us);
        self.window_head = (self.window_head + 1) % self.window.len();
        if self.window_len < self.window.len() {
            self.window_len += 1;
        }

        let mut sorted = [(0u64, 0.0f64); 16];
        sorted[..self.window_len].copy_from_slice(&self.window[..self.window_len]);
        sorted[..self.window_len].sort_unstable_by_key(|&(r, _)| r);

        let best_rtt = sorted[0].0;
        // Take the lowest-RTT quartile (1..=4 cleanest uncongested probes) and average their
        // offsets; jitter tolerance scales smoothly from 1.5 ms on LAN up to 25 ms on high-RTT WAN.
        let max_keep = (self.window_len / 4).clamp(1, 4);
        let jitter_slack = (best_rtt / 10).clamp(1_500, 25_000);
        let rtt_cap = best_rtt.saturating_add(jitter_slack);
        let mut sum_offset = 0.0f64;
        let mut kept = 0usize;
        for &(r, off) in &sorted[..max_keep] {
            if kept == 0 || r <= rtt_cap {
                sum_offset += off;
                kept += 1;
            }
        }
        let filtered_offset_us = sum_offset / (kept.max(1) as f64);

        if self.samples == 0 {
            self.rtt_us = rtt_us;
            self.best_rtt_us = best_rtt;
            self.offset_us = filtered_offset_us;
        } else {
            self.rtt_us = (self.rtt_us * 3 + rtt_us) / 4;
            self.best_rtt_us = best_rtt;
            // Fast convergence during calibration (<= 8 samples), then gentle lock-in so
            // jitter never shifts the countdown epoch mid-countdown.
            let alpha = if self.samples < 8 { 0.75 } else { 0.35 };
            self.offset_us += (filtered_offset_us - self.offset_us) * alpha;
        }
        self.samples = self.samples.saturating_add(1);
        self.baseline_offset_us = Some(self.offset_us);

        self.rtt_ms = ((self.rtt_us + 500) / 1000).min(u32::MAX as u64) as u32;
        self.best_rtt_ms = ((self.best_rtt_us + 500) / 1000).min(u32::MAX as u64) as u32;
        self.offset_ms = (self.offset_us / 1000.0).round() as i64;
    }

    /// Legacy millisecond reply compatibility wrapper.
    pub fn record_reply(&mut self, client_send_ms: u32, server_time_ms: u32, client_recv_ms: u32) {
        self.record_reply_us(
            client_send_ms as u64 * 1000,
            server_time_ms as u64 * 1000,
            client_recv_ms as u64 * 1000,
        );
    }

    /// Returns true once enough clean post-load probes have locked the offset.
    /// Uses 6 probes on fast LAN (< 80 ms RTT) and 4 probes on higher-latency WAN (>= 80 ms RTT)
    /// so intercontinental links lock accurately without stalling at the loading barrier.
    pub fn is_calibrated(&self) -> bool {
        if self.best_rtt_us >= 80_000 {
            self.samples >= 4
        } else {
            self.samples >= 6
        }
    }

    fn effective_offset_us(&self) -> f64 {
        if self.samples > 0 {
            self.offset_us
        } else {
            self.baseline_offset_us.unwrap_or(self.offset_us)
        }
    }

    pub fn local_to_server_us(&self, local_us: u64) -> i64 {
        (local_us as f64 + self.effective_offset_us()).round() as i64
    }

    pub fn server_to_local_us(&self, server_us: u64) -> i64 {
        (server_us as f64 - self.effective_offset_us()).round() as i64
    }

    pub fn local_to_server_ms(&self, local_ms: u32) -> i64 {
        ((local_ms as f64 * 1000.0 + self.effective_offset_us()) / 1000.0).round() as i64
    }
}

/// Smooth remote racer interpolator & extrapolator (`GoNetKart` `0x9d06d4` / `0x79e200`).
///
/// Uses bounded kinematic extrapolation + critically-damped exponential error decay so incoming
/// packets never cause sudden pops/flashes, sideways acceleration runaway, or spring overshoot.
#[derive(Debug, Clone)]
pub struct GoNetKart {
    pub pos: Vec3,
    pub rot: Mat3,
    pub quat: Quat,
    pub vel: Vec3,
    pub ang_vel: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
    pub speed_kmh: f32,

    pub target_pos: Vec3,
    pub target_vel: Vec3,
    pub target_ang_vel: Vec3,
    pub target_quat: Quat,
    pub accel_est: Vec3,
    pub boost_state: u8,
    pub is_drifting: bool,
    pub is_boosting: bool,
    pub lap: u32,
    pub section: u32,
    pub progress: f32,

    pub last_pkt_ms: u32,
    pub last_pkt_sim_ms: u32,
    pub last_sim_ms: u32,
    pub stale_age_ms: u32,
    pub connected: bool,
    pub force_snap: bool,

    pos_error: Vec3,
    quat_error: Quat,
    visual_sep_offset: Vec3,
    visual_recoil_vel: Vec3,
    visual_recoil_yaw: f32,
    visual_recoil_yaw_vel: f32,
    recoil_hold_s: f32,
    extrap_s: f32,
    /// Rolling 32-packet window of `(recv_ms as i64 - pkt.sim_time_ms as i64)` so each packet is
    /// led by its own measured queuing/jitter age above the uncongested minimum, rather than a
    /// fixed half-RTT scalar.
    clock_diff_window: [i64; 32],
    clock_diff_len: usize,
    clock_diff_pos: usize,
}

impl Default for GoNetKart {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            rot: Mat3::IDENTITY,
            quat: Quat::IDENTITY,
            vel: Vec3::ZERO,
            ang_vel: Vec3::ZERO,
            forward: Vec3::Y,
            up: Vec3::Z,
            speed_kmh: 0.0,
            target_pos: Vec3::ZERO,
            target_vel: Vec3::ZERO,
            target_ang_vel: Vec3::ZERO,
            target_quat: Quat::IDENTITY,
            accel_est: Vec3::ZERO,
            boost_state: 0,
            is_drifting: false,
            is_boosting: false,
            lap: 1,
            section: 0,
            progress: 0.0,
            last_pkt_ms: 0,
            last_pkt_sim_ms: 0,
            last_sim_ms: 0,
            stale_age_ms: 0,
            connected: false,
            force_snap: true,
            pos_error: Vec3::ZERO,
            quat_error: Quat::IDENTITY,
            visual_sep_offset: Vec3::ZERO,
            visual_recoil_vel: Vec3::ZERO,
            visual_recoil_yaw: 0.0,
            visual_recoil_yaw_vel: 0.0,
            recoil_hold_s: 0.0,
            extrap_s: 0.0,
            clock_diff_window: [0; 32],
            clock_diff_len: 0,
            clock_diff_pos: 0,
        }
    }
}

#[inline]
fn integrate_body_quat(q: Quat, ang_vel: Vec3, dt: f32) -> Quat {
    if dt <= 0.0 || ang_vel.length_squared() <= 1e-8 {
        return q;
    }
    // Matches `GoPlayKart::integrate_orientation` (`0x67c730`): body-local `omega` -> `q + (q * omega) * 0.5 * dt`.
    let omega_q = Quat::from_xyzw(ang_vel.x, ang_vel.y, ang_vel.z, 0.0);
    let dq = q * omega_q;
    let next = q + dq * (0.5 * dt);
    if next.length_squared() > 1e-8 {
        next.normalize()
    } else {
        q
    }
}

impl GoNetKart {
    /// Ingest a decoded `GameKartPacket` / `GameKartHalfPacket` at local timestamp `recv_ms`.
    pub fn apply_packet(&mut self, pkt: &GameKartPacket, recv_ms: u32) {
        self.apply_packet_with_latency(pkt, recv_ms, 0);
    }

    /// Ingest a decoded packet with measured one-way transit latency (`rtt_ms / 2`) for clean
    /// dead-reckoning alignment without teleport pops or acceleration overshoot.
    pub fn apply_packet_with_latency(
        &mut self,
        pkt: &GameKartPacket,
        recv_ms: u32,
        one_way_ms: u32,
    ) {
        if !pkt.pos.is_finite() || !pkt.vel.is_finite() || !pkt.ang_vel.is_finite() {
            return;
        }
        // Drop stale / out-of-order packets (while allowing race restarts where sim_time resets).
        if self.last_pkt_ms > 0
            && pkt.sim_time_ms > 0
            && self.last_pkt_sim_ms > 0
            && pkt.sim_time_ms < self.last_pkt_sim_ms
            && (self.last_pkt_sim_ms - pkt.sim_time_ms) < 2000
        {
            return;
        }

        let raw_q = if pkt.quat.is_finite() && pkt.quat.length_squared() > 1e-6 {
            pkt.quat.normalize()
        } else {
            self.target_quat
        };

        // Compute this packet's own age relative to the uncongested sliding-minimum baseline
        // (`raw_diff - min_diff`) so transit jitter and rAF queue wait (0..16.7 ms) do not inject
        // frame-to-frame position error steps. Reset the baseline when `|raw_diff - prev_min| > 80 ms`
        // (and clamp extra age to `80 ms`): if a remote sender freezes for 150..450 ms, its game
        // clock hits the 100 ms hitch cap and permanently loses wall time; a 500 ms reset threshold
        // would leave the old baseline stuck in the 32-packet window for ~1.1 s and draw the kart
        // 5..6 m ahead at 180 km/h, whereas 80 ms re-baselines immediately with zero healthy-link cost.
        let extra_age_ms: f32 = if pkt.sim_time_ms > 0 && recv_ms > 0 {
            let raw_diff = recv_ms as i64 - pkt.sim_time_ms as i64;
            if self.clock_diff_len > 0 {
                let prev_min = self.clock_diff_window[..self.clock_diff_len]
                    .iter()
                    .copied()
                    .min()
                    .unwrap_or(raw_diff);
                if (raw_diff - prev_min).abs() > 80 {
                    self.clock_diff_len = 0;
                    self.clock_diff_pos = 0;
                }
            }
            self.clock_diff_window[self.clock_diff_pos] = raw_diff;
            self.clock_diff_pos = (self.clock_diff_pos + 1) % self.clock_diff_window.len();
            if self.clock_diff_len < self.clock_diff_window.len() {
                self.clock_diff_len += 1;
            }
            let min_diff = self.clock_diff_window[..self.clock_diff_len]
                .iter()
                .copied()
                .min()
                .unwrap_or(raw_diff);
            (raw_diff - min_diff).clamp(0, 80) as f32
        } else {
            0.0
        };

        // Clamp total lead cleanly (`<= 125ms`) and disable when stationary so idle karts never creep.
        let lead_s = if pkt.vel.length_squared() > 0.25 {
            ((one_way_ms.min(75) as f32 + extra_age_ms) * 0.001).clamp(0.0, 0.125)
        } else {
            0.0
        };
        let new_target_pos = pkt.pos + pkt.vel * lead_s;
        let new_target_quat = integrate_body_quat(raw_q, pkt.ang_vel, lead_s * 0.5);

        let jump_sq = self.pos.distance_squared(new_target_pos);
        if self.last_pkt_ms == 0 || jump_sq > 14.0 * 14.0 {
            self.force_snap = true;
            self.pos_error = Vec3::ZERO;
            self.quat_error = Quat::IDENTITY;
            self.visual_sep_offset = Vec3::ZERO;
            self.visual_recoil_vel = Vec3::ZERO;
            self.visual_recoil_yaw = 0.0;
            self.visual_recoil_yaw_vel = 0.0;
            self.recoil_hold_s = 0.0;
        } else if !self.force_snap {
            // If a peer's authoritative velocity already jumped (its post-bounce packet arrived!)
            // or our local recoil hold expired, hand over seamlessly to authoritative state with
            // zero visual pop ($C^0$ continuous); otherwise keep local frame-0 bounce recoil alive
            // across in-flight pre-bounce packets!
            let peer_vel_jumped = (pkt.vel - self.target_vel).length_squared() > 9.0;
            if self.recoil_hold_s <= 0.0 || peer_vel_jumped {
                self.visual_sep_offset = Vec3::ZERO;
                self.visual_recoil_vel = Vec3::ZERO;
                self.visual_recoil_yaw = 0.0;
                self.visual_recoil_yaw_vel = 0.0;
                self.recoil_hold_s = 0.0;
            }
            let mut err = (self.pos - self.visual_sep_offset) - new_target_pos;
            let err_len_sq = err.length_squared();
            if err_len_sq > 6.0 * 6.0 {
                err *= 6.0 / err_len_sq.sqrt();
            }
            self.pos_error = err;

            let dst_q = if self.quat.dot(new_target_quat) < 0.0 {
                -new_target_quat
            } else {
                new_target_quat
            };
            let q_err = self.quat * dst_q.conjugate();
            self.quat_error = if q_err.length_squared() > 1e-6 {
                q_err.normalize()
            } else {
                Quat::IDENTITY
            };
        }

        self.target_pos = new_target_pos;
        self.target_vel = pkt.vel;
        self.target_ang_vel = pkt.ang_vel.clamp(Vec3::splat(-8.0), Vec3::splat(8.0));
        self.target_quat = new_target_quat;
        self.accel_est = Vec3::ZERO;
        self.extrap_s = 0.0;

        self.boost_state = pkt.flags[1] & 0x0f;
        self.is_drifting = pkt.is_drifting();
        self.is_boosting = pkt.is_boosting();
        if pkt.course_state[0] > 0 {
            self.lap = pkt.course_state[0];
        }
        self.section = pkt.course_state[1];
        let prog = f32::from_bits(pkt.course_state[2]);
        if prog.is_finite() {
            self.progress = prog;
        }
        self.last_pkt_sim_ms = pkt.sim_time_ms;
        self.last_pkt_ms = recv_ms.max(1);
        self.connected = true;
    }

    /// Adds a temporary local visual collision separation cushion that decays smoothly without
    /// corrupting the remote peer's authoritative network target state.
    pub fn add_visual_separation(&mut self, delta: Vec3) {
        self.visual_sep_offset = (self.visual_sep_offset + delta).clamp_length_max(1.25);
        self.pos = self.target_pos + self.pos_error + self.visual_sep_offset;
    }

    /// Applies an immediate frame-0 local predictive bounce recoil (`sep`, `recoil_dv`, `recoil_yaw`)
    /// so the remote kart visibly rebounds right on impact while waiting for the peer's post-bounce
    /// `GameKartPacket` across RTT, then seamlessly hands over with zero teleport pop.
    pub fn apply_local_bump_recoil(&mut self, sep: Vec3, recoil_dv: Vec3, recoil_yaw_vel: f32) {
        if sep.is_finite() {
            self.visual_sep_offset = (self.visual_sep_offset + sep).clamp_length_max(1.35);
        }
        if recoil_dv.is_finite() && recoil_dv.length_squared() > 0.04 {
            let mut dv = recoil_dv;
            dv.z = dv.z.clamp(-1.5, 1.5);
            self.visual_recoil_vel = (self.visual_recoil_vel + dv).clamp_length_max(12.0);
            self.recoil_hold_s = self.recoil_hold_s.max(0.14);
        }
        if recoil_yaw_vel.is_finite() && recoil_yaw_vel.abs() > 0.01 {
            self.visual_recoil_yaw_vel =
                (self.visual_recoil_yaw_vel + recoil_yaw_vel).clamp(-2.4, 2.4);
        }
        self.pos = self.target_pos + self.pos_error + self.visual_sep_offset;
    }

    /// Advance dead-reckoning & critically-damped smoothing (`GoNetKart::update` `0x79e200`).
    pub fn update(&mut self, now_ms: u32) {
        if self.last_pkt_ms == 0 {
            self.connected = false;
            self.stale_age_ms = 0;
            return;
        }
        let age = now_ms.saturating_sub(self.last_pkt_ms);
        if age > NET_STALE_TIMEOUT_MS {
            self.connected = false;
            self.stale_age_ms = 0;
            return;
        }
        self.connected = true;
        self.stale_age_ms = age.max(1);

        if self.last_sim_ms == 0 || self.force_snap {
            self.pos = self.target_pos;
            self.vel = self.target_vel;
            self.ang_vel = self.target_ang_vel;
            self.quat = self.target_quat;
            self.pos_error = Vec3::ZERO;
            self.quat_error = Quat::IDENTITY;
            self.visual_sep_offset = Vec3::ZERO;
            self.visual_recoil_vel = Vec3::ZERO;
            self.visual_recoil_yaw = 0.0;
            self.visual_recoil_yaw_vel = 0.0;
            self.recoil_hold_s = 0.0;
            self.last_sim_ms = now_ms.max(self.last_pkt_ms);
            self.force_snap = false;
            self.refresh_basis();
            return;
        }

        let mut remaining = now_ms.saturating_sub(self.last_sim_ms).min(NET_MAX_CATCHUP_MS);
        while remaining > 0 {
            let step_ms = remaining.min(NET_SUBSTEP_MS);
            remaining -= step_ms;
            let dt = step_ms as f32 * 0.001;

            // Bounded kinematic extrapolation: full speed up to 150ms, ramps cleanly to 0 by 450ms
            // so lagging peers never launch into walls or drift sideways while parked.
            let speed_sq = self.target_vel.length_squared();
            if speed_sq > 0.04 {
                let vel_scale = if self.extrap_s < 0.15 {
                    1.0
                } else {
                    (1.0 - (self.extrap_s - 0.15) / 0.30).clamp(0.0, 1.0)
                };
                if vel_scale > 0.0 {
                    // Gently curve velocity along yaw rate during short gaps (<120ms) so cornering
                    // peers stay glued to the racing arc instead of flying off tangentially.
                    if self.extrap_s < 0.12 && self.target_ang_vel.z.abs() > 0.02 {
                        let yaw_d = self.target_ang_vel.z * dt * vel_scale * 0.65;
                        let (s, c) = yaw_d.sin_cos();
                        let vx = self.target_vel.x;
                        let vy = self.target_vel.y;
                        self.target_vel.x = vx * c - vy * s;
                        self.target_vel.y = vx * s + vy * c;
                    }
                    self.target_pos += self.target_vel * (dt * vel_scale);
                    if self.extrap_s < 0.12 {
                        self.target_quat = integrate_body_quat(
                            self.target_quat,
                            self.target_ang_vel,
                            dt * vel_scale,
                        );
                    }
                }
            }

            // Critically-damped exponential error decay (zero oscillation / zero overshoot).
            let pos_rate = if self.pos_error.length_squared() > 4.0 {
                22.0
            } else {
                15.0
            };
            self.pos_error *= (-pos_rate * dt).exp();
            if self.pos_error.length_squared() < 1e-6 {
                self.pos_error = Vec3::ZERO;
            }
            if self.recoil_hold_s > 0.0 {
                self.recoil_hold_s = (self.recoil_hold_s - dt).max(0.0);
            }
            if self.visual_recoil_vel.length_squared() > 1e-4 {
                self.visual_sep_offset = (self.visual_sep_offset + self.visual_recoil_vel * dt)
                    .clamp_length_max(1.85);
                self.visual_recoil_vel *= (-7.5 * dt).exp();
                if self.visual_recoil_vel.length_squared() < 1e-4 {
                    self.visual_recoil_vel = Vec3::ZERO;
                }
            }
            let sep_decay = if self.recoil_hold_s > 0.0 { 3.5 } else { 8.5 };
            self.visual_sep_offset *= (-sep_decay * dt).exp();
            if self.visual_sep_offset.length_squared() < 1e-6 {
                self.visual_sep_offset = Vec3::ZERO;
            }
            if self.visual_recoil_yaw_vel.abs() > 1e-4 || self.visual_recoil_yaw.abs() > 1e-4 {
                self.visual_recoil_yaw = (self.visual_recoil_yaw + self.visual_recoil_yaw_vel * dt)
                    .clamp(-0.32, 0.32);
                self.visual_recoil_yaw_vel *= (-9.0 * dt).exp();
                self.visual_recoil_yaw *= (-7.0 * dt).exp();
                if self.visual_recoil_yaw.abs() < 1e-4 && self.visual_recoil_yaw_vel.abs() < 1e-4 {
                    self.visual_recoil_yaw = 0.0;
                    self.visual_recoil_yaw_vel = 0.0;
                }
            }

            self.pos = self.target_pos + self.pos_error + self.visual_sep_offset;
            let vel_a = 1.0 - (-18.0 * dt).exp();
            self.vel = self.vel.lerp(self.target_vel + self.visual_recoil_vel, vel_a);
            self.ang_vel = self.ang_vel.lerp(self.target_ang_vel, vel_a);

            let mut qe = self.quat_error;
            if qe.w < 0.0 {
                qe = -qe;
            }
            self.quat_error = qe
                .slerp(Quat::IDENTITY, 1.0 - (-18.0 * dt).exp())
                .normalize();
            let base_q = (self.quat_error * self.target_quat).normalize();
            self.quat = if self.visual_recoil_yaw.abs() > 1e-4 {
                (Quat::from_rotation_z(self.visual_recoil_yaw) * base_q).normalize()
            } else {
                base_q
            };

            self.extrap_s += dt;
        }

        self.last_sim_ms = now_ms;
        self.refresh_basis();
    }

    fn refresh_basis(&mut self) {
        self.rot = Mat3::from_quat(self.quat);
        // Matches `GoPlayKart` body axes (`rot.y_axis = -forward`, `rot.z_axis = up`).
        self.forward = (-self.rot.y_axis).normalize_or(Vec3::Y);
        self.up = self.rot.z_axis.normalize_or(Vec3::Z);
        self.speed_kmh = self.vel.length() * 3.6;
    }
}

/// Peak kart telemetry synchronization rate under light server load & close wheel-to-wheel racing.
pub const SYNC_MAX_HZ: u8 = 60;
/// Hard lower bound for close-range racing even under peak server load (20 Hz = 50 ms).
pub const SYNC_MIN_CLOSE_HZ: u8 = 20;
/// Hard lower bound for distant/minimap-only peers so remote karts never stall or time out (10 Hz = 100 ms).
pub const SYNC_MIN_FAR_HZ: u8 = 10;
/// Distance threshold (meters) for wheel-to-wheel close synchronization (full `server_max_hz`).
pub const SYNC_PROX_CLOSE_M: f32 = 45.0;
/// Distance threshold (meters) for mid-range visibility synchronization.
pub const SYNC_PROX_MID_M: f32 = 120.0;
/// Mid-range proximity target rate (Hz) under light/medium load.
pub const SYNC_PROX_MID_HZ: u8 = 30;
/// Far-range (minimap / out-of-view) target rate (Hz) under light/medium load.
pub const SYNC_PROX_FAR_HZ: u8 = 15;

/// Computes the server-wide synchronization ceiling (Hz) from active racing load,
/// strictly bounded within `[SYNC_MIN_CLOSE_HZ, SYNC_MAX_HZ]`.
///
/// - `active_racing_rooms`: rooms currently in `RoomPhase::Racing` with `>= 2` active players.
/// - `active_racing_streams`: total active relay fan-out streams (`sum of N * (N - 1)` across racing rooms).
pub fn load_aware_sync_hz(active_racing_rooms: usize, active_racing_streams: usize) -> u8 {
    if active_racing_streams <= 280 && active_racing_rooms <= 16 {
        SYNC_MAX_HZ
    } else if active_racing_streams <= 700 && active_racing_rooms <= 32 {
        45
    } else if active_racing_streams <= 1_400 && active_racing_rooms <= 64 {
        30
    } else {
        SYNC_MIN_CLOSE_HZ
    }
}

/// Computes the effective kart telemetry rate (Hz) for a peer at `peer_dist_m` under `server_max_hz`.
///
/// - `None` or non-finite or `<= SYNC_PROX_CLOSE_M` (45 m): full `server_max_hz` (floored at `SYNC_MIN_CLOSE_HZ = 20 Hz`).
/// - `45..=120 m`: scales down to `30 / 20 / 15 Hz` depending on `server_max_hz`.
/// - `> 120 m`: scales down to `15 / 10 Hz`, never dropping below `SYNC_MIN_FAR_HZ = 10 Hz`.
pub fn adaptive_sync_hz(peer_dist_m: Option<f32>, server_max_hz: u8) -> u8 {
    let cap = server_max_hz.clamp(SYNC_MIN_CLOSE_HZ, SYNC_MAX_HZ);
    match peer_dist_m {
        None => cap,
        Some(d) if !d.is_finite() || d <= SYNC_PROX_CLOSE_M => cap,
        Some(d) if d <= SYNC_PROX_MID_M => {
            let mid = if cap >= 45 {
                SYNC_PROX_MID_HZ
            } else if cap >= 30 {
                20
            } else {
                15
            };
            mid.min(cap).max(SYNC_MIN_FAR_HZ)
        }
        Some(_) => {
            let far = if cap >= 45 {
                SYNC_PROX_FAR_HZ
            } else {
                SYNC_MIN_FAR_HZ
            };
            far.min(cap).max(SYNC_MIN_FAR_HZ)
        }
    }
}

/// Minimum interval (milliseconds) between kart telemetry frames for a peer at `peer_dist_m`
/// under `server_max_hz`. Subtracts 1 ms (floored at 15 ms) so 60 Hz display VSync (`16.67 ms`)
/// aligns cleanly with `60 / 30 / 20 / 15 / 10 Hz` tiers without beat-frequency sawtooth jitter.
pub fn adaptive_sync_interval_ms(peer_dist_m: Option<f32>, server_max_hz: u8) -> u32 {
    let hz = adaptive_sync_hz(peer_dist_m, server_max_hz).max(SYNC_MIN_FAR_HZ) as u32;
    (1000 / hz).saturating_sub(1).max(15)
}

/// Adaptive full/half kart packet cadence scheduler inspired by original `FUN_00837bc0`:
/// - Active racing: dynamically adapts between `SYNC_MIN_FAR_HZ` (10 Hz) and `SYNC_MAX_HZ` (60 Hz)
///   based on nearest peer proximity and the server's load-aware sync ceiling, alternating 3 compact
///   `GameKartHalfPacket` updates with 1 full `GameKartPacket`.
/// - Idle / countdown: 10 Hz (`100 ms`) heartbeat to avoid wasting bandwidth when stationary.
/// - Discrete state edges (bump, boost/drift toggle, lap/finish change): immediate full packet flush.
#[derive(Debug, Clone, Default)]
pub struct NetSendScheduler {
    seq: u32,
    last_state_sig: u32,
}

impl NetSendScheduler {
    /// Returns `Some(is_half)` when a kart packet should be transmitted right now at peak cadence.
    pub fn poll(
        &mut self,
        elapsed_ms: u32,
        speed_kmh: f32,
        is_drifting: bool,
        is_boosting: bool,
        lap: u32,
        finished: bool,
        force: bool,
    ) -> Option<bool> {
        self.poll_adaptive(
            elapsed_ms,
            speed_kmh,
            is_drifting,
            is_boosting,
            lap,
            finished,
            force,
            None,
            SYNC_MAX_HZ,
        )
    }

    /// Proximity- and server-load-aware variant of [`Self::poll`].
    #[allow(clippy::too_many_arguments)]
    pub fn poll_adaptive(
        &mut self,
        elapsed_ms: u32,
        speed_kmh: f32,
        is_drifting: bool,
        is_boosting: bool,
        lap: u32,
        finished: bool,
        force: bool,
        nearest_peer_dist_m: Option<f32>,
        server_max_hz: u8,
    ) -> Option<bool> {
        let sig = (is_drifting as u32)
            | ((is_boosting as u32) << 1)
            | ((finished as u32) << 2)
            | ((lap & 0xff) << 8);
        let state_changed = self.seq == 0 || sig != self.last_state_sig;
        let min_interval_ms = if speed_kmh > 1.0 || is_boosting {
            adaptive_sync_interval_ms(nearest_peer_dist_m, server_max_hz)
        } else {
            100 // 10 Hz stationary heartbeat
        };
        if !force && !state_changed && elapsed_ms < min_interval_ms {
            return None;
        }
        self.last_state_sig = sig;
        let is_half = !force && !state_changed && (self.seq % 4 != 0);
        self.seq = self.seq.wrapping_add(1);
        Some(is_half)
    }
}
