//! AI opponent controller matching `GoAiKart` (`0x50f9f0..0x5127d0`) and `GoTrackAiKart`
//! (`0x5cf670..0x5cfbe0`) + `etc/aiLevel@kr.xml`, extended with authentic KartRider corner
//! drifting (`拖漂`), N2O gauge charging & bottle deployment, `小喷` mini-boosts, start boosts,
//! live steering/roll/pitch animation telemetry, and strict wall-aware road containment.

use glam::{Mat3, Vec3};
use kr_physics::{BoostKind, N2oSlotKind, StartPose, SurfaceKind, TrackCollisionWorld};

use crate::course::{CourseGraph, KartCourseProgress};
use crate::items::{AiLevelTier, ItemKind, ItemSlotInventory, RacerItemStatus};
use crate::stage::TeamId;

/// Standard S3/Cotton N2O full-bottle threshold matching `KartPhysSpec::drift_max_gauge`.
const AI_DRIFT_MAX_GAUGE: f32 = 2600.0;
/// Maximum N2O bottles an AI carries in Speed mode (matching standard Speed KartRider slots).
const AI_MAX_N2O_STOCK: u8 = 2;

/// Runtime state of a CPU racer following course splines (`vecs2`) with wall-aware road clamping,
/// active corner drifting, N2O bottle charging/usage, and authentic bounce physics.
#[derive(Debug, Clone)]
pub struct AiKart {
    pub index: usize,
    pub name: String,
    pub char_name: String,
    pub is_stationary_target: bool,
    /// Optional native target 3D model stem under `stage/challengeItem/{stem}.1s` (`target2`, `target`, `iron`, `scaver`, `brodi`).
    pub target_model_name: Option<String>,
    /// True for magnetic iron blocks (`iron` dummy on `0x14`, `0x16`, `0x31`) targeted by Magnet rather than Rocket.
    pub is_iron_target: bool,
    /// True once a stationary mission target has been knocked out by a hit (prevents re-locking onto destroyed dummies).
    pub target_hit_done: bool,
    pub team: TeamId,
    pub pos: Vec3,
    pub prev_pos: Vec3,
    pub rot: Mat3,
    /// True travel/road forward tangent (used for spline progress & physics).
    pub forward: Vec3,
    /// Chassis visual forward heading including drift yaw slip angle & bounce shimmy.
    pub visual_forward: Vec3,
    pub velocity: Vec3,
    pub speed: f32,
    pub target_speed: f32,
    pub accel: f32,
    pub boost_until_ms: u32,
    pub boost_mul: f32,
    pub boost_kind: BoostKind,
    pub lane_offset: f32,
    pub stuck_since_ms: u32,
    pub stuck_pos: Vec3,
    pub grounded: bool,
    pub finished: bool,
    pub finish_time_ms: Option<u32>,
    pub progress: KartCourseProgress,
    pub inventory: ItemSlotInventory,
    pub status: RacerItemStatus,
    pub next_item_use_ms: u32,
    pub min_item_interval_ms: u32,
    pub max_item_interval_ms: u32,

    // Authentic KartRider Speed-mode drifting, N2O accumulation & visual telemetry:
    pub is_drifting: bool,
    pub is_sliding_visually: bool,
    /// Signed drift direction (`+1.0` = turning left, `-1.0` = turning right, `0.0` = none).
    pub drift_dir: f32,
    pub drift_time_s: f32,
    pub drift_cooldown_s: f32,
    /// Signed chassis yaw slip angle in radians (`+` = drifting left, `-` = drifting right).
    pub drift_slip_angle: f32,
    /// Normalized slip intensity (`0.0..1.0`) for sparks, tire marks, and driver lean.
    pub drift_slip_ratio: f32,
    pub drift_gauge: f32,
    pub drift_gauge_pending: f32,
    /// Clean drift gauge delta ready to be folded into the SpeedTeam shared blue gauge (`0x6785a6`).
    pub team_gauge_delta: f32,
    pub n2o_stock: u8,
    /// Number of held N2O bottles upgraded to Blue Team Boosters (`0x0e`) via full team gauge.
    pub n2o_team_stock: u8,
    pub n2o_cooldown_until_ms: u32,
    /// Front wheel & handlebar steering angle in radians (`+` = left, `-` = right).
    pub visual_steer_rad: f32,
    /// Chassis body roll into corners & drifts (radians).
    pub visual_body_roll_rad: f32,
    /// Chassis nose pitch (`+` on boost, `-` on heavy corner entry brake).
    pub visual_body_pitch_rad: f32,
    /// Pending `小喷` mini-boost countdown after exiting a clean drift.
    mini_boost_delay_s: f32,
    mini_boost_armed: bool,
    /// Launch start-boost gate & elapsed active driving time since `GO!`.
    start_launch_done: bool,
    race_drive_ms: u32,
    /// Per-AI personality parameters so opponents take varied racing lines & drift styles.
    pace_factor: f32,
    drift_threshold_rad: f32,
    drift_eagerness: f32,
    cur_lane: f32,
    /// Continuous arc-length cursor along `course.ai_path` (meters, gap-bridged & C1-smooth).
    spline_s: f32,
    /// Elapsed coasting time after crossing the finish line on an open 1-lap point-to-point track.
    post_finish_coast_s: f32,
    /// Negative longitudinal launch offset behind `wp0` for rear starting-grid rows (meters).
    start_back_offset_m: f32,
    /// Smoothly filtered left/right road-corridor clearance bounds (prevents instant wall-clamp teleports).
    smooth_max_left: f32,
    smooth_max_right: f32,
    cached_max_left: f32,
    cached_max_right: f32,
    wall_probe_timer_ms: u32,
    wall_probe_dist_accum: f32,
    wall_probe_initialized: bool,
    /// Exponentially filtered surface normal, lateral axis & road elevation (eliminates triangle-seam & waypoint flicker).
    smooth_road_up: Vec3,
    smooth_lateral_right: Vec3,
    smooth_z: f32,
    /// Debounce counter (ms) before declaring an AI airborne (prevents 1-tick shadow blink on seams).
    ungrounded_ms: u32,
    /// Smooth transient lane yield applied when bumping other karts (prevents 60Hz bump ping-pong).
    bump_lane_avoid: f32,
    /// Last position written internally by `step_with_mode` / `apply_bump_separation` so external
    /// position overrides (e.g. respawn or test placement) seamlessly re-sync `cur_lane` & `smooth_z`.
    last_computed_pos: Vec3,
    /// Non-zero while an AI kart is riding a non-fairy `warpnext` ski-lift (`ice_R01`, `3000 ms` hold).
    warp_hold_until_ms: u32,
    warp_hold_target_s: f32,

    /// Exact decompiled `GoAiKart` collision bounce state (`0x511f60` / `0x50fcd0` / `0x5127d0`).
    pub bounce_active: bool,
    pub bounce_start_ms: u32,
    pub bounce_dir: Vec3,
    pub bounce_speed: f32,
    pub bounce_other_id: u32,
    bounce_yaw_offset: f32,
    bounce_yaw_vel: f32,
    ray_scratch: Vec<usize>,
}

impl AiKart {
    pub fn spawn_at(
        index: usize,
        name: impl Into<String>,
        start: &StartPose,
        course: &CourseGraph,
        tier: &AiLevelTier,
        start_time_ms: u32,
    ) -> Self {
        let forward = start.forward.normalize_or(Vec3::Y);
        let up = start.up.normalize_or(Vec3::Z);
        let right = start.right.normalize_or(Vec3::X);
        let rot = Mat3::from_cols(right, forward, up);
        const LANES: [f32; 7] = [-2.0, 2.0, -1.0, 1.0, -2.3, 2.3, 0.0];
        const PACE_VAR: [f32; 7] = [1.03, 0.99, 1.01, 0.96, 1.04, 0.97, 1.00];
        const DRIFT_THRESH: [f32; 7] = [0.24, 0.28, 0.26, 0.31, 0.23, 0.29, 0.27];
        const DRIFT_EAGER: [f32; 7] = [1.15, 1.00, 1.08, 0.92, 1.18, 0.96, 1.04];

        let lane_offset = LANES[index % LANES.len()];
        let pace_factor = PACE_VAR[index % PACE_VAR.len()];
        let drift_threshold_rad = DRIFT_THRESH[index % DRIFT_THRESH.len()];
        let drift_eagerness = DRIFT_EAGER[index % DRIFT_EAGER.len()];

        let mut progress = KartCourseProgress::at_start(course);
        let start_sec = &course.sections[progress.section_id];
        let mut start_back_offset_m = 0.0f32;
        let ai_path = &course.ai_path;
        let start_eval = ai_path.sample_at(0.0);
        let proj = (start.pos - start_eval.pos).dot(start_eval.tangent);
        let mut best_s = if proj < 0.0 {
            start_back_offset_m = proj.max(-16.0);
            0.0
        } else {
            proj.clamp(0.0, ai_path.total_length.min(start_sec.length.max(24.0)))
        };
        if ai_path.sample_at(best_s).pos.distance(start.pos) > 25.0 && ai_path.total_length > 1.0 {
            best_s = ai_path.project_near(start.pos, 0.0, 0.0, ai_path.total_length);
            start_back_offset_m = 0.0;
        }
        progress.section_progress = best_s.min(start_sec.length);
        let center_ev = ai_path.sample_at(best_s);
        let center_pt = center_ev.pos;
        let center_dir = center_ev.tangent;
        let launch_center = center_pt + center_dir * start_back_offset_m;
        let lat_r = center_dir.cross(Vec3::Z).normalize_or(right);
        let cur_lane = (start.pos - launch_center).dot(lat_r);
        let init_margin = cur_lane.abs().max(2.6).min(4.2);

        Self {
            index,
            name: name.into(),
            char_name: String::new(),
            is_stationary_target: false,
            target_model_name: None,
            is_iron_target: false,
            target_hit_done: false,
            team: TeamId::Red,
            pos: start.pos,
            prev_pos: start.pos,
            rot,
            forward,
            visual_forward: forward,
            velocity: Vec3::ZERO,
            speed: 0.0,
            target_speed: tier.speed,
            accel: tier.accel,
            boost_until_ms: 0,
            boost_mul: 1.0,
            boost_kind: BoostKind::None,
            lane_offset,
            stuck_since_ms: start_time_ms,
            stuck_pos: start.pos,
            grounded: true,
            finished: false,
            finish_time_ms: None,
            progress,
            inventory: ItemSlotInventory::new(),
            status: RacerItemStatus::default(),
            next_item_use_ms: start_time_ms + tier.min_interval_ms,
            min_item_interval_ms: tier.min_interval_ms,
            max_item_interval_ms: tier.max_interval_ms,
            is_drifting: false,
            is_sliding_visually: false,
            drift_dir: 0.0,
            drift_time_s: 0.0,
            drift_cooldown_s: 0.0,
            drift_slip_angle: 0.0,
            drift_slip_ratio: 0.0,
            drift_gauge: 0.0,
            drift_gauge_pending: 0.0,
            team_gauge_delta: 0.0,
            n2o_stock: 0,
            n2o_team_stock: 0,
            n2o_cooldown_until_ms: 0,
            visual_steer_rad: 0.0,
            visual_body_roll_rad: 0.0,
            visual_body_pitch_rad: 0.0,
            mini_boost_delay_s: 0.0,
            mini_boost_armed: false,
            start_launch_done: false,
            race_drive_ms: 0,
            pace_factor,
            drift_threshold_rad,
            drift_eagerness,
            cur_lane,
            spline_s: best_s,
            post_finish_coast_s: 0.0,
            start_back_offset_m,
            smooth_max_left: init_margin,
            smooth_max_right: init_margin,
            cached_max_left: init_margin,
            cached_max_right: init_margin,
            wall_probe_timer_ms: 0,
            wall_probe_dist_accum: 0.0,
            wall_probe_initialized: false,
            smooth_road_up: up,
            smooth_lateral_right: lat_r,
            smooth_z: start.pos.z,
            ungrounded_ms: 0,
            bump_lane_avoid: 0.0,
            last_computed_pos: start.pos,
            warp_hold_until_ms: 0,
            warp_hold_target_s: 0.0,
            bounce_active: false,
            bounce_start_ms: 0,
            bounce_dir: Vec3::ZERO,
            bounce_speed: 0.0,
            bounce_other_id: 0,
            bounce_yaw_offset: 0.0,
            bounce_yaw_vel: 0.0,
            ray_scratch: Vec::with_capacity(64),
        }
    }

    /// Smoothly integrates lateral kart-vs-kart bump separation into `pos`, `cur_lane`, and
    /// `bump_lane_avoid` at a dt-bounded velocity so `resolve_kart_bumps` and spline following
    /// never ping-pong or spike on short `2ms` render substeps.
    #[inline]
    pub fn apply_bump_separation(&mut self, sep: Vec3, dt_s: f32) {
        let max_step = (8.0 * dt_s.max(0.001)).min(0.09);
        let raw_xy = Vec3::new(sep.x, sep.y, 0.0);
        let right = self.forward.cross(Vec3::Z).normalize_or(self.rot.x_axis);
        let desired_lat = raw_xy.dot(right);
        let lat_delta = desired_lat.clamp(-max_step, max_step);
        let next_lane =
            (self.cur_lane + lat_delta).clamp(-self.smooth_max_left, self.smooth_max_right);
        let applied_lat = next_lane - self.cur_lane;
        self.cur_lane = next_lane;
        self.pos += right * applied_lat;
        self.last_computed_pos = self.pos;
        let avoid_push = desired_lat.clamp(-0.22, 0.22) * 1.8;
        self.bump_lane_avoid = (self.bump_lane_avoid + avoid_push).clamp(-2.0, 2.0);
    }

    /// Places a mission rival or target dummy `lead_m` ahead along the course spline (or at an
    /// explicit `ToDummy` target position/rotation when `override_pos`/`override_rot` are provided),
    /// snapped cleanly to the drivable road surface.
    pub fn place_for_mission(
        &mut self,
        lead_m: f32,
        override_pos: Option<Vec3>,
        override_rot: Option<Mat3>,
        course: &CourseGraph,
        track: &TrackCollisionWorld,
    ) {
        let (pt, dir, placed_s) = if let Some(p) = override_pos {
            let ev = course.ai_path.sample_at(lead_m.max(10.0));
            let s = course.ai_path.project_near(p, lead_m.max(0.0), 40.0, 120.0);
            (p, ev.tangent, s)
        } else if lead_m > 0.5 {
            let ev = course.ai_path.sample_at(lead_m);
            (ev.pos, ev.tangent, lead_m.min(course.ai_path.total_length))
        } else {
            return;
        };
        let (fwd, right, rot) = if let Some(r) = override_rot {
            // Exact `ChallengeItemStage::spawnTarget` (`0x739aa7`) orientation from `ToDummy.rot_3x3`:
            // `col(0) = right`, `col(1) = -forward`, `col(2) = up`.
            let f = (-r.y_axis).normalize_or(self.forward);
            let ri = r
                .x_axis
                .normalize_or(f.cross(r.z_axis.normalize_or(Vec3::Z)).normalize_or(Vec3::X));
            (f, ri, r)
        } else {
            let f = Vec3::new(dir.x, dir.y, 0.0).normalize_or(self.forward);
            let u = Vec3::Z;
            let ri = f.cross(u).normalize_or(Vec3::X);
            (f, ri, Mat3::from_cols(ri, -f, u))
        };
        let z_clear = if self.is_stationary_target { 0.0 } else { 0.35 };
        let snapped_z = track
            .raycast_road_only_fast(
                pt + Vec3::Z * 4.5,
                Vec3::NEG_Z * 16.0,
                false,
                &mut self.ray_scratch,
            )
            .map(|h| h.point.z + z_clear)
            .unwrap_or(pt.z + z_clear);
        let final_pos = Vec3::new(pt.x, pt.y, snapped_z);
        self.pos = final_pos;
        self.prev_pos = final_pos;
        self.last_computed_pos = final_pos;
        self.smooth_z = snapped_z;
        self.forward = fwd;
        self.visual_forward = fwd;
        self.smooth_lateral_right = right;
        self.rot = rot;
        self.cur_lane = 0.0;
        self.spline_s = placed_s;
        self.post_finish_coast_s = 0.0;
        self.start_back_offset_m = 0.0;
        // Advance course progress to match placed position so gap/rank math starts accurately.
        if lead_m > 0.5 {
            let ev = course.ai_path.sample_at(placed_s);
            let sec_id = ev.section_id.min(course.sections.len().saturating_sub(1));
            let sec_s = ev.section_progress;
            self.progress.section_id = sec_id;
            self.progress.section_progress = sec_s;
            let sec_cum = course.sections.get(sec_id).map_or(0.0, |s| s.cumulative_dist);
            self.progress.total_progress =
                ((self.progress.lap - 1) as f32) * course.primary_loop_length + sec_cum + sec_s;
            self.progress.rank_progress =
                course.rank_progress_at(self.progress.lap, sec_id, sec_s);
            self.progress.has_left_start = lead_m > 3.0;
        }
    }

    /// Neutralise the generic AI-cast personality for a scripted mission rival (license boss):
    /// exact authored speed at `pace_factor = 1.0` on the plain `ai_path` centreline
    /// (`lane_offset = 0`). The cast personality otherwise adds a ±2 m lane offset and ±3 %
    /// pace factor, making the boss hold a slightly different, slower line than the original.
    pub fn use_authored_mission_pace(&mut self) {
        self.pace_factor = 1.0;
        self.lane_offset = 0.0;
    }

    pub fn trigger_boost(&mut self, duration_ms: u32, now_ms: u32, mul: f32) {
        self.trigger_boost_kind(duration_ms, now_ms, mul, BoostKind::Normal);
    }

    pub fn trigger_boost_kind(
        &mut self,
        duration_ms: u32,
        now_ms: u32,
        mul: f32,
        kind: BoostKind,
    ) {
        let new_until = now_ms.saturating_add(duration_ms);
        // Normal/Team/BoostPad overrides Mini/Start; Mini doesn't downgrade an active Normal boost.
        let currently_strong = self.boost_until_ms > now_ms
            && matches!(
                self.boost_kind,
                BoostKind::Normal | BoostKind::Team | BoostKind::BoostPad
            );
        if currently_strong && matches!(kind, BoostKind::Mini | BoostKind::Start) {
            return;
        }
        self.boost_until_ms = self.boost_until_ms.max(new_until);
        self.boost_mul = self.boost_mul.max(mul);
        self.boost_kind = kind;
    }

    #[inline]
    pub fn is_boosting(&self, now_ms: u32) -> bool {
        self.boost_until_ms > now_ms && self.boost_kind != BoostKind::None
    }

    #[inline]
    pub fn active_boost_kind(&self, now_ms: u32) -> BoostKind {
        if self.boost_until_ms > now_ms {
            self.boost_kind
        } else {
            BoostKind::None
        }
    }

    /// Triggers exact decompiled `GoAiKart::onCollide` (`FUN_00511f60`) bounce response:
    /// - `bounce_dir = normalize((ai.pos - other.pos)_xy)`
    /// - `bounce_speed = |ai.vel - other.vel| * 0.5 + (15.0 if AI else 20.0)`
    /// - Active for `1000 ms` with forward speed modulation (`0x50fcd0`) + lateral shove (`0x5127d0`).
    pub fn on_collide(
        &mut self,
        other_id: u32,
        other_pos: Vec3,
        other_vel: Vec3,
        is_ai: bool,
        now_ms: u32,
    ) {
        let mut dir = self.pos - other_pos;
        dir.z = 0.0;
        let dir = if dir.length_squared() > 1e-4 {
            dir.normalize()
        } else {
            let right = self.rot.x_axis;
            let flat_r = Vec3::new(right.x, right.y, 0.0);
            if flat_r.length_squared() > 1e-4 {
                flat_r.normalize()
            } else {
                Vec3::X
            }
        };
        let ai_vel = if self.velocity.length_squared() > 0.25 {
            self.velocity
        } else {
            self.forward * self.speed
        };
        let base_kick = if is_ai { 15.0 } else { 20.0 };
        let rel_speed = (ai_vel - other_vel).length().min(60.0);
        self.bounce_active = true;
        self.bounce_start_ms = now_ms;
        self.bounce_dir = dir;
        self.bounce_speed = rel_speed * 0.5 + base_kick;
        self.bounce_other_id = other_id;
        // Exact `0x67cd00`: kart bumps disarm pending mini-boost while preserving banked N2O.
        self.mini_boost_armed = false;
        let side = dir.dot(self.rot.x_axis);
        self.bounce_yaw_vel = (-side * (rel_speed * 0.06 + 1.1)).clamp(-2.2, 2.2);
    }

    /// Drains pending clean-drift gauge delta for `SpeedTeam` shared team booster accumulation.
    #[inline]
    pub fn consume_team_gauge_delta(&mut self) -> f32 {
        let d = self.team_gauge_delta;
        self.team_gauge_delta = 0.0;
        d
    }

    /// Converts all held Red N2O bottles to Blue Team Boosters (`0x0e`) when the team gauge fills!
    #[inline]
    pub fn convert_all_n2o_to_team(&mut self) -> bool {
        let upgraded = self.n2o_stock > self.n2o_team_stock;
        self.n2o_team_stock = self.n2o_stock;
        upgraded
    }

    /// Snapshot of the AI's held N2O bottle slots (`Team` blue bottles prioritized first).
    #[inline]
    pub fn n2o_slots(&self) -> [N2oSlotKind; 3] {
        let mut slots = [N2oSlotKind::Empty; 3];
        let total = self.n2o_stock.min(3) as usize;
        let blue = self.n2o_team_stock.min(self.n2o_stock).min(3) as usize;
        for (i, slot) in slots.iter_mut().enumerate().take(total) {
            *slot = if i < blue {
                N2oSlotKind::Team
            } else {
                N2oSlotKind::Normal
            };
        }
        slots
    }

    fn commit_drift_gauge(&mut self, is_item_mode: bool, now_ms: u32) {
        if !is_item_mode && self.drift_gauge_pending > 0.0 {
            self.team_gauge_delta += self.drift_gauge_pending;
            self.drift_gauge =
                (self.drift_gauge + self.drift_gauge_pending).min(AI_DRIFT_MAX_GAUGE);
            if self.drift_gauge >= AI_DRIFT_MAX_GAUGE {
                if self.n2o_stock < AI_MAX_N2O_STOCK {
                    self.n2o_stock += 1;
                    self.drift_gauge = 0.0;
                    // Brief natural beat so `小喷` finishes and the earned N2O icon shows cleanly
                    // in the HUD before the AI fires the bottle on the next straightaway!
                    self.n2o_cooldown_until_ms =
                        self.n2o_cooldown_until_ms.max(now_ms.saturating_add(650));
                } else {
                    self.drift_gauge = AI_DRIFT_MAX_GAUGE;
                }
            }
        }
        self.drift_gauge_pending = 0.0;
    }

    /// Advance one fixed step `dt_ms` in Speed mode (backwards-compatible wrapper).
    pub fn step(
        &mut self,
        dt_ms: u32,
        now_ms: u32,
        can_move: bool,
        course: &CourseGraph,
        track: &TrackCollisionWorld,
    ) {
        self.step_with_mode(dt_ms, now_ms, can_move, false, course, track);
    }

    /// Advance one fixed step `dt_ms` with full KartRider AI driving, drifting, N2O charging,
    /// boost deployment, live wheel/body animation telemetry, and strict wall-aware road clamping.
    pub fn step_with_mode(
        &mut self,
        dt_ms: u32,
        now_ms: u32,
        can_move: bool,
        is_item_mode: bool,
        course: &CourseGraph,
        track: &TrackCollisionWorld,
    ) {
        self.prev_pos = self.pos;
        let dt = (dt_ms as f32 * 0.001).clamp(1e-4, 0.1);
        if self.is_stationary_target {
            self.speed = 0.0;
            self.velocity = Vec3::ZERO;
            self.grounded = true;
            return;
        }
        if !can_move {
            self.stuck_since_ms = now_ms;
            self.stuck_pos = self.pos;
            self.is_drifting = false;
            self.is_sliding_visually = false;
            self.drift_slip_angle = 0.0;
            self.drift_slip_ratio = 0.0;
            self.visual_steer_rad = 0.0;
            self.visual_body_roll_rad = 0.0;
            self.visual_body_pitch_rad = 0.0;
            return;
        }

        self.race_drive_ms = self.race_drive_ms.saturating_add(dt_ms);

        // 1) Launch start-boost right after `GO!` (moderate burst so rear-row AI never punts
        //    front-row racers off the grid while still giving lively staggered starts).
        if !self.start_launch_done {
            self.start_launch_done = true;
            if self.index % 2 == 0 {
                self.trigger_boost_kind(750, now_ms, 1.14, BoostKind::Start);
            }
        }

        if self.boost_until_ms != 0 && now_ms >= self.boost_until_ms {
            self.boost_until_ms = 0;
            self.boost_mul = 1.0;
            self.boost_kind = BoostKind::None;
        }
        if self.drift_cooldown_s > 0.0 {
            self.drift_cooldown_s = (self.drift_cooldown_s - dt).max(0.0);
        }

        // Fire scheduled `小喷` mini-boost smoothly after exiting a clean corner drift!
        if self.mini_boost_armed && !self.is_drifting {
            self.mini_boost_delay_s -= dt;
            if self.mini_boost_delay_s <= 0.0 {
                self.mini_boost_armed = false;
                self.trigger_boost_kind(520, now_ms, 1.22, BoostKind::Mini);
            }
        }

        // 2) Multi-horizon spline curvature lookahead along the continuous gap-bridged `AiPath`!
        let ai_path = &course.ai_path;
        let path_len = ai_path.total_length.max(1.0);
        let dir_now = ai_path.sample_at(self.spline_s).tangent;
        let dir_near = ai_path.sample_at(self.spline_s + 18.0).tangent;
        let dir_mid = ai_path.sample_at(self.spline_s + 32.0).tangent;
        let dir_far = ai_path.sample_at(self.spline_s + 48.0).tangent;

        let turn_near = signed_planar_angle(dir_now, dir_near);
        let turn_mid = signed_planar_angle(dir_now, dir_mid);
        let turn_far = signed_planar_angle(dir_near, dir_far);
        let turn_mag_near = turn_near.abs();
        let turn_mag_mid = turn_mid.abs();
        let turn_mag_far = turn_far.abs();
        let primary_turn = if turn_mag_mid >= turn_mag_near {
            turn_mid
        } else {
            turn_near
        };

        // 3) Authentic KartRider corner drifting & N2O accumulation state machine!
        let can_drift = self.grounded && !self.finished && self.speed >= 26.0 && !self.bounce_active;
        if !self.is_drifting {
            let sharp_curve_ahead = turn_mag_mid >= self.drift_threshold_rad
                || turn_mag_near >= (self.drift_threshold_rad * 0.85);
            if can_drift && self.drift_cooldown_s <= 0.0 && sharp_curve_ahead {
                self.is_drifting = true;
                self.drift_dir = if primary_turn >= 0.0 { 1.0 } else { -1.0 };
                self.drift_time_s = 0.0;
                self.drift_gauge_pending = 0.0;
                self.mini_boost_armed = false;
            }
        } else {
            self.drift_time_s += dt;
            // Accumulate N2O pending gauge using KartRider's 3-tier `dt * v_lat^2` curve (`0x676070`)!
            if !is_item_mode && self.grounded {
                let lat_v = self.speed * self.drift_slip_angle.sin().abs();
                let inc = dt * lat_v * lat_v * self.drift_eagerness;
                if self.drift_time_s >= 0.20 {
                    if self.drift_time_s >= 0.50 {
                        self.drift_gauge_pending += inc / (self.drift_time_s * 1.45);
                    } else {
                        self.drift_gauge_pending += inc * 1.65;
                    }
                } else {
                    self.drift_gauge_pending += inc * 2.8;
                }
                self.drift_gauge_pending = self.drift_gauge_pending.min(AI_DRIFT_MAX_GAUGE);
            }

            // Exit drift cleanly once corner straightens, direction flips, or drift ran long enough.
            let same_dir_remaining = primary_turn * self.drift_dir;
            let corner_done = self.drift_time_s >= 0.36 && same_dir_remaining < 0.14;
            let flipped_hard = self.drift_time_s >= 0.25 && same_dir_remaining < -0.18;
            let too_long = self.drift_time_s >= 1.95;
            if !can_drift || corner_done || flipped_hard || too_long {
                // Kart-vs-kart bumps do not wipe earned drift gauge (`0x67cd00`), only disarm `小喷`.
                let commit_ok = self.drift_time_s >= 0.28;
                let mini_ok = self.grounded && !self.bounce_active && self.drift_time_s >= 0.34;
                self.is_drifting = false;
                self.drift_cooldown_s = 0.30;
                if commit_ok {
                    self.commit_drift_gauge(is_item_mode, now_ms);
                } else {
                    self.drift_gauge_pending = 0.0;
                }
                if mini_ok {
                    self.mini_boost_armed = true;
                    self.mini_boost_delay_s = 0.12;
                }
            }
        }

        // 4) Tactical Speed-Mode N2O Bottle Deployment (`BoostKind::Team` blue or `BoostKind::Normal`)!
        if !is_item_mode
            && !self.finished
            && self.grounded
            && self.n2o_stock > 0
            && now_ms >= self.n2o_cooldown_until_ms
            && !self.is_boosting(now_ms)
        {
            let straight_ahead = turn_mag_near < 0.22 && turn_mag_far < 0.30 && !self.is_drifting;
            let stock_full = self.n2o_stock >= AI_MAX_N2O_STOCK && !self.is_drifting;
            if straight_ahead || stock_full {
                self.n2o_stock -= 1;
                if self.n2o_team_stock > 0 {
                    self.n2o_team_stock = self.n2o_team_stock.saturating_sub(1).min(self.n2o_stock);
                    self.n2o_cooldown_until_ms = now_ms.saturating_add(4400);
                    self.trigger_boost_kind(4200, now_ms, 1.44, BoostKind::Team);
                } else {
                    self.n2o_cooldown_until_ms = now_ms.saturating_add(3100);
                    self.trigger_boost_kind(2800, now_ms, 1.38, BoostKind::Normal);
                }
            }
        }

        // 5) Exact decompiled `GoAiKart::drive` (`0x50fcd0`) bounce forward-speed modulation (`0..1000 ms`).
        let mut bounce_elapsed_s = 1.0f32;
        if self.bounce_active {
            let elapsed_ms = now_ms.saturating_sub(self.bounce_start_ms);
            if elapsed_ms >= 1000 {
                self.bounce_active = false;
            } else {
                bounce_elapsed_s = elapsed_ms as f32 * 0.001;
            }
        }

        // Speed modulation: realistic corner speed reduction + drift slip drag + N2O/mini boost surge!
        let corner_align = dir_now.dot(dir_mid).clamp(0.0, 1.0);
        let mut corner_scale = 0.76 + 0.24 * corner_align;
        if self.is_drifting {
            // Drifting scrubs a bit of speed entering the apex, then rockets out with `小喷`!
            corner_scale *= 0.88;
        }

        let base_pace = self.target_speed * self.pace_factor;
        let on_rail_sec = course
            .sections
            .get(self.progress.section_id)
            .is_some_and(|s| s.is_rail());
        let mut desired = if on_rail_sec {
            // Exact `GoAiKart::drive` (`0x50fcd0`): `2.0x` rail speed multiplier (~280..315 km/h).
            (base_pace * 1.85).clamp(74.0, 88.0)
        } else if self.boost_until_ms > now_ms {
            base_pace * self.boost_mul * (0.86 + 0.14 * corner_align)
        } else {
            base_pace * corner_scale
        };
        desired *= self.status.speed_scale(now_ms);
        if self.status.invert_steering(now_ms) {
            // Devil steering inversion slows AI slightly while swerving across lanes.
            desired *= 0.84;
        }
        if self.bounce_active {
            let along = self.forward.dot(self.bounce_dir).clamp(-1.0, 1.0);
            let speed_mul = if bounce_elapsed_s < 0.5 {
                1.0 + bounce_elapsed_s * along
            } else {
                (1.0 + 0.5 * along) - (bounce_elapsed_s - 0.5) * along
            };
            desired *= speed_mul.clamp(0.45, 1.55);
        }
        if self.finished {
            if !ai_path.is_closed_loop {
                self.post_finish_coast_s += dt;
                // Smoothly coast & brake to a natural halt beyond the finish line on point-to-point tracks.
                desired = if self.post_finish_coast_s < 1.2 {
                    desired * 0.45
                } else {
                    0.0
                };
            } else {
                desired *= 0.55;
            }
        }

        let accel_rate = if self.bounce_active || self.is_boosting(now_ms) {
            self.accel * 2.2
        } else {
            self.accel * 1.25
        };
        if self.speed < desired {
            self.speed = (self.speed + accel_rate * dt).min(desired);
        } else {
            self.speed = (self.speed - accel_rate * 1.45 * dt).max(desired);
        }

        // 6) Advance continuous `AiPath` arc-length cursor smoothly (zero section-gap teleports!).
        let dist = (self.speed * dt).max(0.0);
        let mut rem = dist;
        if self.start_back_offset_m < 0.0 {
            let advance = rem.min(-self.start_back_offset_m);
            self.start_back_offset_m += advance;
            rem -= advance;
            if self.start_back_offset_m > -1e-4 {
                self.start_back_offset_m = 0.0;
            }
        }

        let prev_s = self.spline_s;
        let prev_eval = ai_path.sample_at(prev_s);
        let prev_sec_id = prev_eval.section_id;
        let mut warped_this_tick = false;
        let mut coasting_past_open_end = false;

        // Authentic 3000 ms ski-lift cable-car ride hold on non-fairy `warpnext` tracks (`ice_R01`)
        // so AI racers spend the exact same 3.0 s riding the lift as human players!
        if self.warp_hold_until_ms > 0 {
            if now_ms < self.warp_hold_until_ms {
                self.speed = (self.speed * 0.80).max(0.0);
                self.velocity = Vec3::ZERO;
                self.visual_steer_rad = 0.0;
                return;
            }
            self.spline_s = self.warp_hold_target_s;
            self.warp_hold_until_ms = 0;
            self.speed = 0.0;
            self.velocity = Vec3::ZERO;
            warped_this_tick = true;
        } else if !ai_path.is_closed_loop && self.finished {
            coasting_past_open_end = true;
        } else if rem > 0.0 {
            let next_s = self.spline_s + rem;
            if ai_path.is_closed_loop {
                if next_s >= path_len {
                    self.spline_s = next_s.rem_euclid(path_len);
                    if self.progress.has_left_start || path_len > 30.0 {
                        self.progress.lap += 1;
                        if self.progress.lap > course.total_laps && !self.finished {
                            self.finished = true;
                            self.finish_time_ms = Some(now_ms);
                        }
                    }
                } else {
                    self.spline_s = next_s;
                    if self.spline_s > 25.0 {
                        self.progress.has_left_start = true;
                    }
                }
            } else if next_s >= path_len - 1.0 {
                self.spline_s = path_len;
                if !self.finished {
                    self.progress.lap = course.total_laps + 1;
                    self.finished = true;
                    self.finish_time_ms = Some(now_ms);
                }
                coasting_past_open_end = true;
            } else {
                self.spline_s = next_s;
                if self.spline_s > 25.0 {
                    self.progress.has_left_start = true;
                }
            }
        }

        let cur_eval = ai_path.sample_at(self.spline_s);
        // Only permit an instant jump across an explicit cross-map warp portal (e.g. `ice_R01` ski-lift).
        if !warped_this_tick && prev_eval.is_warp_next && prev_eval.pos.distance(cur_eval.pos) > 120.0 {
            if !course.warp_config.is_fairy {
                self.warp_hold_target_s = self.spline_s;
                self.spline_s = prev_s;
                self.warp_hold_until_ms = now_ms.saturating_add(3_000);
                self.speed = 0.0;
                self.velocity = Vec3::ZERO;
                return;
            }
            warped_this_tick = true;
        }
        if cur_eval.section_id != prev_sec_id {
            if let Some(dur) = cur_eval.boost_ai_duration_ms {
                self.trigger_boost_kind(dur, now_ms, 1.45, BoostKind::BoostPad);
            }
        }

        let sec_id = cur_eval.section_id.min(course.sections.len().saturating_sub(1));
        let sec_s = cur_eval.section_progress;
        self.progress.section_id = sec_id;
        self.progress.section_progress = sec_s;
        // Share the exact course-graph progress metric used by the player (not normalized
        // `ai_path` arc length, which drifts on curves, forks, and overshoot-trimmed sections).
        let sec_cum = course.sections.get(sec_id).map_or(0.0, |s| s.cumulative_dist);
        self.progress.total_progress = ((self.progress.lap - 1) as f32)
            * course.primary_loop_length
            + sec_cum
            + sec_s
            + self.start_back_offset_m;
        self.progress.rank_progress =
            course.rank_progress_at(self.progress.lap, sec_id, sec_s) + self.start_back_offset_m;

        // 7) Sample continuous `AiPath` centerline + smooth, flicker-free, wall-aware containment!
        let center_dir = cur_eval.tangent;
        let center_pt = if coasting_past_open_end {
            // Smooth straight continuation past finish banner on open point-to-point tracks.
            let fwd_flat = Vec3::new(self.forward.x, self.forward.y, 0.0).normalize_or(center_dir);
            Vec3::new(self.pos.x, self.pos.y, self.smooth_z) + fwd_flat * dist
        } else if self.start_back_offset_m < 0.0 {
            cur_eval.pos + center_dir * self.start_back_offset_m
        } else {
            cur_eval.pos
        };
        let look_dir = ai_path.sample_at(self.spline_s + 10.0).tangent;
        let tangent = if look_dir.length_squared() > 0.01 {
            center_dir.lerp(look_dir, 0.35).normalize_or(center_dir)
        } else {
            center_dir
        };
        let raw_lateral_right = tangent.cross(Vec3::Z).normalize_or(self.rot.x_axis);
        let lat_axis_a = 1.0 - (-12.0 * dt).exp();
        self.smooth_lateral_right = self
            .smooth_lateral_right
            .lerp(raw_lateral_right, lat_axis_a)
            .normalize_or(raw_lateral_right);
        let lateral_right = self.smooth_lateral_right;
        if !warped_this_tick && (self.pos - self.last_computed_pos).length_squared() > 0.01 {
            self.spline_s = ai_path.project_near(self.pos, self.spline_s, 40.0, 80.0);
            let synced = ai_path.sample_at(self.spline_s);
            self.cur_lane = (self.pos - synced.pos).dot(lateral_right).clamp(-4.0, 4.0);
            self.smooth_z = self.pos.z;
        }

        // Rate-limited corridor clearance probe (~25 Hz / every 1.8 m): replaces 6-22 rays/tick
        // with ~1.5 rays/tick avg while strictly respecting walls, grass verges & unguarded cliffs!
        self.wall_probe_timer_ms = self.wall_probe_timer_ms.saturating_add(dt_ms);
        self.wall_probe_dist_accum += dist;
        if !self.wall_probe_initialized
            || self.wall_probe_timer_ms >= 40
            || self.wall_probe_dist_accum >= 1.8
        {
            self.wall_probe_timer_ms = 0;
            self.wall_probe_dist_accum = 0.0;
            let first_probe = !self.wall_probe_initialized;
            self.wall_probe_initialized = true;
            let deck_z = track
                .raycast_road_only_fast(
                    center_pt + Vec3::Z * 4.5,
                    Vec3::NEG_Z * 16.0,
                    false,
                    &mut self.ray_scratch,
                )
                .filter(|h| h.surface != SurfaceKind::Reset && h.normal.z >= 0.68)
                .map(|h| h.point.z)
                .unwrap_or(self.smooth_z);
            let wall_origin = Vec3::new(center_pt.x, center_pt.y, deck_z + 0.85);
            let right_wall_d = track
                .raycast_lateral_wall_dist(wall_origin, lateral_right, 6.2, &mut self.ray_scratch)
                .unwrap_or(6.2);
            let left_wall_d = track
                .raycast_lateral_wall_dist(wall_origin, -lateral_right, 6.2, &mut self.ray_scratch)
                .unwrap_or(6.2);
            let mut max_r = (right_wall_d - 1.25).clamp(0.0, 3.8);
            let mut max_l = (left_wall_d - 1.25).clamp(0.0, 3.8);

            // Always verify drivable road exists at the edge on BOTH sides (handles open cliffs AND
            // tracks like `village_R01` with non-drivable grass/curb strips inside the fence!).
            for (side_sign, bound) in [(1.0f32, &mut max_r), (-1.0f32, &mut max_l)] {
                if *bound <= 0.35 {
                    continue;
                }
                let mut safe_d = 0.0f32;
                for &scale in &[1.0f32, 0.72, 0.45, 0.22] {
                    let d = *bound * scale;
                    let probe = center_pt + lateral_right * (side_sign * (d + 0.55));
                    let ok = track
                        .raycast_road_only_fast(
                            Vec3::new(probe.x, probe.y, deck_z + 3.0),
                            Vec3::NEG_Z * 7.5,
                            false,
                            &mut self.ray_scratch,
                        )
                        .is_some_and(|h| {
                            h.surface != SurfaceKind::Reset
                                && h.normal.z >= 0.68
                                && (h.point.z - deck_z).abs() <= 2.2
                        });
                    if ok {
                        safe_d = d;
                        break;
                    }
                }
                *bound = safe_d;
            }
            self.cached_max_right = max_r;
            self.cached_max_left = max_l;
            if first_probe {
                self.smooth_max_right = max_r;
                self.smooth_max_left = max_l;
            }
        }

        // Asymmetric corridor smoothing: tighten promptly when road narrows (never clip off-road),
        // widen gently when road opens up (zero sideways snap!).
        let tighten_a = 1.0 - (-22.0 * dt).exp();
        let widen_a = 1.0 - (-6.5 * dt).exp();
        let a_r = if self.cached_max_right < self.smooth_max_right {
            tighten_a
        } else {
            widen_a
        };
        let a_l = if self.cached_max_left < self.smooth_max_left {
            tighten_a
        } else {
            widen_a
        };
        self.smooth_max_right += (self.cached_max_right - self.smooth_max_right) * a_r;
        self.smooth_max_left += (self.cached_max_left - self.smooth_max_left) * a_l;
        self.bump_lane_avoid *= (-1.8 * dt).exp();

        let prev_lane = self.cur_lane;
        // Authentic racing line: carve smoothly toward inside apex during curves/drifts!
        let weave = ((now_ms as f32 * 0.00045) + self.index as f32 * 1.7).sin() * 0.55;
        let devil_inverted = self.status.invert_steering(now_ms);
        let apex_pull = if self.is_drifting {
            -self.drift_dir * 2.0
        } else if turn_mag_mid > 0.12 {
            let sign = if devil_inverted { 1.0 } else { -1.0 };
            sign * primary_turn.signum() * (turn_mag_mid * 2.1).min(1.5)
        } else {
            0.0
        };
        let devil_swerve = if devil_inverted {
            ((now_ms as f32 * 0.0055) + self.index as f32 * 2.1).sin() * 2.6
        } else {
            0.0
        };
        let desired_lane = (self.lane_offset * 0.75 + weave + apex_pull + devil_swerve + self.bump_lane_avoid)
            .clamp(-self.smooth_max_left, self.smooth_max_right);

        // Hold strictly in starting-grid lane for the first 1.2s AFTER `GO!` so launch stays tidy!
        let grid_blend = ((self.race_drive_ms as f32 - 1200.0) / 1800.0).clamp(0.0, 1.0);
        let target_lane = self.cur_lane + (desired_lane - self.cur_lane) * grid_blend;
        let max_lat_step = (if self.is_drifting { 6.0 } else { 4.2 }) * dt;
        let mut lane_step = (target_lane - self.cur_lane).clamp(-max_lat_step, max_lat_step);

        // Exact decompiled `GoAiKart::computeBounceOffset` (`0x5127d0`): smooth lateral bounce shove!
        let mut bounce_lat_step = 0.0f32;
        if self.bounce_active {
            let align_fwd = self.bounce_dir.dot(tangent);
            let k = if align_fwd > 0.7 { 0.001 } else { 0.1 };
            let env = (1.35 - 0.95 * bounce_elapsed_s).clamp(0.25, 1.35);
            let lat_proj = self.bounce_dir.dot(lateral_right);
            bounce_lat_step = (lat_proj * k * self.bounce_speed * env * dt).clamp(-9.0 * dt, 9.0 * dt);
            let return_weight = ((bounce_elapsed_s - 0.25) / 0.45).clamp(0.0, 1.0);
            lane_step *= return_weight;
        }

        let raw_next_lane = self.cur_lane + lane_step + bounce_lat_step;
        let hit_wall = raw_next_lane > self.smooth_max_right + 0.08
            || raw_next_lane < -self.smooth_max_left - 0.08;
        if hit_wall && self.bounce_active {
            self.bounce_dir = (self.bounce_dir
                - lateral_right * (2.0 * self.bounce_dir.dot(lateral_right)))
            .normalize_or(tangent);
            if self.is_drifting && self.bounce_speed > 12.0 {
                self.drift_gauge_pending = 0.0;
                self.mini_boost_armed = false;
            }
            self.bounce_speed *= 0.45;
        }
        // Softly pull lane inside corridor bounds at a bounded rate (never teleports!).
        let target_clamped = raw_next_lane.clamp(-self.smooth_max_left, self.smooth_max_right);
        let clamp_step = (target_clamped - self.cur_lane).clamp(-11.0 * dt, 11.0 * dt);
        let mut accepted_lane = self.cur_lane + clamp_step;

        // Single downward road probe at actual candidate XY (zero `for frac` teleport loop!).
        let candidate_xy = center_pt + lateral_right * accepted_lane;
        let probe_z_top = self.smooth_z.max(center_pt.z) + 3.5;
        let mut ground_hit = track
            .raycast_road_only_fast(
                Vec3::new(candidate_xy.x, candidate_xy.y, probe_z_top),
                Vec3::NEG_Z * 11.5,
                false,
                &mut self.ray_scratch,
            )
            .filter(|h| {
                h.surface != SurfaceKind::Reset
                    && h.normal.z >= 0.68
                    && (h.point.z - self.smooth_z).abs() <= 4.5
            });

        // If the outer edge missed the road (e.g. tight inner apex curb), steer smoothly inward
        // within our bounded lateral velocity and re-check so we stay strictly on drivable asphalt.
        if ground_hit.is_none() && accepted_lane.abs() > 0.08 {
            let inward = (-accepted_lane).clamp(-11.0 * dt, 11.0 * dt);
            let test_lane = accepted_lane + inward;
            let test_xy = center_pt + lateral_right * test_lane;
            if let Some(hit) = track
                .raycast_road_only_fast(
                    Vec3::new(test_xy.x, test_xy.y, probe_z_top),
                    Vec3::NEG_Z * 11.5,
                    false,
                    &mut self.ray_scratch,
                )
                .filter(|h| {
                    h.surface != SurfaceKind::Reset
                        && h.normal.z >= 0.68
                        && (h.point.z - self.smooth_z).abs() <= 4.5
                })
            {
                accepted_lane = test_lane;
                ground_hit = Some(hit);
            }
        }

        if let Some(hit) = ground_hit {
            // Follow continuous road ramps/hills closely (scales with speed so 250 km/h uphill
            // boosts never sink beneath steep ramps) while rejecting vertical floor-snap teleports.
            let z_alpha = 1.0 - (-45.0 * dt).exp();
            let max_dz = (self.speed * 0.65 * dt).max(0.22);
            let dz = ((hit.point.z - self.smooth_z) * z_alpha).clamp(-max_dz, max_dz);
            self.smooth_z += dz;
            // Only report grounded once the chassis has actually descended onto the deck.
            self.grounded = (hit.point.z - self.smooth_z).abs() <= 1.0;
            if self.grounded {
                self.ungrounded_ms = 0;
            } else {
                self.ungrounded_ms = self.ungrounded_ms.saturating_add(dt_ms);
            }
            let target_up = hit.normal.normalize_or(Vec3::Z);
            let up_alpha = 1.0 - (-12.0 * dt).exp();
            self.smooth_road_up = self
                .smooth_road_up
                .lerp(target_up, up_alpha)
                .normalize_or(Vec3::Z);
            if let SurfaceKind::BoostPad(force_mag) = hit.surface {
                let speed_mul = (1.0 + force_mag / 180_000.0).clamp(1.35, 1.75);
                self.trigger_boost_kind(1500, now_ms, speed_mul, BoostKind::BoostPad);
            }
        } else {
            // Genuine mid-air jump gap or brief seam: report `grounded = false` accurately
            // while guiding smoothly toward centerline and keeping Z/normal continuous.
            self.ungrounded_ms = self.ungrounded_ms.saturating_add(dt_ms);
            self.grounded = false;
            let inward = (-accepted_lane).clamp(-6.5 * dt, 6.5 * dt);
            accepted_lane += inward;
            let z_alpha = 1.0 - (-16.0 * dt).exp();
            let max_dz = (self.speed * 0.65 * dt).max(0.22);
            let dz = ((center_pt.z - self.smooth_z) * z_alpha).clamp(-max_dz, max_dz);
            self.smooth_z += dz;
            let up_alpha = 1.0 - (-8.0 * dt).exp();
            self.smooth_road_up = self
                .smooth_road_up
                .lerp(Vec3::Z, up_alpha)
                .normalize_or(Vec3::Z);
        }

        self.cur_lane = accepted_lane;
        let raw_target_xy = if coasting_past_open_end {
            center_pt
        } else {
            center_pt + lateral_right * self.cur_lane
        };
        // Strict physical speed-bounded XY integration: guarantees AI karts NEVER snap or
        // teleport across sharp hairpins, road merges, or sudden lateral corridor changes!
        let next_pos = if warped_this_tick {
            self.smooth_z = center_pt.z;
            Vec3::new(raw_target_xy.x, raw_target_xy.y, self.smooth_z)
        } else {
            let delta_xy = Vec3::new(raw_target_xy.x - self.pos.x, raw_target_xy.y - self.pos.y, 0.0);
            let max_xy_step = ((self.speed * 1.15) + 6.5) * dt;
            let delta_len = delta_xy.length();
            let clamped_xy = if delta_len > max_xy_step && delta_len > 1e-4 {
                let scale = max_xy_step / delta_len;
                // Don't let `spline_s` outrun the physical kart if we're steering smoothly across a wide transition.
                let catchup_lag = (delta_len - max_xy_step).min(rem * 0.75);
                if catchup_lag > 0.0 && !coasting_past_open_end {
                    self.spline_s = if ai_path.is_closed_loop {
                        (self.spline_s - catchup_lag).rem_euclid(path_len)
                    } else {
                        (self.spline_s - catchup_lag).max(0.0)
                    };
                }
                Vec3::new(
                    self.pos.x + delta_xy.x * scale,
                    self.pos.y + delta_xy.y * scale,
                    0.0,
                )
            } else {
                raw_target_xy
            };
            Vec3::new(clamped_xy.x, clamped_xy.y, self.smooth_z)
        };
        let road_up = self.smooth_road_up;

        // 8) Compute live KartRider visual animation signals (front wheel steering, drift yaw slip,
        //    chassis body roll, boost pitch, and bounce shimmy)!
        let smooth_yaw_rate = 1.0 - (-11.0 * dt).exp();
        let target_slip_rad = if self.is_drifting {
            // Nose angled cleanly inward into the corner (`~20°..34°` slip angle!).
            let curve_boost = (turn_mag_mid / 0.85).clamp(0.0, 1.0);
            self.drift_dir * (0.34 + 0.24 * curve_boost)
        } else {
            0.0
        };
        let slip_rate = if self.is_drifting { 9.5 } else { 7.5 };
        self.drift_slip_angle +=
            (target_slip_rad - self.drift_slip_angle) * (1.0 - (-slip_rate * dt).exp());
        self.drift_slip_ratio = (self.drift_slip_angle.abs() / 0.58).clamp(0.0, 1.0);
        self.is_sliding_visually =
            self.grounded && (self.is_drifting || self.drift_slip_angle.abs() > 0.14);

        // Front wheel & driver steering angle (`+` = left, `-` = right, matching `GoPlayKart`):
        // - During normal cornering: steer smoothly into the curve & lane changes.
        // - During drift: hard lock into turn on entry (`< 0.24s`), then counter-steer (`拉车头`)!
        let lane_steer = ((self.cur_lane - prev_lane) / (dt * 14.0).max(0.1)).clamp(-0.35, 0.35);
        let target_steer_rad = if self.is_drifting {
            if self.drift_time_s < 0.24 {
                self.drift_dir * 0.44
            } else {
                // Authentic counter-steer while holding drift slide!
                -self.drift_dir * 0.28 + (primary_turn * 0.25).clamp(-0.14, 0.14)
            }
        } else {
            (primary_turn * 0.85 - lane_steer * 0.5).clamp(-0.46, 0.46)
        };
        self.visual_steer_rad +=
            (target_steer_rad - self.visual_steer_rad) * (1.0 - (-14.0 * dt).exp());

        // Chassis roll into turns/drifts & nose pitch on boost/corner entry!
        let target_roll = if self.is_sliding_visually {
            (self.drift_slip_angle / 0.52).clamp(-1.0, 1.0) * 0.15
        } else {
            (-self.visual_steer_rad * (self.speed / 45.0).clamp(0.0, 1.0) * 0.24).clamp(-0.10, 0.10)
        };
        let target_pitch = if self.is_boosting(now_ms) {
            0.055
        } else if self.is_drifting && self.drift_time_s < 0.25 {
            -0.032
        } else {
            0.0
        };
        let lean_a = 1.0 - (-11.0 * dt).exp();
        self.visual_body_roll_rad += (target_roll - self.visual_body_roll_rad) * lean_a;
        self.visual_body_pitch_rad += (target_pitch - self.visual_body_pitch_rad) * lean_a;

        // Integrate decaying visual bounce yaw shimmy so impacted AI karts visibly twist & recover.
        if self.bounce_yaw_vel.abs() > 1e-4 || self.bounce_yaw_offset.abs() > 1e-4 {
            self.bounce_yaw_offset =
                (self.bounce_yaw_offset + self.bounce_yaw_vel * dt).clamp(-0.28, 0.28);
            self.bounce_yaw_vel *= (-8.5 * dt).exp();
            self.bounce_yaw_offset *= (-6.5 * dt).exp();
            if self.bounce_yaw_offset.abs() < 1e-4 && self.bounce_yaw_vel.abs() < 1e-4 {
                self.bounce_yaw_offset = 0.0;
                self.bounce_yaw_vel = 0.0;
            }
        }

        // Smooth travel heading alignment with actual physical velocity + road tangent so chassis
        // heading always matches true physical motion (zero sideways skating or snaps)!
        let step_xy = Vec3::new(next_pos.x - self.pos.x, next_pos.y - self.pos.y, 0.0);
        let move_dir_xy = if !warped_this_tick && step_xy.length_squared() > 0.0025 {
            Some(step_xy.normalize())
        } else {
            None
        };
        let target_fwd = match (move_dir_xy, tangent.length_squared() > 0.01) {
            (Some(md), true) if md.dot(tangent) > 0.25 => {
                md.lerp(tangent, 0.35).normalize_or(tangent)
            }
            (Some(md), _) => md,
            (None, true) => tangent,
            (None, false) => self.forward,
        };
        self.forward = self
            .forward
            .lerp(target_fwd, smooth_yaw_rate)
            .normalize_or(target_fwd);

        let total_vis_yaw = (self.drift_slip_angle + self.bounce_yaw_offset).clamp(-0.68, 0.68);
        let vis_fwd = if total_vis_yaw.abs() > 1e-4 {
            let (s, c) = total_vis_yaw.sin_cos();
            let fx = self.forward.x * c - self.forward.y * s;
            let fy = self.forward.x * s + self.forward.y * c;
            Vec3::new(fx, fy, self.forward.z).normalize_or(self.forward)
        } else {
            self.forward
        };
        // Project chassis forward orthogonal to road normal so pitch follows hills/slopes naturally.
        let right = vis_fwd.cross(road_up).normalize_or(self.rot.x_axis);
        let up = right.cross(vis_fwd).normalize_or(road_up);
        if right.length_squared() > 0.01 && up.length_squared() > 0.01 {
            let ortho_fwd = road_up.cross(right).normalize_or(vis_fwd);
            self.visual_forward = ortho_fwd;
            self.rot = Mat3::from_cols(right, ortho_fwd, up);
        } else {
            self.visual_forward = vis_fwd;
        }

        self.velocity = (next_pos - self.pos) / dt;
        self.pos = next_pos;
        self.last_computed_pos = next_pos;
    }

    /// Decide if this AI kart should fire its front item slot right now.
    /// Reacts authentically to incoming missiles (`Shield` / `Angel`), active team UFOs (`Emp`),
    /// and avoids wasting targeted attacks when no valid target exists ahead.
    pub fn poll_use_item(
        &mut self,
        now_ms: u32,
        rank: usize,
        _total_racers: usize,
        seed: u64,
        incoming_missile_soon: bool,
        team_has_ufo: bool,
        has_forward_target: bool,
    ) -> Option<ItemKind> {
        // Also check slot 1 if slot 0 isn't the urgent defensive counter (AI swaps slots!).
        if team_has_ufo && self.inventory.slots[0] != Some(ItemKind::Emp) && self.inventory.slots[1] == Some(ItemKind::Emp) {
            self.inventory.swap_slots();
        } else if incoming_missile_soon
            && !matches!(self.inventory.slots[0], Some(ItemKind::Shield | ItemKind::Angel))
            && matches!(self.inventory.slots[1], Some(ItemKind::Shield | ItemKind::Angel))
        {
            self.inventory.swap_slots();
        }
        let front = self.inventory.slots[0]?;
        let urgent_defend = match front {
            ItemKind::Emp => team_has_ufo,
            ItemKind::Shield => incoming_missile_soon && !self.status.has_shield(now_ms),
            ItemKind::Angel => {
                (incoming_missile_soon || self.status.is_devil_preaffect(now_ms))
                    && !self.status.has_angel(now_ms)
            }
            _ => false,
        };
        if urgent_defend {
            let span = (self.max_item_interval_ms.saturating_sub(self.min_item_interval_ms)).max(1);
            let jitter = (seed % span as u64) as u32;
            self.next_item_use_ms = now_ms + self.min_item_interval_ms + jitter;
            return self.inventory.consume_front();
        }
        // Hold EMP strictly until a teammate (or self) is actually hit by a UFO.
        if front == ItemKind::Emp {
            return None;
        }
        // Don't waste forward-targeting attacks when in 1st place / no valid target exists.
        if matches!(front, ItemKind::Rocket | ItemKind::WaterFly | ItemKind::Magnet | ItemKind::Ufo)
            && !has_forward_target
            && rank == 0
        {
            return None;
        }
        // Hold Shield until threatened or next normal interval if already shielded.
        if matches!(front, ItemKind::Shield | ItemKind::Angel) && self.status.has_shield(now_ms) {
            return None;
        }
        if now_ms >= self.next_item_use_ms {
            let span = (self.max_item_interval_ms.saturating_sub(self.min_item_interval_ms)).max(1);
            let jitter = (seed % span as u64) as u32;
            self.next_item_use_ms = now_ms + self.min_item_interval_ms + jitter;
            return self.inventory.consume_front();
        }
        None
    }
}

/// Signed planar turn angle `atan2((a x b).z, a.b)` in radians (`+` = left turn, `-` = right turn).
#[inline]
fn signed_planar_angle(a: Vec3, b: Vec3) -> f32 {
    let ax = a.x;
    let ay = a.y;
    let bx = b.x;
    let by = b.y;
    let cross_z = ax * by - ay * bx;
    let dot_xy = ax * bx + ay * by;
    if cross_z * cross_z + dot_xy * dot_xy < 1e-6 {
        0.0
    } else {
        cross_z.atan2(dot_xy)
    }
}
