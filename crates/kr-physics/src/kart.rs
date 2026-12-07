//! Fixed-timestep (`500 Hz`, `<= 2 ms` substep) kart vehicle dynamics faithfully matching
//! `GoPlayKart` (`0x674880..0x681b60`) from `kartrider_unpacked.exe`.
//!
//! Verified subsystems:
//! - `0x674f40` (`applySpec`): suspension `spring_k = 0.5*m*g`, `rebound = 0.2*spring_k`, `I_inv = 12/m`
//! - `0x67e5c0..0x67ea60`: edge-triggered `steerKey`, `accelKey` (tap-Up `小喷` mini-boost), `brakeKey`, `driftKey`
//! - `0x676190`: body axes (`col0=left`, `col1=-forward`, `col2=up`) and local velocities (`v_fwd`, `v_right`, `v_up`)
//! - `0x676480` + `0x676a20`: 4-wheel downward raycasts & spring/damper suspension + `-58.8 m/s²` gravity
//! - `0x676c40`: throttle, `drift_escape_force` exit boost, booster multipliers, reverse/braking
//! - `0x6773b0`: exact `10°` bicycle steering + `exp(-|v/c|)` attenuation, `drift_triggering` rear kick,
//!   `drift_slip_factor (0.20)` dual-axle drift glide, `corner_draw_factor` normal-grip corner pull,
//!   and `0.5s` `小喷` mini-boost window arming
//! - `0x676070`: tiered `dt * v_right²` pending N2O drift gauge (`x3.0`, `x1.5`, `/(2t)`), commit on clean exit,
//!   wipe on wall collision
//! - `0x67aa40` + `0x67b630`: floor vs wall (`n.z <= 0.65`) OBB collision, `-1.5 * v_n` bounce +
//!   `min(1.5*|v_n|, 0.6*|v_t|)` tangential friction, wall-alignment yaw torque, low-speed unstuck assist

use glam::{Mat3, Quat, Vec3};

use crate::collision::{
    DRIVABLE_NORMAL_Z_MIN, ObbContact, RailSpec, StartPose, SurfaceKind, TrackCollisionWorld,
};
use crate::spec::KartPhysSpec;

/// Sample returned by a track's course spline for rail transport belts (`GoCourse::sample`, `0x77aa50`).
#[derive(Debug, Clone, Copy)]
pub struct RailSample {
    pub pos: Vec3,
    pub dir: Vec3,
    pub up: Vec3,
    pub is_rail: bool,
}

/// Course-spline sampler queried by `GoPlayKart` at 500 Hz while entering/riding a transport rail.
pub trait RailSplineSampler {
    /// Sample the course spline `lookahead_m` ahead of `kart_pos`.
    fn sample_rail(&self, kart_pos: Vec3, lookahead_m: f32) -> Option<RailSample>;
}

/// No-op rail sampler used by standalone `GoPlayKart::update` callers without a `CourseGraph`.
pub struct NoRailSpline;

impl RailSplineSampler for NoRailSpline {
    fn sample_rail(&self, _kart_pos: Vec3, _lookahead_m: f32) -> Option<RailSample> {
        None
    }
}

/// Native `GoPlayKart + 0x144` rail / high-speed transport belt state machine (`0x67f420`..`0x67fa60`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum RailState {
    #[default]
    None = 0,
    /// Crossed `rail:in:next` (`0x67f420`), waiting to latch onto a `<road rail="...">` floor surface (`0x67f5f0`).
    PendingLatch = 1,
    /// Riding the rail while drifting / yaw-angled (`0x679fb0` branch 2) — accumulates 2x N2O gauge!
    RidingDrift = 2,
    /// Riding the rail straight along the spline (`0x679fb0` branch 3) — auto-propelled at `[min_vel, max_vel]`.
    RidingStraight = 3,
    /// Post-rail exit / abort cooldowns (`0x67f520` / `0x67f8c0`).
    ExitCooldown4 = 4,
    ExitCooldown5 = 5,
    ExitCooldown6 = 6,
}

/// World gravity constant matching `GoPlayKart::ctor` (`0x6748a7`: `0xc26b3334 = -58.8 m/s^2`).
pub const WORLD_GRAVITY_Z: f32 = -58.8;
/// Nominal 1g tire load acceleration matching `_DAT_009c3e88 = 9.8f`.
const TIRE_GRAVITY: f32 = 9.8;
/// Max fixed physics substep in milliseconds (`FUN_00675330` line 1545).
const MAX_SUBSTEP_MS: u32 = 2;

/// Discrete logical driving key matching `0x836c50` (`0=Left, 1=Right, 2=Accel, 3=Brake, 4=Shift`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KartKey {
    Left = 0,
    Right = 1,
    Accel = 2,
    Brake = 3,
    Shift = 4,
}

/// Chronological press/release transition matching `0x5aa680` DirectInput `GetDeviceData` FIFO -> `0x836ba0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KartKeyEvent {
    pub key: KartKey,
    pub down: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct KartInput {
    /// Forward throttle `[0.0, 1.0]`.
    pub throttle: f32,
    /// Brake / reverse `[0.0, 1.0]`.
    pub brake: f32,
    /// Steering input `[-1.0, 1.0]` (`-1.0` = turn left, `+1.0` = turn right).
    pub steer: f32,
    /// Optional raw discrete Left/Right key states so `process_key_edges` mirrors `0x836c50`
    /// verbatim (releasing one arrow while the opposite arrow + Shift stay held still triggers `driftKey(0)`).
    pub left_down: Option<bool>,
    pub right_down: Option<bool>,
    /// Drift / Shift key held.
    pub drift: bool,
    /// Booster / Ctrl / Space trigger requested.
    pub trigger_booster: bool,
}

/// Per-slot N2O booster type matching `SpeedTeamGameStage` (`0x47a1b0` + `0x805877`):
/// `Normal` (`item_id = 6`) = Red N2O bottle; `Team` (`item_id = 14 / 0x0e`) = Blue Team Booster
/// upgraded when the shared Team Booster Gauge hits 100%!
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum N2oSlotKind {
    #[default]
    Empty = 0,
    Normal = 1,
    Team = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BoostKind {
    #[default]
    None = 0,
    Normal = 1,
    Team = 2,
    Mini = 3,
    Animal = 4,
    /// `BSx.y` green boost pad / speed-boosting tunnel (`0x6791c0`).
    BoostPad = 5,
    /// `JMx.y` / `JMx.y/z.w` jump coil / jump pad (`0x679400`).
    JumpPad = 6,
    /// Countdown-1 -> GO launch boost (`0x493700`).
    Start = 7,
    /// `DJx/y/z` directional jump pad (`0x679400`).
    DirectionalJump = 9,
    /// `MZ s x,y,z` moving/launch zone (`0x678fd0`).
    MovingZone = 10,
    /// `DJx/y/z/twist` twist jump pad (`0x679400`).
    TwistJump = 11,
}

impl BoostKind {
    /// Returns true for track-zone booster states (`0x493780`: `5, 6, 9, 10, 11`).
    #[inline]
    pub fn is_zone_boost(self) -> bool {
        matches!(
            self,
            Self::BoostPad
                | Self::JumpPad
                | Self::DirectionalJump
                | Self::MovingZone
                | Self::TwistJump
        )
    }

    /// Returns true for track-pad / launch-boost states that are NOT cancelled when the player
    /// releases Forward (`0x67e7e1` / `0x493750`).
    #[inline]
    pub fn is_sticky(self) -> bool {
        self.is_zone_boost() || matches!(self, Self::Start)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SurfaceState {
    #[default]
    Asphalt = 0,
    Dirt = 1,
    Slip = 2,
}

#[derive(Debug, Clone)]
pub struct GoPlayKart {
    pub spec: KartPhysSpec,
    pub pos: Vec3,
    pub rot: Mat3,
    pub quat: Quat,
    pub vel: Vec3,
    pub ang_vel: Vec3,

    // Body axes & projected velocities (`0x676190`)
    /// `rot.col0` (`+left` in right-handed Z-up when `col1 = -forward`, `col2 = up`).
    pub right: Vec3,
    /// `-rot.col1` (world forward travel heading of nose).
    pub forward: Vec3,
    /// `rot.col2` (chassis up).
    pub up: Vec3,
    pub v_fwd: f32,
    /// Lateral velocity along `rot.col0` (`0x6d4`).
    pub v_right: f32,
    pub v_up: f32,
    pub speed_ms: f32,
    pub speed_kmh: f32,

    // Geometry / suspension (`0x674d30`, `0x6743f0`)
    pub half_width: f32,
    pub half_length: f32,
    pub wheel_rest_len: f32,
    pub spring_k: f32,
    pub rebound_damp: f32,
    pub inv_inertia: Vec3,
    pub wheel_contact: [bool; 4],
    pub wheel_comp: [f32; 4],
    pub wheel_delta: [f32; 4],
    pub wheel_normal: [Vec3; 4],
    pub wheel_visual_offset: [f32; 4],
    pub contact_normal_sum: Vec3,
    pub on_ground: bool,
    pub was_on_ground: bool,
    pub airborne_ms: u32,
    pub ground_surface: SurfaceKind,
    /// UV-derived boost/jump pad forward direction (`this + 0x124..0x12c` in `0x676480`).
    pub ground_pad_dir: Vec3,
    pub ground_tag: String,
    pub surface_state: SurfaceState,
    /// Active `MR` magnetic road adhesion flag (`this + 0x9d4` / `in_ECX[0x275]` in `0x680d30`).
    pub is_magnetic_road: bool,
    /// Active gravity vector (`this + 0x470..0x478`); `(0, 0, -58.8)` normally, or `-58.8 * surface_normal` on `MR`.
    pub gravity_vec: Vec3,

    // High-speed transport belt / rail state (`0x67f420`, `0x67f5f0`, `0x679d50`, `0x679fb0`, `0x67cb00`)
    /// Current rail state (`this + 0x144`).
    pub rail_state: RailState,
    /// Active rail profile copied from `<road rail="...">` / `track/common/rail.xml` (`this + 0x794..0x7ac`).
    pub rail_spec: RailSpec,
    /// Pulsed on the substep where the kart latches onto a rail (`PendingLatch -> RidingDrift`).
    pub rail_latched_last_step: bool,
    /// Set if the kart loses the rail spline for `> 0.5 s` (`this + 0x47c` in `0x679d50` / `0x67f8c0`).
    pub rail_reset_requested: bool,
    rail_target_pos: Vec3,
    rail_basis: Mat3,
    rail_local_rot: Mat3,
    rail_latch_timeout_s: f32,
    rail_latch_delay_s: f32,
    rail_drift_min_s: f32,
    rail_drift_hold_s: f32,
    rail_exit_cooldown_s: f32,
    rail_offtrack_s: f32,
    rail_jump_offset: f32,
    rail_jump_vel: f32,
    rail_jump_hold_s: f32,

    // Steering, drift & booster state (`0x6773b0`, `0x67e730`, `0x67e980`, `0x67ea60`)
    /// Speed-attenuated steering angle (`this + 0x698`, radians).
    pub steer_angle: f32,
    /// Previous substep steering angle for throttle-held clamp (`this + 0x69c`).
    pub prev_steer_angle: f32,
    /// Unattenuated raw steering angle (`steer * base_steer_deg * pi/180`, radians).
    pub raw_steer_rad: f32,
    pub brake_hold_s: f32,
    /// Shift drift key latched (`this + 0x6e0`).
    pub is_drifting: bool,
    /// High-slip post-Shift drift slide flag (`this + 0x6e8`); activates `drift_escape_force`!
    pub drift_entry_flag: bool,
    /// Initial `drift_trigger_time` (`0.20 s`) rear-kick phase (`this + 0x6e9`).
    pub drift_triggering: bool,
    /// Countdown for `drift_triggering` (`this + 0x6ec`).
    pub drift_trigger_timer_s: f32,
    /// Grace window (`2 * drift_trigger_time = 0.40 s`) keeping drift slip active after Shift press (`this + 0x6e4`).
    pub drift_release_grace_s: f32,
    /// True when the current drift is eligible to arm the `0.5 s` `小喷` window upon clean exit (`this + 0x70c`).
    pub mini_boost_armed: bool,
    /// Remaining `0.5 s` window to tap Forward/W for `小喷` mini-boost (`this + 0x708`).
    pub mini_boost_window_s: f32,
    /// Remaining duration of active `小喷` mini-boost (`this + 0x704`).
    pub mini_boost_active_s: f32,
    /// True while actively charging pending N2O drift gauge (`this + 0x6f4`).
    pub drift_charging: bool,
    pub drift_slip_angle: f32,
    pub drift_dir: f32,
    pub drift_grip_blend: f32,
    pub drift_rear_slip: f32,
    /// Motorbike / `use_drift_slip` lean accumulator (`this + 0x458`, ramps `±0.002` up to `0.66`).
    pub drift_lean_accum: f32,
    /// Binary-exact tire skid-mark state (`in_ECX[0x4e]`): true while grounded and in drift/grace/slide;
    /// transitions `true -> false` at the exact instant of `断胎` (tire-track break).
    pub tire_marks_active: bool,
    /// Committed N2O gauge `[0, drift_max_gauge]` (`this + 0x6f0`).
    pub drift_gauge: f32,
    /// Live unbanked red/amber N2O gauge accumulated during the current drift (`this + 0x6fc`).
    /// Commits to `drift_gauge` on clean drift exit; wiped to 0 on wall crash!
    pub drift_gauge_pending: f32,
    /// Elapsed seconds in current drift charge (`this + 0x6f8`).
    pub drift_charge_time_s: f32,
    /// Last committed drift gauge delta (`this + 0x700`) for UI flash feedback.
    pub last_drift_gauge_commit: f32,
    /// Unconsumed committed drift gauge delta (`this + 0x700`) fed to `SpeedTeamGameStage`
    /// (`0x675300` -> `GameTeamBoosterRequestAddGaugePacket`).
    pub team_gauge_delta: f32,
    pub n2o_stock: u8,
    pub max_n2o_stock: u8,
    /// Per-slot N2O bottle types (`Empty`, `Normal` red, `Team` blue), FIFO-ordered.
    pub n2o_slots: [N2oSlotKind; 3],
    pub boost_kind: BoostKind,
    pub boost_timer_ms: u32,
    /// SR/Z7/HT/X9 booster transformation progress (`0.0 = Closed`, `0..1 = Opening/Closing`,
    /// `1.0 = Transformed (KartModel +0x2b8 == 2)`). Exact `0x676cc3` / `0x721c47` / `0x8b4e00`:
    /// while opening, thrust is `1.50x`; once `>= 1.0`, thrust shifts to `spec.trans_accel_factor`
    /// (`变身二段加速`) for `Normal`, `Team`, and `Animal` boosters!
    pub transform_progress: f32,
    /// Transform opening/closing duration in ms (matches `kart/*/f01.1s`, default `666.0` ms).
    pub transform_duration_ms: f32,
    /// Monotonically incremented whenever a new non-`None` boost begins (`FUN_0067ea60`),
    /// allowing `GoPlayKart::updateSound` (`0x006802c0`) to distinguish fresh boost activations
    /// from an ongoing boost without fire-and-forget SFX leaks.
    pub boost_generation: u32,
    pub hit_wall_last_step: bool,
    pub wall_impact_speed: f32,
    pub mini_boost_triggered_last_step: bool,
    pub n2o_bottle_gained_last_step: bool,
    /// True only on the step where `Ctrl` / `trigger_booster` actually consumed & activated N2O.
    pub n2o_activated_last_step: bool,
    /// Pulsed when a `BS` green boost pad / speed tunnel or `MZ` moving zone triggers `boosterZone.ogg` (`0x6791c0` / `0x678fd0`).
    pub boost_zone_triggered_last_step: bool,
    /// Pulsed when a `JM` jump coil or `DJ` directional jump pad triggers `boosterJumpZone.ogg` (`0x679400`).
    pub jump_zone_triggered_last_step: bool,
    /// Control-lock flag matching `GoKart+0x142` (`FUN_00493450`): when true (after crossing
    /// finish line), throttle/steer/drift are ignored and `FUN_00676c40` engages smooth
    /// coast-braking inertia (`base_drive_drag`) down to a gradual halt.
    pub is_locked: bool,
    pub sim_time_ms: u64,

    // Visual animation telemetry for 3D kart / wheels / seated character / exhaust effects
    pub wheel_spin_rad: f32,
    /// Visual front-wheel / steering-wheel angle (`steer_angle * -3.0` per `0x675330:1686`).
    pub visual_steer_rad: f32,
    pub visual_body_roll_rad: f32,
    pub visual_body_pitch_rad: f32,
    pub drift_slip_ratio: f32,
    pub is_sliding_visually: bool,

    // Sign multiplier matching right-handed Z-up `ToDummy` frame so input.steer=-1 turns left (+col0).
    steer_handedness: f32,
    prev_throttle_pressed: bool,
    prev_drift_pressed: bool,
    prev_brake_pressed: bool,
    prev_left_pressed: bool,
    prev_right_pressed: bool,
    prev_steer_sign: i8,
    prev_active_drift_cmd: bool,
    /// One-substep rising edge of Forward/Accel (`this + 0x4b0`, set in `0x67e753`, cleared in `0x67c844`).
    /// Drives Dirt/Slip auto-mini-boost (`0x6776c9`) and Ice mini-boost traction align (`0x67c741`).
    accel_just_pressed: bool,
    /// Simulation timestamp of the last active drift substep (`this + 0x45c`) for bike grip roll (`0x6784d2`).
    last_drift_sim_ms: u64,
    force_accum: Vec3,
    torque_accum: Vec3,
    external_force: Vec3,
    external_torque: Vec3,
    pad_cooldown_s: f32,
    dirt_release_grace_s: f32,
    last_ground_tri: usize,
    pub last_ground_is_wall: bool,
    floor_scratch: Vec<usize>,
    wall_scratch: Vec<usize>,
    ray_scratch: Vec<usize>,
    floor_hits_scratch: Vec<ObbContact>,
    wall_hits_scratch: Vec<ObbContact>,
}

impl GoPlayKart {
    /// Creates a new `GoPlayKart` with KartRider's default chassis box and applies `spec`.
    pub fn new(spec: KartPhysSpec) -> Self {
        let mut kart = Self {
            spec,
            pos: Vec3::ZERO,
            rot: Mat3::IDENTITY,
            quat: Quat::IDENTITY,
            vel: Vec3::ZERO,
            ang_vel: Vec3::ZERO,
            right: Vec3::X,
            forward: -Vec3::Y,
            up: Vec3::Z,
            v_fwd: 0.0,
            v_right: 0.0,
            v_up: 0.0,
            speed_ms: 0.0,
            speed_kmh: 0.0,
            // Typical `ReKart` bbox halves (`0x674d30`: max_w <= 0.98, half_len ~ 1.05, wheel_rest = 0.5).
            half_width: 0.90,
            half_length: 1.05,
            wheel_rest_len: 0.5,
            spring_k: 0.0,
            rebound_damp: 0.0,
            inv_inertia: Vec3::ZERO,
            wheel_contact: [false; 4],
            wheel_comp: [0.5; 4],
            wheel_delta: [0.0; 4],
            wheel_normal: [Vec3::Z; 4],
            wheel_visual_offset: [0.0; 4],
            contact_normal_sum: Vec3::ZERO,
            on_ground: false,
            was_on_ground: false,
            airborne_ms: 0,
            ground_surface: SurfaceKind::Road,
            ground_pad_dir: Vec3::ZERO,
            ground_tag: String::new(),
            surface_state: SurfaceState::Asphalt,
            is_magnetic_road: false,
            gravity_vec: Vec3::new(0.0, 0.0, WORLD_GRAVITY_Z),
            rail_state: RailState::None,
            rail_spec: RailSpec::default(),
            rail_latched_last_step: false,
            rail_reset_requested: false,
            rail_target_pos: Vec3::ZERO,
            rail_basis: Mat3::IDENTITY,
            rail_local_rot: Mat3::IDENTITY,
            rail_latch_timeout_s: 0.0,
            rail_latch_delay_s: 0.0,
            rail_drift_min_s: 0.0,
            rail_drift_hold_s: 0.0,
            rail_exit_cooldown_s: 0.0,
            rail_offtrack_s: 0.0,
            rail_jump_offset: 0.0,
            rail_jump_vel: 0.0,
            rail_jump_hold_s: 0.0,
            steer_angle: 0.0,
            prev_steer_angle: 0.0,
            raw_steer_rad: 0.0,
            brake_hold_s: 0.0,
            is_drifting: false,
            drift_entry_flag: false,
            drift_triggering: false,
            drift_trigger_timer_s: 0.0,
            drift_release_grace_s: 0.0,
            mini_boost_armed: false,
            mini_boost_window_s: 0.0,
            mini_boost_active_s: 0.0,
            drift_charging: false,
            drift_slip_angle: 0.0,
            drift_dir: 0.0,
            drift_grip_blend: 0.0,
            drift_rear_slip: 0.0,
            drift_lean_accum: 0.0,
            tire_marks_active: false,
            drift_gauge: 0.0,
            drift_gauge_pending: 0.0,
            drift_charge_time_s: 0.0,
            last_drift_gauge_commit: 0.0,
            team_gauge_delta: 0.0,
            n2o_stock: 0,
            max_n2o_stock: spec.speed_slots.max(1).min(3),
            n2o_slots: [N2oSlotKind::Empty; 3],
            boost_kind: BoostKind::None,
            boost_timer_ms: 0,
            transform_progress: 0.0,
            transform_duration_ms: 666.0,
            boost_generation: 0,
            hit_wall_last_step: false,
            wall_impact_speed: 0.0,
            mini_boost_triggered_last_step: false,
            n2o_bottle_gained_last_step: false,
            n2o_activated_last_step: false,
            boost_zone_triggered_last_step: false,
            jump_zone_triggered_last_step: false,
            is_locked: false,
            sim_time_ms: 0,
            wheel_spin_rad: 0.0,
            visual_steer_rad: 0.0,
            visual_body_roll_rad: 0.0,
            visual_body_pitch_rad: 0.0,
            drift_slip_ratio: 0.0,
            is_sliding_visually: false,
            steer_handedness: -1.0,
            prev_throttle_pressed: false,
            prev_drift_pressed: false,
            prev_brake_pressed: false,
            prev_left_pressed: false,
            prev_right_pressed: false,
            prev_steer_sign: 0,
            prev_active_drift_cmd: false,
            accel_just_pressed: false,
            last_drift_sim_ms: 0,
            force_accum: Vec3::ZERO,
            torque_accum: Vec3::ZERO,
            external_force: Vec3::ZERO,
            external_torque: Vec3::ZERO,
            pad_cooldown_s: 0.0,
            dirt_release_grace_s: 0.0,
            last_ground_tri: usize::MAX,
            last_ground_is_wall: false,
            floor_scratch: Vec::with_capacity(64),
            wall_scratch: Vec::with_capacity(64),
            ray_scratch: Vec::with_capacity(64),
            floor_hits_scratch: Vec::with_capacity(32),
            wall_hits_scratch: Vec::with_capacity(32),
        };
        kart.apply_spec(spec);
        kart.update_axes_and_local_vel();
        kart
    }

    /// Recomputes derived suspension and inertia constants matching `0x674f40`.
    pub fn apply_spec(&mut self, spec: KartPhysSpec) {
        self.spec = spec;
        self.max_n2o_stock = spec.speed_slots.max(1);
        let g = WORLD_GRAVITY_Z.abs();
        self.spring_k = spec.mass * g * 0.5;
        self.rebound_damp = self.spring_k * 0.2;
        let inv_i = 12.0 / spec.mass;
        self.inv_inertia = Vec3::splat(inv_i);
    }

    /// Sets kart chassis half-extents from a `ReKart` bounding box (`0x674d30`).
    pub fn set_chassis_extents(&mut self, half_width: f32, half_length: f32) {
        self.half_width = half_width.clamp(0.4, 0.98);
        self.half_length = half_length.clamp(0.5, 2.0);
    }

    /// Places the kart at a track `ToDummy` starting pose and snaps suspension onto the road below.
    pub fn spawn_at(&mut self, start: &StartPose, track: Option<&TrackCollisionWorld>) {
        self.pos = start.pos;
        // `GoPlayKart` stores `rot.col0 = geometric_left`, `rot.col1 = -forward`, `rot.col2 = up`
        // (`0x676190`), preserving right-handed `det = +1` while `forward = start.forward`.
        let fwd = start.forward.normalize_or_zero();
        let up = start.up.normalize_or_zero();
        let right_geo = start.right.normalize_or_zero();
        let left_geo = if right_geo.length_squared() >= 0.5 {
            -right_geo
        } else {
            up.cross(fwd).normalize_or_zero()
        };
        let mut rot = Mat3::from_cols(left_geo, -fwd, up);
        if rot.x_axis.length_squared() < 0.5
            || rot.y_axis.length_squared() < 0.5
            || rot.z_axis.length_squared() < 0.5
        {
            rot = Mat3::IDENTITY;
        }
        // Positive `input.steer` (+1 = right) must yield negative `steer_left` (turns right around +Z).
        let geometric_right = (-rot.y_axis).cross(rot.z_axis);
        self.steer_handedness = if geometric_right.dot(rot.x_axis) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        self.rot = rot;
        self.quat = Quat::from_mat3(&rot).normalize();
        self.vel = Vec3::ZERO;
        self.ang_vel = Vec3::ZERO;
        self.steer_angle = 0.0;
        self.prev_steer_angle = 0.0;
        self.raw_steer_rad = 0.0;
        self.is_drifting = false;
        self.drift_entry_flag = false;
        self.drift_triggering = false;
        self.drift_trigger_timer_s = 0.0;
        self.drift_release_grace_s = 0.0;
        self.mini_boost_armed = false;
        self.mini_boost_window_s = 0.0;
        self.mini_boost_active_s = 0.0;
        self.drift_charging = false;
        self.drift_charge_time_s = 0.0;
        self.drift_gauge = 0.0;
        self.drift_gauge_pending = 0.0;
        self.last_drift_gauge_commit = 0.0;
        self.team_gauge_delta = 0.0;
        self.boost_kind = BoostKind::None;
        self.boost_timer_ms = 0;
        self.transform_progress = 0.0;
        self.accel_just_pressed = false;
        self.last_drift_sim_ms = 0;
        self.is_locked = false;
        self.prev_throttle_pressed = false;
        self.prev_drift_pressed = false;
        self.prev_brake_pressed = false;
        self.prev_left_pressed = false;
        self.prev_right_pressed = false;
        self.prev_steer_sign = 0;
        self.prev_active_drift_cmd = false;
        self.visual_steer_rad = 0.0;
        self.visual_body_roll_rad = 0.0;
        self.visual_body_pitch_rad = 0.0;
        self.drift_slip_ratio = 0.0;
        self.is_sliding_visually = false;
        self.wheel_normal = [Vec3::Z; 4];
        self.airborne_ms = 0;
        self.drift_grip_blend = 0.0;
        self.drift_rear_slip = 0.0;
        self.dirt_release_grace_s = 0.0;
        self.drift_lean_accum = 0.0;
        self.tire_marks_active = false;
        self.last_ground_tri = usize::MAX;
        self.last_ground_is_wall = false;
        self.ground_surface = SurfaceKind::Road;
        self.ground_pad_dir = Vec3::ZERO;
        self.ground_tag.clear();
        self.is_magnetic_road = false;
        self.gravity_vec = Vec3::new(0.0, 0.0, WORLD_GRAVITY_Z);
        self.clear_rail_state();
        self.pad_cooldown_s = 0.0;
        self.boost_zone_triggered_last_step = false;
        self.jump_zone_triggered_last_step = false;
        self.n2o_activated_last_step = false;

        if let Some(world) = track
            && let Some(hit) = world.raycast_track_fast(
                start.pos + rot.z_axis * 4.0,
                -rot.z_axis * 10.0,
                false,
                &mut self.ray_scratch,
            )
        {
            self.pos = hit.point;
        }
        self.update_axes_and_local_vel();
    }

    /// Synchronizes `n2o_slots` count with `n2o_stock` (handles tests or callers that mutate `n2o_stock`).
    fn sync_n2o_slots_from_stock(&mut self) {
        let cap = (self.max_n2o_stock as usize).min(3);
        let cur = self.n2o_slots[..cap]
            .iter()
            .filter(|&&s| s != N2oSlotKind::Empty)
            .count();
        let target = (self.n2o_stock as usize).min(cap);
        if target > cur {
            let mut need = target - cur;
            for s in &mut self.n2o_slots[..cap] {
                if *s == N2oSlotKind::Empty {
                    *s = N2oSlotKind::Normal;
                    need -= 1;
                    if need == 0 {
                        break;
                    }
                }
            }
        } else if target < cur {
            for idx in (target..cap).rev() {
                self.n2o_slots[idx] = N2oSlotKind::Empty;
            }
        }
        self.n2o_stock = self.n2o_slots[..cap]
            .iter()
            .filter(|&&s| s != N2oSlotKind::Empty)
            .count() as u8;
    }

    /// Appends one N2O bottle (`Normal` or `Team`) into the first free slot (`<= max_n2o_stock`).
    pub fn push_n2o_bottle(&mut self, kind: N2oSlotKind) -> bool {
        self.sync_n2o_slots_from_stock();
        let cap = (self.max_n2o_stock as usize).min(3);
        let mut inserted = false;
        for slot in &mut self.n2o_slots[..cap] {
            if *slot == N2oSlotKind::Empty {
                *slot = kind;
                inserted = true;
                break;
            }
        }
        if inserted {
            self.n2o_stock = self.n2o_slots[..cap]
                .iter()
                .filter(|&&s| s != N2oSlotKind::Empty)
                .count() as u8;
        }
        inserted
    }

    /// Consumes the front-most N2O bottle (FIFO shift) and returns its kind (`Normal` or `Team`).
    pub fn pop_n2o_bottle(&mut self) -> Option<N2oSlotKind> {
        self.sync_n2o_slots_from_stock();
        let cap = (self.max_n2o_stock as usize).min(3);
        if cap == 0 || self.n2o_slots[0] == N2oSlotKind::Empty {
            return None;
        }
        let kind = self.n2o_slots[0];
        for i in 0..(cap - 1) {
            self.n2o_slots[i] = self.n2o_slots[i + 1];
        }
        self.n2o_slots[cap - 1] = N2oSlotKind::Empty;
        self.n2o_stock = self.n2o_slots[..cap]
            .iter()
            .filter(|&&s| s != N2oSlotKind::Empty)
            .count() as u8;
        Some(kind)
    }

    /// Exact port of `SpeedTeamGameStage` `0x47a1b0`: upgrades every held `Normal` (Red) N2O bottle
    /// in the player's slots into a `Team` (Blue) Booster (`item_id = 0x0e`).
    pub fn convert_all_n2o_to_team(&mut self) -> bool {
        self.sync_n2o_slots_from_stock();
        let cap = (self.max_n2o_stock as usize).min(3);
        let mut upgraded = false;
        for slot in &mut self.n2o_slots[..cap] {
            if *slot == N2oSlotKind::Normal {
                *slot = N2oSlotKind::Team;
                upgraded = true;
            }
        }
        upgraded
    }

    /// Exact port of `GoPlayKart::consumeTeamGaugeDelta` (`0x675300`): returns and clears `+0x700`.
    pub fn consume_team_gauge_delta(&mut self) -> f32 {
        let d = self.team_gauge_delta;
        self.team_gauge_delta = 0.0;
        if d.is_finite() && d > 0.0 { d } else { 0.0 }
    }

    /// Returns count of held Blue Team Boosters.
    pub fn team_n2o_count(&self) -> u8 {
        let cap = (self.max_n2o_stock as usize).min(3);
        self.n2o_slots[..cap]
            .iter()
            .filter(|&&s| s == N2oSlotKind::Team)
            .count() as u8
    }

    /// Triggers a booster of `kind` for `duration_ms` (`FUN_0067ea60`).
    pub fn trigger_boost(&mut self, duration_ms: u32, kind: BoostKind) {
        if kind != BoostKind::None && (duration_ms > 0 || kind == BoostKind::Mini) {
            self.boost_generation = self.boost_generation.wrapping_add(1).max(1);
        }
        if kind == BoostKind::Mini && duration_ms > 0 && self.mini_boost_active_s <= 0.0 {
            self.mini_boost_active_s = duration_ms as f32 * 0.001;
        } else if kind == BoostKind::None {
            self.mini_boost_active_s = 0.0;
        }
        self.boost_timer_ms = duration_ms;
        self.boost_kind = kind;
    }

    /// Exact `SpeedGameStage`/`SpeedTeamGameStage`/`ItemGameStage` N2O activation gate
    /// (`0x591204`, `0x8057e3`, `0x621cc0`, `0x67eaef`):
    /// requires unlocked kart, forward throttle held (`0x4937d0`), and no player/zone boost
    /// already active (`!0x4936d0 && !0x493750`).
    #[inline]
    pub fn can_activate_n2o(&self, throttle: f32) -> bool {
        !self.is_locked && throttle > 0.0 && !self.is_boosting()
    }

    /// Evaluates whether N2O / Item Booster activation will be legal AFTER replaying same-frame
    /// discrete key events (e.g. `Accel(false) -> Accel(true) + Ctrl` for `断小喷接气` / `断气接气`).
    #[inline]
    pub fn can_activate_n2o_after_events(
        &self,
        final_throttle: f32,
        events: &[KartKeyEvent],
    ) -> bool {
        if self.is_locked || final_throttle <= 0.0 {
            return false;
        }
        let mut boosting = self.is_boosting();
        let mut sticky = self.boost_kind.is_sticky();
        let mut mini_win = self.mini_boost_window_s > 0.0;
        let mut prev_accel = self.prev_throttle_pressed;
        for &ev in events {
            if ev.key == KartKey::Accel && ev.down != prev_accel {
                prev_accel = ev.down;
                if ev.down {
                    if mini_win {
                        mini_win = false;
                        boosting = true;
                        sticky = false;
                    }
                } else if boosting && !sticky {
                    boosting = false;
                }
            }
        }
        !boosting
    }

    /// Returns true when a transform-booster kart (`use_transform_booster == true`) has completed
    /// its opening animation (`KartModel +0x2b8 == 2`) and is delivering Stage-2 `trans_accel_factor`.
    #[inline]
    pub fn is_transformed(&self) -> bool {
        self.spec.use_transform_booster && self.transform_progress >= 1.0
    }

    /// Exact `0x676cc3..0x676f0a` & `0x67a216..0x67a3a0` engine thrust multiplier:
    /// - Transform karts (`use_transform_booster`) on `Normal`, `Team` (`蓝气`), or `Animal` boost:
    ///   Stage 1 (`Opening`, `transform_progress < 1.0`) uses `1.50x` (`+0x9d0`);
    ///   Stage 2 (`Transformed`, `transform_progress >= 1.0`) shifts up to `trans_accel_factor` (`变身二段加速`)!
    /// - Non-transform karts use `normal_booster_factor` / `team_booster_factor` (`1.50x`).
    /// - `Mini` (`小喷`) uses `1.50x` (`+0x9d0`).
    #[inline]
    pub fn current_boost_accel_mul(&self) -> f32 {
        match self.boost_kind {
            BoostKind::Normal | BoostKind::Team | BoostKind::Animal => {
                if self.spec.use_transform_booster {
                    if self.transform_progress >= 1.0 {
                        self.spec.trans_accel_factor
                    } else {
                        1.50
                    }
                } else {
                    match self.boost_kind {
                        BoostKind::Team => self.spec.team_booster_factor,
                        _ => self.spec.normal_booster_factor,
                    }
                }
            }
            BoostKind::Mini => 1.50, // Exact `0x674ace`: `this + 0x9d0 = 0x3fc00000` (1.50)
            BoostKind::Start => 1.0, // already uses `start_forward_accel` (`>= 1.55x` launch surge)
            BoostKind::BoostPad
            | BoostKind::JumpPad
            | BoostKind::DirectionalJump
            | BoostKind::MovingZone
            | BoostKind::TwistJump
            | BoostKind::None => 1.0,
        }
    }

    /// Returns whether any booster (`Normal`, `Team`, `Mini`, `Start`, `BoostPad`, `JumpPad`, `DirectionalJump`, `MovingZone`, `TwistJump`, `Animal`) is active.
    #[inline]
    pub fn is_boosting(&self) -> bool {
        self.boost_kind != BoostKind::None
            && (self.boost_timer_ms > 0 || self.mini_boost_active_s > 0.0)
    }

    /// Returns true when the kart is backing up or holding Reverse/Brake at near-zero forward speed,
    /// triggering the character look-back animation (`character/common` reverse glance).
    #[inline]
    pub fn is_reversing(&self, input_brake: f32) -> bool {
        self.v_fwd < -0.5 || (input_brake > 0.5 && self.v_fwd < 0.5)
    }

    /// Applies a single discrete press/release transition matching `0x836c50` verbatim:
    /// `steerKey` (`0x67e5c0`), `accelKey` (`0x67e730`), `brakeKey` (`0x67e860`), `driftKey` (`0x67e980`).
    fn apply_drift_key(&mut self, pressed: bool) {
        if pressed {
            // Pressing Shift + Steer enters drift ONLY when `drift_release_grace_s <= 0.0` (`0x67e994`)!
            if self.drift_release_grace_s <= 0.0 {
                self.is_drifting = true;
                self.drift_triggering = true;
                self.mini_boost_armed = self.v_fwd > 0.0;
            }
        } else {
            if self.surface_state == SurfaceState::Dirt
                && self.is_drifting
                && self.dirt_release_grace_s <= 0.0
            {
                let ratio = self.speed_ms / 120.0;
                self.dirt_release_grace_s = 10.0 * ratio * ratio;
            }
            self.is_drifting = false;
        }
    }

    fn apply_accel_key(&mut self, down: bool) {
        if down {
            // Exact `0x67e753`: mark single-substep Accel rising edge (`this + 0x4b0 = 1`)
            // for Dirt/Slip auto-mini-boost (`0x6776c9`) and Ice traction alignment (`0x67c741`).
            self.accel_just_pressed = true;
            if self.mini_boost_window_s > 0.0 {
                // Authentic KartRider `小喷` (tap Up/W inside the 0.5s post-drift window, `0x67e75d`)!
                // Exact `0x67e78a`: `trigger_boost(0, 3)` — `mini_boost_active_s = 0.5` is the sole timer.
                self.mini_boost_window_s = 0.0;
                self.mini_boost_active_s = 0.5;
                self.trigger_boost(0, BoostKind::Mini);
                self.mini_boost_triggered_last_step = true;
            }
        } else {
            // Exact `0x67e7e1` / `0x493750`: releasing Forward immediately cancels ALL non-sticky
            // boosters (`Normal`, `Team`, `Mini`, `Animal`), while keeping `Start` & `BoostPad`.
            if self.boost_kind != BoostKind::None && !self.boost_kind.is_sticky() {
                self.mini_boost_active_s = 0.0;
                self.trigger_boost(0, BoostKind::None);
            }
        }
    }

    /// Replays one discrete `KartKeyEvent` onto `(live_input, prev_*)` in exact `0x836c50` order.
    fn apply_key_event(&mut self, ev: KartKeyEvent, live: &mut KartInput) {
        if self.is_locked {
            return;
        }
        match ev.key {
            KartKey::Left => {
                self.prev_left_pressed = ev.down;
                live.left_down = Some(ev.down);
                if ev.down {
                    live.steer = -1.0;
                } else if live.steer < -0.1 {
                    // `0x836c9f`: releasing Left while steering Left drops steer to neutral (`0.0`),
                    // clearing stale high-speed `prev_steer_angle` (`0x67758c`) even on `<16 ms` re-taps!
                    live.steer = 0.0;
                    self.prev_steer_angle = 0.0;
                }
                // `0x836cf3`: fall-through Shift+Steer drift coupling!
                if ev.down {
                    if live.drift && live.steer.abs() > 0.1 {
                        self.apply_drift_key(true);
                    }
                } else {
                    self.apply_drift_key(false);
                }
            }
            KartKey::Right => {
                self.prev_right_pressed = ev.down;
                live.right_down = Some(ev.down);
                if ev.down {
                    live.steer = 1.0;
                } else if live.steer > 0.1 {
                    // `0x836cba`: releasing Right while steering Right drops steer to neutral (`0.0`),
                    // clearing stale high-speed `prev_steer_angle` (`0x67758c`) even on `<16 ms` re-taps!
                    live.steer = 0.0;
                    self.prev_steer_angle = 0.0;
                }
                // `0x836cf3`: fall-through Shift+Steer drift coupling!
                if ev.down {
                    if live.drift && live.steer.abs() > 0.1 {
                        self.apply_drift_key(true);
                    }
                } else {
                    self.apply_drift_key(false);
                }
            }
            KartKey::Shift => {
                live.drift = ev.down;
                self.prev_drift_pressed = ev.down;
                if ev.down {
                    if live.steer.abs() > 0.1 {
                        self.apply_drift_key(true);
                    }
                } else {
                    self.apply_drift_key(false);
                }
            }
            KartKey::Accel => {
                live.throttle = if ev.down { 1.0 } else { 0.0 };
                if ev.down != self.prev_throttle_pressed {
                    self.apply_accel_key(ev.down);
                    self.prev_throttle_pressed = ev.down;
                }
            }
            KartKey::Brake => {
                live.brake = if ev.down { 1.0 } else { 0.0 };
                self.prev_brake_pressed = ev.down;
            }
        }
        let steer_sign: i8 = if live.steer > 0.1 {
            1
        } else if live.steer < -0.1 {
            -1
        } else {
            0
        };
        self.prev_steer_sign = steer_sign;
        self.prev_active_drift_cmd = live.drift && steer_sign != 0;
    }

    /// Applies edge-triggered key transitions matching `0x836c50` / `0x836cf3` (input-to-kart bridge),
    /// `0x67e730` (`accelKey`), `0x67e860` (`brakeKey`), and `0x67e980` (`driftKey`).
    fn process_key_edges(&mut self, input: KartInput) {
        if self.is_locked {
            self.is_drifting = false;
            self.drift_entry_flag = false;
            self.drift_triggering = false;
            self.drift_trigger_timer_s = 0.0;
            self.drift_release_grace_s = 0.0;
            self.tire_marks_active = false;
            self.is_sliding_visually = false;
            self.prev_throttle_pressed = false;
            self.prev_drift_pressed = false;
            self.prev_brake_pressed = false;
            self.prev_left_pressed = false;
            self.prev_right_pressed = false;
            self.prev_steer_sign = 0;
            self.prev_active_drift_cmd = false;
            return;
        }
        let throttle_on = input.throttle > 0.5;
        let brake_on = input.brake > 0.5;
        let drift_on = input.drift;
        let steer_sign: i8 = if input.steer > 0.1 {
            1
        } else if input.steer < -0.1 {
            -1
        } else {
            0
        };

        // `FUN_0067e730` (`accelKey`):
        if throttle_on != self.prev_throttle_pressed {
            self.apply_accel_key(throttle_on);
        }

        // Exact `0x836c50` / `0x836cf3` Shift+Steer coupling -> `FUN_0067e980` (`driftKey`):
        let active_drift_cmd = drift_on && steer_sign != 0;
        if let (Some(left_on), Some(right_on)) = (input.left_down, input.right_down) {
            let left_down_edge = left_on && !self.prev_left_pressed;
            let left_up_edge = !left_on && self.prev_left_pressed;
            let right_down_edge = right_on && !self.prev_right_pressed;
            let right_up_edge = !right_on && self.prev_right_pressed;
            let drift_down_edge = drift_on && !self.prev_drift_pressed;
            let drift_up_edge = !drift_on && self.prev_drift_pressed;

            // Releasing Shift or either steer arrow while Shift stays held fires `driftKey(0)` per `0x836d36`!
            if drift_up_edge || ((left_up_edge || right_up_edge) && drift_on) {
                self.apply_drift_key(false);
            }
            if (drift_down_edge || left_down_edge || right_down_edge)
                && drift_on
                && steer_sign != 0
            {
                self.apply_drift_key(true);
            }
            self.prev_left_pressed = left_on;
            self.prev_right_pressed = right_on;
        } else {
            let switched_dir_while_drifting =
                active_drift_cmd && self.prev_active_drift_cmd && steer_sign != self.prev_steer_sign;
            if (active_drift_cmd && !self.prev_active_drift_cmd) || switched_dir_while_drifting {
                self.apply_drift_key(true);
            } else if !active_drift_cmd && self.prev_active_drift_cmd {
                self.apply_drift_key(false);
            }
            self.prev_left_pressed = steer_sign < 0;
            self.prev_right_pressed = steer_sign > 0;
        }

        self.prev_throttle_pressed = throttle_on;
        self.prev_brake_pressed = brake_on;
        self.prev_drift_pressed = drift_on;
        self.prev_steer_sign = steer_sign;
        self.prev_active_drift_cmd = active_drift_cmd;
    }

    /// Steps physics forward by `dt_ms` using fixed `<= 2 ms` substeps (`FUN_00675330`).
    pub fn update(&mut self, dt_ms: u32, input: KartInput, track: &TrackCollisionWorld) {
        self.update_with_events_and_rail(dt_ms, input, &[], track, &NoRailSpline);
    }

    /// Steps physics forward by `dt_ms` while replaying chronological discrete key transitions
    /// (`0x5aa680` DirectInput FIFO -> `0x836ba0` -> `0x836c50`), preserving exact key order and
    /// ensuring rapid `<16 ms` taps (`小喷` Up tap, `点漂` Shift tap, `点拉` counter-steer tap)
    /// are never dropped or reordered within a frame!
    pub fn update_with_events(
        &mut self,
        dt_ms: u32,
        input: KartInput,
        events: &[KartKeyEvent],
        track: &TrackCollisionWorld,
    ) {
        self.update_with_events_and_rail(dt_ms, input, events, track, &NoRailSpline);
    }

    /// Returns true while the kart is actively riding a high-speed transport belt / rail (`rail_state == 2 | 3`).
    #[inline]
    pub fn is_on_rail(&self) -> bool {
        matches!(
            self.rail_state,
            RailState::RidingDrift | RailState::RidingStraight
        )
    }

    /// Returns true while drifting sideways on a transport rail and charging 2x N2O gauge.
    #[inline]
    pub fn is_rail_drifting(&self) -> bool {
        self.rail_state == RailState::RidingDrift && self.v_right.abs() >= self.v_fwd * 0.20
    }

    /// Resets all rail transport belt state cleanly (e.g. on respawn or race restart).
    pub fn clear_rail_state(&mut self) {
        self.rail_state = RailState::None;
        self.rail_spec = RailSpec::default();
        self.rail_latched_last_step = false;
        self.rail_reset_requested = false;
        self.rail_target_pos = Vec3::ZERO;
        self.rail_basis = Mat3::IDENTITY;
        self.rail_local_rot = Mat3::IDENTITY;
        self.rail_latch_timeout_s = 0.0;
        self.rail_latch_delay_s = 0.0;
        self.rail_drift_min_s = 0.0;
        self.rail_drift_hold_s = 0.0;
        self.rail_exit_cooldown_s = 0.0;
        self.rail_offtrack_s = 0.0;
        self.rail_jump_offset = 0.0;
        self.rail_jump_vel = 0.0;
        self.rail_jump_hold_s = 0.0;
    }

    /// Arms rail latch on `rail:in:next` (`FUN_0067f420`).
    pub fn enter_rail(&mut self) {
        if self.is_on_rail() {
            return;
        }
        self.rail_state = RailState::PendingLatch;
        self.rail_latch_delay_s = 0.01;
        let kmh = self.speed_ms * 3.6;
        let mut timeout = 1.618;
        if kmh < 100.0 {
            let diff = 100.0 - kmh;
            timeout += (diff * diff) / 1000.0;
        }
        self.rail_latch_timeout_s = timeout;
        self.rail_local_rot = Mat3::IDENTITY;
        self.rail_jump_offset = 0.0;
        self.rail_jump_vel = 0.0;
        self.rail_jump_hold_s = 0.0;
        self.rail_offtrack_s = 0.0;
    }

    /// Exits rail state (`FUN_0067f520`), banking any accumulated rail-drift N2O and applying
    /// KartRider's upward exit hop when leaving cleanly at the end of the belt.
    pub fn exit_rail(&mut self, apply_exit_pop: bool, target_state: RailState) {
        let was_riding = self.is_on_rail();
        if was_riding && apply_exit_pop {
            // Exact `0x67f549`: one-substep `600_000 N` along `+up` (`+12 m/s` at 100 kg / 2 ms)
            // applied dt-invariantly so high-FPS and 60-FPS exit trajectories match identically.
            let dv = (1200.0 / self.spec.mass.max(50.0)).min(14.0);
            self.vel += self.up * dv;
        }
        if self.rail_state != RailState::None {
            if self.rail_state == RailState::RidingDrift && self.drift_charging {
                self.mini_boost_window_s = self.mini_boost_window_s.max(0.5);
                self.commit_drift_gauge();
            }
            self.rail_exit_cooldown_s = match target_state {
                RailState::ExitCooldown6 => 0.1,
                RailState::ExitCooldown5 => 1.0,
                RailState::ExitCooldown4 => 0.2,
                _ => 0.1,
            };
            self.rail_state = target_state;
        }
    }

    /// Steps physics forward by `dt_ms` with both discrete key replay and course rail-spline sampling.
    pub fn update_with_events_and_rail(
        &mut self,
        dt_ms: u32,
        input: KartInput,
        events: &[KartKeyEvent],
        track: &TrackCollisionWorld,
        rail_sampler: &dyn RailSplineSampler,
    ) {
        let clamped_ms = dt_ms.min(1000);
        self.hit_wall_last_step = false;
        self.wall_impact_speed = 0.0;
        self.mini_boost_triggered_last_step = false;
        self.n2o_bottle_gained_last_step = false;
        self.boost_zone_triggered_last_step = false;
        self.jump_zone_triggered_last_step = false;
        self.n2o_activated_last_step = false;
        self.rail_latched_last_step = false;
        self.rail_reset_requested = false;
        self.tire_marks_active = false;

        // Reconstruct pre-event input state so chronological event replay transitions smoothly
        // from the previous frame's state to this frame's final `input` state.
        let mut live_input = if !events.is_empty() && !self.is_locked {
            KartInput {
                throttle: if self.prev_throttle_pressed { 1.0 } else { 0.0 },
                brake: if self.prev_brake_pressed { 1.0 } else { 0.0 },
                steer: self.prev_steer_sign as f32,
                left_down: Some(self.prev_left_pressed),
                right_down: Some(self.prev_right_pressed),
                drift: self.prev_drift_pressed,
                trigger_booster: input.trigger_booster,
            }
        } else {
            self.process_key_edges(input);
            input
        };

        let mut remaining = clamped_ms;
        if !events.is_empty() && !self.is_locked {
            // Replay events in exact chronological order. If a steer arrow (`点拉` / `톡톡이`) or
            // `Shift` (`点漂` / brief `拖漂` tap) is pressed AND released within the same frame,
            // execute half the remaining substeps before applying the release so the pulse delivers
            // real steering/drift physics instead of collapsing to zero substeps!
            let mut left_pressed_this_frame = false;
            let mut right_pressed_this_frame = false;
            let mut shift_pressed_this_frame = false;
            for &ev in events {
                let is_same_frame_tap_release = !ev.down
                    && ((ev.key == KartKey::Left && left_pressed_this_frame)
                        || (ev.key == KartKey::Right && right_pressed_this_frame)
                        || (ev.key == KartKey::Shift && shift_pressed_this_frame));
                if is_same_frame_tap_release && remaining > MAX_SUBSTEP_MS {
                    let pulse_ms = ((remaining / 2) / MAX_SUBSTEP_MS).max(1) * MAX_SUBSTEP_MS;
                    let mut run = pulse_ms.min(remaining);
                    remaining -= run;
                    while run > 0 {
                        let step_ms = run.min(MAX_SUBSTEP_MS);
                        run -= step_ms;
                        self.sim_time_ms += step_ms as u64;
                        self.substep(step_ms, step_ms as f32 * 0.001, live_input, track, rail_sampler);
                    }
                }
                if ev.down {
                    match ev.key {
                        KartKey::Left => left_pressed_this_frame = true,
                        KartKey::Right => right_pressed_this_frame = true,
                        KartKey::Shift => shift_pressed_this_frame = true,
                        _ => {}
                    }
                }
                self.apply_key_event(ev, &mut live_input);
            }
            // Reconcile final continuous state (e.g., analog / touch input) cleanly with `input`.
            live_input = input;
            self.prev_throttle_pressed = input.throttle > 0.5;
            self.prev_brake_pressed = input.brake > 0.5;
            self.prev_drift_pressed = input.drift;
            if let (Some(l), Some(r)) = (input.left_down, input.right_down) {
                self.prev_left_pressed = l;
                self.prev_right_pressed = r;
            }
            self.prev_steer_sign = if input.steer > 0.1 {
                1
            } else if input.steer < -0.1 {
                -1
            } else {
                0
            };
            self.prev_active_drift_cmd = input.drift && self.prev_steer_sign != 0;
        } else if self.is_locked && !events.is_empty() {
            self.process_key_edges(input);
        }

        // Exact `0x591204` / `0x8057e3` / `0x67eaef` N2O activation AFTER key events reconcile:
        // requires forward throttle held (`0x4937d0`) and no active player/zone boost (`!0x4936d0 && !0x493750`).
        // Never wastes a bottle or triggers phantom audio if `Up` is released or a boost is already active!
        if input.trigger_booster
            && self.n2o_stock > 0
            && self.can_activate_n2o(live_input.throttle)
        {
            if let Some(slot_kind) = self.pop_n2o_bottle() {
                self.mini_boost_active_s = 0.0;
                match slot_kind {
                    N2oSlotKind::Team => {
                        // Exact `SpeedTeamGameStage` (`0x8058df`): Blue Team Booster (`BoostKind::Team`)
                        // uses `spec.team_booster_time_ms` (~4250ms vs 3000ms) and `team_booster_factor`.
                        let ms = self
                            .spec
                            .team_booster_time_ms
                            .max(self.spec.normal_booster_time_ms)
                            as u32;
                        self.trigger_boost(ms, BoostKind::Team);
                    }
                    N2oSlotKind::Normal | N2oSlotKind::Empty => {
                        self.trigger_boost(
                            self.spec.normal_booster_time_ms as u32,
                            BoostKind::Normal,
                        );
                    }
                }
                self.n2o_activated_last_step = true;
            }
        }

        while remaining > 0 {
            let step_ms = remaining.min(MAX_SUBSTEP_MS);
            remaining -= step_ms;
            self.sim_time_ms += step_ms as u64;
            let dt = step_ms as f32 * 0.001;
            self.substep(step_ms, dt, live_input, track, rail_sampler);
        }

        // Visual telemetry updated once per frame (`0x675330` lines 1686-1699).
        let frame_dt = clamped_ms as f32 * 0.001;
        for i in 0..4 {
            self.wheel_visual_offset[i] =
                (self.wheel_comp[i] - self.wheel_rest_len).clamp(-0.1, 0.1);
        }
        // Wheel angular spin (tire radius ~0.34 m).
        self.wheel_spin_rad = (self.wheel_spin_rad + (self.v_fwd / 0.34) * frame_dt)
            .rem_euclid(std::f32::consts::TAU);
        // `0x675330:1686`: `visual_steer = steer_angle * -3.0` — ultra-snappy visual wheel turn
        // so front wheels and steering column visually track rapid post/mid-drift counter-steers!
        let target_v_steer = (self.raw_steer_rad * 2.2).clamp(-0.48, 0.48);
        let smooth = (1.0 - (-42.0 * frame_dt).exp()).clamp(0.0, 1.0);
        self.visual_steer_rad += (target_v_steer - self.visual_steer_rad) * smooth;

        let planar = (self.v_fwd * self.v_fwd + self.v_right * self.v_right).sqrt();
        self.drift_slip_ratio = if planar > 6.0 {
            (self.v_right.abs() / planar).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.drift_slip_angle = self.v_right.atan2(self.v_fwd.abs().max(0.1));
        self.is_sliding_visually = self.tire_marks_active;

        // Chassis roll into turns/drifts and nose pitch on boost/brake for crisp visual feel.
        let roll_target = if self.is_sliding_visually {
            (self.v_right / 45.0).clamp(-1.0, 1.0) * 0.14
        } else {
            (-self.raw_steer_rad * (self.v_fwd / 50.0).clamp(0.0, 1.0) * 0.45).clamp(-0.09, 0.09)
        };
        let pitch_target = if self.is_boosting() {
            0.055
        } else if input.brake > 0.5 && self.v_fwd > 5.0 {
            -0.045
        } else {
            0.0
        };
        let lean_alpha = (1.0 - (-12.0 * frame_dt).exp()).clamp(0.0, 1.0);
        self.visual_body_roll_rad += (roll_target - self.visual_body_roll_rad) * lean_alpha;
        self.visual_body_pitch_rad += (pitch_target - self.visual_body_pitch_rad) * lean_alpha;
    }

    fn substep(
        &mut self,
        step_ms: u32,
        dt: f32,
        input: KartInput,
        track: &TrackCollisionWorld,
        rail_sampler: &dyn RailSplineSampler,
    ) {
        if self.boost_timer_ms != 0 {
            self.boost_timer_ms = self.boost_timer_ms.saturating_sub(step_ms);
            if self.boost_timer_ms == 0 && self.boost_kind != BoostKind::Mini {
                self.trigger_boost(0, BoostKind::None);
            }
        }

        self.step_timers(dt);
        self.update_magnetic_road(track);
        let is_on_rail = self.is_on_rail();
        self.update_axes_and_local_vel();

        let grounded = self.raycast_wheels(track, is_on_rail);

        if is_on_rail {
            self.airborne_ms = 0;
            self.update_rail_physics(dt, input, rail_sampler);
        }

        if grounded || self.is_magnetic_road {
            self.airborne_ms = 0;
            if !is_on_rail {
                self.apply_suspension_and_gravity(dt);
                self.apply_drive_and_brake(dt, input);
                self.apply_steering_and_drift(dt, input);
            }
            self.apply_surface_zone_effects(dt);
        } else if !is_on_rail {
            self.airborne_ms = self.airborne_ms.saturating_add(step_ms);
            self.apply_airborne_forces();
        }

        self.apply_air_drag_and_downforce(is_on_rail);

        if !is_on_rail {
            self.step_rail_pending_latch(dt, track, rail_sampler);
            self.step_rail_exit_cooldown(dt, track);
        }

        // Linear/angular velocity integration (`0x679c50`).
        let accel = self.force_accum / self.spec.mass;
        self.vel += accel * dt;
        let ang_acc = self.inv_inertia * self.torque_accum;
        self.ang_vel += ang_acc * dt;

        // N2O pending gauge accumulation (`0x676070`) runs right after `0x679c50` (2x gain while `is_on_rail`!).
        self.accumulate_drift_gauge(dt, is_on_rail);

        if !is_on_rail {
            // Floor & wall OBB collision resolution (`0x67aa40`, `0x67b630`).
            let floor_hit = self.resolve_floor_obb(track, input, dt);
            let wall_hit = self.resolve_wall_obb(track, input, dt);
            if floor_hit || wall_hit {
                self.hit_wall_last_step = true;
            }

            // Partial-wheel slope/seam cushion (`0x67c4e0`).
            self.apply_partial_wheel_slope_assist(track, dt);

            // Exact `0x67c741..0x67c80b`: On Ice (`SurfaceState::Slip`), firing `小喷` (`accel_just_pressed`
            // with `mini_boost_active_s > 0.0`) aligns velocity 50/50 onto `drive_dir` for crisp ice recovery!
            if self.surface_state == SurfaceState::Slip
                && self.accel_just_pressed
                && self.mini_boost_active_s > 0.0
            {
                let drive_dir = (self.forward
                    - self.contact_normal_sum * self.forward.dot(self.contact_normal_sum))
                .normalize_or(self.forward);
                let spd = self.vel.length();
                self.vel = self.vel * 0.5 + drive_dir * (spd * 0.5);
            }

            // Position & orientation update + upright guard (`0x67c730`).
            self.pos += self.vel * dt;
            self.integrate_orientation(dt);
        } else {
            // Exact `0x67cb00` rail position & basis-relative orientation integration.
            self.integrate_rail_motion(dt);
        }
        // Exact `0x67c844`: clear single-substep Accel rising edge (`this + 0x4b0 = 0`).
        self.accel_just_pressed = false;
        self.update_axes_and_local_vel();

        // Exact `in_ECX[0x4e]` tire skid-mark latch (`0x675330:1645-1652`).
        if self.on_ground
            && (self.is_drifting || self.drift_release_grace_s > 0.0 || self.drift_entry_flag)
        {
            self.tire_marks_active = true;
        }
    }

    /// `FUN_00675f80`: counts down `mini_boost_window_s (0x708)` and `mini_boost_active_s (0x704)`.
    fn step_timers(&mut self, dt: f32) {
        if self.pad_cooldown_s > 0.0 {
            self.pad_cooldown_s = (self.pad_cooldown_s - dt).max(0.0);
        }
        if self.mini_boost_window_s > 0.0 {
            self.mini_boost_window_s = (self.mini_boost_window_s - dt).max(0.0);
        }
        if self.mini_boost_active_s > 0.0 || self.boost_kind == BoostKind::Mini {
            self.mini_boost_active_s -= dt;
            if self.mini_boost_active_s <= 0.0 {
                self.mini_boost_active_s = 0.0;
                if self.boost_kind == BoostKind::Mini {
                    self.trigger_boost(0, BoostKind::None);
                }
            }
        }
        // Exact `0x721c47` + `0x8b4540..0x8b4e9e` booster transformation state machine:
        // opens over `f01.1s` (`transform_duration_ms`) for `Normal | Team | Animal` boosters and
        // smoothly mirrors closing->opening when chaining N2O (`连气`) so Stage-2 engages immediately!
        if self.spec.use_transform_booster {
            let step = (dt * 1000.0) / self.transform_duration_ms.max(150.0);
            let wants_transform = self.is_boosting()
                && matches!(
                    self.boost_kind,
                    BoostKind::Normal | BoostKind::Team | BoostKind::Animal
                );
            if wants_transform {
                self.transform_progress = (self.transform_progress + step).min(1.0);
            } else {
                self.transform_progress = (self.transform_progress - step).max(0.0);
            }
        } else {
            self.transform_progress = 0.0;
        }
    }

    /// `FUN_00676190`: clears frame forces, extracts axes (`col0`, `-col1`, `col2`), projects velocity.
    fn update_axes_and_local_vel(&mut self) {
        self.force_accum = self.external_force;
        self.torque_accum = self.external_torque;
        self.external_force = Vec3::ZERO;
        self.external_torque = Vec3::ZERO;

        self.right = self.rot.x_axis;
        self.forward = -self.rot.y_axis;
        self.up = self.rot.z_axis;
        self.v_fwd = self.vel.dot(self.forward);
        self.v_right = self.vel.dot(self.right);
        self.v_up = self.vel.dot(self.up);
        self.speed_ms = self.vel.length();
        self.speed_kmh = self.speed_ms * 3.6;
    }

    /// `FUN_00680d30`: Magnetic road (`MR`) surface-normal adhesion & normal-aligned gravity.
    fn update_magnetic_road(&mut self, track: &TrackCollisionWorld) {
        if !track.has_magnetic_road && !self.is_magnetic_road {
            return;
        }
        let up = self.rot.z_axis;
        let forward = -self.rot.y_axis;
        let right = self.rot.x_axis;
        let ray_origin = self.pos + forward * (self.half_length * 0.8) + up * self.wheel_rest_len;
        let ray_vec = -up * (self.wheel_rest_len * 2.0);
        let probe = track.raycast_track_fast(ray_origin, ray_vec, true, &mut self.ray_scratch);
        let on_mr = probe.is_some_and(|h| h.surface == SurfaceKind::MagneticRoad)
            || self.ground_surface == SurfaceKind::MagneticRoad;
        if !on_mr {
            self.is_magnetic_road = false;
            self.gravity_vec = Vec3::new(0.0, 0.0, WORLD_GRAVITY_Z);
            return;
        }
        self.is_magnetic_road = true;
        self.on_ground = true;
        let num_rays: usize = if self.speed_ms > 180.0 {
            10
        } else if self.speed_ms > 100.0 {
            14
        } else if self.speed_ms > 50.0 {
            18
        } else {
            25
        };
        let step = 2.0 / (num_rays - 1) as f32;
        let rx = right * (self.half_width * 0.8);
        let ry = forward * (self.half_length * 0.8);
        let base = self.pos + up * self.wheel_rest_len;
        let mut normal_sum = Vec3::ZERO;
        let mut hits = 0usize;
        for i in 0..num_rays {
            let fi = i as f32;
            let fwd_off = ry * (1.0 - step * fi);
            let lat_off = if i % 2 == 0 {
                rx * (step * fi - 1.0)
            } else {
                rx * (1.0 - step * fi)
            };
            if let Some(h) =
                track.raycast_track_fast(base + fwd_off + lat_off, ray_vec, true, &mut self.ray_scratch)
            {
                normal_sum += h.normal;
                hits += 1;
            }
        }
        if hits > 0 {
            let avg_n = (normal_sum / hits as f32).normalize_or(up);
            let new_right = right;
            let new_neg_fwd = avg_n.cross(new_right).normalize_or(-forward);
            let ortho_right = new_neg_fwd.cross(avg_n).normalize_or(new_right);
            self.rot = Mat3::from_cols(ortho_right, new_neg_fwd, avg_n);
            self.quat = Quat::from_mat3(&self.rot).normalize();
            // Exact `0x680d30`: `gravity = avg_normal * (-9.8 * 6.0)` (`-58.8 m/s²` along normal).
            self.gravity_vec = avg_n * (-9.8 * 6.0);
        }
    }

    /// 4-wheel downward raycast (`FUN_00676480`).
    fn raycast_wheels(&mut self, track: &TrackCollisionWorld, is_on_rail: bool) -> bool {
        self.was_on_ground = self.on_ground;
        self.on_ground = false;
        self.contact_normal_sum = Vec3::ZERO;
        // Exact `0x676480` lines 38-41: reset surface handle & pad_dir before scanning the 4 wheels
        // so ANY wheel touching a special tag (`BS`, `JM`, `DJ`, `MZ`, `MR`, `DF`, `Rail`, `Dirt`, `Slip`, `Reset`)
        // latches it over untagged road!
        self.ground_surface = SurfaceKind::Road;
        self.ground_pad_dir = Vec3::ZERO;
        self.surface_state = SurfaceState::Asphalt;
        let mut latched_special = false;

        let wheel_up = self.up * self.wheel_rest_len;
        let ray_vec = -self.up * (self.wheel_rest_len * 2.0);
        let ray_base = self.pos + wheel_up;
        let rx = self.right * (self.half_width * 0.8);
        let ry = self.forward * (self.half_length * 0.8);
        const CORNERS: [(f32, f32); 4] = [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];

        let base_z = self.pos.dot(self.up) - self.wheel_rest_len;
        let mut hit_count = 0usize;
        // Exact `0x676480` line 63: `is_magnetic_road ^ is_on_rail` allows steep/banked rail triangles too.
        let include_steep = self.is_magnetic_road || is_on_rail;

        for (i, &(cx, cy)) in CORNERS.iter().enumerate() {
            let origin = ray_base + rx * cx + ry * cy;
            if let Some(hit) =
                track.raycast_track_fast(origin, ray_vec, include_steep, &mut self.ray_scratch)
            {
                self.wheel_contact[i] = true;
                self.wheel_normal[i] = hit.normal;
                self.on_ground = true;
                hit_count += 1;
                self.contact_normal_sum += hit.normal;
                if !latched_special && (hit.surface.is_special() || hit_count == 1) {
                    self.ground_surface = hit.surface;
                    self.ground_pad_dir = hit.pad_dir;
                    if hit.tri_index != self.last_ground_tri
                        || hit.is_mesh_wall != self.last_ground_is_wall
                    {
                        self.last_ground_tri = hit.tri_index;
                        self.last_ground_is_wall = hit.is_mesh_wall;
                        self.ground_tag.clear();
                        self.ground_tag
                            .push_str(track.tri_tag(hit.tri_index, hit.is_mesh_wall));
                    }
                    self.surface_state = match hit.surface {
                        SurfaceKind::Dirt => SurfaceState::Dirt,
                        SurfaceKind::Slip => SurfaceState::Slip,
                        _ => SurfaceState::Asphalt,
                    };
                    if hit.surface.is_special() {
                        latched_special = true;
                    }
                }
                let raw_comp = hit.point.dot(self.up) - base_z;
                let prev_comp = self.wheel_comp[i];
                let max_travel = self.wheel_rest_len * 2.0;
                self.wheel_comp[i] = raw_comp.clamp(0.0, max_travel);
                self.wheel_delta[i] = self.wheel_comp[i] - prev_comp;
            } else {
                self.wheel_contact[i] = false;
                self.wheel_normal[i] = Vec3::Z;
                self.wheel_comp[i] = 0.0;
                self.wheel_delta[i] = 0.0;
            }
        }

        if hit_count > 0 {
            self.contact_normal_sum =
                (self.contact_normal_sum / hit_count as f32).normalize_or_zero();
        }
        self.on_ground
    }

    /// 4-wheel spring/damper suspension + world gravity (`FUN_00676a20`).
    fn apply_suspension_and_gravity(&mut self, dt: f32) {
        const CORNERS: [(f32, f32); 4] = [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
        for (i, &(cx, cy)) in CORNERS.iter().enumerate() {
            if !self.wheel_contact[i] {
                continue;
            }
            // Exact `0x676a20`: rebound (`delta <= 0`) uses `rebound_damp (0x5a8)`;
            // compression (`delta > 0`) uses `0x5a4 == 0.0` (pure spring stiffness).
            let raw_f = if self.wheel_delta[i] <= 0.0 {
                (self.wheel_delta[i] / dt) * self.rebound_damp + self.spring_k * self.wheel_comp[i]
            } else {
                self.spring_k * self.wheel_comp[i]
            };
            // Exact `0x676a20:243`: project upward suspension force by `dot(wheel_normal, up)`.
            let wheel_f = if raw_f > 0.0 {
                raw_f * self.wheel_normal[i].dot(self.up).max(0.0)
            } else {
                0.0
            };
            self.force_accum += self.up * wheel_f;

            let r_local = Vec3::new(self.half_width * cx, -self.half_length * cy, 0.0);
            self.torque_accum += r_local.cross(Vec3::new(0.0, 0.0, wheel_f)) * 0.1;
        }
        self.force_accum += self.gravity_vec * self.spec.mass;
    }

    /// Forward throttle, `drift_escape_force` exit burst, booster factor, reverse & brake (`FUN_00676c40`).
    fn apply_drive_and_brake(&mut self, dt: f32, input: KartInput) {
        // `local_10 = right x contact_normal` -> forward vector projected cleanly onto road slope.
        let drive_dir = (self.forward
            - self.contact_normal_sum * self.forward.dot(self.contact_normal_sum))
        .normalize_or(self.forward);

        if input.throttle > 0.0 && !self.is_locked {
            // `0x676c40` lines 123-170:
            // When `drift_entry_flag (0x6e8)` is active (sliding sideways out of a drift),
            // use `drift_escape_force` (`0x53c`, 3600..5500 N!) instead of `forward_accel`!
            let base_accel = if self.boost_kind == BoostKind::Start && !self.drift_entry_flag {
                self.spec.start_forward_accel.max(self.spec.forward_accel * 1.55)
            } else if self.drift_entry_flag {
                self.spec.drift_escape_force
            } else {
                self.spec.forward_accel
            };

            // Exact `0x676cc3..0x676f0a` & `0x4936d0`: Normal/Team/Animal/Mini multiply engine thrust
            // (with SR/Z7 2-stage transform kick `1.50x -> trans_accel_factor` once `transform_progress >= 1.0`).
            let boost_mul = self.current_boost_accel_mul();

            self.force_accum += drive_dir * (base_accel * input.throttle * boost_mul);

            // Reverse recovery traction when rolling backwards while holding gas (`0x676f27`).
            if self.v_fwd < 0.0 {
                let cap = if !self.is_drifting && !self.drift_entry_flag {
                    self.speed_ms.min(5.0)
                } else {
                    self.speed_ms
                };
                self.force_accum += self.forward * (cap * self.spec.mass * TIRE_GRAVITY);
            }
            self.brake_hold_s = 0.0;
        } else {
            // Exact `FUN_00676c40` lines 51-85 (`0x677069..0x67739c`): when `is_locked` (`0x142 != 0`),
            // engage strong coast-braking inertia (`base_drive_drag`) and snap smoothly to rest.
            // Mid-drift S/Down tap (`停滞漂移`) uses `reverse_base_drag` when `v_unit · drive_dir <= 0.8`.
            if input.brake > 0.0 || self.is_locked {
                let mut coast_brake = true;
                if self.v_fwd < 0.5 {
                    self.brake_hold_s += dt;
                    if self.v_fwd < -0.5 {
                        self.brake_hold_s = 1.0;
                    }
                    if self.brake_hold_s <= 0.2 {
                        if self.v_right.abs() < 0.2 {
                            self.vel = Vec3::ZERO;
                            coast_brake = false;
                        }
                    } else if !self.is_locked {
                        self.force_accum -=
                            drive_dir * (self.spec.backward_accel * input.brake);
                        coast_brake = false;
                    } else if self.v_fwd >= -0.5 {
                        self.vel = Vec3::ZERO;
                        coast_brake = false;
                    }
                }
                if coast_brake {
                    let v_horiz = self.vel - self.up * self.vel.dot(self.up);
                    let v_unit = v_horiz.normalize_or_zero();
                    let drag = if v_unit.dot(drive_dir) > 0.8 {
                        self.spec.base_drive_drag
                    } else {
                        self.spec.reverse_base_drag
                    };
                    self.force_accum -= v_unit * drag;
                }
            } else if self.v_fwd < 0.5 && self.v_fwd >= -0.5 {
                // Exact `0x67734f`: ONLY when neither gas nor brake is held near rest!
                self.brake_hold_s += dt;
            }
        }
    }

    /// Exact bicycle tire lateral grip, `10°` steering, drift trigger/glide/exit,
    /// `corner_draw_factor`, and `小喷` mini-boost window arming (`FUN_006773b0`).
    fn apply_steering_and_drift(&mut self, dt: f32, input: KartInput) {
        let planar_speed = (self.v_fwd * self.v_fwd + self.v_right * self.v_right).sqrt();
        let fwd_sign = if self.v_fwd <= 0.0 { -1.0 } else { 1.0 };

        // `0x681ac0` (`steerMul`) * `0x681aa0` (`base_steer_deg * PI / 180.0`):
        // NOTE: `base_steer_deg` is `10.0°` (`0.17453 rad`) from `kart_specs_1001.bin +0x24`!
        let steer_left = input.steer.clamp(-1.0, 1.0) * self.steer_handedness;
        let raw_steer = steer_left * (self.spec.base_steer_deg * std::f32::consts::PI / 180.0);
        self.raw_steer_rad = raw_steer;

        // `0x677494..0x677592`: speed-attenuated steering angle with throttle-held monotonic clamp.
        let speed_ratio = (self.v_fwd / self.spec.steer_constraint).abs();
        let mut target_steer = raw_steer * (-speed_ratio).exp();
        if input.throttle > 0.0
            && self.prev_steer_angle * target_steer > 0.0
            && target_steer.abs() > self.prev_steer_angle.abs()
        {
            target_steer = self.prev_steer_angle;
        }
        self.prev_steer_angle = target_steer;
        self.steer_angle = target_steer;

        let front_weight = 0.5f32;
        let rear_weight = 0.5f32;

        // Exact `0x6773b0:302`: `local_5 = (is_drifting != 0) || (drift_entry_flag != 0)`.
        // Does NOT include `drift_release_grace_s`, so `小喷` arms immediately upon Shift release
        // once slip settles below `|v_right| <= 1.2 * |v_fwd|`!
        let was_drifting = self.is_drifting || self.drift_entry_flag;
        self.drift_entry_flag = false;

        // Scale per-substep constants relative to the classic 2 ms (`MAX_SUBSTEP_MS`) step so
        // 1 ms high-FPS ticks (500-1000+ FPS) match 60/120 FPS physics identically.
        let sub_scale = dt * 500.0;

        // Low-speed branch (`planar_speed <= 5.0`, `0x6773b0` lines 310-360).
        if planar_speed <= 5.0 {
            if self.drift_lean_accum > 0.0 {
                self.drift_lean_accum = (self.drift_lean_accum - 0.004 * sub_scale).max(0.0);
            } else if self.drift_lean_accum < 0.0 {
                self.drift_lean_accum = (self.drift_lean_accum + 0.004 * sub_scale).min(0.0);
            }
            self.is_drifting = false;
            self.drift_release_grace_s = 0.0;
            self.drift_triggering = false;
            self.drift_trigger_timer_s = 0.0;
            self.mini_boost_armed = false;
            self.commit_drift_gauge();

            let slip_yaw_f = (front_weight * self.ang_vel.z) / 5.0;
            let slip_yaw_r = (rear_weight * self.ang_vel.z) / 5.0;
            let slip_v = self.v_right / 5.0;
            let steer_term = if planar_speed >= 0.5 {
                fwd_sign * self.steer_angle
            } else {
                0.0
            };
            let f_g = self.spec.mass * TIRE_GRAVITY;
            let f_lat_front = (steer_term - slip_v - slip_yaw_f) * f_g * self.spec.front_grip;
            let f_lat_rear = (-slip_v + slip_yaw_r) * f_g * self.spec.rear_grip;

            let f_local = Vec3::new(f_lat_front + f_lat_rear, 0.0, 0.0);
            self.force_accum += self.rot * f_local;
            self.torque_accum +=
                Vec3::new(0.0, 0.0, front_weight * f_lat_front - rear_weight * f_lat_rear);
            return;
        }

        // High-speed bicycle slip ratios (`0x6773b0` lines 364-376).
        let slip_yaw_f = (front_weight * self.ang_vel.z) / planar_speed;
        let slip_yaw_r = (rear_weight * self.ang_vel.z) / planar_speed;
        let mut slip_v = self.v_right / planar_speed;
        if self.spec.use_drift_slip {
            let damp = 1.14 + 0.9 * (self.drift_lean_accum.abs() * 2.0).min(0.99);
            slip_v /= damp;
        }

        // Exact `0x6776c9..0x67778a`: On Dirt or Ice (`surface_state != Asphalt`), tapping Forward
        // (`accel_just_pressed`) while sliding (`|slip_v| > 0.6` from `0x680c50` surface table)
        // fires an instant recovery `小喷` and briefly treats surface grip as Asphalt for this substep!
        let mut eff_surface = self.surface_state;
        if eff_surface != SurfaceState::Asphalt
            && self.accel_just_pressed
            && slip_v.abs() > 0.6
            && self.mini_boost_active_s <= 0.0
        {
            eff_surface = SurfaceState::Asphalt;
            self.mini_boost_window_s = 0.0;
            self.mini_boost_active_s = 0.5;
            self.trigger_boost(0, BoostKind::Mini);
            self.mini_boost_triggered_last_step = true;
        }

        // `0x67778b..0x67780d`: Detect continued sideways slide after releasing Shift (`0x6e8`).
        // Keeps `drift_slip_factor` & `drift_escape_force` engaged until the driver counter-steers
        // (`拉车头`) below the slip threshold!
        if !self.is_drifting && !self.drift_triggering {
            if self.v_fwd.abs() * 1.2 < self.v_right.abs() && planar_speed > 15.0 {
                self.drift_entry_flag = true;
            }
        }

        let f_g = self.spec.mass * TIRE_GRAVITY;
        let f_lat_front: f32;
        let f_lat_rear: f32;
        let mut roll_torque = 0.0f32;
        let mut is_normal_grip = false;

        if self.drift_triggering {
            // `0x677814..0x677a5d`: Initial rear tail-kick phase (`drift_trigger_time = 0.20 s`).
            self.drift_grip_blend = 0.0;
            self.drift_rear_slip = 0.0;
            f_lat_front = 0.0;
            let mut rear_kick =
                raw_steer * self.spec.drift_trigger_factor * (-f_g * self.spec.front_grip);
            if self.spec.use_drift_slip {
                rear_kick *= 0.045 * 24.0;
            }
            f_lat_rear = rear_kick;

            if self.drift_trigger_timer_s <= 0.0 {
                // First substep of drift trigger: initialize trigger & release-grace timers.
                self.drift_trigger_timer_s = self.spec.drift_trigger_time;
                self.drift_release_grace_s = self.spec.drift_trigger_time * 2.0;
                self.drift_dir = steer_left;
            } else {
                self.drift_trigger_timer_s -= dt;
                if self.drift_trigger_timer_s <= 0.0 {
                    self.drift_trigger_timer_s = 0.0;
                    self.drift_triggering = false;
                    // Begin N2O pending gauge accumulation (`0x6f4 = 1`)!
                    if !self.drift_charging {
                        self.drift_charging = true;
                        self.drift_charge_time_s = 0.0;
                        self.drift_gauge_pending = 0.0;
                    }
                }
                if self.spec.use_drift_slip && self.drift_lean_accum.abs() < 6.0 * 0.11 {
                    self.drift_lean_accum += 0.002 * sub_scale * self.drift_dir;
                }
            }
        } else if self.is_drifting
            || self.drift_release_grace_s > 0.0
            || self.drift_entry_flag
            || self.dirt_release_grace_s > 0.0
        {
            // Active drift / post-Shift glide (`0x677a62..0x6781d3`).
            self.last_drift_sim_ms = self.sim_time_ms;
            let (fg, rg, slip_k, steer_cmd) = if eff_surface == SurfaceState::Dirt {
                // `0x677ae8..0x677e45`: Dirt ramps `drift_grip_blend (0x6a4)` & `drift_rear_slip (0x6a8)`
                // instead of constant additives, scales `force_accum *= (1 - drift_rear_slip)` while
                // drifting (`0x677bb2`), then scales both axles by `drift_slip_factor * blend`.
                if self.is_drifting {
                    let v_ratio = (planar_speed / 120.0).powi(2).min(1.0);
                    self.drift_grip_blend = ((1.0 - self.drift_grip_blend)
                        * (1.0e-6 * sub_scale)
                        * v_ratio
                        + self.drift_grip_blend)
                        .min(1.0);
                    self.drift_rear_slip += (1.0 - self.drift_rear_slip) * (0.005 * sub_scale);
                    self.force_accum *= (1.0 - self.drift_rear_slip).max(0.0);
                    (
                        self.spec.front_grip.max(0.5),
                        (self.spec.rear_grip - self.drift_rear_slip).max(0.5),
                        self.spec.drift_slip_factor * self.drift_grip_blend,
                        raw_steer,
                    )
                } else {
                    self.drift_grip_blend = ((1.0 - self.drift_grip_blend)
                        * (0.001 * sub_scale)
                        + self.drift_grip_blend)
                        .min(1.0);
                    self.drift_rear_slip = 0.0;
                    (
                        self.spec.front_grip,
                        self.spec.rear_grip,
                        self.spec.drift_slip_factor * self.drift_grip_blend,
                        self.steer_angle,
                    )
                }
            } else if self.is_drifting {
                // Holding Shift (`0x677ea4..0x677fdf` + `0x680c50` surface table):
                // Front wheel uses unattenuated `raw_steer` (10 deg full lock) & `Slip` subtracts 2.0 grip.
                let surf_add = if eff_surface == SurfaceState::Slip {
                    -2.0
                } else {
                    0.0
                };
                (
                    (self.spec.front_grip + surf_add).max(0.5),
                    (self.spec.rear_grip + surf_add).max(0.5),
                    self.spec.drift_slip_factor,
                    raw_steer,
                )
            } else {
                // Released Shift while in grace (`0x6e4 > 0`) or wide slide (`0x6e8 == 1`)
                // (`0x677fe4..0x67807e`): speed-attenuated `steer_angle` + `drift_slip_factor (0.20)`.
                (
                    self.spec.front_grip,
                    self.spec.rear_grip,
                    self.spec.drift_slip_factor,
                    self.steer_angle,
                )
            };

            f_lat_front = (fwd_sign * steer_cmd - slip_v - slip_yaw_f) * f_g * fg * slip_k;
            f_lat_rear = (-slip_v + slip_yaw_r) * f_g * rg * slip_k;

            roll_torque = -(f_lat_front + f_lat_rear)
                * self.spec.drift_lean_factor
                * if self.speed_ms <= 10.0 { 0.5 } else { 1.0 };
            if self.spec.use_drift_slip {
                if self.drift_lean_accum.abs() < 6.0 * 0.11 {
                    self.drift_lean_accum += 0.002 * sub_scale * self.drift_dir;
                }
                roll_torque *= -0.05 * 7.0;
            }

            self.drift_release_grace_s = (self.drift_release_grace_s - dt).max(0.0);
            self.dirt_release_grace_s = (self.dirt_release_grace_s - dt).max(0.0);
        } else {
            // Normal high-speed cornering grip (`0x6781d8..0x6785c0`, `local_21 = 1`).
            is_normal_grip = true;
            if self.drift_lean_accum > 0.0 {
                self.drift_lean_accum = (self.drift_lean_accum - 0.002 * sub_scale).max(0.0);
            } else if self.drift_lean_accum < 0.0 {
                self.drift_lean_accum = (self.drift_lean_accum + 0.002 * sub_scale).min(0.0);
            }
            let (eff_steer, grip_mul) = match eff_surface {
                SurfaceState::Asphalt => (self.steer_angle, 1.0),
                SurfaceState::Dirt => {
                    let ratio = planar_speed / 340.0;
                    let t_spd = (2.0 * ratio * ratio + 0.5).min(1.0);
                    (self.steer_angle * (1.0 + t_spd), 1.0)
                }
                SurfaceState::Slip => {
                    let ratio = planar_speed / 180.0;
                    let t_spd = (2.0 * ratio * ratio + 0.5).min(1.0);
                    (raw_steer * t_spd, 0.5)
                }
            };
            f_lat_front = (fwd_sign * eff_steer - slip_v - slip_yaw_f)
                * f_g
                * self.spec.front_grip
                * grip_mul;
            f_lat_rear = (-slip_v + slip_yaw_r) * f_g * self.spec.rear_grip * grip_mul;
            // Exact `0x6784af..0x678520`: bikes (`use_drift_slip`) counter-lean `-4.0x` after 700ms out of drift.
            roll_torque = if self.spec.use_drift_slip {
                if self.sim_time_ms.saturating_sub(self.last_drift_sim_ms) > 700 {
                    -(f_lat_front + f_lat_rear) * self.spec.steer_lean_factor * -4.0
                } else {
                    0.0
                }
            } else {
                -(f_lat_front + f_lat_rear) * self.spec.steer_lean_factor
            };

            // Clean drift completion commits pending N2O gauge!
            if self.drift_charging {
                self.commit_drift_gauge();
            }
        }

        // `0x6773b0` lines 642-653 (`corner_draw_factor`):
        // In `GoPlayKart`, `rot.col1 = -forward`, so NEGATIVE `f_local_y` pushes along `+forward`,
        // pulling the kart briskly through normal-grip corners! Zero during drift (`local_21 == 0`).
        let f_local_y = if is_normal_grip {
            -(f_lat_front + f_lat_rear).abs() * self.spec.corner_draw_factor
        } else {
            0.0
        };

        let f_local = Vec3::new(f_lat_front + f_lat_rear, f_local_y, 0.0);
        self.force_accum += self.rot * f_local;
        self.torque_accum += Vec3::new(
            0.0,
            roll_torque,
            front_weight * f_lat_front - rear_weight * f_lat_rear,
        );

        // Exact `0x678a05..0x678a78`: Arm the `0.50 s` `小喷` mini-boost tap-Up window as soon as
        // `is_drifting` and `drift_entry_flag` both go false (without blocking on `drift_release_grace_s`)!
        if self.mini_boost_armed
            && was_drifting
            && !self.is_drifting
            && !self.drift_entry_flag
            && self.mini_boost_window_s == 0.0
        {
            self.mini_boost_armed = false;
            self.mini_boost_window_s = 0.5;
        }
    }

    /// `FUN_00676070`: Accumulates pending N2O gauge from `dt * v_right²` in 3 time tiers.
    /// Exact binary parity: when `is_on_rail` (`param_2 != 0`), doubles (`2.0x`) the charge rate
    /// so entering a high-speed transport belt while drifting rapidly fills N2O!
    fn accumulate_drift_gauge(&mut self, dt: f32, is_on_rail: bool) {
        if !self.drift_gauge.is_finite() {
            self.drift_gauge = 0.0;
        }
        if !self.drift_gauge_pending.is_finite() {
            self.drift_gauge_pending = 0.0;
        }
        if (is_on_rail || self.on_ground) && self.drift_charging && self.v_fwd >= 0.0 {
            let mut inc = dt * self.v_right * self.v_right;
            if is_on_rail {
                inc += inc;
            }
            if inc.is_finite() {
                self.drift_charge_time_s += dt;
                if self.drift_charge_time_s >= 0.2 {
                    if self.drift_charge_time_s >= 0.5 {
                        self.drift_gauge_pending += inc / (self.drift_charge_time_s * 2.0);
                    } else {
                        self.drift_gauge_pending += inc * 1.5;
                    }
                } else {
                    self.drift_gauge_pending += inc * 3.0;
                }
                self.drift_gauge_pending = self
                    .drift_gauge_pending
                    .clamp(0.0, self.spec.drift_max_gauge * 2.0);
            }
        }
    }

    /// Commits pending red drift gauge into `drift_gauge` and awards at most one N2O bottle when full.
    /// Matches `0x678541` + `0x57e613`: non-overflow clamp — filling the gauge awards 1 bottle and
    /// resets `drift_gauge` to `0.0` with no remainder carried over into the next bottle.
    fn commit_drift_gauge(&mut self) {
        if !self.drift_gauge.is_finite() {
            self.drift_gauge = 0.0;
        }
        if self.drift_charging
            && self.drift_gauge_pending.is_finite()
            && self.drift_gauge_pending > 0.0
        {
            self.last_drift_gauge_commit = self.drift_gauge_pending;
            // Exact `0x6785a6`: every clean drift commit feeds `+0x700` for Team Booster Gauge!
            self.team_gauge_delta += self.drift_gauge_pending;
            self.drift_gauge =
                (self.drift_gauge + self.drift_gauge_pending).min(self.spec.drift_max_gauge);
            if self.drift_gauge >= self.spec.drift_max_gauge {
                if self.push_n2o_bottle(N2oSlotKind::Normal) {
                    self.drift_gauge = 0.0;
                    self.n2o_bottle_gained_last_step = true;
                } else {
                    self.drift_gauge = self.spec.drift_max_gauge;
                }
            }
        }
        self.drift_charging = false;
        self.drift_charge_time_s = 0.0;
        self.drift_gauge_pending = 0.0;
    }

    /// Wipes unbanked pending N2O gauge and disarms `小喷` on steep wall impact (`0x67b630:845-848`).
    pub fn cancel_pending_drift_on_crash(&mut self) {
        self.mini_boost_armed = false;
        self.drift_charging = false;
        self.drift_charge_time_s = 0.0;
        self.drift_gauge_pending = 0.0;
    }

    /// Authentic KartRider special track surface zones matching `FUN_00678fd0` (`MZ`),
    /// `FUN_006791c0` (`BSx.y`), and `FUN_00679400` (`JMx.y`, `JMx.y/z.w`, `DJx/y/z`).
    fn apply_surface_zone_effects(&mut self, _dt: f32) {
        match self.ground_surface {
            // 1. `FUN_00678fd0` (`MZ s x,y,z` MovingZone):
            //    Sets XY velocity to `(target_xy - pos_xy) * speed` and triggers 3000ms MovingZone boost.
            SurfaceKind::MovingZone {
                speed,
                target_x,
                target_y,
            } => {
                self.vel = Vec3::new(target_x - self.pos.x, target_y - self.pos.y, 0.0) * speed;
                if !self.boost_kind.is_zone_boost() {
                    self.trigger_boost(3000, BoostKind::MovingZone);
                    self.boost_zone_triggered_last_step = true;
                }
            }
            // 2. `FUN_006791c0` (`BSx.y` Green Boost Pad & Speed-Boosting Tunnel):
            //    Overwrites `force_accum` with `pad_dir * force_mag - 0.7 * force_mag * normalize(vel)`
            //    on every grounded substep while touching the pad, and triggers 1000ms `BoostPad` + `boosterZone.ogg`!
            SurfaceKind::BoostPad(force_mag) => {
                let pad_dir = if self.ground_pad_dir.length_squared() > 1e-4 {
                    self.ground_pad_dir
                } else {
                    self.forward
                };
                let vel_damp = if self.speed_ms > 0.0 {
                    (self.vel / self.speed_ms) * (force_mag * 0.7)
                } else {
                    Vec3::ZERO
                };
                self.force_accum = pad_dir * force_mag - vel_damp;
                if !self.boost_kind.is_zone_boost() {
                    self.trigger_boost(1000, BoostKind::BoostPad);
                    self.boost_zone_triggered_last_step = true;
                }
            }
            // 3. `FUN_00679400` (`JMx.y` / `JMx.y/z.w` Jump Coil / Jump Pad):
            //    Adds `Vec3(0, 0, up_vel) + pad_dir * forward_vel` to kart velocity with 0.3s cooldown,
            //    exits drift (`FUN_0067f520(0, 6)`), and triggers 1000ms `JumpPad` + `boosterJumpZone.ogg`!
            SurfaceKind::JumpPad {
                up_vel,
                forward_vel,
            } => {
                if self.pad_cooldown_s <= 0.0 {
                    let pad_dir = if self.ground_pad_dir.length_squared() > 1e-4 {
                        self.ground_pad_dir
                    } else {
                        self.forward
                    };
                    self.vel += Vec3::new(0.0, 0.0, up_vel) + pad_dir * forward_vel;
                    if !self.boost_kind.is_zone_boost() {
                        self.trigger_boost(1000, BoostKind::JumpPad);
                        self.jump_zone_triggered_last_step = true;
                    }
                    self.pad_cooldown_s = 0.3;
                    self.is_drifting = false;
                    self.drift_entry_flag = false;
                    self.drift_triggering = false;
                    self.drift_trigger_timer_s = 0.0;
                    self.exit_rail(false, RailState::ExitCooldown6);
                }
            }
            // 4. `FUN_00679400` (`DJx/y/z[/twist]` Directional Jump Pad):
            //    Overwrites kart world velocity directly to `vel` with 0.3s cooldown, exits drift,
            //    and triggers `DirectionalJump` (1000ms) or `TwistJump` (`dur * 1000`ms) + `boosterJumpZone.ogg`!
            SurfaceKind::DirectionalJump { vel, twist_dur_s } => {
                if self.pad_cooldown_s <= 0.0 {
                    self.vel = vel;
                    if !self.boost_kind.is_zone_boost() {
                        if let Some(dur_s) = twist_dur_s {
                            let ms = (dur_s.max(0.1) * 1000.0) as u32;
                            self.trigger_boost(ms, BoostKind::TwistJump);
                        } else {
                            self.trigger_boost(1000, BoostKind::DirectionalJump);
                        }
                        self.jump_zone_triggered_last_step = true;
                    }
                    self.pad_cooldown_s = 0.3;
                    self.is_drifting = false;
                    self.drift_entry_flag = false;
                    self.drift_triggering = false;
                    self.drift_trigger_timer_s = 0.0;
                    self.exit_rail(false, RailState::ExitCooldown6);
                }
            }
            _ => {}
        }
    }

    /// `FUN_0067f5f0`: When in `PendingLatch`, waits `0.01 s` over a `<road rail="...">` floor
    /// triangle near the course spline, copies its `RailSpec`, and enters `RailState::RidingDrift`.
    fn step_rail_pending_latch(
        &mut self,
        dt: f32,
        track: &TrackCollisionWorld,
        rail_sampler: &dyn RailSplineSampler,
    ) {
        if self.rail_state != RailState::PendingLatch {
            return;
        }
        let rail_spec_hit = match self.ground_surface {
            SurfaceKind::Rail(spec) if self.on_ground => Some(spec),
            _ if !self.on_ground => {
                let origin = self.pos + self.up * self.wheel_rest_len;
                let ray_vec = -self.up * (self.wheel_rest_len * 2.0);
                track
                    .raycast_track_fast(origin, ray_vec, false, &mut self.ray_scratch)
                    .and_then(|h| match h.surface {
                        SurfaceKind::Rail(spec) => Some(spec),
                        _ => None,
                    })
            }
            _ => None,
        };

        if let Some(spec) = rail_spec_hit {
            self.rail_latch_delay_s -= dt;
            if self.rail_latch_delay_s >= 0.0 {
                return;
            }
            if let Some(sample) = rail_sampler.sample_rail(self.pos, 0.0) {
                let dist = (sample.pos - self.pos).length();
                if dist >= 10.0 || sample.pos.z >= self.pos.z + 2.0 {
                    return;
                }
                self.rail_spec = spec;
                // Exact `0x67f854..0x67f896`:
                self.rail_drift_min_s = (self.spec.drift_trigger_time * self.speed_ms) / 20.0;
                self.rail_drift_hold_s = self.spec.drift_trigger_time * 0.5;
                self.rail_state = RailState::RidingDrift;
                self.rail_latched_last_step = true;
                // Initialize basis & relative offset smoothly from current chassis orientation (zero snap).
                let col1 = (-sample.dir).normalize_or(-self.forward);
                let col0 = col1.cross(sample.up).normalize_or(self.right);
                let col2 = col0.cross(col1).normalize_or(sample.up);
                self.rail_basis = Mat3::from_cols(col0, col1, col2);
                self.rail_local_rot = self.rail_basis.transpose() * self.rot;
                return;
            }
        }

        self.rail_latch_timeout_s -= dt;
        if self.rail_latch_timeout_s < 0.0 {
            self.exit_rail(false, RailState::ExitCooldown5);
        }
    }

    /// `FUN_0067f8c0`: Clears post-rail cooldowns (`ExitCooldown4..6`) once off the rail floor.
    fn step_rail_exit_cooldown(&mut self, dt: f32, track: &TrackCollisionWorld) {
        if !matches!(
            self.rail_state,
            RailState::ExitCooldown4 | RailState::ExitCooldown5 | RailState::ExitCooldown6
        ) {
            return;
        }
        let on_rail_floor = if self.on_ground {
            matches!(self.ground_surface, SurfaceKind::Rail(_))
        } else {
            let origin = self.pos + self.up * self.wheel_rest_len;
            let ray_vec = -self.up * (self.wheel_rest_len * 2.0);
            track
                .raycast_track_fast(origin, ray_vec, false, &mut self.ray_scratch)
                .is_some_and(|h| matches!(h.surface, SurfaceKind::Rail(_)))
        };
        if !on_rail_floor {
            self.rail_exit_cooldown_s -= dt;
            if self.rail_exit_cooldown_s < 0.0 {
                if self.rail_state == RailState::ExitCooldown4 {
                    self.rail_reset_requested = true;
                }
                self.rail_state = RailState::None;
            }
        }
    }

    /// `FUN_00679d50` + `FUN_00679fb0`: High-speed transport belt spline propulsion (`[min_vel, max_vel]`),
    /// hands-free tracking along `GoCourse`, and sideways drift N2O accumulation (`RidingDrift -> RidingStraight`).
    fn update_rail_physics(
        &mut self,
        dt: f32,
        input: KartInput,
        rail_sampler: &dyn RailSplineSampler,
    ) {
        // 1) `FUN_00679d50`: Sample course spline ahead of kart (min 1.5m so 350 km/h never overshoots).
        let lookahead = (self.speed_ms * 0.04).clamp(1.5, 4.5);
        let Some(sample) = rail_sampler.sample_rail(self.pos, lookahead) else {
            self.exit_rail(true, RailState::ExitCooldown6);
            return;
        };
        if !sample.is_rail {
            self.exit_rail(true, RailState::ExitCooldown6);
            return;
        }

        let target_pos = sample.pos + self.up * self.rail_jump_offset;
        let to_target = target_pos - self.pos;
        let dist = to_target.length();
        if dist < 0.3 || to_target.dot(sample.dir) < 0.0 {
            self.rail_offtrack_s += dt;
            if self.rail_offtrack_s > 0.5 {
                self.rail_reset_requested = true;
            }
            return;
        }
        self.rail_offtrack_s = 0.0;
        self.rail_target_pos = target_pos;

        // Orthonormal rail tangent frame (`+0x7bc`): col0 = +left, col1 = -forward, col2 = +up.
        let col1 = (-sample.dir).normalize_or(-self.forward);
        let col0 = col1.cross(sample.up).normalize_or(self.right);
        let col2 = col0.cross(col1).normalize_or(sample.up);
        self.rail_basis = Mat3::from_cols(col0, col1, col2);

        // 2) `0x67a012..0x67a1c0`: Lock velocity onto spline tangent, clamped to `[min_vel, max_vel]`.
        //    Requires ZERO throttle/steering input — `highSpeed` immediately propels at 300..350 km/h!
        let dir = to_target / dist;
        let cur_spd = self.vel.length();
        let clamped_spd = if cur_spd < self.rail_spec.min_vel {
            self.rail_spec.min_vel
        } else if cur_spd > self.rail_spec.max_vel {
            self.rail_spec.max_vel
        } else {
            self.vel
                .dot(dir)
                .clamp(self.rail_spec.min_vel, self.rail_spec.max_vel)
        };
        self.vel = dir * clamped_spd;
        self.v_fwd = self.vel.dot(self.forward);
        self.v_right = self.vel.dot(self.right);
        self.v_up = self.vel.dot(self.up);
        self.speed_ms = clamped_spd;
        self.speed_kmh = clamped_spd * 3.6;

        // 3) `0x67a1c5..0x67a48f`: Optional throttle/brake/boost modulation during straight rail ride.
        if self.rail_state == RailState::RidingStraight && !self.is_locked {
            if input.throttle > 0.0 {
                let boost_mul = self.current_boost_accel_mul();
                self.force_accum += dir
                    * (self.spec.forward_accel
                        * self.rail_spec.accel_factor
                        * input.throttle
                        * boost_mul);
            } else if input.brake > 0.0 {
                self.force_accum -=
                    dir * (self.spec.backward_accel * self.rail_spec.accel_factor * input.brake);
            }
        }

        // 4) `0x67a48f..0x67a570`: Vertical rail jump offset decay (zero during normal rail ride).
        if self.rail_jump_offset + self.rail_jump_vel >= 0.0 {
            if self.rail_jump_hold_s >= 0.0 {
                self.rail_jump_hold_s -= dt;
            } else {
                let decel = self.rail_jump_offset * self.rail_jump_offset * -1.0e-5;
                self.rail_jump_vel += decel;
                self.rail_jump_offset += self.rail_jump_vel;
            }
        } else {
            self.rail_jump_vel = 0.0;
            self.rail_jump_offset = 0.0;
        }

        // 5) `0x67a570..0x67a9ae`: Drift-preserving N2O charging (`RidingDrift`) vs straight slerp (`RidingStraight`).
        let steer_left = if self.is_locked {
            0.0
        } else {
            input.steer.clamp(-1.0, 1.0) * self.steer_handedness
        };
        let raw_steer = steer_left * (self.spec.base_steer_deg * std::f32::consts::PI / 180.0);
        self.raw_steer_rad = raw_steer;
        self.steer_angle = raw_steer;

        if self.rail_state == RailState::RidingDrift {
            if !self.drift_charging {
                self.drift_charging = true;
                self.drift_charge_time_s = 0.0;
                self.drift_gauge_pending = 0.0;
            }
            self.torque_accum.z += raw_steer * 600.0;
            self.rail_drift_min_s -= dt;

            if self.v_right.abs() >= self.v_fwd * 0.20 {
                // Still angled sideways on the belt: gentle restoring yaw + pitch + angular damp while
                // `accumulate_drift_gauge(dt, true)` charges 2.0x N2O at 300..350 km/h!
                self.torque_accum.z += self.v_right * 1.6;
                let pitch_t = if self.v_fwd <= 0.0 {
                    self.v_up * 2.0
                } else {
                    self.v_up * -2.0
                };
                self.torque_accum.x += pitch_t;
                self.torque_accum -= self.ang_vel * 20.0;
                self.tire_marks_active = true;
            } else {
                self.rail_drift_hold_s -= dt;
                if self.rail_drift_min_s < 0.0 && self.rail_drift_hold_s < 0.0 {
                    self.rail_state = RailState::RidingStraight;
                    self.mini_boost_window_s = 0.5;
                    if self.drift_charging {
                        self.commit_drift_gauge();
                    }
                }
            }
        } else {
            // `RidingStraight`: align chassis smoothly onto the rail spline (`slerp` at rate `3.0 * dt`).
            self.torque_accum.y += raw_steer * 200.0;
            self.torque_accum -= self.ang_vel * 30.0;
            let q_cur = Quat::from_mat3(&self.rail_local_rot).normalize();
            let t = (dt * 3.0).clamp(0.0, 1.0);
            let q_next = q_cur.slerp(Quat::IDENTITY, t).normalize();
            self.rail_local_rot = Mat3::from_quat(q_next);
        }

        // 6) `0x67a9ae..0x67aa26`: Rail gravity (`gravity_vec * mass * rail_spec.gravity_factor`).
        self.force_accum += self.gravity_vec * (self.spec.mass * self.rail_spec.gravity_factor);
    }

    /// `FUN_0067cb00`: Integrates kart position and rail-relative orientation while on a rail.
    fn integrate_rail_motion(&mut self, dt: f32) {
        self.pos += self.vel * dt;
        let step_quat = |q: Quat, w: Vec3, dt: f32| -> (Quat, Mat3) {
            let omega_q = Quat::from_xyzw(w.x, w.y, w.z, 0.0);
            let dq = q * omega_q;
            let q_next = (q + dq * (0.5 * dt)).normalize();
            (q_next, Mat3::from_quat(q_next))
        };
        if self.rail_state == RailState::RidingStraight {
            let q_local = Quat::from_mat3(&self.rail_local_rot).normalize();
            let (_, r_local) = step_quat(q_local, self.ang_vel, dt);
            self.rail_local_rot = r_local;
            self.rot = self.rail_basis * self.rail_local_rot;
            self.quat = Quat::from_mat3(&self.rot).normalize();
        } else {
            let (q_next, r_next) = step_quat(self.quat, self.ang_vel, dt);
            self.quat = q_next;
            self.rot = r_next;
            self.rail_local_rot = self.rail_basis.transpose() * self.rot;
        }
    }

    /// `FUN_00678aa0`: Airborne gravity + angular damping (`-30.0 * ang_vel`).
    /// Tolerates brief `< 40 ms` road-crest/seam micro-hops during `drift_triggering` so bumps
    /// never silently abort N2O charging; on real airtime (`>= 40 ms`), cleanly resets
    /// `is_drifting`/`drift_entry_flag`/`drift_triggering`/`drift_trigger_timer_s` while
    /// preserving `drift_release_grace_s`, `drift_charging`, `drift_gauge_pending`, and
    /// `mini_boost_armed` so landing off a slope seamlessly continues into `拖漂`!
    fn apply_airborne_forces(&mut self) {
        if self.airborne_ms >= 40 {
            self.is_drifting = false;
            self.drift_entry_flag = false;
            self.drift_triggering = false;
            self.drift_trigger_timer_s = 0.0;
        }
        self.prev_steer_angle = 0.0;
        self.force_accum += self.gravity_vec * self.spec.mass;
        self.torque_accum -= self.ang_vel * 30.0;
    }

    /// Air resistance (`-air_resist * vel`, `-air_resist * ang_vel`) + grounded surface drag (`0x678c80`).
    fn apply_air_drag_and_downforce(&mut self, is_on_rail: bool) {
        self.force_accum -= self.vel * self.spec.air_resist;
        self.torque_accum -= self.ang_vel * self.spec.air_resist;

        if is_on_rail || self.on_ground || self.is_magnetic_road {
            let df_mul = match self.ground_surface {
                SurfaceKind::Downforce(m) => m,
                _ => 1.0,
            };
            self.force_accum -= self.vel * (self.speed_ms * self.spec.drag_factor * df_mul);
        }
    }

    fn resolve_floor_obb(&mut self, track: &TrackCollisionWorld, input: KartInput, dt: f32) -> bool {
        let up_scale = self.wheel_rest_len;
        let half_extents = Vec3::new(self.half_width, self.half_length, 0.7 * up_scale);
        let center = self.pos + self.up * up_scale;
        let mut hits = std::mem::take(&mut self.floor_hits_scratch);
        track.query_obb_road_into(
            center,
            self.rot,
            half_extents,
            &mut self.floor_scratch,
            &mut hits,
        );
        let res = self.apply_obb_contact_list(&hits, false, input, dt);
        self.floor_hits_scratch = hits;
        res
    }

    fn resolve_wall_obb(&mut self, track: &TrackCollisionWorld, input: KartInput, dt: f32) -> bool {
        let half_extents = Vec3::new(
            self.half_width,
            self.half_length,
            0.7 * self.wheel_rest_len,
        );
        let center = self.pos + self.up * self.wheel_rest_len;
        let mut hits = std::mem::take(&mut self.wall_hits_scratch);
        track.query_obb_walls_into(
            center,
            self.rot,
            half_extents,
            &mut self.wall_scratch,
            &mut hits,
        );
        let res = self.apply_obb_contact_list(&hits, true, input, dt);
        self.wall_hits_scratch = hits;
        res
    }

    /// Faithful `floorCol` (`0x67aa40`) & `wallCol` (`0x67b630`) OBB contact response:
    /// - Splits contacts by `n.z <= 0.65` (steep wall) vs `n.z > 0.65` (floor/ramp).
    /// - Steep wall: wipes pending drift gauge + disarms mini-boost, applies `-1.5 * v_n` bounce
    ///   plus `min(1.5*|v_n|, 0.6*|v_t|)` horizontal tangential friction, bounded wall-alignment
    ///   yaw torque (`0x67b630:875-926`), low-speed unstuck assist (`0x67aa40:1194-1255`), and
    ///   exact OBB depenetration.
    fn apply_obb_contact_list(
        &mut self,
        hits: &[ObbContact],
        is_wall_pass: bool,
        input: KartInput,
        dt: f32,
    ) -> bool {
        let sub_scale = dt * 500.0;
        let mut hit_steep_wall = false;
        let chassis_center = self.pos + self.up * self.wheel_rest_len;

        for hit in hits {
            // Single-sided `<road>` scene contacts keep their exact authored front-face normal
            // matching native `ToRoad::down` (`0x5cced0`) + `floorCol` (`0x67aa40`).
            // Explicit `ToMesh` walls remain two-sided oriented toward `chassis_center`.
            let signed_center_dist = (chassis_center - hit.center).dot(hit.normal);
            let n = if hit.single_sided {
                hit.normal
            } else if signed_center_dist < 0.0 {
                -hit.normal
            } else {
                hit.normal
            };

            let is_steep_wall =
                hit.surface != SurfaceKind::MagneticRoad && n.z <= DRIVABLE_NORMAL_Z_MIN;

            // In wall pass, skip nearly-flat road triangles while grounded so wheel suspension owns them.
            if is_wall_pass && !is_steep_wall && self.on_ground {
                continue;
            }

            // Skip buried under-road ramp/slab underside caps (e.g. `발판@s0` exit lip `Z=15.11..15.42`
            // flush under the `15.42` bell-tower 1F floor) whose highest vertex never rises above the road!
            if hit.single_sided && is_steep_wall && self.on_ground && hit.tri_max_z <= self.pos.z + 0.08 {
                continue;
            }

            let vn = self.vel.dot(n);
            // Single-sided back-face crossing (`vn >= 0` and chassis is behind the triangle front face,
            // e.g. entering `village_I01` 1F bell tower across `발판@s0@1941/1942`): ignore completely
            // (zero bounce AND zero depenetration, matching `0x67aa40` `dot(n, vel) < 0`!).
            if hit.single_sided && vn >= 0.0 && signed_center_dist <= 0.0 {
                continue;
            }
            if vn < 0.0 {
                self.prev_steer_angle = 0.0;
                let v_n = n * vn;
                let v_t = self.vel - v_n;

                if is_steep_wall {
                    hit_steep_wall = true;
                    let impact_speed = -vn;
                    self.wall_impact_speed = self.wall_impact_speed.max(impact_speed);

                    // `0x67b630:845-848`: genuine steep-wall crash cancels unbanked drift N2O and
                    // disarms mini-boost, while ignoring tiny `< 0.8 m/s` floor/curb seam grazes.
                    if impact_speed > 0.8 {
                        self.cancel_pending_drift_on_crash();
                    }

                    // `0x67b630:849-874`: restitution 0.5 (`-1.5 * v_n`) + tangential friction
                    // `min(1.5 * |v_n|, 0.6 * |v_t|)` with vertical component stripped.
                    let v_t_len = v_t.length();
                    let v_t_dir = if v_t_len > 1e-5 {
                        v_t / v_t_len
                    } else {
                        Vec3::ZERO
                    };
                    let fric = (impact_speed * 1.5).min(v_t_len * 0.6);
                    let mut dv = v_n * (-1.5) - v_t_dir * fric;
                    dv.z = 0.0;
                    self.vel += dv;

                    // `0x67b630:875-926`: Glancing wall-alignment yaw impulse so scraping a guardrail
                    // aligns the kart cleanly along the wall instead of bouncing nose-in or spinning.
                    let d_fwd = n.dot(self.forward);
                    let d_side = n.dot(self.right);
                    let speed_scale = (impact_speed * 0.5).clamp(1.0, 30.0);
                    let yaw_impulse = if (d_fwd * 0.8).abs() <= d_side.abs() {
                        let s = if d_side <= 0.0 { 1.0 } else { -1.0 };
                        d_fwd * s * speed_scale * 0.35
                    } else {
                        let s = if d_fwd <= 0.0 { -1.0 } else { 1.0 };
                        d_side * s * speed_scale * 0.35
                    };
                    if yaw_impulse * self.ang_vel.z <= 1.0 {
                        self.ang_vel.z += yaw_impulse.clamp(-4.0, 4.0);
                    }

                    // `0x67aa40:1194-1255`: Low-speed wall unstuck assist when pushing gas+steer into wall.
                    if self.vel.length_squared() < 100.0
                        && !self.is_drifting
                        && self.on_ground
                        && input.throttle > 0.5
                        && input.steer.abs() > 0.5
                    {
                        let turn_dir = input.steer * self.steer_handedness;
                        self.ang_vel.z += turn_dir * 0.25 * sub_scale;
                        self.vel += self.right * (turn_dir * 0.20 * sub_scale);
                    }
                } else {
                    // `0x67aa40:1120-1140`: Floor / landing impact absorption + gentle pitch/roll damp.
                    let bounce = self.forward.dot(n).abs() * 0.7;
                    self.vel = v_t - v_n * bounce;
                    let tilt_x = n.cross(self.up).dot(self.right);
                    let tilt_y = n.cross(self.up).dot(-self.forward);
                    self.ang_vel.x -= tilt_x * 0.1;
                    self.ang_vel.y -= tilt_y * 0.1;
                }
            }

            // Positional depenetration along outward contact normal so chassis stays flush.
            if hit.penetration > 0.001 && (is_steep_wall || !is_wall_pass) {
                let push_n = if is_steep_wall {
                    Vec3::new(n.x, n.y, 0.0).normalize_or(n)
                } else {
                    n
                };
                self.pos += push_n * hit.penetration.min(0.22);
            }
        }
        hit_steep_wall
    }

    /// `FUN_0067c4e0`: When `1..=3` wheels are grounded (e.g. rolling hard or cresting a slope seam),
    /// casts vertical rays `(0, 0, -2.0)` from `wheel_origin + Vec3::Z` for each ungrounded wheel;
    /// if all 4 corners have drivable road beneath them, adds `+0.18 m/s` vertical cushion to `vel.z`.
    fn apply_partial_wheel_slope_assist(&mut self, track: &TrackCollisionWorld, dt: f32) {
        if !self.on_ground {
            return;
        }
        let mut grounded_count = self.wheel_contact.iter().filter(|&&c| c).count();
        if grounded_count == 0 || grounded_count >= 4 {
            return;
        }
        const CORNERS: [(f32, f32); 4] = [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
        let ray_base = self.pos + self.up * self.wheel_rest_len;
        let rx = self.right * (self.half_width * 0.8);
        let ry = self.forward * (self.half_length * 0.8);
        for (i, &(cx, cy)) in CORNERS.iter().enumerate() {
            if !self.wheel_contact[i] {
                let origin = ray_base + rx * cx + ry * cy + Vec3::Z;
                if track
                    .raycast_track_fast(origin, Vec3::new(0.0, 0.0, -2.0), false, &mut self.ray_scratch)
                    .is_some()
                {
                    grounded_count += 1;
                }
            }
        }
        if grounded_count == 4 {
            self.vel.z += 0.18 * (dt * 500.0);
        }
    }

    fn integrate_orientation(&mut self, dt: f32) {
        // Exact `0x67c730`: save `prev_quat` before integrating so the upright
        // safety guard rewinds & re-integrates with attenuated pitch/roll rates (`* 0.1`).
        let prev_quat = self.quat;

        let integrate = |q: Quat, w: Vec3, dt: f32| -> (Quat, Mat3) {
            let omega_q = Quat::from_xyzw(w.x, w.y, w.z, 0.0);
            let dq = q * omega_q;
            let q_next = (q + dq * (0.5 * dt)).normalize();
            (q_next, Mat3::from_quat(q_next))
        };

        let (q0, r0) = integrate(prev_quat, self.ang_vel, dt);
        self.quat = q0;
        self.rot = r0;

        // Exact `0x67c730:1395-1431`: retry up to 4 times if `rot.col2.z < 0.5` (`> 60 deg` tilt),
        // skipped on `MR` magnetic roads where loops/tubes intentionally invert the chassis.
        if !self.is_magnetic_road {
            for attempt in 0..4 {
                if self.rot.z_axis.z >= 0.5 {
                    break;
                }
                if attempt == 3 {
                    self.ang_vel.x = 0.0;
                    self.ang_vel.y = 0.0;
                } else {
                    self.ang_vel.x *= 0.1;
                    self.ang_vel.y *= 0.1;
                }
                let (qr, rr) = integrate(prev_quat, self.ang_vel, dt);
                self.quat = qr;
                self.rot = rr;
            }
        }
    }
}
