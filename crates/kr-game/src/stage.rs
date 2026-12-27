//! Unified single-player & race stage orchestration (`TimeAttackStage`, `SpeedIndiGameStage`,
//! `ItemIndiGameStage`, `SpeedTeamGameStage`, `ItemTeamGameStage`).

use glam::{Mat3, Quat, Vec3};
use kr_net::{GameControlPacket, GameKartBumpPacket, GameKartPacket, GoNetKart, ItemControlMsg};
use kr_physics::{
    BoostKind, GoPlayKart, KartInput, KartKey, KartKeyEvent, KartPhysOverride, KartPhysSpec,
    N2oSlotKind, RailState, StartPose, SurfaceKind, TrackCollisionWorld,
};
use kr_rho::{ReObject, Vfs};

use crate::ai::AiKart;
use crate::course::{CourseGraph, KartCourseProgress, TrackCatalog};
use crate::items::{
    ActiveHazard, ActiveMagnetPull, ActiveMissile, AiLevelTier, AimItemState, FlagState,
    HazardKind, ItemKind, ItemSlotInventory, ItemTableConfig, RacerItemStatus, RankTier, SpinKind,
    TrappedKind, WorldItemCube, WorldLucciCoin, load_ai_levels,
};
use crate::mission::{ActiveMission, MissionConfig, MissionKind, MissionOutcome};

/// Team assignment matching KartRider Red (`0`) vs Blue (`1`) team rooms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TeamId {
    #[default]
    Red = 0,
    Blue = 1,
}

impl TeamId {
    #[inline]
    pub const fn from_u8(v: u8) -> Self {
        if v == 1 { Self::Blue } else { Self::Red }
    }

    #[inline]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn other(self) -> Self {
        match self {
            Self::Red => Self::Blue,
            Self::Blue => Self::Red,
        }
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Red => "RED TEAM",
            Self::Blue => "BLUE TEAM",
        }
    }

    #[inline]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Red => "RED",
            Self::Blue => "BLUE",
        }
    }
}

/// Authentic KartRider SpeedTeam finish points by 1-based rank (`1st..8th`, Retire = `0`).
/// How far past an arch (along the course) the rider may get without driving through it before the
/// arch counts as missed.
const ARCH_MISS_MARGIN_M: f32 = 20.0;

pub const SPEED_TEAM_POINTS: [u32; 8] = [10, 8, 6, 5, 4, 3, 2, 1];

#[inline]
pub fn speed_team_points_for_rank(rank_1based: usize, finished: bool) -> u32 {
    if !finished || rank_1based == 0 {
        0
    } else {
        SPEED_TEAM_POINTS
            .get(rank_1based - 1)
            .copied()
            .unwrap_or(1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameMode {
    TimeAttack,
    SpeedIndi,
    ItemIndi,
    SpeedTeam,
    ItemTeam,
}

impl GameMode {
    pub fn is_item_mode(self) -> bool {
        matches!(self, Self::ItemIndi | Self::ItemTeam)
    }

    pub fn is_team_mode(self) -> bool {
        matches!(self, Self::SpeedTeam | Self::ItemTeam)
    }
}

/// Phase progression matching `TimeAttackStage` (`0x58f710`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RacePhase {
    Init,
    Countdown(u8),
    Racing,
    FinishHold,
    Finished,
}

/// Authentic KartRider `warpnext` transition phases (`0x82e4f0` + `0x83a4e0`):
/// - Ski-Lift / Escalator mode (`warpMode = 0`, e.g. `ice_R01` 冰山滑雪场):
///   `0..500 ms` fade-out + letterbox in + input lock/ghost + HUD hide →
///   `500..2500 ms` `warpnextcamera_cam` scenic overlook (`500..1000 ms` fade-in) →
///   `2500..3000 ms` fade-out →
///   `3000..4000 ms` teleport to `liftup` (`zeroVel`), unlock input, snap chase cam, fade-in (`3000..3500 ms`) →
///   `4000..4375 ms` end ghost, restore HUD, retract letterbox bars.
/// - Fairy Portal mode (`warpMode = 5`, 26 `<warp inType='fairy'/>` tracks):
///   instant velocity-preserving teleport + dynamic FOV sweep (`outFovAdjust`/`outFovBase`) + luminous flash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WarpPhase {
    #[default]
    Idle,
    SkiFadeOut,
    SkiCutscene,
    SkiCutsceneFadeOut,
    SkiRespawnFadeIn,
    SkiLetterboxExit,
    FairyFlash,
}

/// Active player warp/ski-lift transition state (`0x82e4f0` / `0x83a4e0`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PlayerWarpState {
    pub phase: WarpPhase,
    pub is_fairy: bool,
    pub elapsed_ms: u32,
    pub total_ms: u32,
    pub warp_sec: usize,
    pub target_sec: usize,
    pub entry_pos: Vec3,
    pub target_pos: Vec3,
    pub target_fwd: Vec3,
    pub teleported: bool,
    pub out_fov_adjust: bool,
    pub out_fov_base: f32,
}

impl PlayerWarpState {
    pub const SKI_FADE_MS: u32 = 500;
    pub const SKI_LETTERBOX_MS: u32 = 375;
    pub const SKI_TELEPORT_MS: u32 = 3000;
    pub const SKI_GHOST_END_MS: u32 = 4000;
    pub const SKI_TOTAL_MS: u32 = 4375;

    #[inline]
    pub fn is_active(&self) -> bool {
        self.phase != WarpPhase::Idle
    }

    #[inline]
    pub fn input_locked(&self) -> bool {
        matches!(
            self.phase,
            WarpPhase::SkiFadeOut | WarpPhase::SkiCutscene | WarpPhase::SkiCutsceneFadeOut
        )
    }

    #[inline]
    pub fn is_ghost(&self) -> bool {
        match self.phase {
            WarpPhase::SkiFadeOut
            | WarpPhase::SkiCutscene
            | WarpPhase::SkiCutsceneFadeOut
            | WarpPhase::SkiRespawnFadeIn => true,
            WarpPhase::FairyFlash => self.elapsed_ms < 500,
            _ => false,
        }
    }

    #[inline]
    pub fn use_cutscene_camera(&self) -> bool {
        matches!(
            self.phase,
            WarpPhase::SkiCutscene | WarpPhase::SkiCutsceneFadeOut
        )
    }

    #[inline]
    pub fn hide_hud(&self) -> bool {
        matches!(
            self.phase,
            WarpPhase::SkiFadeOut
                | WarpPhase::SkiCutscene
                | WarpPhase::SkiCutsceneFadeOut
                | WarpPhase::SkiRespawnFadeIn
        )
    }

    /// Cinema letterbox bar extension `0.0..=1.0` (`375 ms` slide in at `0 ms`, `375 ms` retract at `4000 ms`).
    #[inline]
    pub fn letterbox_progress(&self) -> f32 {
        match self.phase {
            WarpPhase::SkiFadeOut => {
                (self.elapsed_ms as f32 / Self::SKI_LETTERBOX_MS as f32).clamp(0.0, 1.0)
            }
            WarpPhase::SkiCutscene
            | WarpPhase::SkiCutsceneFadeOut
            | WarpPhase::SkiRespawnFadeIn => 1.0,
            WarpPhase::SkiLetterboxExit => {
                let rem = self.elapsed_ms.saturating_sub(Self::SKI_GHOST_END_MS);
                (1.0 - rem as f32 / Self::SKI_LETTERBOX_MS as f32).clamp(0.0, 1.0)
            }
            WarpPhase::Idle | WarpPhase::FairyFlash => 0.0,
        }
    }

    /// Black fade overlay alpha `0.0..=1.0` (`0.002/ms` = exact `500 ms` ramps at `0/500/2500/3000 ms`).
    #[inline]
    pub fn fade_black_alpha(&self) -> f32 {
        match self.phase {
            WarpPhase::SkiFadeOut => {
                (self.elapsed_ms as f32 / Self::SKI_FADE_MS as f32).clamp(0.0, 1.0)
            }
            WarpPhase::SkiCutscene => {
                let dt = self.elapsed_ms.saturating_sub(500);
                if dt < Self::SKI_FADE_MS {
                    (1.0 - dt as f32 / Self::SKI_FADE_MS as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            }
            WarpPhase::SkiCutsceneFadeOut => {
                let dt = self.elapsed_ms.saturating_sub(2500);
                (dt as f32 / Self::SKI_FADE_MS as f32).clamp(0.0, 1.0)
            }
            WarpPhase::SkiRespawnFadeIn => {
                let dt = self.elapsed_ms.saturating_sub(Self::SKI_TELEPORT_MS);
                if dt < Self::SKI_FADE_MS {
                    (1.0 - dt as f32 / Self::SKI_FADE_MS as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            }
            WarpPhase::Idle | WarpPhase::SkiLetterboxExit | WarpPhase::FairyFlash => 0.0,
        }
    }

    /// Brief luminous portal flash alpha for instant `<warp inType='fairy'/>` warps.
    #[inline]
    pub fn fairy_flash_alpha(&self) -> f32 {
        if self.phase != WarpPhase::FairyFlash || self.elapsed_ms >= 420 {
            return 0.0;
        }
        let u = (1.0 - self.elapsed_ms as f32 / 420.0).clamp(0.0, 1.0);
        0.72 * u * u
    }

    /// Dynamic 4:3 hFOV sweep during `<warp outFovAdjust='true' outFovBase='...'/>` (`0x82e4f0`).
    #[inline]
    pub fn fairy_fov_override(&self, base_hfov_deg: f32) -> Option<f32> {
        if self.phase != WarpPhase::FairyFlash
            || !self.out_fov_adjust
            || self.out_fov_base <= 1.0
            || self.elapsed_ms >= self.total_ms
        {
            return None;
        }
        let raw = base_hfov_deg * (self.elapsed_ms as f32 / self.out_fov_base);
        Some(raw.clamp(65.0, base_hfov_deg.max(105.0)))
    }
}

/// Audio/UI events emitted by `RaceWorld::step`.
#[derive(Debug, Clone, PartialEq)]
pub enum RaceEvent {
    CountdownTick(u8),
    RaceGo,
    LapAdvance {
        racer_idx: usize,
        new_lap: i32,
        total_laps: i32,
        is_final: bool,
    },
    WrongWayChanged {
        racer_idx: usize,
        wrong_way: bool,
    },
    Respawn {
        racer_idx: usize,
    },
    ItemPickedUp {
        racer_idx: usize,
        item: ItemKind,
    },
    /// Fired whenever ANY racer smashes an ItemCube (even when their 2 slots are full) so
    /// `itemCube/fired01.1s` shatter shards and `itemCube/eaten.ogg` always trigger authentically.
    ItemCubeBroken {
        cube_idx: usize,
        pos: Vec3,
        racer_idx: usize,
        item: Option<ItemKind>,
    },
    ItemUsed {
        racer_idx: usize,
        item: ItemKind,
    },
    ItemHit {
        attacker_idx: usize,
        target_idx: usize,
        item: ItemKind,
        blocked: bool,
    },
    /// `GoItemEmp` (`0x692e10`) cancelled an active `GoItemUfo` on `target_idx` (same team!),
    /// triggering `emp/fired01.1s` (lightning-zapped falling UFO) and `emp/affecting.ogg`.
    EmpClearedUfo {
        caster_idx: usize,
        target_idx: usize,
    },
    /// `GoItemAngel` activated team-wide halo/wings (`angel/affecting.ogg`).
    AngelAffect {
        caster_idx: usize,
    },
    /// `GoItemCloud` entered its `666 ms` `Remove` dissipation (`cloud/item02.1s`, `cloud/disappear.ogg`).
    CloudDissipate {
        pos: Vec3,
    },
    /// `WaterBomb` / `TimeBomb` transitioned from `Use` (`1000 ms` sky launch/fall) into `Set`
    /// (`1000 ms` erupting ground water dome, `GoItemWaterBomb::onStateChange` `0x74871f`).
    WaterBombDetonate {
        pos: Vec3,
        kind: ItemKind,
    },
    /// Player began holding `Ctrl` to aim a targeted item (`Rocket` / `Magnet`, `0x65aba0` / `0x65fc00`).
    ItemAimStart {
        item: ItemKind,
    },
    /// Player released `Ctrl` without red `OnTarget` lock-on (`0x65ace0` / `0x65fcb0`, plays `misfire.ogg`).
    ItemMisfire {
        item: ItemKind,
    },
    /// Player swapped item slots 0 and 1 via `Alt`/`Tab` (`0x5238e0`, plays `slot_changer.flac`).
    ItemSlotSwapped,
    /// Player collected a 3D `ToLucci` track coin (`0x5960b0`, plays `lucci/eaten.ogg`).
    CoinCollected {
        count: u16,
        total: u16,
    },
    /// Incoming targeted attack warning (`Alert` pulsing red crosshair + `waterFly/firing.ogg`).
    IncomingWarning {
        item: ItemKind,
    },
    MiniBoost {
        racer_idx: usize,
    },
    StartBoost {
        racer_idx: usize,
    },
    BoostZone {
        racer_idx: usize,
    },
    JumpZone {
        racer_idx: usize,
    },
    WallCrash {
        racer_idx: usize,
        impact_speed: f32,
    },
    KartBump {
        racer_idx: usize,
        impact_speed: f32,
    },
    N2oEarned {
        racer_idx: usize,
    },
    /// Fired when a team's shared SpeedTeam gauge hits `100%`, upgrading held Red N2O to Blue Team Boosters!
    TeamBoosterReady {
        team: TeamId,
    },
    RacerFinished {
        racer_idx: usize,
        rank: usize,
        time_ms: u32,
    },
    MissionStart,
    MissionCountdownTick(u8),
    MissionCheckpoint {
        bonus_ms: u32,
    },
    MissionTargetHit {
        hits: u8,
        needed: u8,
    },
    MissionCollision {
        count: u32,
        max: u32,
    },
    MissionPassed {
        time_ms: u32,
    },
    MissionFailed {
        reason: String,
    },
    RaceOver,
}

#[derive(Debug, Clone)]
pub struct RemoteKartConfig {
    pub slot: u8,
    pub name: String,
    pub team: TeamId,
    pub kart_id: i16,
    pub kart_folder: String,
    pub char_name: String,
}

#[derive(Debug, Clone)]
pub struct RemoteKart {
    pub slot: u8,
    pub name: String,
    pub team: TeamId,
    pub kart_id: i16,
    pub kart_folder: String,
    pub char_name: String,
    pub net: GoNetKart,
    pub steer_angle: f32,
    pub progress: KartCourseProgress,
    pub inventory: ItemSlotInventory,
    pub status: RacerItemStatus,
    pub finished: bool,
    pub finish_time_ms: Option<u32>,
    pub last_bump_ms: u32,
    pub last_local_impulse_ms: u32,
    pub last_remote_impulse_ms: u32,
    pub last_bump_tx_ms: u32,
    pub n2o_charges: u8,
    pub ping_ms: u16,
    pub disconnected: bool,
    last_rx_world_ms: u32,
    has_rx_packet: bool,
}

impl RemoteKart {
    pub fn spawn_at(cfg: &RemoteKartConfig, start: &StartPose, course: &CourseGraph) -> Self {
        let mut net = GoNetKart::default();
        let quat = quat_from_start_pose(start);
        net.pos = start.pos;
        net.target_pos = start.pos;
        net.quat = quat;
        net.target_quat = quat;
        net.rot = Mat3::from_quat(quat);
        net.forward = (-net.rot.y_axis).normalize_or(start.forward.normalize_or(Vec3::Y));
        net.up = net.rot.z_axis.normalize_or(start.up.normalize_or(Vec3::Z));
        Self {
            slot: cfg.slot,
            name: cfg.name.clone(),
            team: cfg.team,
            kart_id: cfg.kart_id,
            kart_folder: cfg.kart_folder.clone(),
            char_name: cfg.char_name.clone(),
            net,
            steer_angle: 0.0,
            progress: KartCourseProgress::at_start(course),
            inventory: ItemSlotInventory::new(),
            status: RacerItemStatus::default(),
            finished: false,
            finish_time_ms: None,
            last_bump_ms: 0,
            last_local_impulse_ms: 0,
            last_remote_impulse_ms: 0,
            last_bump_tx_ms: 0,
            n2o_charges: 0,
            ping_ms: 0,
            disconnected: false,
            last_rx_world_ms: 0,
            has_rx_packet: false,
        }
    }

    pub fn boost_kind(&self) -> BoostKind {
        boost_kind_from_u8(self.net.boost_state)
    }
}

#[derive(Debug, Clone)]
pub struct RaceConfig {
    pub track_id: String,
    pub mode: GameMode,
    pub speed_type: u8,
    pub kart_id: i16,
    /// Optional explicit VFS kart model folder (synchronized via [`crate::KartCatalog`]).
    pub kart_folder: Option<String>,
    /// Optional per-kart physics overrides loaded from JSON (`--kart-config`).
    pub kart_override: Option<KartPhysOverride>,
    pub ai_count: usize,
    pub ai_difficulty_pt: u32,
    pub laps_override: Option<i32>,
    pub skip_countdown: bool,
    pub local_slot: u8,
    pub player_team: TeamId,
    pub player_name: String,
    pub char_name: String,
    pub remote_racers: Vec<RemoteKartConfig>,
    /// Optional Time Attack (`计时赛`) shadow / ghost replay to race alongside.
    pub ghost_track: Option<kr_store::GhostTrack>,
    /// True when `ghost_track` is a leaderboard rival (gold shadow) instead of own PB (cyan).
    pub ghost_is_server_record: bool,
    /// True when watching a recorded Top 10 ghost from the exact player chase camera (`第一视角`).
    pub replay_watch_mode: bool,
    /// Optional 1-based leaderboard rank shown on the Replay Watch HUD banner (`0` = unranked).
    pub replay_watch_rank: u32,
    /// Persistent Personal Best finish time from the control-plane database (displayed in HUD `BEST`).
    pub db_best_time_ms: Option<u32>,
    /// Optional Story Mode or Driver License mission specification (`None` = standard racing).
    pub mission: Option<MissionConfig>,
}

impl Default for RaceConfig {
    fn default() -> Self {
        Self {
            track_id: "village_R01".into(),
            mode: GameMode::TimeAttack,
            speed_type: 2,
            kart_id: 0,
            kart_folder: None,
            kart_override: None,
            ai_count: 0,
            ai_difficulty_pt: 65,
            laps_override: None,
            skip_countdown: false,
            local_slot: 0,
            player_team: TeamId::Red,
            player_name: "Player".into(),
            char_name: "dao".into(),
            remote_racers: Vec::new(),
            ghost_track: None,
            ghost_is_server_record: false,
            replay_watch_mode: false,
            replay_watch_rank: 0,
            db_best_time_ms: None,
            mission: None,
        }
    }
}

/// Unified snapshot of either the player kart (`0`) or an AI opponent (`1..=N`).
#[derive(Debug, Clone)]
pub struct RacerSummary {
    pub index: usize,
    pub name: String,
    pub is_player: bool,
    pub team: TeamId,
    pub pos: Vec3,
    pub rot: Mat3,
    pub forward: Vec3,
    pub speed_kmh: f32,
    pub lap: i32,
    pub total_progress: f32,
    pub rank: usize,
    pub finished: bool,
    pub finish_time_ms: Option<u32>,
    pub is_wrong_way: bool,
    pub is_drifting: bool,
    pub is_boosting: bool,
    pub boost_kind: BoostKind,
    pub drift_gauge: f32,
    pub drift_gauge_pending: f32,
    pub mini_boost_window_s: f32,
    pub slots: [Option<ItemKind>; 2],
    pub n2o_charges: u8,
    pub n2o_slots: [N2oSlotKind; 3],
    pub team_points: u32,
    pub reward_rp: u32,
    pub reward_lucci: u32,
    pub ping_ms: u16,
    pub disconnected: bool,
    pub status: RacerItemStatus,
}

#[derive(Debug, Clone, Copy)]
struct SafeRespawnPose {
    sec_id: usize,
    sec_s: f32,
    pos: Vec3,
    dir: Vec3,
}

pub struct RaceWorld {
    pub config: RaceConfig,
    pub track: TrackCollisionWorld,
    pub course: CourseGraph,
    pub start_pose: StartPose,
    /// Precomputed minimum drivable (non-`Reset`) road `Z` per `CourseSection` for fast
    /// zero-allocation cliff/chasm fall detection without false-triggering on downhill jumps.
    section_min_road_z: Vec<f32>,
    /// Cumulative ms the player has been falling below or stranded off the active track corridor.
    off_track_fall_ms: u32,
    /// Most recent verified flat drivable road pose snapshot (fallback if spline rewind fails).
    last_safe_road: Option<SafeRespawnPose>,
    last_safe_record_ms: u32,
    pub item_tables: ItemTableConfig,
    pub cubes: Vec<WorldItemCube>,
    pub luccis: Vec<WorldLucciCoin>,
    pub hazards: Vec<ActiveHazard>,
    /// Active hold-Ctrl Rocket / Magnet aiming state (`0x65d3c0` / `0x660550`).
    pub player_aim: Option<AimItemState>,
    /// Live 3D homing projectiles (`Rocket` 1500 ms parabolic arc, `WaterFly` 1800 ms).
    pub active_missiles: Vec<ActiveMissile>,
    /// Live magnetic pull tethers (`Magnet` 3000 ms, 4000N force per `0x660550`).
    pub active_magnets: Vec<ActiveMagnetPull>,
    /// Active Flag Practice state (`0x26`, `village_C113`).
    pub flag_state: Option<FlagState>,
    /// Timestamp until which the incoming red `Alert` crosshair flashes on player HUD.
    pub player_incoming_alert_until_ms: u32,
    prev_item_held: bool,
    /// Road section `zone_tag` (`name2`) events already triggered during this run.
    triggered_road_zones: Vec<String>,

    pub player: GoPlayKart,
    pub player_progress: KartCourseProgress,
    pub player_inventory: ItemSlotInventory,
    pub player_status: RacerItemStatus,
    /// Active ski-lift / fairy portal `warpnext` transition state (`0x82e4f0` + `0x83a4e0`).
    pub player_warp: PlayerWarpState,
    /// One-shot hint to `DriveCameraman` to snap immediately behind the kart (after warp or respawn).
    pub camera_snap_requested: bool,
    /// Total count of manual/auto respawns during this race session (used for telemetry & tests).
    pub respawn_count: u32,
    pub player_finished: bool,
    pub player_finish_ms: Option<u32>,
    /// Race clock (`elapsed_race_ms`) when the first racer (player, remote, or AI) finished.
    pub first_finish_ms: Option<u32>,
    /// Local `now_ms` deadline (10,000 ms after the first racer finishes) for remaining racers.
    pub finish_deadline_ms: Option<u32>,
    /// Authoritative server remaining ms before the room returns to Waiting Lobby.
    pub server_finish_countdown_ms: Option<u32>,
    player_prev_pos: Vec3,
    /// Check-point arches of the active gate mission, ordered along the course (track geometry).
    pub arch_gates: Vec<crate::course::ArchGate>,
    /// Player position at the previous arch check (`None` right after a respawn/teleport, so a
    /// reposition can never count as driving through an arch).
    gate_check_pos: Option<Vec3>,
    last_wall_sfx_ms: u32,
    last_bump_sfx_ms: u32,

    pub ai_karts: Vec<AiKart>,
    pub remote_karts: Vec<RemoteKart>,
    pub local_ping_ms: u16,
    pub local_disconnected: bool,
    pub bumped_last_step: bool,
    /// Outbound PvP elastic reaction impulses queued by `resolve_kart_bumps()` for binary relay.
    pub pending_remote_bumps: Vec<GameKartBumpPacket>,
    /// Outbound PvP Item Mode control events (`NetPacket::Control`) queued for binary relay.
    pub pending_remote_controls: Vec<GameControlPacket>,
    pub racers_order: Vec<usize>,
    pub lap_splits_ms: Vec<u32>,
    /// Shared `SpeedTeam` blue team booster gauge (`0.0..=1.0`, `[0] = Red`, `[1] = Blue`, `0x80656f`).
    pub team_booster_gauge: [f32; 2],
    /// Remaining ms for HUD team-booster upgrade celebration pulse (`[0] = Red`, `[1] = Blue`).
    pub team_booster_flash_ms: [u32; 2],

    pub now_ms: u32,
    pub phase: RacePhase,
    race_start_ms: u32,
    finish_hold_until_ms: u32,
    prev_start_throttle: bool,
    start_boost_armed: bool,
    start_boost_fired: bool,
    /// True while server microsecond clock sync owns countdown phase transitions (`Init -> 3 -> 2 -> 1 -> GO!`)
    /// so local `step()` never advances countdown ticks a frame early.
    pub network_countdown_locked: bool,
    /// True once countdown tones (`count_n` x3 + `count_go`) have been pre-scheduled sample-accurately
    /// into `AudioMixer`, preventing duplicate immediate triggers in `dispatch_audio`.
    pub countdown_audio_scheduled: bool,
    prev_wrong_way: bool,
    last_wrong_way_sfx_ms: u32,
    rng_state: u64,
    pub events: Vec<RaceEvent>,
    /// Recorded 20 Hz ghost keyframes of the local player's current attempt.
    pub ghost_samples: Vec<kr_store::GhostSample>,
    ghost_last_sample_ms: u32,
    /// Loaded Time Attack shadow replay racing alongside the player (zero physical collision).
    pub active_ghost: Option<kr_store::GhostTrack>,
    pub ghost_is_server_record: bool,
    pub ghost_pose: Option<kr_store::GhostPose>,
    /// True while playback is paused in Time Attack watch mode (`Space` or Play/Pause button).
    pub replay_paused: bool,
    /// Completed `GhostTrack` populated once on finish for control-plane upload (`POST /api/runs`).
    pub pending_finished_ghost: Option<kr_store::GhostTrack>,
    /// Per-kart engine/booster audio family from `kart/<folder>/param.bml` (`EngineSound`,
    /// e.g. `"lovelove1"`, `"cotton6"`, `"sweepi1"`, `"bike"`, fallback `"pro"`).
    pub engine_sound_family: String,
    /// Optional active Story Mode or Driver License mission runtime state.
    pub mission: Option<ActiveMission>,
}

impl RaceWorld {
    pub fn from_vfs(vfs: &Vfs, config: RaceConfig) -> Result<Self, String> {
        let catalog = TrackCatalog::load(vfs);
        let meta = catalog.get(&config.track_id).cloned();
        let folder = meta
            .as_ref()
            .map(|m| m.folder.clone())
            .unwrap_or_else(|| config.track_id.clone());
        let laps = config
            .laps_override
            .unwrap_or_else(|| meta.as_ref().map(|m| m.laps).unwrap_or(2));

        let track_path = format!("track/{folder}/track.1s");
        let bytes = vfs
            .read(&track_path)
            .or_else(|_| vfs.read(&format!("track/{folder}/track_cn.1s")))
            .map_err(|e| format!("failed to read {track_path}: {e}"))?;
        let root =
            kr_rho::parse_reobject(&bytes).map_err(|e| format!("parse {track_path}: {e}"))?;

        let item_tables = ItemTableConfig::load(vfs);
        let ai_tiers = load_ai_levels(vfs);
        let ai_tier = ai_tiers
            .iter()
            .find(|t| config.ai_difficulty_pt >= t.min_pt && config.ai_difficulty_pt <= t.max_pt)
            .cloned()
            .unwrap_or(AiLevelTier {
                min_pt: 50,
                max_pt: 55,
                difficulty: "normal".into(),
                min_interval_ms: 4000,
                max_interval_ms: 10000,
                speed: 50.0,
                accel: 18.0,
            });

        let resolved_engine = config.kart_folder.as_deref().and_then(|kf| {
            vfs.read_bml(&format!("KartRider/kart/{kf}/param@cn.bml"))
                .or_else(|_| vfs.read_bml(&format!("KartRider/kart/{kf}/param.bml")))
                .ok()
                .and_then(|bml| {
                    fn find_eng(n: &kr_rho::BinXmlNode) -> Option<String> {
                        for (k, v) in &n.attrs {
                            if k.eq_ignore_ascii_case("enginesound") && !v.trim().is_empty() {
                                return Some(v.trim().to_string());
                            }
                        }
                        for c in &n.children {
                            if let Some(found) = find_eng(c) {
                                return Some(found);
                            }
                        }
                        None
                    }
                    find_eng(&bml)
                })
        });

        // Load native `kart/<folder>/param.bml` `<BodyParam>` tuning for Practice Kart variants
        // that share `kart_id = 0` (`practiceblack0..5` G3 engine upgrade earned via exam `0x17`,
        // plus `practiceR4` when spawned under `kart_id = 0`).
        let practice_body_param = if config.kart_id == 0 {
            config.kart_folder.as_deref().and_then(|kf| {
                let low = kf.to_ascii_lowercase();
                if low.starts_with("practiceblack") || low == "practicer4" {
                    vfs.read_bml(&format!("KartRider/kart/{kf}/param.bml"))
                        .or_else(|_| vfs.read_bml(&format!("kart/{kf}/param.bml")))
                        .ok()
                } else {
                    None
                }
            })
        } else {
            None
        };

        let mut world = Self::from_track_object(&root, laps, item_tables, &ai_tier, config)?;
        world.course.load_warp_config(vfs, &folder);
        if let Some(ref bml) = practice_body_param {
            world.player.spec.apply_body_param_bml(bml);
        }
        if let Some(eng) = resolved_engine {
            world.engine_sound_family = eng;
        }
        Ok(world)
    }

    pub fn from_track_object(
        root: &ReObject,
        total_laps: i32,
        item_tables: ItemTableConfig,
        ai_tier: &AiLevelTier,
        config: RaceConfig,
    ) -> Result<Self, String> {
        let track = TrackCollisionWorld::from_track(root);
        let course = CourseGraph::from_track(root, total_laps)?;
        let cubes = WorldItemCube::collect_from_track(root);
        let luccis = WorldLucciCoin::collect_from_track(root);

        // Matching `GoCourse::init` (`0x774e62..0x774fa7`): use the primary course section's
        // starting waypoint (`wp0.pos - 0.5 * fwd`, `wp0.dir`, `Z`) instead of `ToDummy "start"`,
        // which may be rotated 180° or placed off the track road (`northeu_R01`, `forest_R02`, etc.).
        // Exception: enclosed 2-section practice plazas (`village_C005`) place `ToDummy "start"`
        // inside the plaza while `wp0` sits behind the arena fence — prefer `ToDummy "start"` there!
        let start_pose = if course.sections.len() <= 2 {
            track.primary_start().cloned()
        } else {
            None
        }
        .or_else(|| {
            course
                .sections
                .get(course.start_section)
                .and_then(|first| {
                    let pos = first
                        .waypoints
                        .first()
                        .copied()
                        .or_else(|| (!first.portal_tris.is_empty()).then_some(first.portal_center))?;
                    let fwd = first
                        .wp_dirs
                        .first()
                        .copied()
                        .filter(|d| d.length_squared() > 0.01)
                        .unwrap_or(first.portal_normal);
                    if fwd.length_squared() < 0.01 {
                        return None;
                    }
                    let fwd = fwd.normalize();
                    Some(pose_from_pos_dir_up(
                        "start",
                        pos - fwd * 0.5,
                        fwd,
                        Vec3::Z,
                    ))
                })
        })
        .or_else(|| track.primary_start().cloned())
        .unwrap_or_else(|| pose_from_pos_dir_up("start", Vec3::Z * 1.2, Vec3::Y, Vec3::Z));

        let mut spec = KartPhysSpec::from_kart_id(config.kart_id, config.speed_type)
            .or_else(|| KartPhysSpec::rider_school(config.speed_type))
            .expect("valid KartPhysSpec");
        if let Some(ov) = &config.kart_override {
            spec.apply_override(ov);
        }

        let mission_rivals = config
            .mission
            .as_ref()
            .map(|m| m.rivals.clone())
            .unwrap_or_default();

        // Precompute the complete sorted list of active starting-line grid slots BEFORE spawning
        // any racer so all 1..=8 racers line up symmetrically on the EXACT same starting line
        // (`back = 0.0`) with deterministic identical positions across all multiplayer peers!
        let mut used_slots = vec![config.local_slot as usize];
        for rc in &config.remote_racers {
            used_slots.push(rc.slot as usize);
        }
        let mut ai_assigned_slots: Vec<usize> = Vec::new();
        let mut next_grid_slot = 0usize;
        if !mission_rivals.is_empty() {
            for mr in &mission_rivals {
                let starts_on_grid =
                    !mr.is_target_dummy && mr.start_lead_m <= 0.5 && mr.dummy_name.is_none();
                if starts_on_grid {
                    while used_slots.contains(&next_grid_slot) {
                        next_grid_slot += 1;
                    }
                    used_slots.push(next_grid_slot);
                    ai_assigned_slots.push(next_grid_slot);
                } else {
                    ai_assigned_slots.push(usize::MAX);
                }
            }
        } else {
            for _ in 0..config.ai_count {
                while used_slots.contains(&next_grid_slot) {
                    next_grid_slot += 1;
                }
                used_slots.push(next_grid_slot);
                ai_assigned_slots.push(next_grid_slot);
            }
        }
        let mut active_grid_slots = used_slots.clone();
        active_grid_slots.sort_unstable();
        active_grid_slots.dedup();
        let start_corridor = probe_start_line_corridor(&start_pose, &track);

        let mut player = GoPlayKart::new(spec);
        let player_start = grid_slot_pose(
            &start_pose,
            config.local_slot as usize,
            &active_grid_slots,
            start_corridor,
            Some(&track),
        );
        player.spawn_at(&player_start, Some(&track));

        let mut remote_karts = Vec::with_capacity(config.remote_racers.len());
        for rc in &config.remote_racers {
            let slot_pose = grid_slot_pose(
                &start_pose,
                rc.slot as usize,
                &active_grid_slots,
                start_corridor,
                Some(&track),
            );
            remote_karts.push(RemoteKart::spawn_at(rc, &slot_pose, &course));
        }

        let mut ai_karts = Vec::with_capacity(config.ai_count);
        let ai_names = ["Bazzi", "Dao", "Dizni", "Marid", "Mos", "Ethi", "Uni"];
        let start_delay = if config.skip_countdown { 0 } else { 7000 };
        let ai_base = 1 + remote_karts.len();
        let mut team_counts = [0usize; 2];
        team_counts[config.player_team.index()] += 1;
        for rc in &config.remote_racers {
            team_counts[rc.team.index()] += 1;
        }

        if !mission_rivals.is_empty() {
            for (i, mr) in mission_rivals.iter().enumerate() {
                let slot_idx = ai_assigned_slots[i];
                let slot_pose = if slot_idx == usize::MAX {
                    start_pose.clone()
                } else {
                    grid_slot_pose(
                        &start_pose,
                        slot_idx,
                        &active_grid_slots,
                        start_corridor,
                        Some(&track),
                    )
                };
                // Map mission `difficulty_pt` (`0..=200`) cleanly to AI cruise speed (`26..=62 m/s`).
                let speed_ms = if mr.is_target_dummy {
                    0.0
                } else if let Some(s) = mr.explicit_speed_ms {
                    // Original challenge data (ChallengeItemStage per-rival speed vector): exact.
                    s
                } else {
                    (28.0 + (mr.difficulty_pt as f32) * 0.22).clamp(28.0, 62.0)
                };
                let rival_tier = AiLevelTier {
                    min_pt: mr.difficulty_pt,
                    max_pt: mr.difficulty_pt,
                    difficulty: "mission".into(),
                    min_interval_ms: 4500,
                    max_interval_ms: 9500,
                    speed: speed_ms,
                    accel: (14.0 + (mr.difficulty_pt as f32) * 0.08).clamp(14.0, 30.0),
                };
                let mut ai = AiKart::spawn_at(
                    ai_base + i,
                    &mr.name,
                    &slot_pose,
                    &course,
                    &rival_tier,
                    start_delay,
                );
                ai.char_name = mr.char_name.clone();
                ai.team = mr.team;
                ai.is_stationary_target = mr.is_target_dummy;
                // Mission rivals (license bosses) are scripted at an exact authored speed on the
                // plain `ai_path` centreline. The generic AI-cast personality (pace ±3 %, lane
                // ±2 m, plus its weave/apex-pull) would make the boss hold a slightly different
                // line than the original and slow it below the challenge data speed.
                if !mr.is_target_dummy {
                    ai.use_authored_mission_pace();
                }
                if mr.is_target_dummy {
                    let mid = config
                        .mission
                        .as_ref()
                        .map(|m| m.mission_id.as_str())
                        .unwrap_or("");
                    let dn = mr.dummy_name.as_deref().unwrap_or("");
                    if dn.eq_ignore_ascii_case("iron")
                        || ((mid.eq_ignore_ascii_case("0x14") || mid.eq_ignore_ascii_case("0x16"))
                            && dn.eq_ignore_ascii_case("target0"))
                    {
                        ai.is_iron_target = true;
                        ai.target_model_name = Some("iron".into());
                    } else if dn.eq_ignore_ascii_case("target_scaver") {
                        ai.target_model_name = Some("scaver".into());
                    } else if dn.eq_ignore_ascii_case("target_brodi") {
                        ai.target_model_name = Some("brodi".into());
                    } else if mid.eq_ignore_ascii_case("0x04") {
                        ai.target_model_name = Some("target2".into());
                    } else if !mid.eq_ignore_ascii_case("0x26") {
                        ai.target_model_name = Some("target".into());
                    }
                }
                let dummy_pos = mr.dummy_name.as_deref().and_then(|dn| {
                    course
                        .dummy_targets
                        .iter()
                        .find(|(n, _)| n.eq_ignore_ascii_case(dn))
                        .map(|(_, p)| *p)
                });
                let dummy_rot = mr.dummy_name.as_deref().and_then(|dn| {
                    course
                        .dummy_target_rots
                        .iter()
                        .find(|(n, _)| n.eq_ignore_ascii_case(dn))
                        .map(|(_, r)| *r)
                });
                if mr.start_lead_m > 0.5 || dummy_pos.is_some() {
                    ai.place_for_mission(mr.start_lead_m, dummy_pos, dummy_rot, &course, &track);
                }
                ai_karts.push(ai);
            }
        } else {
            for i in 0..config.ai_count {
                let slot_idx = ai_assigned_slots[i];
                let slot_pose = grid_slot_pose(
                    &start_pose,
                    slot_idx,
                    &active_grid_slots,
                    start_corridor,
                    Some(&track),
                );
                let name = ai_names.get(i).copied().unwrap_or("Bot");
                let mut ai = AiKart::spawn_at(
                    ai_base + i,
                    name,
                    &slot_pose,
                    &course,
                    ai_tier,
                    start_delay,
                );
                // Balance Red vs Blue teams; ties break opposite the player first so 1v1 / 2v2 / 4v4 stay fair!
                let assign_team = if team_counts[0] < team_counts[1] {
                    TeamId::Red
                } else if team_counts[1] < team_counts[0] {
                    TeamId::Blue
                } else {
                    config.player_team.other()
                };
                ai.team = assign_team;
                team_counts[assign_team.index()] += 1;
                ai_karts.push(ai);
            }
        }

        let mut player_inventory = ItemSlotInventory::new();
        let lucci_count = luccis.len() as u16;
        let mut flag_state = None;
        let active_mission = config.mission.clone().map(|mcfg| {
            if let Some(i0) = mcfg.parsed_itemslot0() {
                player_inventory.push_item(i0);
            }
            if let Some(i1) = mcfg.parsed_itemslot1() {
                player_inventory.push_item(i1);
            }
            if mcfg.special_drill == "flag_run" {
                let target_pos = course
                    .dummy_targets
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case("target0"))
                    .map(|(_, p)| *p)
                    .or_else(|| ai_karts.first().map(|a| a.pos))
                    .unwrap_or(start_pose.pos + start_pose.forward * 40.0);
                let portal_pos = course
                    .dummy_targets
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case("portal0"))
                    .map(|(_, p)| *p)
                    .unwrap_or(start_pose.pos);
                flag_state = Some(FlagState {
                    holder_idx: if ai_karts.is_empty() { None } else { Some(ai_base) },
                    pos: target_pos,
                    portal_pos,
                    delivered: false,
                });
            }
            let total_dist = course.primary_loop_length * (total_laps.max(1) as f32);
            ActiveMission::new_with_coins(mcfg, total_dist, lucci_count)
        });
        // Ordered check-point arches: read from the track geometry; fall back to synthesized arches at
        // the configured fractions only on tracks that have none placed.
        let mut active_mission = active_mission;
        let mut arch_gates = Vec::new();
        if let Some(m) = active_mission.as_mut().filter(|m| m.config.gate_count > 0) {
            arch_gates = course.collect_arch_gates(root);
            if arch_gates.is_empty() && !m.config.gate_progress.is_empty() {
                arch_gates = course.arch_gates_at_fractions(&m.config.gate_progress, 30.0);
            }
            arch_gates.truncate(m.config.gate_count as usize);
            m.set_gate_distances(arch_gates.iter().map(|g| g.dist_m).collect());
        }

        let phase = if config.skip_countdown {
            RacePhase::Racing
        } else {
            RacePhase::Init
        };
        let total = 1 + remote_karts.len() + ai_karts.len();
        let prog = KartCourseProgress::at_start(&course);

        let canon_speed = kr_store::canonical_speed_type(config.speed_type);
        let active_ghost = config.ghost_track.clone().filter(|gt| {
            gt.track_id.eq_ignore_ascii_case(&config.track_id)
                && kr_store::canonical_speed_type(gt.speed_type) == canon_speed
        });
        let ghost_is_server_record = active_ghost.is_some() && config.ghost_is_server_record;
        let ghost_pose = active_ghost.as_ref().and_then(|g| g.sample_at(0));
        if config.replay_watch_mode {
            if let Some(gp) = ghost_pose {
                let quat = gp.rot.normalize();
                let rot = glam::Mat3::from_quat(quat);
                player.pos = gp.pos;
                player.quat = quat;
                player.rot = rot;
                player.right = rot.x_axis;
                player.forward = -rot.y_axis;
                player.up = rot.z_axis;
                if config.skip_countdown {
                    player.speed_kmh = gp.speed_kmh;
                    player.speed_ms = (gp.speed_kmh / 3.6).max(0.0);
                    player.vel = player.forward * player.speed_ms;
                } else {
                    player.speed_kmh = 0.0;
                    player.speed_ms = 0.0;
                    player.vel = Vec3::ZERO;
                }
                player.on_ground = gp.grounded;
                player.was_on_ground = gp.grounded;
                player.wheel_contact = [gp.grounded; 4];
            }
        }

        // Precompute per-section minimum drivable (non-Reset) road Z once at load time so
        // per-frame cliff/chasm fall detection does zero raycasts and ignores broken-bridge
        // VOID/Reset waypoints (e.g. `desert_R01` `sec=114` `断桥`) while tracking real downhills.
        let section_min_road_z = precompute_section_min_road_z(&course, &track);
        let initial_safe_road = Some(SafeRespawnPose {
            sec_id: course.start_section,
            sec_s: 0.0,
            pos: player.pos,
            dir: player.forward,
        });

        let default_engine_family = if config.kart_id == 114 {
            "cotton6".to_string()
        } else {
            "pro".to_string()
        };

        Ok(Self {
            config,
            track,
            course,
            start_pose,
            section_min_road_z,
            off_track_fall_ms: 0,
            last_safe_road: initial_safe_road,
            last_safe_record_ms: 0,
            item_tables,
            cubes,
            luccis,
            hazards: Vec::new(),
            player_aim: None,
            active_missiles: Vec::new(),
            active_magnets: Vec::new(),
            flag_state,
            player_incoming_alert_until_ms: 0,
            prev_item_held: false,
            triggered_road_zones: Vec::new(),
            player_prev_pos: player.pos,
            arch_gates,
            gate_check_pos: None,
            player,
            player_progress: prog,
            player_inventory,
            player_status: RacerItemStatus::default(),
            player_warp: PlayerWarpState::default(),
            camera_snap_requested: false,
            respawn_count: 0,
            player_finished: false,
            player_finish_ms: None,
            first_finish_ms: None,
            finish_deadline_ms: None,
            server_finish_countdown_ms: None,
            last_wall_sfx_ms: 0,
            last_bump_sfx_ms: 0,
            ai_karts,
            remote_karts,
            local_ping_ms: 0,
            local_disconnected: false,
            bumped_last_step: false,
            pending_remote_bumps: Vec::with_capacity(8),
            pending_remote_controls: Vec::with_capacity(8),
            racers_order: (0..total).collect(),
            lap_splits_ms: Vec::new(),
            team_booster_gauge: [0.0, 0.0],
            team_booster_flash_ms: [0, 0],
            now_ms: 0,
            phase,
            race_start_ms: start_delay,
            finish_hold_until_ms: 0,
            prev_start_throttle: false,
            start_boost_armed: false,
            start_boost_fired: false,
            network_countdown_locked: false,
            countdown_audio_scheduled: false,
            prev_wrong_way: false,
            last_wrong_way_sfx_ms: 0,
            rng_state: 0x9e37_79b9_7f4a_7c15,
            events: Vec::new(),
            ghost_samples: Vec::with_capacity(2048),
            ghost_last_sample_ms: 0,
            active_ghost,
            ghost_is_server_record,
            ghost_pose,
            replay_paused: false,
            pending_finished_ghost: None,
            engine_sound_family: default_engine_family,
            mission: active_mission,
        })
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    #[inline]
    fn arm_finish_countdown(&mut self) {
        if self.finish_deadline_ms.is_none() {
            self.first_finish_ms = Some(self.elapsed_race_ms());
            self.finish_deadline_ms = Some(self.now_ms.saturating_add(10_000));
        }
    }

    /// Remaining milliseconds in the 10-second post-finish window (prefers server authority when connected).
    pub fn finish_remaining_ms(&self) -> Option<u32> {
        if let Some(srv) = self.server_finish_countdown_ms {
            return Some(srv);
        }
        self.finish_deadline_ms
            .map(|dl| dl.saturating_sub(self.now_ms))
    }

    pub fn total_racers(&self) -> usize {
        1 + self.remote_karts.len() + self.ai_karts.len()
    }

    #[inline]
    pub fn ai_base(&self) -> usize {
        1 + self.remote_karts.len()
    }

    pub fn mark_remote_disconnected(&mut self, slot: u8, disconnected: bool) {
        if let Some(r) = self.remote_karts.iter_mut().find(|r| r.slot == slot) {
            r.disconnected = disconnected;
        }
    }

    /// Euclidean distance (meters) from the local kart to the nearest connected human remote kart.
    /// Returns `None` if there are no connected human remote karts in this race.
    pub fn nearest_remote_kart_distance_m(&self) -> Option<f32> {
        let mut best: Option<f32> = None;
        for r in &self.remote_karts {
            if r.disconnected {
                continue;
            }
            let d = self.player.pos.distance(r.net.pos);
            if d.is_finite() {
                best = Some(match best {
                    Some(cur) => cur.min(d),
                    None => d,
                });
            }
        }
        best
    }

    pub fn build_local_kart_packet(&self, is_half: bool) -> GameKartPacket {
        let mut pkt = GameKartPacket::from_go_play_kart(
            &self.player,
            self.now_ms,
            self.player_progress.lap.max(1) as u32,
            self.player_progress.section_id as u32,
            self.player_progress.rank_progress,
            is_half,
        );
        let local_n2o: u8 = if self.config.mode.is_item_mode() {
            self.player_inventory
                .slots
                .iter()
                .filter(|s| matches!(s, Some(ItemKind::Booster)))
                .count() as u8
        } else {
            self.player.n2o_stock
        };
        pkt.ext_flags =
            ((local_n2o as u16) & 0x000F) | (((self.local_ping_ms.min(4095)) & 0x0FFF) << 4);
        pkt.course_state[3] = self
            .player_finish_ms
            .map(|ms| 0x8000_0000 | (ms & 0x7FFF_FFFF))
            .unwrap_or(0);
        pkt
    }

    pub fn apply_remote_kart_packet(&mut self, slot: u8, pkt: &GameKartPacket) -> bool {
        self.apply_remote_kart_packet_with_latency(slot, pkt, 0)
    }

    pub fn apply_remote_kart_packet_with_latency(
        &mut self,
        slot: u8,
        pkt: &GameKartPacket,
        one_way_ms: u32,
    ) -> bool {
        let Some(pos) = self.remote_karts.iter().position(|r| r.slot == slot) else {
            return false;
        };
        let idx = 1 + pos;
        let total_laps = self.course.total_laps;
        let r = &mut self.remote_karts[pos];
        let prev_lap = r.progress.lap;
        let was_finished = r.finished;

        r.net.apply_packet_with_latency(pkt, self.now_ms, one_way_ms);
        r.steer_angle = r.steer_angle * 0.4 + pkt.wheel_vec.x * 0.6;
        r.n2o_charges = (pkt.ext_flags & 0x000F) as u8;
        r.ping_ms = (pkt.ext_flags >> 4) & 0x0FFF;
        r.disconnected = false;
        r.has_rx_packet = true;
        r.last_rx_world_ms = self.now_ms;
        if pkt.course_state[0] > 0 {
            r.progress.lap = (pkt.course_state[0] as i32).max(1);
        }
        r.progress.section_id = pkt.course_state[1] as usize;
        let prog = f32::from_bits(pkt.course_state[2]);
        if prog.is_finite() {
            r.progress.total_progress = prog;
            r.progress.rank_progress = prog;
        }

        if (pkt.course_state[3] & 0x8000_0000) != 0 && !r.finished {
            r.finished = true;
            r.finish_time_ms = Some(pkt.course_state[3] & 0x7FFF_FFFF);
        }

        let cur_lap = r.progress.lap;
        let newly_finished = !was_finished && r.finished;
        let finish_ms = r.finish_time_ms;

        if cur_lap > prev_lap && cur_lap <= total_laps {
            self.events.push(RaceEvent::LapAdvance {
                racer_idx: idx,
                new_lap: cur_lap,
                total_laps,
                is_final: cur_lap == total_laps,
            });
        }
        if newly_finished {
            self.arm_finish_countdown();
            self.recompute_rankings();
            let rank = self.rank_of(idx);
            self.events.push(RaceEvent::RacerFinished {
                racer_idx: idx,
                rank,
                time_ms: finish_ms.unwrap_or_else(|| self.elapsed_race_ms()),
            });
        }
        true
    }

    /// Applies a peer-relayed elastic collision reaction impulse (`GameKartBumpPacket`) so PvP
    /// collisions bounce symmetrically across RTT even when the sender's next `GameKartPacket`
    /// arrives already post-bounce. Deduplicated against recent local collisions (`140 ms`) so a
    /// single bump never double-impulses either player.
    pub fn apply_remote_kart_bump(&mut self, sender_slot: u8, bp: &GameKartBumpPacket) -> bool {
        if bp.target_slot != self.config.local_slot
            || self.phase != RacePhase::Racing
            || self.player_finished
            || !bp.dv.is_finite()
            || !bp.d_omega.is_finite()
            || !bp.impact_speed.is_finite()
        {
            return false;
        }
        let now_ms = self.now_ms;
        let Some(r) = self.remote_karts.iter_mut().find(|r| r.slot == sender_slot) else {
            return false;
        };
        if r.disconnected {
            return false;
        }
        // Skip if we already resolved this collision locally or applied a relayed bump recently.
        if (r.last_local_impulse_ms > 0 && now_ms.saturating_sub(r.last_local_impulse_ms) < 140)
            || (r.last_remote_impulse_ms > 0 && now_ms.saturating_sub(r.last_remote_impulse_ms) < 120)
        {
            return false;
        }
        // Proximity guard: allow up to 10 m horizontal RTT drift at 200+ km/h while rejecting
        // stale or out-of-range packets.
        let delta_xy = Vec3::new(self.player.pos.x - r.net.pos.x, self.player.pos.y - r.net.pos.y, 0.0);
        if delta_xy.length_squared() > 10.0 * 10.0 || (self.player.pos.z - r.net.pos.z).abs() > 3.0 {
            return false;
        }
        let ping_scale = high_ping_collision_scale(r.ping_ms.max(self.local_ping_ms));
        let mut dv = (bp.dv * ping_scale).clamp_length_max(18.0);
        dv.z = dv.z.clamp(-2.0, 2.0);
        let d_omega = Vec3::new(
            (bp.d_omega.x * ping_scale * 0.25).clamp(-0.6, 0.6),
            (bp.d_omega.y * ping_scale * 0.25).clamp(-0.6, 0.6),
            (bp.d_omega.z * ping_scale).clamp(-2.2, 2.2),
        );
        self.player.vel += dv;
        self.player.ang_vel += d_omega;
        // Exact `0x67cd00` (`in_ECX + 0x70c = 0`): disarm pending mini-boost, keep N2O gauge!
        self.player.mini_boost_armed = false;
        r.last_remote_impulse_ms = now_ms.max(1);
        r.last_bump_ms = now_ms.max(1);
        self.bumped_last_step = true;

        let impact = (bp.impact_speed * ping_scale).clamp(0.0, 40.0);
        if impact > 1.2 && (self.last_bump_sfx_ms == 0 || now_ms.saturating_sub(self.last_bump_sfx_ms) > 220) {
            self.last_bump_sfx_ms = now_ms.max(1);
            self.events.push(RaceEvent::KartBump {
                racer_idx: 0,
                impact_speed: impact,
            });
        }
        true
    }

    /// Maps a room network `slot` to its local `RaceWorld` racer index (`0` = local player,
    /// `1..=remote_karts.len()` = remote PvP peer).
    pub fn racer_idx_for_slot(&self, slot: u8) -> Option<usize> {
        if slot == self.config.local_slot {
            Some(0)
        } else {
            self.remote_karts
                .iter()
                .position(|r| r.slot == slot)
                .map(|i| 1 + i)
        }
    }

    /// Maps a `RaceWorld` racer index back to its network room `slot` (`None` for AI bots).
    pub fn slot_for_racer_idx(&self, idx: usize) -> Option<u8> {
        if idx == 0 {
            Some(self.config.local_slot)
        } else {
            let ri = idx - 1;
            self.remote_karts.get(ri).map(|r| r.slot)
        }
    }

    fn push_remote_item_control(&mut self, msg: ItemControlMsg) {
        if self.remote_karts.is_empty() || self.pending_remote_controls.len() >= 32 {
            return;
        }
        self.pending_remote_controls
            .push(msg.to_packet(self.now_ms, self.config.local_slot));
    }

    /// Applies a peer-relayed `GameControlPacket` (`NetPacket::Control`) carrying an
    /// `ItemControlMsg` (item cube break, item cast, or trapped breakout).
    /// Because remote senders always map to `caster_idx >= 1`, this never echoes back out.
    pub fn apply_remote_control_packet(
        &mut self,
        sender_slot: u8,
        pkt: &GameControlPacket,
    ) -> bool {
        let Some(msg) = ItemControlMsg::from_packet(pkt) else {
            return false;
        };
        // Ignore echoed packets from our own slot or unknown senders.
        if sender_slot == self.config.local_slot {
            return false;
        }
        let Some(caster_idx) = self.racer_idx_for_slot(sender_slot) else {
            return false;
        };
        match msg {
            ItemControlMsg::CubeBroken {
                cube_idx,
                respawn_delay_ms,
            } => {
                let c_idx = cube_idx as usize;
                let Some(cube) = self.cubes.get_mut(c_idx) else {
                    return false;
                };
                let now = self.now_ms;
                let delay = (respawn_delay_ms as u32).clamp(500, 10_000);
                if cube.respawn_at_ms <= now {
                    cube.respawn_at_ms = now + delay;
                    let cpos = cube.pos;
                    self.events.push(RaceEvent::ItemCubeBroken {
                        cube_idx: c_idx,
                        pos: cpos,
                        racer_idx: caster_idx,
                        item: None,
                    });
                }
                true
            }
            ItemControlMsg::ItemCast {
                item_idx,
                target_slot,
                pos,
                fwd,
            } => {
                let Some(kind) = ItemKind::from_idx(item_idx as u32) else {
                    return false;
                };
                let net_pos = Vec3::from_array(pos);
                let net_fwd = Vec3::from_array(fwd);
                let live_pos = self.racer_pos(caster_idx);
                let pose_override = if net_pos.is_finite()
                    && net_fwd.is_finite()
                    && (net_pos - live_pos).length_squared() <= 60.0 * 60.0
                {
                    Some((net_pos, net_fwd.normalize_or(Vec3::Y)))
                } else {
                    None
                };
                match kind {
                    ItemKind::Rocket | ItemKind::WaterFly => {
                        if let Some(t_idx) =
                            target_slot.and_then(|s| self.racer_idx_for_slot(s))
                        {
                            let dur = if kind == ItemKind::WaterFly {
                                self.item_tables.spec(kind).use_ms.max(2_000)
                            } else {
                                self.item_tables.spec(kind).use_ms.max(1_500)
                            };
                            self.launch_homing_missile(kind, caster_idx, t_idx, dur);
                        } else {
                            self.activate_item_at(caster_idx, kind, pose_override);
                        }
                    }
                    ItemKind::Magnet => {
                        if let Some(t_idx) =
                            target_slot.and_then(|s| self.racer_idx_for_slot(s))
                        {
                            self.launch_magnet_pull(caster_idx, t_idx);
                        } else {
                            self.activate_item_at(caster_idx, kind, pose_override);
                        }
                    }
                    _ => {
                        self.activate_item_at(caster_idx, kind, pose_override);
                    }
                }
                true
            }
            ItemControlMsg::TrappedBreakout { remaining_ms } => {
                let now = self.now_ms;
                let clamped = (remaining_ms as u32).min(5_000);
                let st = self.status_mut(caster_idx);
                if st.trapped_until_ms > now {
                    st.trapped_until_ms = st.trapped_until_ms.min(now + clamped);
                }
                true
            }
        }
    }

    /// Hold the race parked on the starting grid while waiting for all room members to finish
    /// loading packs/audio/GPU pipelines and microsecond clock calibration before `3-2-1-GO`.
    /// Remaining milliseconds until `GO!` during `RacePhase::Init` / `RacePhase::Countdown(_)`.
    #[inline]
    pub fn countdown_remaining_ms(&self) -> u32 {
        self.race_start_ms.saturating_sub(self.now_ms)
    }

    pub fn hold_for_network_sync(&mut self) {
        if matches!(
            self.phase,
            RacePhase::Racing | RacePhase::FinishHold | RacePhase::Finished
        ) {
            return;
        }
        self.network_countdown_locked = true;
        self.countdown_audio_scheduled = false;
        self.phase = RacePhase::Init;
        self.race_start_ms = self.now_ms.saturating_add(10_000);
    }

    /// Releases a solo race from its pre-race loading transition screen into a fresh full
    /// `READY -> 3 -> 2 -> 1 -> GO!` countdown (`3.6 s` lead).
    pub fn release_solo_countdown_from_transition(&mut self) {
        if matches!(
            self.phase,
            RacePhase::Racing | RacePhase::FinishHold | RacePhase::Finished
        ) {
            return;
        }
        self.network_countdown_locked = false;
        self.countdown_audio_scheduled = false;
        self.phase = RacePhase::Init;
        self.race_start_ms = self.now_ms.saturating_add(3_600);
    }

    /// Synchronize the local countdown phase and start timestamp to authoritative server-remaining
    /// microseconds (`server_race_start_us - server_now_us`, signed so `<= 0` means past `GO!`).
    ///
    /// Returns the sub-frame overshoot milliseconds past `GO!` on the exact transition frame so
    /// callers know how far past `T_go` the current VSync landed.
    pub fn sync_countdown_to_server_remaining_us(&mut self, remaining_us: i64) -> u32 {
        if matches!(
            self.phase,
            RacePhase::Racing | RacePhase::FinishHold | RacePhase::Finished
        ) {
            self.network_countdown_locked = false;
            return 0;
        }
        if remaining_us <= 0 {
            let overshoot_ms = ((-remaining_us) / 1000).clamp(0, 120) as u32;
            self.network_countdown_locked = false;
            self.phase = RacePhase::Racing;
            self.race_start_ms = self.now_ms.saturating_sub(overshoot_ms);
            self.events.push(RaceEvent::RaceGo);
            if !self.start_boost_fired && self.start_boost_armed && self.prev_start_throttle {
                self.start_boost_fired = true;
                let dur_ms = (self.player.spec.start_booster_time_ms.round() as u32).clamp(900, 1500);
                self.player.trigger_boost(dur_ms, BoostKind::Start);
                self.events.push(RaceEvent::StartBoost { racer_idx: 0 });
            }
            return overshoot_ms;
        }
        self.network_countdown_locked = true;
        let rem_ms = ((remaining_us + 500) / 1000).min(u32::MAX as i64) as u32;
        self.race_start_ms = self.now_ms.saturating_add(rem_ms);
        if remaining_us <= 1_000_000 {
            if !matches!(self.phase, RacePhase::Countdown(1)) {
                self.phase = RacePhase::Countdown(1);
                self.events.push(RaceEvent::CountdownTick(1));
            }
        } else if remaining_us <= 2_000_000 {
            if matches!(self.phase, RacePhase::Init | RacePhase::Countdown(3)) {
                self.phase = RacePhase::Countdown(2);
                self.events.push(RaceEvent::CountdownTick(2));
            }
        } else if remaining_us <= 3_000_000 {
            if matches!(self.phase, RacePhase::Init) {
                self.phase = RacePhase::Countdown(3);
                self.events.push(RaceEvent::CountdownTick(3));
            }
        } else {
            self.phase = RacePhase::Init;
        }
        0
    }

    /// Legacy millisecond wrapper delegating to exact microsecond countdown sync.
    pub fn sync_countdown_to_server_remaining(&mut self, remaining_ms: u32) {
        self.sync_countdown_to_server_remaining_us(remaining_ms as i64 * 1000);
    }

    /// Swaps item slot 0 and slot 1 (`Alt` / `Tab`), emitting `ItemSlotSwapped` (`slot_changer.flac`)
    /// and marking `slot_swapped = true` for Driver License exam `0x16` (`0x5238e0`).
    pub fn swap_player_item_slots(&mut self) -> bool {
        if self.player_inventory.slots[0].is_some() && self.player_inventory.slots[1].is_some() {
            self.player_inventory.swap_slots();
            if let Some(m) = self.mission.as_mut() {
                m.slot_swapped = true;
            }
            self.events.push(RaceEvent::ItemSlotSwapped);
            true
        } else {
            false
        }
    }

    /// True while an incoming Rocket / WaterFly targets the local player (renders red `Alert` crosshair).
    pub fn player_incoming_alert_active(&self) -> bool {
        self.now_ms < self.player_incoming_alert_until_ms
            || self
                .active_missiles
                .iter()
                .any(|m| m.target_idx == 0 && self.now_ms < m.started_at_ms.saturating_add(m.duration_ms))
    }

    pub fn step(
        &mut self,
        dt_ms: u32,
        input: KartInput,
        item_trigger: bool,
        reset_trigger: bool,
    ) {
        self.step_with_events(dt_ms, input, &[], item_trigger, reset_trigger);
    }

    /// Advances simulation by `dt_ms` while replaying chronological discrete `key_events` into
    /// `GoPlayKart` (`0x5aa680` -> `0x836ba0` -> `0x836c50`) with zero heap allocation.
    pub fn step_with_events(
        &mut self,
        dt_ms: u32,
        input: KartInput,
        key_events: &[KartKeyEvent],
        item_trigger: bool,
        reset_trigger: bool,
    ) {
        let item_released = self.prev_item_held && !item_trigger;
        self.step_with_events_and_hold(
            dt_ms,
            input,
            key_events,
            item_trigger,
            item_trigger,
            item_released,
            reset_trigger,
        );
    }

    /// Full simulation step receiving continuous `item_held` (`Ctrl` held down), rising edge
    /// `item_pressed`, and falling edge `item_released` so targeted items (`Rocket` & `Magnet`)
    /// execute authentic KartRider hold-to-aim crosshair lock-on & release-to-fire (`0x65d3c0`/`0x660550`).
    #[allow(clippy::too_many_arguments)]
    pub fn step_with_events_and_hold(
        &mut self,
        dt_ms: u32,
        mut input: KartInput,
        key_events: &[KartKeyEvent],
        item_pressed: bool,
        item_held: bool,
        item_released: bool,
        reset_trigger: bool,
    ) {
        self.prev_item_held = item_held;
        let item_trigger = item_pressed;
        let step_ms = dt_ms.max(1);
        let tick_events_start = self.events.len();
        if self.config.replay_watch_mode {
            self.bumped_last_step = false;
            if !self.replay_paused {
                self.now_ms = self.now_ms.saturating_add(step_ms);
                self.track.update_dynamic_obstacles(self.now_ms as f32);
                self.step_replay_watch(step_ms);
            }
            return;
        }
        self.now_ms = self.now_ms.saturating_add(step_ms);
        self.track.update_dynamic_obstacles(self.now_ms as f32);
        self.bumped_last_step = false;

        // Authentic `0x591111..0x59118c` Start Boost rising-edge tracking:
        // pressing Up/W when Countdown hits `1` (or within +180ms of `GO!`) arms/triggers
        // `BoostKind::Start` with `spec.start_booster_time_ms` + `boosterStart.ogg` SFX!
        let throttle_down = input.throttle > 0.5;
        let throttle_event_press = key_events
            .iter()
            .any(|ev| ev.key == KartKey::Accel && ev.down);
        let throttle_edge = (throttle_down && !self.prev_start_throttle) || throttle_event_press;
        self.prev_start_throttle = throttle_down;
        if matches!(self.phase, RacePhase::Countdown(1)) && throttle_edge {
            self.start_boost_armed = true;
        } else if !matches!(self.phase, RacePhase::Countdown(1) | RacePhase::Racing) {
            self.start_boost_armed = false;
        }

        let trigger_start_boost = |player: &mut GoPlayKart, events: &mut Vec<RaceEvent>| {
            let dur_ms = (player.spec.start_booster_time_ms.round() as u32).clamp(900, 1500);
            player.trigger_boost(dur_ms, BoostKind::Start);
            events.push(RaceEvent::StartBoost { racer_idx: 0 });
        };

        match self.phase {
            RacePhase::Init => {
                if !self.network_countdown_locked
                    && self.now_ms.saturating_add(3000) >= self.race_start_ms
                {
                    self.phase = RacePhase::Countdown(3);
                    self.events.push(RaceEvent::CountdownTick(3));
                }
            }
            RacePhase::Countdown(3) => {
                if !self.network_countdown_locked
                    && self.now_ms.saturating_add(2000) >= self.race_start_ms
                {
                    self.phase = RacePhase::Countdown(2);
                    self.events.push(RaceEvent::CountdownTick(2));
                }
            }
            RacePhase::Countdown(2) => {
                if !self.network_countdown_locked
                    && self.now_ms.saturating_add(1000) >= self.race_start_ms
                {
                    self.phase = RacePhase::Countdown(1);
                    self.events.push(RaceEvent::CountdownTick(1));
                }
            }
            RacePhase::Countdown(1) => {
                if !self.network_countdown_locked && self.now_ms >= self.race_start_ms {
                    self.phase = RacePhase::Racing;
                    self.events.push(RaceEvent::RaceGo);
                    if !self.start_boost_fired && ((self.start_boost_armed && throttle_down) || throttle_edge) {
                        self.start_boost_fired = true;
                        trigger_start_boost(&mut self.player, &mut self.events);
                    }
                }
            }
            RacePhase::FinishHold => {
                let all_others_finished = self.remote_karts.iter().all(|r| r.finished)
                    && self.ai_karts.iter().all(|a| a.finished);
                let timed_out = self
                    .finish_deadline_ms
                    .is_some_and(|dl| self.now_ms >= dl);
                if self.now_ms >= self.finish_hold_until_ms && (all_others_finished || timed_out)
                {
                    self.phase = RacePhase::Finished;
                    self.events.push(RaceEvent::RaceOver);
                }
            }
            RacePhase::Racing => {
                // `0x591130` (`race_start_ms + 100ms` window, +180ms for 60Hz browser cadence):
                // tapping Up/W right as `GO!` appears still fires the Start Boost cleanly!
                if !self.start_boost_fired
                    && !self.config.skip_countdown
                    && self.now_ms <= self.race_start_ms.saturating_add(180)
                    && ((self.start_boost_armed && throttle_down) || throttle_edge)
                {
                    self.start_boost_fired = true;
                    trigger_start_boost(&mut self.player, &mut self.events);
                }
                // If someone else crossed first and the 10-second grace window expired, retire race!
                if self
                    .finish_deadline_ms
                    .is_some_and(|dl| self.now_ms >= dl)
                {
                    self.phase = RacePhase::Finished;
                    self.events.push(RaceEvent::RaceOver);
                }
            }
            RacePhase::Countdown(_) | RacePhase::Finished => {}
        }

        let can_move = matches!(self.phase, RacePhase::Racing | RacePhase::FinishHold);
        let sim_player_physics = matches!(
            self.phase,
            RacePhase::Racing | RacePhase::FinishHold | RacePhase::Finished
        );

        // Advance active `warpnext` ski-lift / fairy transition (`0x82e4f0` + `0x83a4e0`)
        // before reading player controls so input unlocks on the exact `t = 3000 ms` respawn tick.
        if can_move && self.player_warp.is_active() {
            self.step_player_warp(step_ms);
        }

        // Lock player controls once finished, retired, or inside a ski-lift warp (`FUN_00493450(1)`),
        // letting `FUN_00676c40` decelerate the kart smoothly to a halt under authentic racing inertia!
        let warp_locked = self.player_warp.input_locked();
        self.player.is_locked =
            self.player_finished || self.phase == RacePhase::Finished || warp_locked;
        let mut ev_buf = [KartKeyEvent {
            key: KartKey::Accel,
            down: false,
        }; 32];
        let mut ev_len = 0usize;
        let player_immobilized = self.player_status.is_immobilized(self.now_ms) || warp_locked;
        // Authentic KartRider WaterBomb / WaterFly bubble breakout: tapping Left/Right rapidly
        // shaves 320ms off `trapped_until_ms` per key press (essential for L3 exam `0x23`!).
        if can_move && !warp_locked && self.now_ms < self.player_status.trapped_until_ms {
            let mut breakout_taps = 0u32;
            for ev in key_events {
                if ev.down && matches!(ev.key, KartKey::Left | KartKey::Right) {
                    breakout_taps = breakout_taps.saturating_add(1);
                }
            }
            if breakout_taps > 0 {
                self.player_status.trapped_until_ms = self
                    .player_status
                    .trapped_until_ms
                    .saturating_sub(breakout_taps.saturating_mul(320));
                if !self.remote_karts.is_empty() {
                    let rem = self
                        .player_status
                        .trapped_until_ms
                        .saturating_sub(self.now_ms)
                        .min(u16::MAX as u32) as u16;
                    self.push_remote_item_control(ItemControlMsg::TrappedBreakout {
                        remaining_ms: rem,
                    });
                }
            }
        }
        if player_immobilized
            && self.player.boost_kind != BoostKind::None
            && !self.player.boost_kind.is_sticky()
        {
            self.player.trigger_boost(0, BoostKind::None);
        }
        // Authentic `GoItemRocket::AfterBoost` (`strokeBoost`): pressing Up/Accel right as a Rocket
        // airborne flip lands triggers a short recovery Mini-Boost (`750 ms`)!
        if can_move
            && !self.player_finished
            && !player_immobilized
            && self.now_ms < self.player_status.rocket_recover_until_ms
            && key_events.iter().any(|ev| ev.down && ev.key == KartKey::Accel)
        {
            self.player_status.rocket_recover_until_ms = 0;
            self.player.trigger_boost(750, BoostKind::Mini);
            self.events.push(RaceEvent::MiniBoost { racer_idx: 0 });
        }
        if !can_move || self.player_finished || player_immobilized {
            input.throttle = 0.0;
            input.brake = 0.0;
            input.steer = 0.0;
            input.drift = false;
            input.trigger_booster = false;
        } else {
            let inverted = self.player_status.invert_steering(self.now_ms);
            if inverted {
                input.steer = -input.steer;
                std::mem::swap(&mut input.left_down, &mut input.right_down);
            }
            for &ev in key_events.iter().take(ev_buf.len()) {
                let mapped_key = if inverted {
                    match ev.key {
                        KartKey::Left => KartKey::Right,
                        KartKey::Right => KartKey::Left,
                        other => other,
                    }
                } else {
                    ev.key
                };
                ev_buf[ev_len] = KartKeyEvent {
                    key: mapped_key,
                    down: ev.down,
                };
                ev_len += 1;
            }
        }

        if can_move && reset_trigger && !self.player_finished && !warp_locked {
            self.respawn_player();
        }

        if can_move && !self.player_finished {
            if self.config.mode.is_item_mode() {
                // Step hold-Ctrl aiming for Rocket & Magnet (`0x65aba0`/`0x65ace0`/`0x65fc00`/`0x65fcb0`).
                let started_or_active_aim = self.step_player_aim(
                    !player_immobilized,
                    item_trigger,
                    item_held,
                    item_released,
                );
                if !started_or_active_aim && item_trigger && !player_immobilized {
                    // Exact `0x621cc0` Item-mode Booster guard: evaluate AFTER any same-frame `Accel(false)`
                    // boost-cancel event so rapid `断小喷接气` / `断气接气` (`Up up -> Up down -> Ctrl`) works!
                    let can_use_front = match self.player_inventory.slots[0] {
                        Some(ItemKind::Booster) => self
                            .player
                            .can_activate_n2o_after_events(input.throttle, &ev_buf[..ev_len]),
                        Some(k) if !k.requires_hold_aim() => true,
                        _ => false,
                    };
                    if can_use_front {
                        if let Some(kind) = self.player_inventory.consume_front() {
                            self.activate_item(0, kind);
                        }
                    }
                }
            } else if item_trigger && !player_immobilized && self.player.n2o_stock > 0 {
                // Exact `SpeedGameStage` (`0x591204`) / `SpeedTeamGameStage` (`0x8057e3`):
                // NO artificial 300ms cooldown and NO pre-event `is_boosting()` rejection —
                // `GoPlayKart::update_with_events_and_rail` checks `can_activate_n2o` AFTER
                // replaying discrete `key_events` so same-frame `断小喷接气` never drops!
                input.trigger_booster = true;
            }
        } else if self.player_aim.is_some() {
            self.player_aim = None;
        }

        self.player_prev_pos = self.player.pos;
        if sim_player_physics {
            // If the kart is already inside a `name2="rail"` section on a `<road rail="...">` floor
            // (e.g. respawned or placed directly onto the belt), arm rail latch immediately.
            if self.player.rail_state == RailState::None
                && matches!(self.player.ground_surface, SurfaceKind::Rail(_))
                && self
                    .course
                    .sections
                    .get(self.player_progress.section_id)
                    .is_some_and(|s| s.is_rail())
            {
                self.player.enter_rail();
            }
            let rail_sampler = self.course.rail_sampler(self.player_progress.section_id);
            self.player.update_with_events_and_rail(
                step_ms,
                input,
                &ev_buf[..ev_len],
                &self.track,
                &rail_sampler,
            );
            if self.player.n2o_activated_last_step {
                self.events.push(RaceEvent::ItemUsed {
                    racer_idx: 0,
                    item: ItemKind::Booster,
                });
            }
            if self.player.mini_boost_triggered_last_step {
                self.events.push(RaceEvent::MiniBoost { racer_idx: 0 });
            }
            if self.player.boost_zone_triggered_last_step || self.player.rail_latched_last_step {
                self.events.push(RaceEvent::BoostZone { racer_idx: 0 });
            }
            if self.player.jump_zone_triggered_last_step {
                self.events.push(RaceEvent::JumpZone { racer_idx: 0 });
            }
            if self.player.n2o_bottle_gained_last_step {
                self.events.push(RaceEvent::N2oEarned { racer_idx: 0 });
            }
            if self.player.hit_wall_last_step
                && self.player.wall_impact_speed > 4.0
                && self.now_ms.saturating_sub(self.last_wall_sfx_ms) > 280
            {
                self.last_wall_sfx_ms = self.now_ms;
                self.events.push(RaceEvent::WallCrash {
                    racer_idx: 0,
                    impact_speed: self.player.wall_impact_speed,
                });
            }
            // Authentic item physics modulation on player kart:
            // - `GoItemUfo::onStateChange` (`0x4093cd`: `0.5f` top-speed cap, ~105-115 km/h — NOT stalling to 22 km/h!)
            // - Trapped / Spinout immobilization smoothly damps horizontal velocity.
            if self.player_status.is_ufo_slowed(self.now_ms) {
                let ufo_cap = 30.5f32; // ~110 km/h (0.5x top speed)
                let h_vel = Vec3::new(self.player.vel.x, self.player.vel.y, 0.0);
                let h_spd = h_vel.length();
                if h_spd > ufo_cap {
                    let blend = 1.0 - (-7.5 * (step_ms as f32 * 0.001)).exp();
                    let new_spd = h_spd + (ufo_cap - h_spd) * blend;
                    let scale = new_spd / h_spd;
                    self.player.vel.x *= scale;
                    self.player.vel.y *= scale;
                }
            }
            if self.now_ms < self.player_status.trapped_until_ms {
                self.player.vel *= 0.12f32.powf(step_ms as f32 * 0.004);
            } else if self.now_ms < self.player_status.spin_until_ms {
                self.player.vel *= 0.35f32.powf(step_ms as f32 * 0.004);
            }
            let ce = self.course.update_kart(
                &mut self.player_progress,
                self.player_prev_pos,
                self.player.pos,
                self.player.forward,
                self.player.vel,
                self.now_ms,
            );
            // Exact `0x82ec75` / `0x82eca0`: `rail:out:next` exits rail, `rail:in:next` arms rail latch!
            if ce.exited_rail && self.player.is_on_rail() {
                self.player.exit_rail(true, RailState::ExitCooldown6);
            }
            if ce.entered_rail {
                self.player.enter_rail();
            }
            // Exact `0x82e4f0` / `0x83a4e0`: entering a `name2="warpnext"` section triggers either
            // the 4.375 s Ski-Lift cutscene (`ice_R01`) or instant velocity-preserving Fairy portal!
            if let Some((warp_sec, target_sec)) = ce.entered_warpnext {
                if !self.player_finished && can_move && !self.player_warp.is_active() {
                    self.begin_player_warp(warp_sec, target_sec);
                }
            }
            let in_warp_lock = self.player_warp.input_locked();
            if in_warp_lock {
                self.player_progress.clear_wrong_way();
            }
            if self.player_progress.is_wrong_way != self.prev_wrong_way && !self.player_finished {
                self.prev_wrong_way = self.player_progress.is_wrong_way;
                if !self.prev_wrong_way {
                    self.last_wrong_way_sfx_ms = 0;
                }
                self.events.push(RaceEvent::WrongWayChanged {
                    racer_idx: 0,
                    wrong_way: self.prev_wrong_way,
                });
            }
            if !self.player_finished && can_move && !in_warp_lock {
                // Record verified safe road pose periodically (~8 Hz) while cleanly driving on road.
                if self.now_ms.saturating_sub(self.last_safe_record_ms) >= 120
                    && self.player.on_ground
                    && !self.player.last_ground_is_wall
                    && self.player.ground_surface != SurfaceKind::Reset
                    && !matches!(
                        self.player.ground_surface,
                        SurfaceKind::JumpPad { .. } | SurfaceKind::DirectionalJump { .. }
                    )
                    && self.player.up.z >= 0.78
                    && self.player_progress.lap >= 1
                {
                    let cor_z = self.corridor_min_road_z(self.player_progress.section_id);
                    if self.player.pos.z >= cor_z - 5.0
                        && (self
                            .course
                            .min_xy_dist_to_section(self.player_progress.section_id, self.player.pos)
                            <= 24.0
                            || self.course.is_near_aux_road(self.player.pos, 48.0, 28.0))
                        && validate_respawn_spot(&self.track, self.player.pos, self.player.forward, true)
                            .is_some()
                    {
                        self.last_safe_road = Some(SafeRespawnPose {
                            sec_id: self.player_progress.section_id,
                            sec_s: self.player_progress.section_progress,
                            pos: self.player.pos,
                            dir: self.player.forward,
                        });
                        self.last_safe_record_ms = self.now_ms;
                    }
                }

                // Auto-recovery triggers:
                // 1) Original `ToBlackPlane` (`ce.hit_black_plane`), native `ToRoadSection::tris2`
                //    out-of-track triangles (`ce.hit_out_of_track_tri`), or `>5s` wrong-way reset.
                // 2) Original `"리셋"` / `"retire"` / `"reset"` surface (`SurfaceKind::Reset`,
                //    e.g. under `desert_R01` 断桥, `mine_R01`, `northeu_R01`, `forest_R04`).
                // 3) Hard void floor below track AABB (`bounds_min.z - 8m`).
                // 4) Cliff/chasm drop below active corridor road deck (ONLY when off valid `<road>`
                //    asphalt — NEVER while driving on un-sectioned `<road>` shortcuts such as
                //    `village_R12` 南山's N2O tunnel `Cylinder120` / `O_018_Geom` / `RoadObj122226`!).
                let hit_reset_surface =
                    self.player.on_ground && self.player.ground_surface == SurfaceKind::Reset;
                let fell_below_world =
                    !self.player.on_ground && self.player.pos.z < self.track.bounds_min.z - 8.0;

                // If wrong-way auto-reset is disabled for a license drill (`wrongWayOff='true'`), ignore wrong-way resets.
                let wrong_way_off = self
                    .mission
                    .as_ref()
                    .is_some_and(|m| m.config.wrong_way_off);
                let mut trigger_auto_respawn = ce.hit_black_plane
                    || ce.hit_out_of_track_tri
                    || (!wrong_way_off && ce.request_wrong_way_reset)
                    || hit_reset_surface
                    || fell_below_world
                    || self.player.rail_reset_requested;

                if self.player.is_on_rail() {
                    self.off_track_fall_ms = 0;
                } else if !trigger_auto_respawn {
                    // Valid `<road>` asphalt (`!last_ground_is_wall`, non-Reset, drivable slope):
                    // original KartRider NEVER auto-resets a kart driving on valid `<road>` mesh!
                    let on_valid_road = self.player.on_ground
                        && !self.player.last_ground_is_wall
                        && self.player.ground_surface != SurfaceKind::Reset
                        && self.player.up.z >= 0.65;
                    let cor_z = self.corridor_min_road_z(self.player_progress.section_id);
                    let mut falling_below_corridor = !self.player.on_ground
                        && self.player.pos.z < cor_z - 8.5
                        && (self.player.vel.z < -3.0 || self.player.airborne_ms >= 800);
                    let mut sustained_abyss_fall = !self.player.on_ground
                        && self.player.airborne_ms >= 2400
                        && self.player.vel.z < -4.0
                        && self.player.pos.z < cor_z - 3.5;
                    // If momentarily airborne over a steep downhill `<road>` shortcut ramp (like
                    // `village_R12`'s `RoadObj122226`), confirm there is NO valid `<road>` surface
                    // directly beneath the kart before counting toward cliff-fall auto-respawn!
                    if falling_below_corridor || sustained_abyss_fall {
                        let over_drivable_road = self
                            .track
                            .raycast_track(
                                self.player.pos + Vec3::Z * 0.5,
                                Vec3::new(0.0, 0.0, -10.5),
                                false,
                            )
                            .is_some_and(|h| {
                                !h.is_mesh_wall
                                    && h.surface != SurfaceKind::Reset
                                    && h.normal.z >= 0.65
                            });
                        if over_drivable_road {
                            falling_below_corridor = false;
                            sustained_abyss_fall = false;
                        }
                    }
                    let stranded_below_canyon_floor = if on_valid_road
                        && self.player.pos.z < cor_z - 15.0
                    {
                        // Catch cliff-bottom `<road>` catch-boxes (e.g. `forest_R04` `Box02@s0`
                        // 51 m directly underneath `sec[58]`) without ever falsely resetting
                        // valid un-sectioned `<road>` shortcuts (e.g. `village_R12` `RoadObj122226`).
                        let mut nearest_xy = f32::INFINITY;
                        let mut nearest_sz = f32::INFINITY;
                        for si in 0..self.course.sections.len() {
                            let d_xy = self.course.min_xy_dist_to_section(si, self.player.pos);
                            if d_xy < nearest_xy {
                                nearest_xy = d_xy;
                                nearest_sz = self
                                    .section_min_road_z
                                    .get(si)
                                    .copied()
                                    .unwrap_or(self.player.pos.z);
                            }
                        }
                        nearest_xy <= 42.0 && self.player.pos.z < nearest_sz - 15.0
                    } else {
                        false
                    };
                    let stranded_below_deck = (self.player.on_ground
                        && !on_valid_road
                        && self.player.pos.z < cor_z - 9.5)
                        || stranded_below_canyon_floor;
                    let stranded_far_off_corridor = self.player.on_ground
                        && !on_valid_road
                        && self.is_far_outside_corridor(self.player.pos);

                    if falling_below_corridor || sustained_abyss_fall {
                        self.off_track_fall_ms = self.off_track_fall_ms.saturating_add(step_ms);
                        if self.off_track_fall_ms >= 300 {
                            trigger_auto_respawn = true;
                        }
                    } else if stranded_below_deck {
                        self.off_track_fall_ms = self.off_track_fall_ms.saturating_add(step_ms);
                        if self.off_track_fall_ms >= 600 {
                            trigger_auto_respawn = true;
                        }
                    } else if stranded_far_off_corridor {
                        self.off_track_fall_ms = self.off_track_fall_ms.saturating_add(step_ms);
                        if self.off_track_fall_ms >= 900 {
                            trigger_auto_respawn = true;
                        }
                    } else {
                        self.off_track_fall_ms = 0;
                    }
                }

                if trigger_auto_respawn {
                    self.respawn_player();
                }
            } else if !in_warp_lock
                && (ce.hit_black_plane || ce.request_wrong_way_reset)
                && !self.player_finished
            {
                self.respawn_player();
            }
            if let Some((_old, new_lap)) = ce.lap_changed {
                if !self.player_finished {
                    let race_ms = self.elapsed_race_ms();
                    if new_lap > 1 && new_lap <= self.course.total_laps + 1 {
                        self.lap_splits_ms.push(race_ms);
                    }
                    if new_lap <= self.course.total_laps {
                        self.events.push(RaceEvent::LapAdvance {
                            racer_idx: 0,
                            new_lap,
                            total_laps: self.course.total_laps,
                            is_final: new_lap == self.course.total_laps,
                        });
                    }
                }
            }
            if ce.finished_race && !self.player_finished {
                self.player_finished = true;
                self.player.is_locked = true;
                self.player.trigger_boost(0, BoostKind::None);
                let finish_t = self.elapsed_race_ms();
                self.player_finish_ms = Some(finish_t);
                // Record final exact finish-crossing ghost sample & package `GhostTrack` for upload!
                self.record_ghost_sample(finish_t, true);
                let kart_folder = self
                    .config
                    .kart_folder
                    .clone()
                    .unwrap_or_else(|| "practice0".to_string());
                self.pending_finished_ghost = Some(kr_store::GhostTrack {
                    track_id: self.config.track_id.clone(),
                    speed_type: kr_store::canonical_speed_type(self.config.speed_type),
                    kart_id: self.config.kart_id,
                    kart_folder,
                    char_name: self.config.char_name.clone(),
                    rider_name: self.config.player_name.clone(),
                    finish_time_ms: finish_t,
                    samples: self.ghost_samples.clone(),
                });
                self.arm_finish_countdown();
                self.recompute_rankings();
                let rank = self.rank_of(0);
                self.events.push(RaceEvent::RacerFinished {
                    racer_idx: 0,
                    rank,
                    time_ms: finish_t,
                });
                self.phase = RacePhase::FinishHold;
                self.finish_hold_until_ms = self.now_ms + 3200;
            }
        }

        // Record 20 Hz ghost keyframes during active race & advance live shadow playback.
        if can_move {
            let race_ms = self.elapsed_race_ms();
            if !self.player_finished
                && (self.ghost_samples.is_empty()
                    || race_ms.saturating_sub(self.ghost_last_sample_ms)
                        >= kr_store::GHOST_SAMPLE_INTERVAL_MS)
            {
                self.record_ghost_sample(race_ms, false);
                self.ghost_last_sample_ms = race_ms;
            }
            if let Some(ref gt) = self.active_ghost {
                self.ghost_pose = gt.sample_at(race_ms);
            }
        } else if let Some(ref gt) = self.active_ghost {
            self.ghost_pose = gt.sample_at(0);
        }

        let race_active = self.phase == RacePhase::Racing;
        let race_elapsed_ms = self.elapsed_race_ms();
        for r in &mut self.remote_karts {
            r.net.update(self.now_ms);
            if race_active && !r.finished {
                if r.has_rx_packet {
                    if self.now_ms.saturating_sub(r.last_rx_world_ms) > 5_000 {
                        r.disconnected = true;
                    }
                } else if race_elapsed_ms > 6_000 {
                    r.disconnected = true;
                }
            }
        }

        let ai_base = self.ai_base();
        let total = self.total_racers();
        let is_item_mode = self.config.mode.is_item_mode();
        for i in 0..self.ai_karts.len() {
            let idx = ai_base + i;
            let prev_lap = self.ai_karts[i].progress.lap;
            let was_finished = self.ai_karts[i].finished;
            self.ai_karts[i].step_with_mode(
                step_ms,
                self.now_ms,
                can_move,
                is_item_mode,
                &self.course,
                &self.track,
            );
            let cur_lap = self.ai_karts[i].progress.lap;
            if cur_lap > prev_lap && cur_lap <= self.course.total_laps {
                self.events.push(RaceEvent::LapAdvance {
                    racer_idx: idx,
                    new_lap: cur_lap,
                    total_laps: self.course.total_laps,
                    is_final: cur_lap == self.course.total_laps,
                });
            }
            if !was_finished && self.ai_karts[i].finished {
                // Record elapsed race time (excluding countdown delay) so AI finishes compare
                // fairly against `player_finish_ms` and remote players' `finish_time_ms`.
                let finish_t = self.elapsed_race_ms();
                self.ai_karts[i].finish_time_ms = Some(finish_t);
                self.arm_finish_countdown();
                self.recompute_rankings();
                let rank = self.rank_of(idx);
                self.events.push(RaceEvent::RacerFinished {
                    racer_idx: idx,
                    rank,
                    time_ms: finish_t,
                });
            }
            if can_move && self.config.mode.is_item_mode() {
                let seed = self.next_rand();
                let rank = self.rank_of(idx);
                let now = self.now_ms;
                let incoming_missile_soon = self.active_missiles.iter().any(|m| {
                    m.target_idx == idx
                        && m.started_at_ms.saturating_add(m.duration_ms).saturating_sub(now) <= 800
                });
                let ai_team = self.ai_karts[i].team;
                let team_has_ufo = if self.config.mode.is_team_mode() {
                    (0..total).any(|r| {
                        self.racer_team(r) == ai_team && self.status_ref(r).has_active_ufo(now)
                    })
                } else {
                    self.ai_karts[i].status.has_active_ufo(now)
                };
                let has_forward_target = if self.config.mode.is_team_mode() {
                    (0..rank).any(|r| self.racer_team(self.racers_order[r]) != ai_team)
                        || (self.ai_karts[i].inventory.slots[0] == Some(ItemKind::Magnet) && rank > 0)
                } else {
                    rank > 0
                };
                if let Some(kind) = self.ai_karts[i].poll_use_item(
                    now,
                    rank,
                    total,
                    seed,
                    incoming_missile_soon,
                    team_has_ufo,
                    has_forward_target,
                ) {
                    self.activate_item(idx, kind);
                }
            }
        }

        if can_move && self.config.mode.is_item_mode() {
            self.step_item_cubes();
            self.step_hazards();
        }
        if can_move {
            self.step_active_missiles();
            self.step_active_magnets(step_ms);
            if !self.luccis.is_empty() {
                self.step_lucci_coins();
            }
            if self.flag_state.is_some() {
                self.step_flag_drill();
            }
        }

        // Authentic `SpeedTeamGameStage` shared Blue Team Booster Gauge (`0x80656f..0x807489`,
        // `0x47a120`, `0x47a1b0`): clean drift commits from teammates charge the team's blue bar
        // (`0.0..=1.0`); hitting `1.0` flashes the HUD and upgrades every teammate's held Red N2O
        // bottles into longer, faster electric-blue Team Boosters (`0x0e` / `BoostKind::Team`)!
        for fl in &mut self.team_booster_flash_ms {
            *fl = fl.saturating_sub(step_ms);
        }
        if can_move && self.config.mode == GameMode::SpeedTeam {
            let max_g = self.player.spec.drift_max_gauge.max(1.0);
            let team_sizes = [
                self.team_member_count(TeamId::Red).max(1) as f32,
                self.team_member_count(TeamId::Blue).max(1) as f32,
            ];
            // Scale full team gauge so 1v1 fills in ~1.25 bottles, 2v2 in ~1.75, 4v4 in ~2.85!
            let team_denom = [
                max_g * (1.25 + 0.52 * (team_sizes[0] - 1.0)),
                max_g * (1.25 + 0.52 * (team_sizes[1] - 1.0)),
            ];
            let p_delta = self.player.consume_team_gauge_delta();
            if p_delta > 0.0 && !self.player_finished {
                let ti = self.config.player_team.index();
                self.team_booster_gauge[ti] += p_delta / team_denom[ti];
            }
            for ai in &mut self.ai_karts {
                let a_delta = ai.consume_team_gauge_delta();
                if a_delta > 0.0 && !ai.finished {
                    let ti = ai.team.index();
                    self.team_booster_gauge[ti] += a_delta / team_denom[ti];
                }
            }
            let dt_s = step_ms as f32 * 0.001;
            for r in &self.remote_karts {
                if !r.disconnected && !r.finished && r.net.is_drifting {
                    let ti = r.team.index();
                    self.team_booster_gauge[ti] += (dt_s * 720.0) / team_denom[ti];
                }
            }
            for ti in 0..2 {
                if self.team_booster_gauge[ti] >= 1.0 {
                    self.team_booster_gauge[ti] = 0.0;
                    self.team_booster_flash_ms[ti] = 2200;
                    let team = TeamId::from_u8(ti as u8);
                    if self.config.player_team == team {
                        self.player.convert_all_n2o_to_team();
                    }
                    for ai in &mut self.ai_karts {
                        if ai.team == team {
                            ai.convert_all_n2o_to_team();
                        }
                    }
                    self.events.push(RaceEvent::TeamBoosterReady { team });
                }
            }
        } else {
            // Drain any stale drift deltas in non-SpeedTeam modes so they never accumulate.
            let _ = self.player.consume_team_gauge_delta();
            for ai in &mut self.ai_karts {
                let _ = ai.consume_team_gauge_delta();
            }
        }

        if can_move && (!self.ai_karts.is_empty() || !self.remote_karts.is_empty()) {
            self.resolve_kart_bumps(dt_ms as f32 * 0.001);
        }

        self.recompute_rankings();
        if self.mission.is_some() {
            self.step_mission(step_ms, tick_events_start, input);
        }
    }

    /// Evaluates Story Mode & Driver License mission objectives, countdown timers, checkpoint refills,
    /// delivery collision caps, chase/escape gaps, interactive license drills, and pass/fail state.
    fn step_mission(&mut self, step_ms: u32, tick_events_start: usize, input: KartInput) {
        let Some(mut m) = self.mission.take() else {
            return;
        };

        // Emit MissionStart once racing begins.
        if matches!(self.phase, RacePhase::Racing) && !m.mission_start_emitted {
            m.mission_start_emitted = true;
            self.events.push(RaceEvent::MissionStart);
            if !m.config.objective_text.is_empty() {
                let txt = m.config.objective_text.clone();
                m.set_hint(txt, 3500);
            }
        }

        if m.outcome != MissionOutcome::Active {
            self.mission = Some(m);
            return;
        }

        if !matches!(self.phase, RacePhase::Racing | RacePhase::FinishHold) {
            self.mission = Some(m);
            return;
        }

        m.elapsed_ms = self.elapsed_race_ms();
        m.coins_collected = self.luccis.iter().filter(|c| c.collected).count() as u16;
        m.incoming_alert = self.player_incoming_alert_active();
        if let Some(aim) = self.player_aim {
            m.aim_active = true;
            m.aim_item_name = aim.item.asset_dir();
            m.aim_lock_state = aim.lock_state;
        } else {
            m.aim_active = false;
            m.aim_item_name = "";
            m.aim_lock_state = 0;
        }

        // Inspect events generated during this simulation tick.
        let mut wall_hit_speed = 0.0f32;
        let mut new_target_hits = 0u8;
        let mut misfired_item: Option<ItemKind> = None;
        let mut collected_coin_now: Option<(u16, u16)> = None;
        let ai_base = self.ai_base();
        for ev in &self.events[tick_events_start..] {
            match ev {
                RaceEvent::WallCrash {
                    racer_idx: 0,
                    impact_speed,
                } => {
                    wall_hit_speed = wall_hit_speed.max(*impact_speed);
                }
                RaceEvent::ItemPickedUp { racer_idx: 0, .. } => {
                    m.items_picked_up = m.items_picked_up.saturating_add(1);
                    if m.config.special_drill == "item_pickup" && m.items_picked_up == 1 {
                        m.set_hint("已吃到道具箱！全速冲过终点线！", 2800);
                    }
                }
                RaceEvent::ItemUsed { racer_idx: 0, item } => {
                    m.items_used = m.items_used.saturating_add(1);
                    if *item == ItemKind::Booster {
                        m.booster_used = true;
                        if !self.config.mode.is_item_mode() {
                            m.drift_boost_used = true;
                            if m.config.special_drill == "drift_boost_req" {
                                m.set_hint("漂移加速成功！冲过终点即可过关！", 2800);
                            }
                        } else if m.config.special_drill == "booster_use" {
                            m.set_hint("加速启动成功！全速冲过终点线！", 2800);
                        }
                    }
                }
                RaceEvent::ItemSlotSwapped => {
                    m.slot_swapped = true;
                    if m.config.special_drill == "slot_changer" {
                        m.set_hint("道具已切换！按住 Ctrl 瞄准前方铁块变红后松开！", 3200);
                    }
                }
                RaceEvent::ItemMisfire { item } => {
                    misfired_item = Some(*item);
                }
                RaceEvent::CoinCollected { count, total } => {
                    collected_coin_now = Some((*count, *total));
                }
                RaceEvent::ItemHit {
                    attacker_idx: 0,
                    target_idx,
                    item,
                    blocked: false,
                } if *target_idx != 0 => {
                    let is_iron = *target_idx >= ai_base
                        && self
                            .ai_karts
                            .get(*target_idx - ai_base)
                            .is_some_and(|a| a.is_iron_target);
                    if *item == ItemKind::Magnet {
                        m.magnet_hits = m.magnet_hits.saturating_add(1);
                        if matches!(
                            m.config.special_drill.as_str(),
                            "magnet_boost" | "slot_changer"
                        ) {
                            new_target_hits = new_target_hits.saturating_add(1);
                        }
                    } else if !is_iron {
                        new_target_hits = new_target_hits.saturating_add(1);
                    }
                }
                RaceEvent::ItemHit {
                    target_idx: 0,
                    blocked: true,
                    ..
                } => {
                    m.shield_blocked = true;
                    if m.config.special_drill == "shield_block" {
                        m.set_hint("护盾完美防御！全速冲过终点线！", 3200);
                    }
                }
                _ => {}
            }
        }

        if let Some(item) = misfired_item {
            if item == ItemKind::Magnet {
                m.set_hint("未锁定目标！按住 Ctrl 对准铁块变红后再松开！", 2600);
            } else {
                m.set_hint("导弹未锁定！按住 Ctrl 对准靶标变红后再松开！", 2600);
            }
        }
        if let Some((cnt, tot)) = collected_coin_now {
            if m.coins_required > 0 && cnt == m.coins_required {
                m.set_hint(
                    format!("金币已达标 ({cnt}/{tot})！继续收集并冲过终点！"),
                    3000,
                );
            }
        }

        if new_target_hits > 0 {
            m.target_hits = m.target_hits.saturating_add(new_target_hits);
            self.events.push(RaceEvent::MissionTargetHit {
                hits: m.target_hits,
                needed: m.config.target_hits_needed,
            });
            if m.config.target_hits_needed > 0 {
                m.set_hint(
                    format!("命中目标 {} / {}！", m.target_hits, m.config.target_hits_needed),
                    2400,
                );
                // On `0x04` Missile Practice (`village_C005`), hitting `target0` immediately passes (`0x521100` line 434)!
                if m.config.special_drill == "rocket_target"
                    && m.target_hits >= m.config.target_hits_needed
                {
                    let ft = m.elapsed_ms;
                    m.outcome = MissionOutcome::Passed;
                    m.finish_time_ms = Some(ft);
                    self.player_finished = true;
                    self.player_finish_ms = Some(ft);
                    self.player.is_locked = true;
                    self.events.push(RaceEvent::MissionPassed { time_ms: ft });
                    self.phase = RacePhase::FinishHold;
                    self.finish_hold_until_ms = self.now_ms + 1600;
                    self.mission = Some(m);
                    return;
                }
            }
        }

        // Flag Practice (`0x26` `village_C113`): delivering flag to `portal0` passes immediately (`0x7b3190`)!
        if let Some(ref fs) = self.flag_state {
            m.flag_picked_up = fs.holder_idx == Some(0) || fs.delivered;
            m.flag_delivered = fs.delivered;
            if fs.delivered {
                let ft = m.elapsed_ms;
                m.outcome = MissionOutcome::Passed;
                m.finish_time_ms = Some(ft);
                self.player_finished = true;
                self.player_finish_ms = Some(ft);
                self.player.is_locked = true;
                m.set_hint("成功夺旗得分！科目通过！", 2600);
                self.events.push(RaceEvent::MissionPassed { time_ms: ft });
                self.phase = RacePhase::FinishHold;
                self.finish_hold_until_ms = self.now_ms + 1600;
                self.mission = Some(m);
                return;
            }
        }

        // 1. Countdown Timer (`TimeAttack`, `CheckPoint`, `Delivery`, `ItemSkill`).
        if let Some(rem) = m.time_remaining_ms.as_mut() {
            if !self.player_finished {
                *rem = rem.saturating_sub(step_ms);
                if *rem <= 10_000 && *rem > 0 {
                    let sec = ((*rem + 999) / 1000) as u8;
                    if sec < m.last_countdown_sec && sec >= 1 {
                        m.last_countdown_sec = sec;
                        self.events.push(RaceEvent::MissionCountdownTick(sec));
                    }
                }
                if *rem == 0 {
                    let reason = "时间耗尽，挑战失败！".to_string();
                    m.outcome = MissionOutcome::Failed(reason.clone());
                    m.finish_time_ms = Some(m.elapsed_ms);
                    self.player.is_locked = true;
                    self.events.push(RaceEvent::MissionFailed { reason });
                    self.phase = RacePhase::Finished;
                    self.events.push(RaceEvent::RaceOver);
                    self.mission = Some(m);
                    return;
                }
            }
        }

        // 1b. Ordered check-point arches. The rider has to physically drive through every arch (between
        // its posts) in order; driving around one, or through a later one first, marks it missed and
        // the exam fails at the finish line even on time.
        if m.has_gates() && !self.player_finished {
            let pos = self.player.pos;
            let from = self.gate_check_pos.replace(pos);
            let total = m.gate_thresholds_m.len();
            let loop_len = self.course.primary_loop_length.max(1.0);
            let d_in_lap = (self.player_progress.total_progress
                - (self.player_progress.lap.saturating_sub(1).max(0) as f32) * loop_len)
                .clamp(0.0, loop_len * 1.05);
            let mut guard = 0;
            while m.gate_idx < total.min(self.arch_gates.len()) && guard < total {
                guard += 1;
                let next = self.arch_gates[m.gate_idx];
                let crossed_next = from.is_some_and(|f| next.crossed_by(f, pos));
                let crossed_later = from.is_some_and(|f| {
                    self.arch_gates[m.gate_idx + 1..]
                        .iter()
                        .any(|g| g.crossed_by(f, pos))
                });
                if crossed_next {
                    let before = m.gate_idx;
                    m.pass_next_gate();
                    let bonus = m
                        .config
                        .checkpoint_bonuses_ms
                        .get(before)
                        .copied()
                        .unwrap_or(0);
                    if bonus > 0 {
                        if let Some(rem) = m.time_remaining_ms.as_mut() {
                            *rem = rem.saturating_add(bonus);
                            if *rem > 10_000 {
                                m.last_countdown_sec = 11;
                            }
                        }
                        m.last_bonus_ms = bonus;
                        m.last_bonus_at_ms = m.elapsed_ms;
                    }
                    self.events.push(RaceEvent::MissionCheckpoint { bonus_ms: bonus });
                    if m.gates_cleared {
                        m.set_hint("所有拱门已通过！冲向终点线！", 3000);
                    } else {
                        m.set_hint(format!("拱门 {}/{} 已通过！", m.gate_idx, total), 2200);
                    }
                    break;
                } else if crossed_later || d_in_lap > next.dist_m + ARCH_MISS_MARGIN_M {
                    m.miss_next_gate();
                    m.set_hint(format!("错过了第 {} 个拱门！", m.gate_idx), 2500);
                    // Re-check the same move against the following arch.
                    continue;
                }
                break;
            }
        }

        // 2. CheckPoint bonus gates (`checkPoint.bml`).
        if m.config.kind == MissionKind::CheckPoint && !self.player_finished {
            let p_dist = self.player_progress.total_progress;
            while m.checkpoint_idx < m.checkpoint_thresholds_m.len()
                && p_dist >= m.checkpoint_thresholds_m[m.checkpoint_idx]
            {
                let bonus = m
                    .config
                    .checkpoint_bonuses_ms
                    .get(m.checkpoint_idx)
                    .copied()
                    .unwrap_or(10_000);
                if let Some(rem) = m.time_remaining_ms.as_mut() {
                    *rem = rem.saturating_add(bonus);
                    if *rem > 10_000 {
                        m.last_countdown_sec = 11;
                    }
                }
                m.last_bonus_ms = bonus;
                m.last_bonus_at_ms = m.elapsed_ms;
                m.checkpoint_idx += 1;
                self.events.push(RaceEvent::MissionCheckpoint { bonus_ms: bonus });
                m.set_hint(
                    format!(
                        "检查点 {}/{}！时间 +{:.1} 秒",
                        m.checkpoint_idx,
                        m.checkpoint_thresholds_m.len(),
                        bonus as f32 * 0.001
                    ),
                    2200,
                );
            }
        }

        // 3. Delivery wall collision cap (`Delivery` in `drive.bml`).
        if m.config.kind == MissionKind::Delivery && !self.player_finished && wall_hit_speed > 3.8 {
            if m.elapsed_ms.saturating_sub(m.last_collision_ms) > 650 {
                m.last_collision_ms = m.elapsed_ms;
                m.collisions = m.collisions.saturating_add(1);
                let max_c = m.config.max_collisions;
                self.events.push(RaceEvent::MissionCollision {
                    count: m.collisions,
                    max: max_c,
                });
                if m.collisions > max_c {
                    let reason = format!("碰撞次数超过上限 ({}/{})，快递任务失败！", m.collisions, max_c);
                    m.outcome = MissionOutcome::Failed(reason.clone());
                    m.finish_time_ms = Some(m.elapsed_ms);
                    self.player.is_locked = true;
                    self.events.push(RaceEvent::MissionFailed { reason });
                    self.phase = RacePhase::Finished;
                    self.events.push(RaceEvent::RaceOver);
                    self.mission = Some(m);
                    return;
                } else {
                    m.set_hint(format!("小心碰撞！已碰撞 {}/{}", m.collisions, max_c), 2000);
                }
            }
        }

        // 4. Escape & Tracing distance checks.
        if matches!(m.config.kind, MissionKind::Escape | MissionKind::Tracing)
            && !self.player_finished
            && !self.ai_karts.is_empty()
        {
            let rival_prog = self.ai_karts[0].progress.rank_progress;
            let player_prog = self.player_progress.rank_progress;
            if m.config.kind == MissionKind::Escape {
                let lead = player_prog - rival_prog;
                m.rival_gap_m = Some(lead);
                if m.elapsed_ms > 3_000 && lead < 1.5 {
                    m.gap_violation_ms = m.gap_violation_ms.saturating_add(step_ms);
                    if m.gap_violation_ms >= 2_600 {
                        let reason = "被追击的对手赶上了！".to_string();
                        m.outcome = MissionOutcome::Failed(reason.clone());
                        m.finish_time_ms = Some(m.elapsed_ms);
                        self.player.is_locked = true;
                        self.events.push(RaceEvent::MissionFailed { reason });
                        self.phase = RacePhase::Finished;
                        self.events.push(RaceEvent::RaceOver);
                        self.mission = Some(m);
                        return;
                    }
                } else {
                    m.gap_violation_ms = 0;
                }
            } else {
                // Tracing: stay within `distance_m` of fleeing rival (catching/overtaking is great!).
                let gap = (rival_prog - player_prog).max(0.0);
                m.rival_gap_m = Some(gap);
                let limit = m.config.distance_m.max(20.0);
                if m.elapsed_ms > 3_500 && gap > limit * 1.4 {
                    m.gap_violation_ms = m.gap_violation_ms.saturating_add(step_ms);
                    if m.gap_violation_ms >= 3_500 {
                        let reason = format!("被追踪目标甩开超过 {:.0}m！", limit);
                        m.outcome = MissionOutcome::Failed(reason.clone());
                        m.finish_time_ms = Some(m.elapsed_ms);
                        self.player.is_locked = true;
                        self.events.push(RaceEvent::MissionFailed { reason });
                        self.phase = RacePhase::Finished;
                        self.events.push(RaceEvent::RaceOver);
                        self.mission = Some(m);
                        return;
                    }
                } else {
                    m.gap_violation_ms = 0;
                }
            }
        }

        // 5. Authentic Interactive Driver License Special Drills!
        if !self.player_finished {
            match m.config.special_drill.as_str() {
                "basic_controls" => {
                    // 0x00 Novice Driving Practice (`village_C005` plaza): verify all 4 core
                    // controls (`↑` forward, `↓` reverse/brake, `←` left, `→` right) in any order!
                    // Bitmask stored in `special_trigger_stage` (`bit 0=Up, 1=Down, 2=Left, 3=Right`).
                    let mut mask = m.special_trigger_stage;
                    if input.throttle > 0.5 && self.player.speed_kmh > 18.0 {
                        mask |= 1 << 0;
                    }
                    if input.brake > 0.5 {
                        mask |= 1 << 1;
                    }
                    if input.steer < -0.4 {
                        mask |= 1 << 2;
                    }
                    if input.steer > 0.4 {
                        mask |= 1 << 3;
                    }
                    if mask != m.special_trigger_stage {
                        m.special_trigger_stage = mask;
                        let done = mask.count_ones() as u8;
                        m.target_hits = done;
                        self.events.push(RaceEvent::MissionTargetHit {
                            hits: done,
                            needed: 4,
                        });
                        if done >= 4 {
                            let ft = m.elapsed_ms;
                            m.outcome = MissionOutcome::Passed;
                            m.finish_time_ms = Some(ft);
                            self.player_finished = true;
                            self.player_finish_ms = Some(ft);
                            self.player.is_locked = true;
                            m.set_hint("基础驾驶全部完成！科目通过！", 2500);
                            self.events.push(RaceEvent::MissionPassed { time_ms: ft });
                            self.phase = RacePhase::FinishHold;
                            self.finish_hold_until_ms = self.now_ms + 1600;
                            self.mission = Some(m);
                            return;
                        } else {
                            let next_tip = if (mask & 1) == 0 {
                                "按 ↑ 向前加速"
                            } else if (mask & 2) == 0 {
                                "按 ↓ 体验刹车/后退"
                            } else if (mask & 4) == 0 {
                                "按 ← 向左转弯"
                            } else {
                                "按 → 向右转弯"
                            };
                            m.set_hint(format!("基础操控 {done}/4 · {next_tip}"), 3500);
                        }
                    } else if m.elapsed_ms < 250 {
                        m.set_hint("基础驾驶练习：分别按下 ↑ ↓ ← → 四个方向键！", 4000);
                    }
                }
                "shield_block" => {
                    // 0x12 Shield Practice (`0x78b430` case 0x12): entering `event:waterfly` (or 1.5s fallback)
                    // launches a real homing WaterFly (`waterFly/firing.ogg` + pulsing red Alert crosshair)!
                    let cur_tag = self
                        .course
                        .sections
                        .get(self.player_progress.section_id)
                        .map(|s| s.zone_tag.as_str())
                        .unwrap_or("");
                    if m.special_trigger_stage == 0
                        && (cur_tag.eq_ignore_ascii_case("event:waterfly") || m.elapsed_ms >= 1_500)
                    {
                        m.special_trigger_stage = 1;
                        self.player_incoming_alert_until_ms = self.now_ms + 1_750;
                        self.events.push(RaceEvent::IncomingWarning {
                            item: ItemKind::WaterFly,
                        });
                        // Launch a real 3D homing WaterFly from behind the player that arrives in 1750 ms!
                        let spawn_pos = self.player.pos - self.player.forward * 28.0 + Vec3::Z * 2.5;
                        self.active_missiles.push(ActiveMissile {
                            kind: ItemKind::WaterFly,
                            caster_idx: usize::MAX,
                            target_idx: 0,
                            start_pos: spawn_pos,
                            launch_fwd: self.player.forward,
                            pos: spawn_pos,
                            prev_pos: spawn_pos,
                            dir: self.player.forward,
                            started_at_ms: self.now_ms,
                            duration_ms: 1_750,
                        });
                        m.set_hint("水苍蝇锁定警告！看准时机按 Ctrl 开启护盾防御！", 2800);
                    }
                }
                "devil_run" => {
                    // 0x21 (`event:devil`) & 0x41 (`devil0`, `devil1`, `cloud70`) matching `0x78b430`:
                    let cur_tag = self
                        .course
                        .sections
                        .get(self.player_progress.section_id)
                        .map(|s| s.zone_tag.as_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let zone_hit = !cur_tag.is_empty()
                        && !self.triggered_road_zones.iter().any(|z| z == &cur_tag);
                    if zone_hit
                        && (cur_tag == "event:devil" || cur_tag == "devil0" || cur_tag == "devil1")
                    {
                        self.triggered_road_zones.push(cur_tag);
                        m.special_trigger_stage = m.special_trigger_stage.saturating_add(1);
                        self.player_status.apply_devil(self.now_ms, 1_000, 5_000);
                        self.events.push(RaceEvent::ItemUsed {
                            racer_idx: usize::MAX,
                            item: ItemKind::Devil,
                        });
                        self.events.push(RaceEvent::ItemHit {
                            attacker_idx: usize::MAX,
                            target_idx: 0,
                            item: ItemKind::Devil,
                            blocked: false,
                        });
                        m.set_hint("大魔王生效中！左右方向已反转，保持平衡！", 3200);
                    } else if zone_hit && cur_tag == "cloud70" {
                        self.triggered_road_zones.push(cur_tag);
                        self.player_status.cloud_until_ms = self.now_ms + 3_500;
                        let (c_pt, c_dir) = self.course.sample_ahead(&self.player_progress, 26.0);
                        self.hazards.push(ActiveHazard {
                            kind: HazardKind::Cloud,
                            owner_idx: usize::MAX,
                            attached_to_racer: None,
                            pos: c_pt,
                            launch_pos: c_pt,
                            launch_fwd: c_dir,
                            drop_fwd: c_dir,
                            radius: 10.0,
                            launched_at_ms: self.now_ms,
                            activate_at_ms: self.now_ms + 666,
                            expires_at_ms: self.now_ms + 30_666,
                            remove_started_ms: 0,
                            triggered: false,
                            detonated: false,
                            hit_mask: 0,
                            balloon_scale: 1.0,
                        });
                        self.events.push(RaceEvent::ItemUsed {
                            racer_idx: 0,
                            item: ItemKind::Cloud,
                        });
                        m.set_hint("前方云雾弥漫！稳住车头冲向终点！", 2800);
                    } else if m.special_trigger_stage == 0 && m.elapsed_ms >= 2_500 {
                        // Fallback if track lacks section tag
                        m.special_trigger_stage = 1;
                        self.player_status.apply_devil(self.now_ms, 1_000, 5_000);
                        self.events.push(RaceEvent::ItemUsed {
                            racer_idx: usize::MAX,
                            item: ItemKind::Devil,
                        });
                        m.set_hint("大魔王生效中！左右方向已反转，保持平衡！", 3200);
                    }
                }
                "waterbomb_escape" => {
                    // 0x23 (`0x78b430` case 0x23): `event:waterbomb` drops 5 WaterBombs ahead;
                    // `event:waterfly` launches a homing WaterFly! Tap ← / → rapidly to break out!
                    let cur_tag = self
                        .course
                        .sections
                        .get(self.player_progress.section_id)
                        .map(|s| s.zone_tag.as_str())
                        .unwrap_or("");
                    if m.special_trigger_stage == 0
                        && (cur_tag.eq_ignore_ascii_case("event:waterbomb") || m.elapsed_ms >= 2_000)
                    {
                        m.special_trigger_stage = 1;
                        for k in 0..5u32 {
                            let (pt, dir) =
                                self.course.sample_ahead(&self.player_progress, 18.0 + k as f32 * 9.0);
                            let act = self.now_ms + 250 + k * 100;
                            self.hazards.push(ActiveHazard {
                                kind: HazardKind::WaterBomb,
                                owner_idx: usize::MAX,
                                attached_to_racer: None,
                                pos: pt,
                                launch_pos: pt,
                                launch_fwd: dir,
                                drop_fwd: dir,
                                radius: 9.0,
                                // Start halfway through `item00.1s` so the falling orb plummets from the sky
                                // directly onto the track ahead of the player before bursting into `item01.1s`!
                                launched_at_ms: act.saturating_sub(1_000),
                                activate_at_ms: act,
                                expires_at_ms: act + 1_200,
                                remove_started_ms: 0,
                                triggered: false,
                                detonated: false,
                                hit_mask: 0,
                                balloon_scale: 1.0,
                            });
                        }
                        m.set_hint("水炸弹来袭！陷入水泡时请快速交替按 ← → 挣脱！", 3600);
                    } else if m.special_trigger_stage == 1
                        && (cur_tag.eq_ignore_ascii_case("event:waterfly") || m.elapsed_ms >= 5_200)
                    {
                        m.special_trigger_stage = 2;
                        self.player_incoming_alert_until_ms = self.now_ms + 1_400;
                        self.events.push(RaceEvent::IncomingWarning {
                            item: ItemKind::WaterFly,
                        });
                        let spawn_pos = self.player.pos - self.player.forward * 22.0 + Vec3::Z * 2.5;
                        self.active_missiles.push(ActiveMissile {
                            kind: ItemKind::WaterFly,
                            caster_idx: usize::MAX,
                            target_idx: 0,
                            start_pos: spawn_pos,
                            launch_fwd: self.player.forward,
                            pos: spawn_pos,
                            prev_pos: spawn_pos,
                            dir: self.player.forward,
                            started_at_ms: self.now_ms,
                            duration_ms: 1_400,
                        });
                        m.set_hint("水苍蝇来袭！快速交替按 ← → 挣脱冲线！", 3000);
                    }
                }
                "rocket_target" => {
                    if m.special_trigger_stage == 0 && m.elapsed_ms < 250 {
                        m.special_trigger_stage = 1;
                        m.set_hint("按住 Ctrl 瞄准前方靶标，待准星变红后松开发射！", 4500);
                    }
                }
                "waterbomb_target" => {
                    let cur_tag = self
                        .course
                        .sections
                        .get(self.player_progress.section_id)
                        .map(|s| s.zone_tag.as_str())
                        .unwrap_or("");
                    if m.special_trigger_stage == 0 && cur_tag.eq_ignore_ascii_case("event:waterbomb") {
                        m.special_trigger_stage = 1;
                        m.set_hint("绝佳射程！立即按 Ctrl 发射水炸弹击中靶标！", 2800);
                    }
                }
                "magnet_boost" => {
                    if m.special_trigger_stage == 0 && m.elapsed_ms < 300 {
                        m.special_trigger_stage = 1;
                        m.set_hint("按住 Ctrl 瞄准前方铁块，准星变红后松开启动磁铁加速！", 4200);
                    }
                }
                "slot_changer" => {
                    if m.special_trigger_stage == 0 && m.elapsed_ms < 300 {
                        m.special_trigger_stage = 1;
                        m.set_hint("先按 Alt/Tab 将磁铁换到1号槽，再按住 Ctrl 瞄准铁块变红松开！", 4500);
                    }
                }
                "lucci_coins" => {
                    if m.special_trigger_stage == 0 && m.elapsed_ms < 300 {
                        m.special_trigger_stage = 1;
                        m.set_hint(
                            format!(
                                "沿赛道收集至少 {} / {} 枚金币并在限时内冲过终点！",
                                m.coins_required, m.coins_total
                            ),
                            4500,
                        );
                    }
                }
                "drift_boost_req" => {
                    if m.special_trigger_stage == 0 && m.elapsed_ms < 300 {
                        m.special_trigger_stage = 1;
                        m.set_hint("按 Shift 漂移集满氮气，按 Ctrl 使用加速器后再冲过终点！", 4500);
                    }
                }
                "team_item" => {
                    let cur_tag = self
                        .course
                        .sections
                        .get(self.player_progress.section_id)
                        .map(|s| s.zone_tag.as_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let zone_hit = !cur_tag.is_empty()
                        && !self.triggered_road_zones.iter().any(|z| z == &cur_tag);
                    if zone_hit && cur_tag == "event:swaterbomb" {
                        self.triggered_road_zones.push(cur_tag);
                        // Drop a timed water bomb on Red teammate so player protects team with Angel!
                        if let Some(ally) = self.ai_karts.iter().find(|a| a.team == self.config.player_team) {
                            let drop_pt = ally.pos + ally.forward * 14.0;
                            self.hazards.push(ActiveHazard {
                                kind: HazardKind::TimeBomb,
                                owner_idx: usize::MAX,
                                attached_to_racer: None,
                                pos: drop_pt,
                                launch_pos: drop_pt,
                                launch_fwd: ally.forward,
                                drop_fwd: ally.forward,
                                radius: 15.0,
                                launched_at_ms: self.now_ms,
                                activate_at_ms: self.now_ms + 1_000,
                                expires_at_ms: self.now_ms + 2_000,
                                remove_started_ms: 0,
                                triggered: false,
                                detonated: false,
                                hit_mask: 0,
                                balloon_scale: 1.0,
                            });
                        }
                        m.set_hint("自爆水炸弹警报！快按 Ctrl 施放天使保护红队！", 3000);
                    } else if zone_hit && cur_tag == "event:ufo" {
                        self.triggered_road_zones.push(cur_tag);
                        let p_team = self.config.player_team;
                        // Authentic `GoItemUfo`: unblockable by Shield/Angel — EMP clears the whole team!
                        self.player_status.apply_ufo(self.now_ms, 1_500, 3_000);
                        for ai in &mut self.ai_karts {
                            if ai.team == p_team {
                                ai.status.apply_ufo(self.now_ms, 1_500, 3_000);
                            }
                        }
                        self.events.push(RaceEvent::ItemHit {
                            attacker_idx: usize::MAX,
                            target_idx: 0,
                            item: ItemKind::Ufo,
                            blocked: false,
                        });
                        m.set_hint("UFO 减速干扰！使用电磁波解除减速助红队夺冠！", 3000);
                    }
                }
                _ => {}
            }
        }

        // 6. Evaluate binary-exact Pass / Fail (`0x521100` + `0x78b430` + `0x5238e0` + `0x6ab150`)!
        if self.player_finished {
            let ft = self.player_finish_ms.unwrap_or(m.elapsed_ms);
            m.finish_time_ms = Some(ft);
            let best_red_ms = self
                .ai_karts
                .iter()
                .filter(|a| a.team == self.config.player_team && a.finished)
                .filter_map(|a| a.finish_time_ms)
                .fold(ft, |acc, t| acc.min(t));
            let enemy_won_ahead = self.ai_karts.iter().any(|a| {
                a.team != self.config.player_team
                    && a.finished
                    && a.finish_time_ms.unwrap_or(u32::MAX) < ft
            });
            let enemy_beat_red_team = self.ai_karts.iter().any(|a| {
                a.team != self.config.player_team
                    && a.finished
                    && a.finish_time_ms.unwrap_or(u32::MAX) < best_red_ms
            });

            let fail_reason = match m.config.special_drill.as_str() {
                _ if m.has_gates() && !m.gates_cleared => Some(format!(
                    "未通过全部拱门 ({}/{})，请依次穿过所有拱门后再冲线！",
                    m.gates_passed(),
                    m.gate_thresholds_m.len()
                )),
                "item_pickup" if m.items_picked_up == 0 => {
                    Some("未吃到道具箱！请驾驶赛车撞击赛道上的道具箱再冲线！".to_string())
                }
                "booster_use" if !m.booster_used && m.items_used == 0 => {
                    Some("未使用加速器！请按 Ctrl 使用加速器后再冲过终点！".to_string())
                }
                "lucci_coins" if m.coins_required > 0 && m.coins_collected < m.coins_required => {
                    Some(format!(
                        "金币收集不足 ({}/{})，请收集赛道上的金币后再冲过终点！",
                        m.coins_collected, m.coins_required
                    ))
                }
                "shield_block" if !m.shield_blocked => {
                    Some("未成功使用护盾防御水苍蝇攻击！请看准警告按 Ctrl 防御！".to_string())
                }
                "magnet_boost" if m.magnet_hits == 0 => {
                    Some("未成功使用磁铁吸附铁块！请按住 Ctrl 瞄准变红后再松开！".to_string())
                }
                "slot_changer" if !m.slot_swapped => {
                    Some("未切换道具槽！请先按 Alt/Tab 切换道具顺序再使用磁铁！".to_string())
                }
                "slot_changer" if m.magnet_hits == 0 => {
                    Some("未成功使用磁铁吸附铁块！请按住 Ctrl 瞄准变红后再松开！".to_string())
                }
                "drift_boost_req" if !m.drift_boost_used => {
                    Some("未使用漂移获得的加速器！请先漂移积满氮气并按 Ctrl 加速！".to_string())
                }
                "flag_run" if !m.flag_delivered => {
                    Some("未将旗帜送入得分点！请用导弹击落旗帜后驶入光柱得分区域！".to_string())
                }
                "team_item" if enemy_beat_red_team => {
                    Some("蓝队抢先冲过终点，组队道具赛挑战失败！".to_string())
                }
                _ => match m.config.kind {
                    MissionKind::RivalDuel | MissionKind::KnockOut if enemy_won_ahead => {
                        Some("对手抢先冲过终点，再挑战一次吧！".to_string())
                    }
                    MissionKind::Escape if enemy_won_ahead => {
                        Some("追击者抢先冲线，逃脱失败！".to_string())
                    }
                    _ if m.config.target_hits_needed > 0
                        && m.target_hits < m.config.target_hits_needed =>
                    {
                        Some(format!(
                            "目标命中不足 ({}/{})，请先用道具击中全部目标再冲线！",
                            m.target_hits, m.config.target_hits_needed
                        ))
                    }
                    _ => None,
                },
            };
            if let Some(reason) = fail_reason {
                m.outcome = MissionOutcome::Failed(reason.clone());
                self.events.push(RaceEvent::MissionFailed { reason });
            } else {
                m.outcome = MissionOutcome::Passed;
                self.events.push(RaceEvent::MissionPassed { time_ms: ft });
            }
            // Snappy 1.8s celebration hold so the result ceremony arrives smoothly.
            self.finish_hold_until_ms = self.now_ms + 1800;
        }

        self.mission = Some(m);
    }

    pub fn elapsed_race_ms(&self) -> u32 {
        self.now_ms.saturating_sub(self.race_start_ms)
    }

    /// Local player's displayed race clock: freezes at the exact finish-line crossing timestamp
    /// once finished (`player_finish_ms`), or at the 10-second `finish_deadline_ms` on DNF/RETIRE.
    pub fn player_race_time_ms(&self) -> u32 {
        if let Some(fin) = self.player_finish_ms {
            return fin;
        }
        if self.phase == RacePhase::Finished {
            if let Some(dl) = self.finish_deadline_ms {
                return dl.saturating_sub(self.race_start_ms);
            }
        }
        self.elapsed_race_ms()
    }

    /// Best single **lap time** for the top-right `BEST` / `最佳` HUD, derived from the completed
    /// cumulative `lap_splits_ms` (Lap 1 = `splits[0]`, Lap k = `splits[k-1] - splits[k-2]`).
    /// Never substitutes the multi-lap total track record (`db_best_time_ms`); shows `0` until a
    /// lap is completed.
    pub fn best_display_ms(&self) -> u32 {
        self.lap_splits_ms
            .windows(2)
            .map(|w| w[1].saturating_sub(w[0]))
            .chain(self.lap_splits_ms.first().copied())
            .filter(|&ms| ms > 0)
            .min()
            .or_else(|| {
                if self.course.total_laps == 1 {
                    self.player_finish_ms
                } else {
                    None
                }
            })
            .unwrap_or(0)
    }

    /// Total duration (ms) of the active replay ghost track in Time Attack watch mode.
    pub fn replay_duration_ms(&self) -> u32 {
        self.active_ghost
            .as_ref()
            .map_or(0, |gt| gt.finish_time_ms)
    }

    /// Current playback position (ms) within `0..=replay_duration_ms()`.
    pub fn replay_progress_ms(&self) -> u32 {
        if !self.config.replay_watch_mode {
            return 0;
        }
        match self.phase {
            RacePhase::Init | RacePhase::Countdown(_) => 0,
            RacePhase::FinishHold | RacePhase::Finished => self.replay_duration_ms(),
            RacePhase::Racing => self.elapsed_race_ms().min(self.replay_duration_ms()),
        }
    }

    /// Seeks Time Attack watch-mode playback directly to `target_ms` (`0..=gt.finish_time_ms`),
    /// jumping straight out of countdown or `FinishHold`/`Finished` without emitting phantom SFX.
    pub fn seek_replay_ms(&mut self, target_ms: u32) -> bool {
        if !self.config.replay_watch_mode {
            return false;
        }
        let Some(gt) = self.active_ghost.clone() else {
            return false;
        };
        let clamped = target_ms.min(gt.finish_time_ms);
        // Keep `now_ms` monotonic so particle/timer clocks never run backwards after seeking back.
        if self.now_ms < clamped {
            self.now_ms = clamped;
        }
        self.race_start_ms = self.now_ms - clamped;
        self.track.update_dynamic_obstacles(self.now_ms as f32);
        self.phase = RacePhase::Racing;
        self.network_countdown_locked = false;
        self.player_finished = false;
        self.player_finish_ms = None;
        self.finish_hold_until_ms = 0;
        self.player_progress.lap = 1;
        self.player.boost_kind = BoostKind::None;
        self.player.boost_timer_ms = 0;
        self.player.is_drifting = false;
        self.player.tire_marks_active = false;
        self.player.is_sliding_visually = false;
        self.player.visual_body_roll_rad = 0.0;
        self.player.visual_body_pitch_rad = 0.0;
        let ok = self.apply_replay_sample(&gt, clamped, 0.016, false);
        if ok {
            self.camera_snap_requested = true;
        }
        ok
    }

    /// Applies one interpolated `GhostTrack` sample at `race_ms` onto `self.player`.
    /// When `emit_events` is `false` (scrubbing), skips boost/lap SFX events and snaps body lean.
    fn apply_replay_sample(
        &mut self,
        gt: &kr_store::GhostTrack,
        race_ms: u32,
        dt_s: f32,
        emit_events: bool,
    ) -> bool {
        let Some(gp) = gt.sample_at(race_ms) else {
            return false;
        };
        self.ghost_pose = Some(gp);

        let prev_boost_kind = self.player.boost_kind;
        let was_sliding = self.player.tire_marks_active;
        let prev_lap = self.player_progress.lap;
        let quat = gp.rot.normalize();
        let rot = glam::Mat3::from_quat(quat);
        let right = rot.x_axis;
        let forward = -rot.y_axis;
        let up = rot.z_axis;
        let speed_ms = (gp.speed_kmh / 3.6).max(0.0);
        // Estimate smooth physical world velocity over a centered 50 ms window matching the
        // 20 Hz ghost cadence so lateral drift slip (`v_right / planar`) is noise-free even on
        // legacy ghosts that only recorded the brief Shift-held bit (`is_drifting`).
        let t0 = race_ms.saturating_sub(25);
        let t1 = (race_ms + 25).min(gt.finish_time_ms);
        let vel = if t1 > t0 {
            if let (Some(p0), Some(p1)) = (gt.sample_at(t0), gt.sample_at(t1)) {
                let span_s = (t1 - t0) as f32 * 0.001;
                let v = (p1.pos - p0.pos) / span_s;
                let max_sane = speed_ms * 3.0 + 30.0;
                if v.length_squared() <= max_sane * max_sane {
                    v
                } else {
                    forward * speed_ms
                }
            } else {
                forward * speed_ms
            }
        } else {
            forward * speed_ms
        };
        let v_fwd = vel.dot(forward);
        let v_right = vel.dot(right);
        let v_up = vel.dot(up);
        let planar = (v_fwd * v_fwd + v_right * v_right).sqrt();
        let raw_slip_ratio = if planar > 6.0 {
            (v_right.abs() / planar).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let raw_slip_angle = v_right.atan2(v_fwd.abs().max(0.1));
        // Engage tire marks, sparks, smoke, and drift tire screech whenever the ghost flag is set
        // OR kinematic lateral slip exceeds the drift angle threshold (~7° enter, ~4.3° hold).
        let sliding = gp.grounded
            && gp.speed_kmh > 24.0
            && (gp.drifting || raw_slip_ratio >= 0.12 || (was_sliding && raw_slip_ratio >= 0.075));

        self.player.pos = gp.pos;
        self.player.quat = quat;
        self.player.rot = rot;
        self.player.right = right;
        self.player.forward = forward;
        self.player.up = up;
        self.player.vel = vel;
        self.player.v_fwd = v_fwd;
        self.player.v_right = v_right;
        self.player.v_up = v_up;
        self.player.speed_ms = speed_ms;
        self.player.speed_kmh = gp.speed_kmh;
        self.player.visual_steer_rad = gp.steer;
        self.player.is_drifting = sliding;
        self.player.tire_marks_active = sliding;
        self.player.is_sliding_visually = sliding;
        self.player.drift_slip_ratio = if sliding {
            raw_slip_ratio.max(0.32)
        } else {
            raw_slip_ratio
        };
        self.player.drift_slip_angle = raw_slip_angle;
        let roll_target = if sliding {
            (v_right / 45.0).clamp(-1.0, 1.0) * 0.14
        } else {
            (-gp.steer * (v_fwd / 50.0).clamp(0.0, 1.0) * 0.35).clamp(-0.09, 0.09)
        };
        let pitch_target = if gp.boosting { 0.055 } else { 0.0 };
        if emit_events {
            let lean_alpha = (1.0 - (-12.0 * dt_s).exp()).clamp(0.0, 1.0);
            self.player.visual_body_roll_rad +=
                (roll_target - self.player.visual_body_roll_rad) * lean_alpha;
            self.player.visual_body_pitch_rad +=
                (pitch_target - self.player.visual_body_pitch_rad) * lean_alpha;
            self.player.wheel_spin_rad = (self.player.wheel_spin_rad + (speed_ms / 0.34) * dt_s)
                .rem_euclid(std::f32::consts::TAU);
        } else {
            self.player.visual_body_roll_rad = roll_target;
            self.player.visual_body_pitch_rad = pitch_target;
            self.player.wheel_spin_rad =
                ((race_ms as f32 * 0.001) * (speed_ms / 0.34)).rem_euclid(std::f32::consts::TAU);
        }
        self.player.on_ground = gp.grounded;
        self.player.was_on_ground = gp.grounded;
        self.player.wheel_contact = [gp.grounded; 4];
        self.player.is_locked = true;

        // Restore recorded N2O accumulator & held bottle slots (remains empty on legacy v1 ghosts).
        let max_g = self.player.spec.drift_max_gauge.max(1.0);
        self.player.drift_gauge = gp.n2o_gauge.clamp(0.0, 1.0) * max_g;
        self.player.drift_gauge_pending = gp.n2o_pending.clamp(0.0, 1.0) * max_g;
        let stock = gp.n2o_stock.min(3);
        self.player.n2o_stock = stock;
        self.player.n2o_slots = [N2oSlotKind::Empty; 3];
        for i in 0..(stock as usize) {
            self.player.n2o_slots[i] = N2oSlotKind::Normal;
        }

        if gp.boosting {
            let next_kind = if gp.transformed {
                BoostKind::Normal
            } else if race_ms < 1_800 && prev_boost_kind != BoostKind::Mini {
                BoostKind::Start
            } else {
                BoostKind::Mini
            };
            self.player.boost_kind = next_kind;
            self.player.boost_timer_ms = 220;
            if emit_events && next_kind != prev_boost_kind {
                self.player.boost_generation = self.player.boost_generation.wrapping_add(1);
                match next_kind {
                    BoostKind::Normal => {
                        self.events.push(RaceEvent::ItemUsed {
                            racer_idx: 0,
                            item: ItemKind::Booster,
                        });
                    }
                    BoostKind::Start => {
                        self.events.push(RaceEvent::StartBoost { racer_idx: 0 });
                    }
                    _ => {
                        self.events.push(RaceEvent::MiniBoost { racer_idx: 0 });
                    }
                }
            }
        } else {
            self.player.boost_kind = BoostKind::None;
            self.player.boost_timer_ms = 0;
        }

        let new_lap = (gp.lap.max(1) as i32).min(self.course.total_laps.max(1));
        if new_lap > prev_lap {
            self.player_progress.lap = new_lap;
            if emit_events {
                self.events.push(RaceEvent::LapAdvance {
                    racer_idx: 0,
                    new_lap,
                    total_laps: self.course.total_laps,
                    is_final: new_lap == self.course.total_laps,
                });
            }
        }

        if race_ms >= gt.finish_time_ms && !self.player_finished {
            self.player_finished = true;
            self.player_finish_ms = Some(gt.finish_time_ms);
            self.phase = RacePhase::FinishHold;
            self.finish_hold_until_ms = self.now_ms.saturating_add(2400);
        }
        true
    }

    /// Drives `self.player` directly from the loaded `GhostTrack` at sub-millisecond precision
    /// when watching a Top 10 leaderboard record from the exact player chase-camera angle.
    fn step_replay_watch(&mut self, step_ms: u32) {
        match self.phase {
            RacePhase::Finished => return,
            RacePhase::FinishHold => {
                self.player.is_drifting = false;
                self.player.tire_marks_active = false;
                self.player.is_sliding_visually = false;
                self.player.drift_slip_ratio = 0.0;
                self.player.drift_slip_angle = 0.0;
                self.player.drift_gauge_pending = 0.0;
                self.player.boost_kind = BoostKind::None;
                self.player.boost_timer_ms = 0;
                self.player.speed_kmh *= 0.96;
                self.player.speed_ms = (self.player.speed_kmh / 3.6).max(0.0);
                if self.now_ms >= self.finish_hold_until_ms {
                    self.phase = RacePhase::Finished;
                    self.events.push(RaceEvent::RaceOver);
                }
                return;
            }
            RacePhase::Init => {
                self.player.is_drifting = false;
                self.player.tire_marks_active = false;
                self.player.is_sliding_visually = false;
                self.player.drift_slip_ratio = 0.0;
                self.player.drift_slip_angle = 0.0;
                self.player.drift_gauge = 0.0;
                self.player.drift_gauge_pending = 0.0;
                self.player.n2o_stock = 0;
                self.player.n2o_slots = [N2oSlotKind::Empty; 3];
                self.player.speed_kmh = 0.0;
                self.player.speed_ms = 0.0;
                self.player.vel = Vec3::ZERO;
                if !self.network_countdown_locked
                    && self.now_ms.saturating_add(3000) >= self.race_start_ms
                {
                    self.phase = RacePhase::Countdown(3);
                    self.events.push(RaceEvent::CountdownTick(3));
                }
                return;
            }
            RacePhase::Countdown(3) => {
                if !self.network_countdown_locked
                    && self.now_ms.saturating_add(2000) >= self.race_start_ms
                {
                    self.phase = RacePhase::Countdown(2);
                    self.events.push(RaceEvent::CountdownTick(2));
                }
                return;
            }
            RacePhase::Countdown(2) => {
                if !self.network_countdown_locked
                    && self.now_ms.saturating_add(1000) >= self.race_start_ms
                {
                    self.phase = RacePhase::Countdown(1);
                    self.events.push(RaceEvent::CountdownTick(1));
                }
                return;
            }
            RacePhase::Countdown(1) | RacePhase::Countdown(_) => {
                if !self.network_countdown_locked && self.now_ms >= self.race_start_ms {
                    self.phase = RacePhase::Racing;
                    self.events.push(RaceEvent::RaceGo);
                } else {
                    return;
                }
            }
            RacePhase::Racing => {}
        }

        let Some(gt) = self.active_ghost.clone() else {
            self.phase = RacePhase::Finished;
            self.events.push(RaceEvent::RaceOver);
            return;
        };
        let race_ms = self.elapsed_race_ms().min(gt.finish_time_ms);
        let dt_s = (step_ms as f32 * 0.001).max(0.001);
        if !self.apply_replay_sample(&gt, race_ms, dt_s, true) {
            self.phase = RacePhase::Finished;
            self.events.push(RaceEvent::RaceOver);
        }
    }

    fn record_ghost_sample(&mut self, t_ms: u32, finished: bool) {
        // Cap recorded length at 10 minutes (12,000 samples @ 20 Hz) to bound memory/blob size.
        if self.ghost_samples.len() >= 12_000 {
            return;
        }
        let rot = glam::Quat::from_mat3(&self.player.rot).normalize();
        let mut flags = 0u8;
        if self.player.is_drifting
            || self.player.tire_marks_active
            || self.player.is_sliding_visually
        {
            flags |= kr_store::GHOST_FLAG_DRIFTING;
        }
        if self.player.is_boosting() {
            flags |= kr_store::GHOST_FLAG_BOOSTING;
        }
        if matches!(self.player.boost_kind, BoostKind::Normal | BoostKind::Team) {
            flags |= kr_store::GHOST_FLAG_TRANSFORMED;
        }
        if self.player.on_ground {
            flags |= kr_store::GHOST_FLAG_GROUNDED;
        }
        if finished {
            flags |= kr_store::GHOST_FLAG_FINISHED;
        }
        let max_g = self.player.spec.drift_max_gauge.max(1.0);
        let n2o_gauge = if self.player.drift_gauge.is_finite() {
            ((self.player.drift_gauge / max_g).clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            0
        };
        let n2o_pending = if self.player.drift_gauge_pending.is_finite() {
            ((self.player.drift_gauge_pending / max_g).clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            0
        };
        let n2o_stock = self.player.n2o_stock.min(3);
        self.ghost_samples.push(kr_store::GhostSample {
            t_ms,
            pos: self.player.pos.to_array(),
            quat: [rot.x, rot.y, rot.z, rot.w],
            speed_kmh: self.player.speed_kmh,
            steer: self.player.visual_steer_rad.clamp(-1.0, 1.0),
            flags,
            lap: self.player_progress.lap.clamp(1, 99) as u8,
            n2o_gauge,
            n2o_pending,
            n2o_stock,
        });
    }

    /// Returns the team assignment (`Red` or `Blue`) for any racer index (`0` = player,
    /// `1..=remotes`, `ai_base..total`).
    #[inline]
    pub fn racer_team(&self, idx: usize) -> TeamId {
        let remote_end = self.ai_base();
        if idx == 0 {
            self.config.player_team
        } else if idx < remote_end {
            self.remote_karts[idx - 1].team
        } else {
            self.ai_karts
                .get(idx - remote_end)
                .map(|a| a.team)
                .unwrap_or(TeamId::Red)
        }
    }

    #[inline]
    pub fn same_team(&self, a: usize, b: usize) -> bool {
        self.config.mode.is_team_mode() && self.racer_team(a) == self.racer_team(b)
    }

    pub fn team_member_count(&self, team: TeamId) -> usize {
        let mut count = 0usize;
        for idx in 0..self.total_racers() {
            if self.racer_team(idx) == team {
                count += 1;
            }
        }
        count
    }

    /// Returns whether racer `idx` crossed the finish line (vs `RETIRE`/racing).
    #[inline]
    pub fn racer_finished(&self, idx: usize) -> bool {
        let remote_end = self.ai_base();
        if idx == 0 {
            self.player_finished
        } else if idx < remote_end {
            self.remote_karts[idx - 1].finished
        } else {
            self.ai_karts
                .get(idx - remote_end)
                .map(|a| a.finished)
                .unwrap_or(false)
        }
    }

    /// Computes authentic `SpeedTeam` team scores (`[Red, Blue]`):
    /// Finished racers award `[10, 8, 6, 5, 4, 3, 2, 1]` by rank; un-finished racers score `0`
    /// after finish (during live racing, projects live points from current race order so the HUD
    /// scoreboard updates dynamically as players overtake!).
    pub fn team_scores(&self) -> [u32; 2] {
        let live_projection = !matches!(self.phase, RacePhase::Finished);
        let mut scores = [0u32; 2];
        for (pos_0, &r_idx) in self.racers_order.iter().enumerate() {
            let counts = if live_projection {
                true
            } else {
                self.racer_finished(r_idx)
            };
            let pts = speed_team_points_for_rank(pos_0 + 1, counts);
            scores[self.racer_team(r_idx).index()] += pts;
        }
        scores
    }

    /// Determines the winning team:
    /// - `ItemTeam`: the team of the 1st-place racer wins for the entire team!
    /// - `SpeedTeam`: higher total team points wins; exact tie breaks to the 1st-place racer's team!
    pub fn winning_team(&self) -> TeamId {
        let first_team = self
            .racers_order
            .first()
            .map(|&r| self.racer_team(r))
            .unwrap_or(self.config.player_team);
        if self.config.mode == GameMode::ItemTeam {
            return first_team;
        }
        let scores = self.team_scores();
        if scores[0] > scores[1] {
            TeamId::Red
        } else if scores[1] > scores[0] {
            TeamId::Blue
        } else {
            first_team
        }
    }

    /// True in `SpeedTeam` when the winning team has >= 2 racers and sweeps all top finishing spots
    /// ahead of every opposing racer (triggers `game_result_perfect` fanfare & Perfect Victory badge!).
    pub fn is_perfect_team_victory(&self) -> bool {
        if self.config.mode != GameMode::SpeedTeam {
            return false;
        }
        let win = self.winning_team();
        let win_count = self.team_member_count(win);
        let lose_count = self.team_member_count(win.other());
        if win_count < 2 || lose_count == 0 || self.racers_order.len() < win_count {
            return false;
        }
        self.racers_order
            .iter()
            .take(win_count)
            .all(|&r| self.racer_team(r) == win && self.racer_finished(r))
    }

    /// Authentic KartRider post-match `(+RP, +LUCCI)` reward calculation per racer.
    pub fn racer_match_reward(&self, racer_idx: usize) -> (u32, u32) {
        let rank_0 = self.rank_of(racer_idx);
        let finished = self.racer_finished(racer_idx);
        if !finished && matches!(self.phase, RacePhase::Finished) {
            return if self.total_racers() <= 1 {
                (0, 0)
            } else {
                (10, 20)
            };
        }
        if self.config.mode.is_team_mode() {
            let win = self.winning_team();
            let my_team = self.racer_team(racer_idx);
            let rank_bonus = (8usize.saturating_sub(rank_0)) as u32;
            if my_team == win {
                let perfect_rp = if self.is_perfect_team_victory() { 50 } else { 0 };
                let rp = 110 + rank_bonus * 10 + perfect_rp;
                let lucci = 220 + rank_bonus * 20 + perfect_rp * 2;
                (rp, lucci)
            } else {
                let rp = 45 + rank_bonus * 5;
                let lucci = 90 + rank_bonus * 10;
                (rp, lucci)
            }
        } else {
            const SOLO_RP: [u32; 8] = [120, 90, 70, 55, 45, 38, 32, 25];
            let rp = SOLO_RP.get(rank_0).copied().unwrap_or(25);
            (rp, rp * 2)
        }
    }

    /// Returns whether the local player's finish rank qualifies as a WIN (`0x0c`: `f49.1s` cheer +
    /// `f01` smiling face + `game_win`) vs LOSE (`0x0d`: `f50.1s` slump + `f03` disappointed face
    /// + `game_lose`).
    /// - Team mode: WIN iff local player's team won (`winning_team() == player_team`).
    /// - Solo (1 racer): WIN
    /// - 2..3 racers: 1st = WIN, 2nd..3rd = LOSE
    /// - 4..5 racers: 1st..2nd = WIN, 3rd..5th = LOSE
    /// - 6..8 racers: 1st..3rd (podium) = WIN, 4th..8th = LOSE
    pub fn player_won_finish(&self) -> bool {
        if self.config.mode.is_team_mode() {
            return self.winning_team() == self.config.player_team;
        }
        // In Solo modes, a racer who did not cross the finish line (RETIRE / DNF) never wins!
        if !self.player_finished {
            return false;
        }
        let total = self.total_racers();
        if total <= 1 {
            return true;
        }
        let rank = self.rank_of(0);
        let win_slots = (total / 2).clamp(1, 3);
        rank < win_slots
    }

    /// Minimum drivable road `Z` across `sec_id`, its immediate predecessors, and forward reachable
    /// sections up to `130m` ahead (zero-allocation stack BFS). Ensures legit downhill jumps
    /// (like `northeu_R01`'s 120m jump coil) stay safe while cliff drops off elevated bridges
    /// (like `desert_R01` `断桥`) are caught promptly.
    fn corridor_min_road_z(&self, start_sec: usize) -> f32 {
        let n = self.section_min_road_z.len();
        if n == 0 {
            return self.track.bounds_min.z;
        }
        let s0 = start_sec.min(n - 1);
        let mut min_z = self.section_min_road_z[s0];
        for &p in &self.course.sections[s0].prevs {
            if p < n {
                min_z = min_z.min(self.section_min_road_z[p]);
            }
        }
        let mut queue: [(usize, f32, u8); 24] = [(0, 0.0, 0); 24];
        let mut head = 0usize;
        let mut tail = 0usize;
        queue[tail] = (s0, 0.0, 0);
        tail += 1;
        while head < tail {
            let (u, dist, hops) = queue[head];
            head += 1;
            if hops >= 6 || dist >= 130.0 {
                continue;
            }
            let next_dist = dist + self.course.sections[u].length;
            for &v in &self.course.sections[u].nexts {
                if v < n {
                    min_z = min_z.min(self.section_min_road_z[v]);
                    let mut seen = false;
                    for item in &queue[..tail] {
                        if item.0 == v {
                            seen = true;
                            break;
                        }
                    }
                    if !seen && tail < queue.len() {
                        queue[tail] = (v, next_dist, hops + 1);
                        tail += 1;
                    }
                }
            }
        }
        if min_z.is_finite() {
            min_z
        } else {
            self.track.bounds_min.z
        }
    }

    /// Returns true if `pos` is far outside the horizontal XY corridor of the active section and
    /// its immediate neighbors AND not near any other drivable course section.
    fn is_far_outside_corridor(&self, pos: Vec3) -> bool {
        let s0 = self
            .player_progress
            .section_id
            .min(self.course.sections.len().saturating_sub(1));
        let mut d = self.course.min_xy_dist_to_section(s0, pos);
        if d <= 52.0 {
            return false;
        }
        for &p in &self.course.sections[s0].prevs {
            d = d.min(self.course.min_xy_dist_to_section(p, pos));
            if d <= 52.0 {
                return false;
            }
        }
        for &nx in &self.course.sections[s0].nexts {
            d = d.min(self.course.min_xy_dist_to_section(nx, pos));
            if d <= 52.0 {
                return false;
            }
        }
        // Auxiliary `ToRoad` sections omitted from `<course>` XML (e.g. `ice_R01`'s 3-way ice
        // tunnels `RoadObj02/04/08/10/11`) are valid drivable corridors and must never false-trigger!
        if self.course.is_near_aux_road(pos, 48.0, 28.0) {
            return false;
        }
        // Double-check against all sections so wide open arenas never false-trigger.
        for si in 0..self.course.sections.len() {
            if self.course.min_xy_dist_to_section(si, pos) <= 42.0 {
                let sz = self
                    .section_min_road_z
                    .get(si)
                    .copied()
                    .unwrap_or(pos.z);
                if (pos.z - sz).abs() <= 9.0 {
                    return false;
                }
            }
        }
        true
    }

    /// Finds a verified, flat, non-`Reset` drivable road pose near `player_progress` so respawning
    /// never lands in mid-air over a broken bridge chasm (`desert_R01` `断桥`), inside a wall, or
    /// on canyon scenery below the road.
    fn find_safe_respawn_pose(&self) -> (usize, f32, Vec3, Vec3) {
        // If the player reversed behind the start line (`lap <= 0`), snap cleanly to start!
        if self.player_progress.lap <= 0 {
            let (pt, dir) = self.course.sample_section_at(self.course.start_section, 0.0);
            if let Some(gp) = validate_respawn_spot(&self.track, pt, dir, false) {
                return (self.course.start_section, 0.0, gp, flatten_dir(dir, self.start_pose.forward));
            }
            return (
                self.course.start_section,
                0.0,
                self.start_pose.pos,
                self.start_pose.forward,
            );
        }

        let start_sec = self
            .player_progress
            .section_id
            .min(self.course.sections.len().saturating_sub(1));
        let start_s = self.player_progress.section_progress.max(0.0);

        // Pass 1 (Strict 5-probe wide road check): walk backward in 3m steps up to 180m.
        // If `d = 0` was invalid (e.g. broken bridge gap / Reset plane), step an extra 6m..3m
        // backward past the cliff lip when valid so the kart gets clean run-up before the jump!
        let mut first_strict: Option<(f32, usize, f32, Vec3, Vec3)> = None;
        for step_idx in 0..=60usize {
            let back_m = (step_idx as f32) * 3.0;
            let (sec_id, sec_s) = self.course.step_backward_no_wrap(start_sec, start_s, back_m);
            let (pt, raw_dir) = self.course.sample_section_at(sec_id, sec_s);
            let dir = flatten_dir(raw_dir, self.course.sections[sec_id].portal_normal);
            if let Some(gp) = try_validated_offsets(&self.track, pt, dir, true) {
                first_strict = Some((back_m, sec_id, sec_s, gp, dir));
                break;
            }
            if sec_id == self.course.start_section && sec_s <= 0.01 {
                break;
            }
        }
        if let Some((found_back_m, sec_id, sec_s, gp, dir)) = first_strict {
            if found_back_m > 0.5 {
                // We skipped a void/Reset/cliff edge — try giving 6m (or 3m) extra run-up!
                for extra in [6.0f32, 3.0] {
                    let (rsec, rs) = self
                        .course
                        .step_backward_no_wrap(start_sec, start_s, found_back_m + extra);
                    let (rpt, rdir_raw) = self.course.sample_section_at(rsec, rs);
                    let rdir = flatten_dir(rdir_raw, self.course.sections[rsec].portal_normal);
                    if let Some(rgp) = try_validated_offsets(&self.track, rpt, rdir, true) {
                        return (rsec, rs, rgp, rdir);
                    }
                }
            }
            return (sec_id, sec_s, gp, dir);
        }

        // Pass 2: Try the most recent verified live safe road pose snapshot!
        if let Some(safe) = self.last_safe_road {
            if let Some(gp) = validate_respawn_spot(&self.track, safe.pos, safe.dir, false) {
                return (safe.sec_id, safe.sec_s, gp, flatten_dir(safe.dir, self.start_pose.forward));
            }
        }

        // Pass 3 (Relaxed center-only check): walk backward up to 180m (for ultra-narrow beams).
        for step_idx in 0..=60usize {
            let back_m = (step_idx as f32) * 3.0;
            let (sec_id, sec_s) = self.course.step_backward_no_wrap(start_sec, start_s, back_m);
            let (pt, raw_dir) = self.course.sample_section_at(sec_id, sec_s);
            let dir = flatten_dir(raw_dir, self.course.sections[sec_id].portal_normal);
            if let Some(gp) = try_validated_offsets(&self.track, pt, dir, false) {
                return (sec_id, sec_s, gp, dir);
            }
            if sec_id == self.course.start_section && sec_s <= 0.01 {
                break;
            }
        }

        // Pass 4: Walk forward (without crossing finish/final portal) up to 90m.
        for step_idx in 1..=30usize {
            let fwd_m = (step_idx as f32) * 3.0;
            let (sec_id, sec_s) = self.course.step_forward_no_wrap(start_sec, start_s, fwd_m);
            let (pt, raw_dir) = self.course.sample_section_at(sec_id, sec_s);
            let dir = flatten_dir(raw_dir, self.course.sections[sec_id].portal_normal);
            if let Some(gp) = try_validated_offsets(&self.track, pt, dir, false) {
                return (sec_id, sec_s, gp, dir);
            }
        }

        // Final fallback: starting grid pose.
        (
            self.course.start_section,
            0.0,
            self.start_pose.pos,
            self.start_pose.forward,
        )
    }

    pub fn respawn_player(&mut self) {
        // Where the rider actually was on this lap before recovering (caps sector re-crediting).
        let prev_dist_in_lap = self
            .course
            .dist_in_lap(self.player_progress.section_id, self.player_progress.section_progress)
            .unwrap_or(0.0);
        let (safe_sec, safe_s, safe_pos, safe_dir) = self.find_safe_respawn_pose();
        let pose = pose_from_pos_dir_up("respawn", safe_pos + Vec3::Z * 0.45, safe_dir, Vec3::Z);
        // Preserve already-banked N2O gauge across respawn (original KartRider only discards
        // unbanked `drift_gauge_pending` while keeping committed `drift_gauge` and `n2o_stock`).
        let saved_drift_gauge = if self.player.drift_gauge.is_finite() {
            self.player
                .drift_gauge
                .clamp(0.0, self.player.spec.drift_max_gauge)
        } else {
            0.0
        };
        self.player.spawn_at(&pose, Some(&self.track));
        self.player.drift_gauge = saved_drift_gauge;
        self.player_prev_pos = self.player.pos;
        self.gate_check_pos = None;
        if self.player_progress.lap <= 0 {
            self.player_progress.lap = 1;
            self.player_progress.lap_sector_mask = 0;
        }
        self.player_progress.section_id = safe_sec;
        self.player_progress.section_progress = safe_s;
        let sec = &self.course.sections[safe_sec];
        // Credit every sector band already behind the respawn point (but not beyond where the rider
        // really was). A recovery on the final lap past the first band would otherwise leave
        // `lap_sector_mask` stuck and make the finish line unreachable for the rest of the lap.
        self.course.resync_sector_mask_after_respawn(
            &mut self.player_progress,
            safe_sec,
            safe_s,
            prev_dist_in_lap,
        );
        self.player_progress.total_progress = ((self.player_progress.lap - 1) as f32)
            * self.course.primary_loop_length
            + sec.cumulative_dist
            + safe_s;
        self.player_progress.clear_wrong_way();
        self.prev_wrong_way = false;
        self.last_wrong_way_sfx_ms = 0;
        self.off_track_fall_ms = 0;
        self.player_warp = PlayerWarpState::default();
        self.camera_snap_requested = true;
        self.respawn_count = self.respawn_count.saturating_add(1);
        self.events.push(RaceEvent::Respawn { racer_idx: 0 });
    }

    /// Initiates a native `name2="warpnext"` transition (`0x82e4f0` + `0x83a4e0`):
    /// - `<warp inType='fairy'/>` (26 tracks): instant velocity-preserving teleport + dynamic FOV sweep.
    /// - Default / Ski-Lift (`ice_R01` 冰山滑雪场): 4.375 s cinema cutscene with `warpnextcamera_cam`,
    ///   500 ms black fades, 9.375% letterbox bars, input lock, ghost protection, and `liftup` respawn.
    fn begin_player_warp(&mut self, warp_sec: usize, target_sec: usize) {
        let Some(t_sec) = self.course.sections.get(target_sec) else {
            return;
        };
        let raw_p = t_sec
            .waypoints
            .first()
            .copied()
            .unwrap_or(t_sec.portal_center);
        let raw_d = t_sec
            .wp_dirs
            .first()
            .copied()
            .filter(|d| d.length_squared() > 0.01)
            .unwrap_or(t_sec.portal_normal);
        let target_fwd = flatten_dir(raw_d, self.start_pose.forward);
        let nominal_pos = raw_p + target_fwd * 0.2;
        let target_pos = validate_respawn_spot(&self.track, nominal_pos, target_fwd, false)
            .unwrap_or(nominal_pos);
        let cfg = self.course.warp_config;
        let entry_pos = self.player.pos;

        if cfg.is_fairy {
            self.execute_warp_teleport(warp_sec, target_sec, target_pos, target_fwd, false);
            self.player_warp = PlayerWarpState {
                phase: WarpPhase::FairyFlash,
                is_fairy: true,
                elapsed_ms: 0,
                total_ms: cfg.out_time_ms.max(420),
                warp_sec,
                target_sec,
                entry_pos,
                target_pos,
                target_fwd,
                teleported: true,
                out_fov_adjust: cfg.out_fov_adjust,
                out_fov_base: cfg.out_fov_base,
            };
        } else {
            self.player.trigger_boost(0, BoostKind::None);
            self.player_warp = PlayerWarpState {
                phase: WarpPhase::SkiFadeOut,
                is_fairy: false,
                elapsed_ms: 0,
                total_ms: PlayerWarpState::SKI_TOTAL_MS,
                warp_sec,
                target_sec,
                entry_pos,
                target_pos,
                target_fwd,
                teleported: false,
                out_fov_adjust: false,
                out_fov_base: 1000.0,
            };
        }
    }

    fn step_player_warp(&mut self, step_ms: u32) {
        if !self.player_warp.is_active() {
            return;
        }
        self.player_warp.elapsed_ms = self.player_warp.elapsed_ms.saturating_add(step_ms);
        let t = self.player_warp.elapsed_ms;

        if self.player_warp.is_fairy {
            if t >= self.player_warp.total_ms {
                self.player_warp = PlayerWarpState::default();
            }
            return;
        }

        // Exact binary Ski-Lift timeline (`0x82e4f0` + `0x83a4e0`):
        // 0..500: SkiFadeOut | 500..2500: SkiCutscene | 2500..3000: SkiCutsceneFadeOut
        // 3000: teleport (`zeroVel`), unlock input, snap chase cam
        // 3000..4000: SkiRespawnFadeIn (ghost=true, hide_hud=true)
        // 4000..4375: SkiLetterboxExit (ghost=false, hide_hud=false, retract letterbox)
        if t >= PlayerWarpState::SKI_TELEPORT_MS && !self.player_warp.teleported {
            let warp_sec = self.player_warp.warp_sec;
            let target_sec = self.player_warp.target_sec;
            let target_pos = self.player_warp.target_pos;
            let target_fwd = self.player_warp.target_fwd;
            self.player_warp.teleported = true;
            self.execute_warp_teleport(warp_sec, target_sec, target_pos, target_fwd, true);
        }

        if t >= PlayerWarpState::SKI_TOTAL_MS {
            self.player_warp = PlayerWarpState::default();
        } else if t >= PlayerWarpState::SKI_GHOST_END_MS {
            self.player_warp.phase = WarpPhase::SkiLetterboxExit;
        } else if t >= PlayerWarpState::SKI_TELEPORT_MS {
            self.player_warp.phase = WarpPhase::SkiRespawnFadeIn;
        } else if t >= 2500 {
            self.player_warp.phase = WarpPhase::SkiCutsceneFadeOut;
        } else if t >= 500 {
            self.player_warp.phase = WarpPhase::SkiCutscene;
        } else {
            self.player_warp.phase = WarpPhase::SkiFadeOut;
        }
    }

    fn execute_warp_teleport(
        &mut self,
        warp_sec: usize,
        target_sec: usize,
        target_pos: Vec3,
        target_fwd: Vec3,
        zero_vel: bool,
    ) {
        let saved_drift_gauge = if self.player.drift_gauge.is_finite() {
            self.player
                .drift_gauge
                .clamp(0.0, self.player.spec.drift_max_gauge)
        } else {
            0.0
        };
        let saved_speed = self.player.vel.dot(self.player.forward).max(0.0);
        let saved_boost_kind = self.player.boost_kind;
        let saved_boost_timer_ms = self.player.boost_timer_ms;
        let saved_transform = self.player.transform_progress;

        let pose = pose_from_pos_dir_up("warp", target_pos + Vec3::Z * 0.45, target_fwd, Vec3::Z);
        self.player.spawn_at(&pose, Some(&self.track));
        self.player.drift_gauge = saved_drift_gauge;
        if !zero_vel {
            let fwd = self.player.forward.normalize_or(target_fwd);
            self.player.vel = fwd * saved_speed;
            self.player.speed_ms = saved_speed;
            self.player.speed_kmh = saved_speed * 3.6;
            self.player.boost_kind = saved_boost_kind;
            self.player.boost_timer_ms = saved_boost_timer_ms;
            self.player.transform_progress = saved_transform;
        }
        self.player_prev_pos = self.player.pos;
        self.off_track_fall_ms = 0;
        self.camera_snap_requested = true;

        let ce = self
            .course
            .advance_warp_edge(&mut self.player_progress, warp_sec, target_sec);
        self.prev_wrong_way = false;
        self.last_wrong_way_sfx_ms = 0;
        if let Some((_old, new_lap)) = ce.lap_changed {
            if !self.player_finished {
                let race_ms = self.elapsed_race_ms();
                if new_lap > 1 && new_lap <= self.course.total_laps + 1 {
                    self.lap_splits_ms.push(race_ms);
                }
                if new_lap <= self.course.total_laps {
                    self.events.push(RaceEvent::LapAdvance {
                        racer_idx: 0,
                        new_lap,
                        total_laps: self.course.total_laps,
                        is_final: new_lap == self.course.total_laps,
                    });
                }
            }
        }
    }

    /// Feature-gated (`dev_debug_hooks` / `test` ONLY — strictly compiled OUT of production builds)
    /// debug teleport hook for rapid verification of mid-track shortcuts and ski-lift warps.
    #[cfg(any(test, feature = "dev_debug_hooks"))]
    pub fn debug_teleport_player(
        &mut self,
        pos: Vec3,
        fwd: Vec3,
        speed_kmh: f32,
        grant_n2o: u8,
    ) {
        let dir = flatten_dir(fwd, self.start_pose.forward);
        let grounded = validate_respawn_spot(&self.track, pos, dir, false).unwrap_or(pos);
        let pose = pose_from_pos_dir_up("dbg_tp", grounded + Vec3::Z * 0.35, dir, Vec3::Z);
        self.player.spawn_at(&pose, Some(&self.track));
        let spd_ms = (speed_kmh.max(0.0)) / 3.6;
        let f = self.player.forward.normalize_or(dir);
        self.player.vel = f * spd_ms;
        self.player.speed_ms = spd_ms;
        self.player.speed_kmh = spd_ms * 3.6;
        if grant_n2o > 0 {
            let cap = 2usize;
            for i in 0..cap {
                if (i as u8) < grant_n2o {
                    self.player.n2o_slots[i] = N2oSlotKind::Normal;
                }
            }
            self.player.n2o_stock = self
                .player
                .n2o_slots
                .iter()
                .filter(|s| **s != N2oSlotKind::Empty)
                .count() as u8;
        }
        let (sec_id, sec_s) = self.course.nearest_section_to_pos(self.player.pos);
        self.player_progress.lap = self.player_progress.lap.max(1);
        self.player_progress.highest_lap_reached =
            self.player_progress.highest_lap_reached.max(self.player_progress.lap);
        self.player_progress.has_left_start = true;
        self.player_progress.section_id = sec_id;
        self.player_progress.section_progress = sec_s;
        self.gate_check_pos = None;
        self.course
            .resync_sector_mask_from_section(&mut self.player_progress, sec_id, sec_s);
        let sec = &self.course.sections[sec_id];
        let dist_in_lap = sec.cumulative_dist + sec_s;
        self.player_progress.total_progress = ((self.player_progress.lap - 1) as f32)
            * self.course.primary_loop_length
            + dist_in_lap;
        self.player_progress.clear_wrong_way();
        self.player_prev_pos = self.player.pos;
        self.prev_wrong_way = false;
        self.off_track_fall_ms = 0;
        self.player_warp = PlayerWarpState::default();
        self.camera_snap_requested = true;
        if matches!(self.phase, RacePhase::Init | RacePhase::Countdown(_)) {
            self.phase = RacePhase::Racing;
            self.race_start_ms = self.now_ms;
        }
    }

    /// Feature-gated (`dev_debug_hooks` / `test` ONLY) teleport onto a specific course section.
    #[cfg(any(test, feature = "dev_debug_hooks"))]
    pub fn debug_teleport_to_section(
        &mut self,
        sec_idx: usize,
        offset_m: f32,
        speed_kmh: f32,
        grant_n2o: u8,
    ) -> bool {
        if sec_idx >= self.course.sections.len() {
            return false;
        }
        let s = offset_m.clamp(0.0, self.course.sections[sec_idx].length);
        let (pt, dir) = self.course.sample_section_at(sec_idx, s);
        let fwd = flatten_dir(dir, self.course.sections[sec_idx].portal_normal);
        self.debug_teleport_player(pt, fwd, speed_kmh, grant_n2o);
        // Pin exact requested section_id so branching/overlapping sections never pick an adjacent road.
        self.player_progress.section_id = sec_idx;
        self.player_progress.section_progress = s;
        self.gate_check_pos = None;
        self.course
            .resync_sector_mask_from_section(&mut self.player_progress, sec_idx, s);
        let sec = &self.course.sections[sec_idx];
        let dist_in_lap = sec.cumulative_dist + s;
        self.player_progress.total_progress = ((self.player_progress.lap - 1) as f32)
            * self.course.primary_loop_length
            + dist_in_lap;
        true
    }

    /// Feature-gated (`dev_debug_hooks` / `test` ONLY) teleport `lead_m` upstream of the first `warpnext` section.
    #[cfg(any(test, feature = "dev_debug_hooks"))]
    pub fn debug_teleport_before_warp(&mut self, lead_m: f32, speed_kmh: f32) -> bool {
        let Some(warp_idx) = self.course.sections.iter().position(|s| s.is_warpnext()) else {
            return false;
        };
        let (sec_id, sec_s) = self
            .course
            .step_backward_no_wrap(warp_idx, 0.0, lead_m.max(2.0));
        self.debug_teleport_to_section(sec_id, sec_s, speed_kmh, 1)
    }

    /// Feature-gated (`dev_debug_hooks` / `test` ONLY) drives the course tracker with an explicit
    /// movement segment, exactly like the real fixed-step sim does, without any physics/lap forcing.
    ///
    /// Returns `true` if that segment crossed the finish line (`CourseStepEvents::finished_race`).
    #[cfg(any(test, feature = "dev_debug_hooks"))]
    pub fn debug_drive_segment(&mut self, from: Vec3, to: Vec3) -> bool {
        let fwd = (to - from).normalize_or(self.player.forward);
        self.player_progress.section_id = self
            .player_progress
            .section_id
            .min(self.course.sections.len().saturating_sub(1));
        let ce = self.course.update_kart(
            &mut self.player_progress,
            from,
            to,
            fwd,
            fwd * 30.0,
            self.now_ms,
        );
        self.player_prev_pos = to;
        self.player.pos = to;
        ce.finished_race
    }

    /// Feature-gated (`dev_debug_hooks` / `test` ONLY) current `lap_sector_mask` for assertions.
    #[cfg(any(test, feature = "dev_debug_hooks"))]
    pub fn debug_sector_mask(&self) -> u8 {
        self.player_progress.lap_sector_mask
    }

    /// Feature-gated (`dev_debug_hooks` / `test` ONLY) index of the `final="end"` portal, if any.
    #[cfg(any(test, feature = "dev_debug_hooks"))]
    pub fn debug_final_portal_section(&self) -> Option<usize> {
        self.course
            .sections
            .iter()
            .position(|s| s.is_final_portal)
    }

    /// Feature-gated (`dev_debug_hooks` / `test` ONLY) forces the rider's distance along the current
    /// lap, so gate sequencing can be exercised without driving the whole track.
    #[cfg(any(test, feature = "dev_debug_hooks"))]
    pub fn debug_set_lap_progress(&mut self, lap: i32, dist_in_lap_m: f32) {
        // Find the real course section nearest that arc-length so `update_kart` recomputes a
        // consistent `total_progress` on the next step instead of snapping back to the old section.
        let target = dist_in_lap_m.max(0.0);
        let mut best = (0usize, f32::INFINITY);
        for (i, s) in self.course.sections.iter().enumerate() {
            let err = (s.cumulative_dist - target).abs();
            if err < best.1 {
                best = (i, err);
            }
        }
        let sec = best.0;
        let local = (target - self.course.sections[sec].cumulative_dist)
            .clamp(0.0, self.course.sections[sec].length);
        self.player_progress.lap = lap.max(1);
        self.player_progress.highest_lap_reached =
            self.player_progress.highest_lap_reached.max(self.player_progress.lap);
        self.player_progress.has_left_start = true;
        self.player_progress.section_id = sec;
        self.player_progress.section_progress = local;
        self.gate_check_pos = None;
        let (pt, dir) = self.course.sample_section_at(sec, local);
        self.player.pos = pt;
        self.player_prev_pos = pt;
        self.player.forward = dir.normalize_or(self.player.forward);
        self.course
            .resync_sector_mask_from_section(&mut self.player_progress, sec, local);
        self.player_progress.total_progress =
            ((self.player_progress.lap - 1) as f32) * self.course.primary_loop_length
                + self.course.sections[sec].cumulative_dist
                + local;
    }

    /// Feature-gated (`dev_debug_hooks` / `test` ONLY) current gate cursor / total, for assertions.
    #[cfg(any(test, feature = "dev_debug_hooks"))]
    pub fn debug_gate_state(&self) -> (usize, usize, bool, bool) {
        self.mission
            .as_ref()
            .map(|m| {
                (
                    m.gate_idx,
                    m.gate_thresholds_m.len(),
                    m.gates_cleared,
                    m.gate_missed,
                )
            })
            .unwrap_or((0, 0, false, false))
    }

    /// Centre of the next arch the 3D guide arrow should point at, or `None` when the arrow is off
    /// (no gate mission, guide limit reached per `disappearArrowIdx`, race over).
    pub fn guide_arrow_target(&self) -> Option<Vec3> {
        let m = self.mission.as_ref()?;
        if m.outcome != MissionOutcome::Active || self.player_finished {
            return None;
        }
        if m.gate_idx >= m.config.arrow_gate_limit as usize {
            return None;
        }
        self.arch_gates.get(m.gate_idx).map(|g| g.center)
    }

    pub fn racer_pos(&self, idx: usize) -> Vec3 {
        let remote_end = self.ai_base();
        if idx == 0 {
            self.player.pos
        } else if idx < remote_end {
            self.remote_karts[idx - 1].net.pos
        } else {
            self.ai_karts[idx - remote_end].pos
        }
    }

    pub fn racer_fwd(&self, idx: usize) -> Vec3 {
        let remote_end = self.ai_base();
        if idx == 0 {
            self.player.forward
        } else if idx < remote_end {
            self.remote_karts[idx - 1].net.forward
        } else {
            self.ai_karts[idx - remote_end].forward
        }
    }

    pub fn racer_rot(&self, idx: usize) -> Mat3 {
        let remote_end = self.ai_base();
        if idx == 0 {
            self.player.rot
        } else if idx < remote_end {
            let r = &self.remote_karts[idx - 1].net;
            let fwd = r.forward.normalize_or(Vec3::Y);
            let up = r.up.normalize_or(Vec3::Z);
            let right = fwd.cross(up).normalize_or(Vec3::X);
            Mat3::from_cols(right, -fwd, up)
        } else {
            self.ai_karts[idx - remote_end].rot
        }
    }

    fn racer_progress(&self, idx: usize) -> f32 {
        let remote_end = self.ai_base();
        if idx == 0 {
            self.player_progress.rank_progress
        } else if idx < remote_end {
            self.remote_karts[idx - 1].progress.rank_progress
        } else {
            self.ai_karts[idx - remote_end].progress.rank_progress
        }
    }

    fn racer_finish_and_progress(&self, idx: usize) -> (Option<u32>, f32) {
        let remote_end = self.ai_base();
        if idx == 0 {
            (self.player_finish_ms, self.player_progress.rank_progress)
        } else if idx < remote_end {
            let r = &self.remote_karts[idx - 1];
            (r.finish_time_ms, r.progress.rank_progress)
        } else {
            let a = &self.ai_karts[idx - remote_end];
            (a.finish_time_ms, a.progress.rank_progress)
        }
    }

    pub fn rank_of(&self, racer_idx: usize) -> usize {
        self.racers_order
            .iter()
            .position(|&r| r == racer_idx)
            .unwrap_or(0)
    }

    fn recompute_rankings(&mut self) {
        let mut order = std::mem::take(&mut self.racers_order);
        order.sort_by(|&a, &b| {
            let (ta, pa) = self.racer_finish_and_progress(a);
            let (tb, pb) = self.racer_finish_and_progress(b);
            match (ta, tb) {
                (Some(x), Some(y)) => x.cmp(&y),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => pb.partial_cmp(&pa).unwrap_or(std::cmp::Ordering::Equal),
            }
        });
        self.racers_order = order;
    }

    /// Exact decompiled KartRider Rocket (`0x65b6f0`) & Magnet (`0x65ff60`) targeting cone:
    /// - `3.0 < fwd_dist < 300.0`
    /// - `max_lat = fwd_dist * 0.0333 + 10.0` (10 m near, 20 m at 300 m)
    /// - `d = |lat_dist| / max_lat` (`< 0.5` = `OnTarget (2)`, `< 1.0` = `InRange (1)`, else `Aim (0)`)
    /// Picks the valid non-teammate target ahead with the lowest `d`.
    pub fn eval_aim_target(&self, caster_idx: usize, item: ItemKind) -> (u8, f32, Option<usize>) {
        let caster_pos = self.racer_pos(caster_idx);
        let caster_fwd = self.racer_fwd(caster_idx).normalize_or(Vec3::Y);
        let caster_right = caster_fwd.cross(Vec3::Z).normalize_or(Vec3::X);
        let is_team = self.config.mode.is_team_mode();
        let caster_team = self.racer_team(caster_idx);
        let ai_base = self.ai_base();
        let total = self.total_racers();

        let mut best_d = f32::MAX;
        let mut best_idx: Option<usize> = None;

        for idx in 0..total {
            if idx == caster_idx {
                continue;
            }
            // Binary-exact (`item_magnet.asm`): Rocket skips teammates in Team mode, whereas
            // Magnet CAN lock onto teammates for iconic Team Item slingshot pulls!
            if is_team && item != ItemKind::Magnet && self.racer_team(idx) == caster_team {
                continue;
            }
            if idx >= ai_base {
                let ai = &self.ai_karts[idx - ai_base];
                // Skip stationary targets already knocked out (e.g., on `0x17`/`0x31`).
                if ai.is_stationary_target && ai.target_hit_done {
                    continue;
                }
                // `iron` blocks are magnetic targets (`Magnet`), NOT rocket targets (`Rocket`),
                // unless no non-iron target exists.
                if item == ItemKind::Rocket && ai.is_iron_target {
                    continue;
                }
            }
            let diff = self.racer_pos(idx) - caster_pos;
            let fwd = diff.dot(caster_fwd);
            if fwd <= 3.0 || fwd >= 300.0 {
                continue;
            }
            let lat = diff.dot(caster_right).abs();
            let max_lat = fwd * 0.0333 + 10.0;
            let d = lat / max_lat;
            if d < 1.0 && d < best_d {
                best_d = d;
                best_idx = Some(idx);
            }
        }

        if let Some(t_idx) = best_idx {
            let state = if best_d < 0.5 { 2 } else { 1 };
            (state, best_d, Some(t_idx))
        } else {
            (0, 1.0, None)
        }
    }

    /// Drives the player's hold-Ctrl targeting crosshair (`Rocket` / `Magnet`) per
    /// `0x65aba0`/`0x65ace0`/`0x65d3c0` & `0x65fc00`/`0x65fcb0`/`0x660550`.
    /// Returns `true` if `Ctrl` was handled by aim mode (so caller should not fall through to instant item use).
    fn step_player_aim(
        &mut self,
        can_act: bool,
        item_pressed: bool,
        item_held: bool,
        item_released: bool,
    ) -> bool {
        if !can_act {
            if let Some(aim) = self.player_aim.take() {
                if aim.infinite_retry {
                    self.player_inventory.slots[0] = Some(aim.item);
                }
            }
            return false;
        }

        // Start aiming on Ctrl press if front item is Rocket or Magnet!
        if self.player_aim.is_none() && item_pressed {
            if let Some(front) = self.player_inventory.slots[0] {
                if front.requires_hold_aim() {
                    let infinite_retry = self
                        .mission
                        .as_ref()
                        .is_some_and(|m| m.config.special_drill == "rocket_target");
                    let _ = self.player_inventory.consume_front();
                    let (lock_state, score_d, target_idx) = self.eval_aim_target(0, front);
                    self.player_aim = Some(AimItemState {
                        item: front,
                        lock_state,
                        score_d,
                        target_idx,
                        started_at_ms: self.now_ms,
                        infinite_retry,
                    });
                    self.events.push(RaceEvent::ItemAimStart { item: front });
                    // If Ctrl was tapped & released within the very same frame, still resolve release cleanly below.
                    if !item_released && item_held {
                        return true;
                    }
                }
            }
        }

        let Some(mut aim) = self.player_aim else {
            return false;
        };

        // Recompute live cone lock state every tick while Ctrl is held.
        let (lock_state, score_d, target_idx) = self.eval_aim_target(0, aim.item);
        aim.lock_state = lock_state;
        aim.score_d = score_d;
        aim.target_idx = target_idx;

        if item_released || !item_held {
            self.player_aim = None;
            if aim.lock_state == 2 {
                if let Some(t_idx) = aim.target_idx {
                    match aim.item {
                        ItemKind::Rocket => {
                            self.launch_homing_missile(ItemKind::Rocket, 0, t_idx, 1_500);
                        }
                        ItemKind::Magnet => {
                            self.launch_magnet_pull(0, t_idx);
                        }
                        _ => {}
                    }
                    return true;
                }
            }
            // Released without red lock-on -> misfire (`misfire.ogg`), NO hit!
            self.events.push(RaceEvent::ItemMisfire { item: aim.item });
            if aim.infinite_retry {
                // `0x04` Novice Missile Practice (`0x739c00`): restore Rocket immediately for infinite retries!
                if self.player_inventory.slots[0].is_none() {
                    self.player_inventory.slots[0] = Some(aim.item);
                } else {
                    let old0 = self.player_inventory.slots[0].replace(aim.item);
                    if self.player_inventory.slots[1].is_none() {
                        self.player_inventory.slots[1] = old0;
                    }
                }
            }
            return true;
        }

        self.player_aim = Some(aim);
        true
    }

    /// Launches a real 3D homing parabolic projectile (`Rocket` 1500 ms per `0x65d3c0`, or `WaterFly`).
    pub fn launch_homing_missile(
        &mut self,
        kind: ItemKind,
        caster_idx: usize,
        target_idx: usize,
        duration_ms: u32,
    ) {
        // Exact `0x65ae10..0x65ae56`: missile spawns 1 m ahead of caster (Z offset `+1.0` comes from
        // the `0x65df5a` parabolic arc so it is not double-counted).
        let launch_fwd = self.racer_fwd(caster_idx).normalize_or(Vec3::Y);
        let caster_pos = self.racer_pos(caster_idx);
        let start_pos = caster_pos + launch_fwd;
        if caster_idx == 0 && !self.remote_karts.is_empty() {
            self.push_remote_item_control(ItemControlMsg::ItemCast {
                item_idx: kind.to_idx(),
                target_slot: self.slot_for_racer_idx(target_idx),
                pos: caster_pos.to_array(),
                fwd: launch_fwd.to_array(),
            });
        }
        let dir = (self.racer_pos(target_idx) - start_pos).normalize_or(launch_fwd);
        self.events.push(RaceEvent::ItemUsed {
            racer_idx: caster_idx,
            item: kind,
        });
        if target_idx == 0 {
            self.player_incoming_alert_until_ms = self.now_ms + duration_ms;
            self.events.push(RaceEvent::IncomingWarning { item: kind });
        }
        self.active_missiles.push(ActiveMissile {
            kind,
            caster_idx,
            target_idx,
            start_pos,
            launch_fwd,
            pos: start_pos,
            prev_pos: start_pos,
            dir,
            started_at_ms: self.now_ms,
            duration_ms: duration_ms.max(200),
        });
    }

    /// Activates an authentic 3000 ms magnetic tether pulling `caster_idx` toward `target_idx` (`0x660550`).
    pub fn launch_magnet_pull(&mut self, caster_idx: usize, target_idx: usize) {
        let now = self.now_ms;
        let dur_ms = self.item_tables.spec(ItemKind::Magnet).use_ms.max(2500);
        {
            let st = self.status_mut(caster_idx);
            st.magnet_started_ms = now;
            st.magnet_until_ms = now + dur_ms;
        }
        self.active_magnets.push(ActiveMagnetPull {
            caster_idx,
            target_idx,
            started_at_ms: now,
            until_ms: now + dur_ms,
        });
        if caster_idx == 0 && !self.remote_karts.is_empty() {
            let caster_pos = self.racer_pos(0);
            let caster_fwd = self.racer_fwd(0).normalize_or(Vec3::Y);
            self.push_remote_item_control(ItemControlMsg::ItemCast {
                item_idx: ItemKind::Magnet.to_idx(),
                target_slot: self.slot_for_racer_idx(target_idx),
                pos: caster_pos.to_array(),
                fwd: caster_fwd.to_array(),
            });
        }
        self.events.push(RaceEvent::ItemUsed {
            racer_idx: caster_idx,
            item: ItemKind::Magnet,
        });
        self.events.push(RaceEvent::ItemHit {
            attacker_idx: caster_idx,
            target_idx,
            item: ItemKind::Magnet,
            blocked: false,
        });
    }

    /// Steps all in-flight homing projectiles (`Rocket` parabolic arc `0x65d3c0` & `WaterFly`
    /// `0..400 ms` rise + cubic Bézier curve `0x74e260`) and resolves impact on arrival.
    fn step_active_missiles(&mut self) {
        if self.active_missiles.is_empty() {
            return;
        }
        let now = self.now_ms;
        let total = self.total_racers();
        let mut arrived: Vec<(ItemKind, usize, usize)> = Vec::new();
        let mut idx = 0usize;
        while idx < self.active_missiles.len() {
            let target_idx = self.active_missiles[idx].target_idx;
            if target_idx >= total {
                self.active_missiles.swap_remove(idx);
                continue;
            }
            let target_pos = self.racer_pos(target_idx);
            let target_fwd = self.racer_fwd(target_idx).normalize_or(Vec3::Y);
            let m = &mut self.active_missiles[idx];
            let elapsed = now.saturating_sub(m.started_at_ms);
            let dur = m.duration_ms.max(1);
            let next_pos = if m.kind == ItemKind::WaterFly {
                // Binary-exact `GoItemWaterfly::onUpdate` (`0x74e260`):
                // `0..400 ms`: vertical buzzing ascent above caster;
                // `400..dur`: cubic Bézier (`P1 = launch + fwd * dist_a`, `P2 = target - target_fwd * dist_b`).
                let rise_ms = (dur / 5).clamp(200, 400);
                let rise_top = m.start_pos + Vec3::Z * 3.8;
                if elapsed < rise_ms {
                    let rt = elapsed as f32 / rise_ms as f32;
                    m.start_pos.lerp(rise_top, rt)
                } else {
                    let t = ((elapsed - rise_ms) as f32 / (dur - rise_ms).max(1) as f32).clamp(0.0, 1.0);
                    let sep = (target_pos - rise_top).length();
                    let p0 = rise_top;
                    let p1 = rise_top + m.launch_fwd * (sep * 0.75).clamp(18.0, 140.0) + Vec3::Z * 8.0;
                    let p2 = target_pos - target_fwd * (sep * 0.40).clamp(10.0, 50.0) + Vec3::Z * 4.5;
                    let p3 = target_pos + Vec3::Z * 1.4;
                    let omt = 1.0 - t;
                    p0 * (omt * omt * omt)
                        + p1 * (3.0 * omt * omt * t)
                        + p2 * (3.0 * omt * t * t)
                        + p3 * (t * t * t)
                }
            } else {
                // Exact `0x65d3c0` (`0x65de9e..0x65df64`) homing curve + parabolic Z arc peaking at +4m.
                let s = (elapsed as f32 / dur as f32).clamp(0.0, 1.0);
                let u = ((1.0 - (-3.5 * s * s).exp()) / (1.0 - (-3.5f32).exp())).clamp(0.0, 1.0);
                let base_pos = m.start_pos.lerp(target_pos, u);
                let tf = elapsed as f32;
                let df = dur as f32;
                let z_arc = ((tf - df) * tf) * (-12.0 / (df * df)) + 1.0;
                base_pos + Vec3::Z * z_arc
            };
            let delta = next_pos - m.pos;
            m.prev_pos = m.pos;
            m.pos = next_pos;
            if delta.length_squared() > 1e-4 {
                m.dir = delta.normalize();
            }
            if elapsed >= dur {
                arrived.push((m.kind, m.caster_idx, m.target_idx));
                self.active_missiles.swap_remove(idx);
            } else {
                idx += 1;
            }
        }

        let ai_base = self.ai_base();
        for (kind, caster_idx, target_idx) in arrived {
            let blocked = self.status_mut(target_idx).try_block_attack(now, kind);
            let spec = self.item_tables.spec(kind).clone();
            if !blocked {
                if kind == ItemKind::WaterFly {
                    // Authentic `waterFly/item.bml`: `Affect 1000 ms + EscapeAffect 2000 ms = 3000 ms`
                    // (accelerated by rapid `←/→` tapping `-320 ms/tap`!).
                    self.status_mut(target_idx)
                        .apply_trapped(now, 3_000, TrappedKind::WaterFly);
                    self.damp_racer_velocity(target_idx, 0.20, 3.2);
                } else {
                    self.status_mut(target_idx)
                        .apply_spin(now, spec.affect_ms.max(1_500), SpinKind::Rocket);
                    let factor = if target_idx == 0 { 0.25 } else { 0.18 };
                    let z_kick = if target_idx == 0 { 7.5 } else { 0.0 };
                    self.damp_racer_velocity(target_idx, factor, z_kick);
                }
                if target_idx >= ai_base {
                    if let Some(ai) = self.ai_karts.get_mut(target_idx - ai_base) {
                        if ai.is_stationary_target {
                            ai.target_hit_done = true;
                        }
                    }
                }
                // Flag Practice (`0x26`): hitting the flag holder knocks the flag onto the ground!
                let drop_pos = self.racer_pos(target_idx) + Vec3::Z * 0.6;
                if let Some(ref mut fs) = self.flag_state {
                    if fs.holder_idx == Some(target_idx) {
                        fs.holder_idx = None;
                        fs.pos = drop_pos;
                        if let Some(m) = self.mission.as_mut() {
                            m.set_hint("海盗船长掉落旗帜！快开过去拾取并送往得分光柱！", 3600);
                        }
                    }
                }
            }
            self.events.push(RaceEvent::ItemHit {
                attacker_idx: caster_idx,
                target_idx,
                item: kind,
                blocked,
            });
        }
    }

    /// Applies authentic 4000N magnetic pull (`GoItemMagnet`, `0x660550`) toward each locked target
    /// for BOTH player and AI casters, guarded so overtaking the target never pulls backward!
    fn step_active_magnets(&mut self, step_ms: u32) {
        if self.active_magnets.is_empty() {
            return;
        }
        let now = self.now_ms;
        let dt_s = step_ms as f32 * 0.001;
        let total = self.total_racers();
        let ai_base = self.ai_base();
        for mag in &self.active_magnets {
            if now >= mag.until_ms || mag.target_idx >= total || mag.caster_idx >= total {
                continue;
            }
            let target_pos = self.racer_pos(mag.target_idx);
            let caster_pos = self.racer_pos(mag.caster_idx);
            let caster_fwd = self.racer_fwd(mag.caster_idx).normalize_or(Vec3::Y);
            let diff = target_pos - caster_pos;
            let fwd_proj = diff.dot(caster_fwd);
            // Forward-hemisphere guard: stop pulling once caster overtakes target!
            if fwd_proj > 1.5 && diff.length() > 2.5 {
                if mag.caster_idx == 0 {
                    let pull_dir = Vec3::new(diff.x, diff.y, 0.0).normalize_or_zero();
                    // Authentic `4000 N / mass (~145 kg) ≈ 27.5 m/s²` forward magnetic pull capped safely!
                    self.player.vel += pull_dir * (26.5 * dt_s);
                    let spd = self.player.vel.length();
                    if spd > 82.0 {
                        self.player.vel *= 82.0 / spd;
                    }
                } else if mag.caster_idx >= ai_base {
                    if let Some(ai) = self.ai_karts.get_mut(mag.caster_idx - ai_base) {
                        ai.speed = (ai.speed + 24.0 * dt_s).min(78.0);
                    }
                }
            }
        }
        self.active_magnets.retain(|m| now < m.until_ms);
    }

    /// Detects player pickup of 3D `ToLucci` track coins (`0x5960b0`, `village_C101` `0x05`).
    fn step_lucci_coins(&mut self) {
        let ppos = self.player.pos;
        let total = self.luccis.len() as u16;
        let mut collected_now = 0u16;
        let mut already = 0u16;
        for coin in &mut self.luccis {
            if coin.collected {
                already = already.saturating_add(1);
                continue;
            }
            let dx = ppos.x - coin.pos.x;
            let dy = ppos.y - coin.pos.y;
            let dz = (ppos.z - coin.pos.z).abs();
            // Generous 3.0 m horizontal + 3.5 m vertical pickup sphere so fast karts never tunnel through coins!
            if dx * dx + dy * dy <= 3.0 * 3.0 && dz <= 3.5 {
                coin.collected = true;
                collected_now = collected_now.saturating_add(1);
            }
        }
        if collected_now > 0 {
            let new_total = already.saturating_add(collected_now);
            self.events.push(RaceEvent::CoinCollected {
                count: new_total,
                total,
            });
        }
    }

    /// Updates Flag Practice (`0x26` `village_C113`, `ChallengeFlagStage` `0x7b3190`).
    fn step_flag_drill(&mut self) {
        let Some(mut fs) = self.flag_state.take() else {
            return;
        };
        if !fs.delivered {
            let ppos = self.player.pos;
            match fs.holder_idx {
                Some(holder) => {
                    fs.pos = self.racer_pos(holder) + Vec3::Z * 1.4;
                    if holder == 0 {
                        // Deliver flag into `portal0` scoring zone!
                        let dx = ppos.x - fs.portal_pos.x;
                        let dy = ppos.y - fs.portal_pos.y;
                        if dx * dx + dy * dy <= 7.0 * 7.0 {
                            fs.delivered = true;
                        }
                    }
                }
                None => {
                    // Dropped flag on ground: drive over within 3.8 m to pick it up!
                    let dx = ppos.x - fs.pos.x;
                    let dy = ppos.y - fs.pos.y;
                    if dx * dx + dy * dy <= 3.8 * 3.8 {
                        fs.holder_idx = Some(0);
                        if let Some(m) = self.mission.as_mut() {
                            m.set_hint("已夺得旗帜！赶紧驶向红色光柱得分点！", 3800);
                        }
                    }
                }
            }
        }
        self.flag_state = Some(fs);
    }

    fn step_item_cubes(&mut self) {
        let total = self.total_racers();
        let remote_end = self.ai_base();
        let now = self.now_ms;
        let team = self.config.mode.is_team_mode();
        for c_idx in 0..self.cubes.len() {
            if !self.cubes[c_idx].is_active(now) {
                continue;
            }
            let cpos = self.cubes[c_idx].pos;
            let c_item_type = self.cubes[c_idx].item_type;
            for r_idx in 0..total {
                let rpos = self.racer_pos(r_idx);
                if (rpos - cpos).length_squared() <= 2.4 * 2.4 {
                    self.cubes[c_idx].respawn_at_ms = now + 3000;
                    let rank = self.rank_of(r_idx);
                    let tier = RankTier::from_rank(rank, total);
                    let seed = self.next_rand();
                    // Binary-exact per-cube overrides from `ChallengeItemStage::onEnter` (`0x738600`):
                    // - `0x31` (`village_L04_02`): cube `item_type == 5` (`ic05` before `iron`) -> `Magnet`, others `Rocket`.
                    // - `0x34` (`village_L04_05`): cube `item_type < 6` (`1..=5`) -> `Angel`, others `Emp`.
                    // - `0x26` (`village_C113`): always `Rocket`.
                    let special_override = self.mission.as_ref().and_then(|m| {
                        match m.config.mission_id.as_str() {
                            "0x31" => Some(if c_item_type == 5 {
                                ItemKind::Magnet
                            } else {
                                ItemKind::Rocket
                            }),
                            "0x34" => Some(if c_item_type < 6 {
                                ItemKind::Angel
                            } else {
                                ItemKind::Emp
                            }),
                            "0x26" => Some(ItemKind::Rocket),
                            _ => None,
                        }
                    });
                    let mission_cube_pool = self
                        .mission
                        .as_ref()
                        .map(|m| m.config.parsed_cube_items())
                        .filter(|v| !v.is_empty());
                    let rolled = if let Some(ov) = special_override {
                        ov
                    } else if let Some(pool) = mission_cube_pool {
                        pool[(seed as usize) % pool.len()]
                    } else {
                        self.item_tables.roll_item(team, tier, seed)
                    };
                    let pushed = if r_idx == 0 {
                        self.player_inventory.push_item(rolled)
                    } else if r_idx < remote_end {
                        self.remote_karts[r_idx - 1].inventory.push_item(rolled)
                    } else {
                        self.ai_karts[r_idx - remote_end].inventory.push_item(rolled)
                    };
                    self.events.push(RaceEvent::ItemCubeBroken {
                        cube_idx: c_idx,
                        pos: cpos,
                        racer_idx: r_idx,
                        item: pushed.then_some(rolled),
                    });
                    if r_idx == 0 && !self.remote_karts.is_empty() {
                        if let Ok(cube_idx_u16) = u16::try_from(c_idx) {
                            self.push_remote_item_control(ItemControlMsg::CubeBroken {
                                cube_idx: cube_idx_u16,
                                respawn_delay_ms: 3000,
                            });
                        }
                    }
                    if pushed {
                        self.events.push(RaceEvent::ItemPickedUp {
                            racer_idx: r_idx,
                            item: rolled,
                        });
                    }
                    break;
                }
            }
        }
    }

    pub fn status_ref(&self, idx: usize) -> &RacerItemStatus {
        let remote_end = self.ai_base();
        if idx == 0 {
            &self.player_status
        } else if idx < remote_end {
            &self.remote_karts[idx - 1].status
        } else {
            &self.ai_karts[idx - remote_end].status
        }
    }

    fn status_mut(&mut self, idx: usize) -> &mut RacerItemStatus {
        let remote_end = self.ai_base();
        if idx == 0 {
            &mut self.player_status
        } else if idx < remote_end {
            &mut self.remote_karts[idx - 1].status
        } else {
            &mut self.ai_karts[idx - remote_end].status
        }
    }

    fn damp_racer_velocity(&mut self, idx: usize, factor: f32, extra_z: f32) {
        let remote_end = self.ai_base();
        if idx == 0 {
            self.player.vel *= factor;
            self.player.vel.z += extra_z;
        } else if idx < remote_end {
            self.remote_karts[idx - 1].net.vel *= factor;
        } else {
            self.ai_karts[idx - remote_end].speed *= factor;
        }
    }

    pub fn activate_item(&mut self, caster_idx: usize, kind: ItemKind) {
        self.activate_item_at(caster_idx, kind, None);
    }

    fn activate_item_at(
        &mut self,
        caster_idx: usize,
        kind: ItemKind,
        pose_override: Option<(Vec3, Vec3)>,
    ) {
        let now = self.now_ms;
        let spec = self.item_tables.spec(kind).clone();
        let (caster_pos, caster_fwd) = pose_override.unwrap_or_else(|| {
            (
                self.racer_pos(caster_idx),
                self.racer_fwd(caster_idx).normalize_or(Vec3::Y),
            )
        });
        let remote_end = self.ai_base();
        let total = self.total_racers();

        // Projectile & tether items emit their own `ItemUsed` + `ItemControlMsg::ItemCast` inside
        // `launch_homing_missile` / `launch_magnet_pull` so events are never double-emitted!
        if !matches!(kind, ItemKind::Rocket | ItemKind::WaterFly | ItemKind::Magnet) {
            self.events.push(RaceEvent::ItemUsed {
                racer_idx: caster_idx,
                item: kind,
            });
            if caster_idx == 0 && !self.remote_karts.is_empty() {
                self.push_remote_item_control(ItemControlMsg::ItemCast {
                    item_idx: kind.to_idx(),
                    target_slot: None,
                    pos: caster_pos.to_array(),
                    fwd: caster_fwd.to_array(),
                });
            }
        }

        match kind {
            ItemKind::Booster => {
                if caster_idx == 0 {
                    self.player.trigger_boost(spec.use_ms, BoostKind::Normal);
                } else if caster_idx >= remote_end {
                    self.ai_karts[caster_idx - remote_end].trigger_boost(spec.use_ms, now, 1.5);
                }
            }
            ItemKind::Shield => {
                self.status_mut(caster_idx).apply_shield(now, spec.use_ms.max(2_000));
            }
            ItemKind::Angel => {
                let use_ms = spec.use_ms.max(500);
                let affect_ms = spec.affect_ms.max(4_000);
                if self.config.mode.is_team_mode() {
                    let caster_team = self.racer_team(caster_idx);
                    for r in 0..total {
                        if self.racer_team(r) == caster_team {
                            self.status_mut(r).apply_angel(now, use_ms, affect_ms);
                        }
                    }
                } else {
                    self.status_mut(caster_idx).apply_angel(now, use_ms, affect_ms);
                }
                self.events.push(RaceEvent::AngelAffect { caster_idx });
            }
            ItemKind::Emp => {
                // Binary-exact `GoItemEmp::onStateChange` (`0x692e10..0x692f7b`):
                // loops over ALL karts on the caster's team and cancels ONLY active `GoItemUfo`
                // (`0x4089e0`), NEVER `Devil`!
                let is_team = self.config.mode.is_team_mode();
                let caster_team = self.racer_team(caster_idx);
                for r in 0..total {
                    let same_side = if is_team {
                        self.racer_team(r) == caster_team
                    } else {
                        r == caster_idx
                    };
                    if same_side && self.status_mut(r).clear_ufo_by_emp(now) {
                        self.events.push(RaceEvent::EmpClearedUfo {
                            caster_idx,
                            target_idx: r,
                        });
                    }
                }
            }
            ItemKind::Magnet => {
                // AI / direct cast: lock onto best valid kart ahead (including teammates in Team Mode!)
                let (_, _, target_opt) = self.eval_aim_target(caster_idx, ItemKind::Magnet);
                let fallback_target = target_opt.or_else(|| {
                    let rank = self.rank_of(caster_idx);
                    if rank > 0 {
                        Some(self.racers_order[rank - 1])
                    } else {
                        None
                    }
                });
                if let Some(t_idx) = fallback_target {
                    self.launch_magnet_pull(caster_idx, t_idx);
                } else {
                    self.events.push(RaceEvent::ItemUsed {
                        racer_idx: caster_idx,
                        item: ItemKind::Magnet,
                    });
                }
            }
            ItemKind::Banana => {
                let drop_pos = caster_pos - caster_fwd * 2.5;
                self.hazards.push(ActiveHazard {
                    kind: HazardKind::Banana,
                    owner_idx: caster_idx,
                    attached_to_racer: None,
                    pos: drop_pos,
                    launch_pos: caster_pos - caster_fwd * 0.8,
                    launch_fwd: caster_fwd,
                    drop_fwd: caster_fwd,
                    radius: spec.size.max(2.0),
                    launched_at_ms: now,
                    activate_at_ms: now + spec.use_ms.max(500),
                    expires_at_ms: now + spec.use_ms.max(500) + spec.set_ms.max(30_000),
                    remove_started_ms: 0,
                    triggered: false,
                    detonated: false,
                    hit_mask: 0,
                    balloon_scale: 1.0,
                });
            }
            ItemKind::Cloud => {
                // Binary-exact `GoItemCloud` (`0x61c0c8`): `20 m` wide x `5 m` tall opaque 3D fog
                // wall placed behind caster along the road (`Use 666 ms` -> `Set 30000 ms` -> `Remove 666 ms`).
                let drop_pos = caster_pos - caster_fwd * 4.5;
                let use_ms = spec.use_ms.max(666);
                let set_ms = spec.set_ms.max(30_000);
                self.hazards.push(ActiveHazard {
                    kind: HazardKind::Cloud,
                    owner_idx: caster_idx,
                    attached_to_racer: None,
                    pos: drop_pos,
                    launch_pos: caster_pos,
                    launch_fwd: caster_fwd,
                    drop_fwd: caster_fwd,
                    radius: 10.0,
                    launched_at_ms: now,
                    activate_at_ms: now + use_ms,
                    expires_at_ms: now + use_ms + set_ms,
                    remove_started_ms: 0,
                    triggered: false,
                    detonated: false,
                    hit_mask: 0,
                    balloon_scale: 1.0,
                });
            }
            ItemKind::TimeBomb => {
                // Binary-exact `GoItemTimebomb` (`0x4ab6e0..0x4ad390`):
                // Attaches a live `3000 ms` ticking fuse directly ON THE CASTER'S KART (with
                // accelerating blink warning), then detonates a huge `15.0 m` water dome at the
                // caster's LIVE position (`Set 1000 ms`), trapping everyone inside!
                let use_ms = spec.use_ms.max(3_000);
                let set_ms = spec.set_ms.max(1_000);
                self.hazards.push(ActiveHazard {
                    kind: HazardKind::TimeBomb,
                    owner_idx: caster_idx,
                    attached_to_racer: Some(caster_idx),
                    pos: caster_pos,
                    launch_pos: caster_pos,
                    launch_fwd: caster_fwd,
                    drop_fwd: caster_fwd,
                    radius: spec.size.max(15.0),
                    launched_at_ms: now,
                    activate_at_ms: now + use_ms,
                    expires_at_ms: now + use_ms + set_ms,
                    remove_started_ms: 0,
                    triggered: false,
                    detonated: false,
                    hit_mask: 0,
                    balloon_scale: 1.0,
                });
            }
            ItemKind::WaterBomb => {
                let prog = if caster_idx == 0 {
                    self.player_progress.clone()
                } else if caster_idx < remote_end {
                    self.remote_karts[caster_idx - 1].progress.clone()
                } else {
                    self.ai_karts[caster_idx - remote_end].progress.clone()
                };
                // Authentic `GoItemWaterBomb::ctor` (`0x746bb4`: `0x43480000 = 200.0f` ahead along road spline).
                let (mut drop_pt, drop_dir) = self.course.sample_ahead(&prog, 200.0);
                let is_0x11_wb = caster_idx == 0
                    && self
                        .mission
                        .as_ref()
                        .is_some_and(|m| m.config.special_drill == "waterbomb_target");
                if is_0x11_wb {
                    if let Some(t) = self
                        .ai_karts
                        .iter()
                        .find(|a| a.is_stationary_target && !a.target_hit_done)
                    {
                        let d = (t.pos - caster_pos).dot(caster_fwd);
                        if (185.0..=222.0).contains(&d) {
                            drop_pt = t.pos;
                        }
                    }
                }
                let use_ms = spec.use_ms.max(1_000);
                let set_ms = spec.set_ms.max(1_000);
                self.hazards.push(ActiveHazard {
                    kind: HazardKind::WaterBomb,
                    owner_idx: caster_idx,
                    attached_to_racer: None,
                    pos: drop_pt,
                    launch_pos: caster_pos + caster_fwd * 2.0,
                    launch_fwd: caster_fwd,
                    drop_fwd: drop_dir,
                    radius: spec.size.max(10.0),
                    launched_at_ms: now,
                    activate_at_ms: now + use_ms,
                    expires_at_ms: now + use_ms + set_ms,
                    remove_started_ms: 0,
                    triggered: false,
                    detonated: false,
                    hit_mask: 0,
                    balloon_scale: if is_0x11_wb { 5.0 } else { 1.0 },
                });
            }
            ItemKind::Rocket | ItemKind::WaterFly => {
                // Unified real-projectile launch for BOTH player WaterFly AND AI Rocket/WaterFly!
                // Never instant-hit: flies 1500 ms (Rocket) or 2000 ms (WaterFly) with incoming
                // red Alert crosshair so the victim can react with Shield / Angel!
                let rank = self.rank_of(caster_idx);
                let target_opt = if self.config.mode.is_team_mode() {
                    let caster_team = self.racer_team(caster_idx);
                    (0..rank)
                        .rev()
                        .map(|r| self.racers_order[r])
                        .find(|&idx| self.racer_team(idx) != caster_team)
                } else if rank > 0 {
                    Some(self.racers_order[rank - 1])
                } else {
                    None
                };
                if let Some(target_idx) = target_opt {
                    let dur = if kind == ItemKind::WaterFly {
                        spec.use_ms.max(2_000)
                    } else {
                        spec.use_ms.max(1_500)
                    };
                    self.launch_homing_missile(kind, caster_idx, target_idx, dur);
                } else {
                    self.events.push(RaceEvent::ItemUsed {
                        racer_idx: caster_idx,
                        item: kind,
                    });
                }
            }
            ItemKind::Ufo => {
                let target_opt = if self.config.mode.is_team_mode() {
                    let caster_team = self.racer_team(caster_idx);
                    self.racers_order
                        .iter()
                        .copied()
                        .find(|&idx| self.racer_team(idx) != caster_team)
                } else {
                    self.racers_order
                        .first()
                        .copied()
                        .filter(|&idx| idx != caster_idx)
                };
                if let Some(target_idx) = target_opt {
                    // Binary-exact `GoItemUfo`: NOT blocked by Shield or Angel (countered only by EMP!).
                    // `Use` (`1500 ms` swoop-in) -> `Affect` (`3000 ms` 0.5x top-speed cap) -> `PostAffect` (`500 ms`).
                    let blocked = self.status_mut(target_idx).try_block_attack(now, ItemKind::Ufo);
                    if !blocked {
                        self.status_mut(target_idx).apply_ufo(
                            now,
                            spec.use_ms.max(1_500),
                            spec.affect_ms.max(3_000),
                        );
                    }
                    self.events.push(RaceEvent::ItemHit {
                        attacker_idx: caster_idx,
                        target_idx,
                        item: kind,
                        blocked,
                    });
                }
            }
            ItemKind::Devil => {
                let is_team = self.config.mode.is_team_mode();
                let caster_team = self.racer_team(caster_idx);
                let affect_ms = spec.affect_ms.max(5_000);
                for r in 0..total {
                    if r != caster_idx && (!is_team || self.racer_team(r) != caster_team) {
                        // Binary-exact `GoItemDevil`: blocked ONLY by Angel (`0x5d7a5c`), NOT regular Shield!
                        // `Preaffect` (`1000 ms` overhead spinning devil warning) -> `Affect` (`5000 ms` inverted controls).
                        let blocked = self.status_mut(r).try_block_attack(now, ItemKind::Devil);
                        if !blocked {
                            self.status_mut(r).apply_devil(now, 1_000, affect_ms);
                        }
                        self.events.push(RaceEvent::ItemHit {
                            attacker_idx: caster_idx,
                            target_idx: r,
                            item: kind,
                            blocked,
                        });
                    }
                }
            }
        }
    }

    fn step_hazards(&mut self) {
        let now = self.now_ms;
        let total = self.total_racers();
        let remote_len = self.remote_karts.len();
        let mut hits: Vec<(usize, usize, HazardKind)> = Vec::new();
        let mut detonations: Vec<(Vec3, ItemKind)> = Vec::new();
        let mut cloud_dissipations: Vec<Vec3> = Vec::new();

        // Live-track caster-attached TimeBombs during their `3000 ms` `Use` fuse (`0x4ac19a`).
        let mut attached_updates: Vec<(usize, Vec3, Vec3)> = Vec::new();
        for (hi, h) in self.hazards.iter().enumerate() {
            if let Some(c_idx) = h.attached_to_racer {
                if now < h.activate_at_ms && c_idx < total {
                    attached_updates.push((hi, self.racer_pos(c_idx), self.racer_fwd(c_idx)));
                }
            }
        }
        for (hi, c_pos, c_fwd) in attached_updates {
            if let Some(h) = self.hazards.get_mut(hi) {
                h.pos = c_pos;
                h.drop_fwd = c_fwd.normalize_or(Vec3::Y);
            }
        }

        for h in &mut self.hazards {
            // Cloud `Remove` (`666 ms` dissipation `item02.1s`): trigger when `expires_at_ms` arrives.
            if h.kind == HazardKind::Cloud && now >= h.expires_at_ms {
                if h.remove_started_ms == 0 {
                    h.remove_started_ms = now;
                    cloud_dissipations.push(h.pos);
                }
                continue;
            }
            if h.triggered || now < h.activate_at_ms || now >= h.expires_at_ms {
                continue;
            }
            // Detach TimeBomb at exact detonation instant so the 15 m water dome stays planted at blast site.
            if h.attached_to_racer.is_some() {
                h.attached_to_racer = None;
            }
            if !h.detonated && matches!(h.kind, HazardKind::WaterBomb | HazardKind::TimeBomb) {
                h.detonated = true;
                let item_k = if h.kind == HazardKind::WaterBomb {
                    ItemKind::WaterBomb
                } else {
                    ItemKind::TimeBomb
                };
                detonations.push((h.pos, item_k));
            }
            if h.kind == HazardKind::Cloud {
                // Cloud is a pure `20 m x 5 m` opaque 3D vision blocker (`0x61c0c8`) — no status stun.
                continue;
            }
            for r_idx in 0..total {
                let (rpos, already_hit_target) = if r_idx == 0 {
                    (self.player.pos, false)
                } else if r_idx <= remote_len {
                    (self.remote_karts[r_idx - 1].net.pos, false)
                } else {
                    let ai = &self.ai_karts[r_idx - 1 - remote_len];
                    (ai.pos, ai.is_stationary_target && ai.target_hit_done)
                };
                if already_hit_target {
                    continue;
                }
                if (rpos - h.pos).length_squared() <= h.radius * h.radius {
                    match h.kind {
                        HazardKind::Banana => {
                            // Binary-exact (`0x75e640`): once armed after `500 ms` `Use`, ANY kart
                            // (enemy, teammate, or caster on next lap!) slips on the peel!
                            h.triggered = true;
                            hits.push((h.owner_idx, r_idx, h.kind));
                            break;
                        }
                        HazardKind::WaterBomb | HazardKind::TimeBomb => {
                            // Binary-exact `GoItemWaterBomb::onCollision` (`0x747c60`) & `GoItemTimebomb`:
                            // dome stays alive for its full `1000 ms` `Set` duration and traps EVERY
                            // kart inside (enemies, teammates, AND caster unless shielded!) once via `hit_mask`.
                            let bit = 1u64 << (r_idx.min(63));
                            if (h.hit_mask & bit) == 0 {
                                h.hit_mask |= bit;
                                hits.push((h.owner_idx, r_idx, h.kind));
                            }
                        }
                        HazardKind::Cloud => {}
                    }
                }
            }
        }

        for (pos, kind) in detonations {
            self.events.push(RaceEvent::WaterBombDetonate { pos, kind });
        }
        for pos in cloud_dissipations {
            self.events.push(RaceEvent::CloudDissipate { pos });
        }

        for (owner_idx, target_idx, kind) in hits {
            let item = match kind {
                HazardKind::Banana => ItemKind::Banana,
                HazardKind::WaterBomb => ItemKind::WaterBomb,
                HazardKind::TimeBomb => ItemKind::TimeBomb,
                HazardKind::Cloud => ItemKind::Cloud,
            };
            match kind {
                HazardKind::Cloud => {}
                HazardKind::Banana => {
                    let blocked = self.status_mut(target_idx).try_block_attack(now, item);
                    if !blocked {
                        self.status_mut(target_idx)
                            .apply_spin(now, 2_000, SpinKind::Banana);
                    }
                    self.events.push(RaceEvent::ItemHit {
                        attacker_idx: owner_idx,
                        target_idx,
                        item,
                        blocked,
                    });
                }
                HazardKind::WaterBomb | HazardKind::TimeBomb => {
                    let blocked = self.status_mut(target_idx).try_block_attack(now, item);
                    if !blocked {
                        let tkind = if kind == HazardKind::TimeBomb {
                            TrappedKind::TimeBomb
                        } else {
                            TrappedKind::WaterBomb
                        };
                        self.status_mut(target_idx).apply_trapped(now, 2_000, tkind);
                        self.damp_racer_velocity(target_idx, 0.15, 0.0);
                        let ai_base = self.ai_base();
                        if target_idx >= ai_base {
                            if let Some(ai) = self.ai_karts.get_mut(target_idx - ai_base) {
                                if ai.is_stationary_target {
                                    ai.target_hit_done = true;
                                }
                            }
                        }
                    }
                    self.events.push(RaceEvent::ItemHit {
                        attacker_idx: owner_idx,
                        target_idx,
                        item,
                        blocked,
                    });
                }
            }
        }

        self.hazards.retain(|h| {
            if h.triggered {
                return false;
            }
            if h.kind == HazardKind::Cloud && h.remove_started_ms > 0 {
                return now < h.remove_started_ms.saturating_add(666);
            }
            now < h.expires_at_ms
        });
    }

    /// Exact decompiled KartRider kart-vs-kart collision & bouncing:
    /// - PvP (`GoPlayKart::collideKart`, `FUN_0067cd00`): true OBB overlap, center-to-center linear
    ///   normal (`n_lin = normalize(pos_b - pos_a)`), restitution `e = 0.4`, velocity-aligned angular
    ///   normal (`|v_rel|^2 >= 6.25`), full world `I_inv` rigid-body yaw impulse (`* 0.05`),
    ///   high-ping dampener (`0x4f3b40`), frame-0 local recoil on `GoNetKart`, and symmetric
    ///   `GameKartBumpPacket` relay so both peers bounce crisply across RTT.
    /// - PvAI (`GoPlayKart::collideAiKart`, `FUN_0067dd60` with `1.1x` AI box) + `GoAiKart::onCollide`
    ///   (`0x511f60` / `0x50fcd0` / `0x5127d0`) for Player-vs-AI, Remote-vs-AI, and AI-vs-AI traffic.
    fn resolve_kart_bumps(&mut self, dt_s: f32) {
        let now_ms = self.now_ms;
        let player_ghost = self.player_warp.is_ghost();

        // 1) Local Player vs Remote Human Peers (`FUN_0067cd00`)
        if !player_ghost {
        for r in &mut self.remote_karts {
            if r.disconnected {
                continue;
            }
            // If we just received a relayed reaction impulse from this peer, allow positional
            // depenetration but don't apply a second impulse on top of it.
            let allow_impulse =
                r.last_remote_impulse_ms == 0 || now_ms.saturating_sub(r.last_remote_impulse_ms) >= 100;
            let other_right = r.net.rot.x_axis;
            let peer_ping = r.ping_ms.max(self.local_ping_ms);
            let res = bump_player_obb_against(
                &mut self.player,
                r.net.pos,
                r.net.rot,
                r.net.forward,
                other_right,
                r.net.vel,
                r.net.ang_vel,
                0.70,
                1.05,
                100.0,
                1.0,
                peer_ping,
                allow_impulse,
                now_ms,
                &mut self.last_bump_sfx_ms,
                &mut self.events,
            );
            if res.collided {
                // Immediately recoil remote kart visually on frame 0 without corrupting its
                // authoritative network target state; decays seamlessly as peer packets arrive!
                r.net.apply_local_bump_recoil(
                    res.other_sep,
                    res.other_dv,
                    res.other_d_omega.z,
                );
                if res.applied_impulse {
                    r.last_bump_ms = now_ms.max(1);
                    r.last_local_impulse_ms = now_ms.max(1);
                    self.bumped_last_step = true;
                    // Relay exact reaction impulse to the impacted peer (throttled >= 60 ms/peer).
                    if r.last_bump_tx_ms == 0 || now_ms.saturating_sub(r.last_bump_tx_ms) >= 60 {
                        r.last_bump_tx_ms = now_ms.max(1);
                        if self.pending_remote_bumps.len() < 16 {
                            self.pending_remote_bumps.push(GameKartBumpPacket {
                                target_slot: r.slot,
                                sim_time_ms: now_ms,
                                dv: res.other_dv,
                                d_omega: res.other_d_omega,
                                impact_speed: res.impact_speed,
                            });
                        }
                    }
                }
            }
        }

        // 2) Local Player vs AI Karts (`FUN_0067dd60` 1.1x AI box + `GoAiKart::onCollide` `0x511f60`)
        for ai in &mut self.ai_karts {
            if ai.is_stationary_target && ai.target_hit_done {
                continue;
            }
            let ai_vel = if ai.velocity.length_squared() > 0.25 {
                ai.velocity
            } else {
                ai.forward * ai.speed
            };
            let ai_right = ai.rot.x_axis;
            let ai_up = ai.rot.z_axis;
            let ai_rot_rh = Mat3::from_cols(ai_right, -ai.forward, ai_up);
            let res = bump_player_obb_against(
                &mut self.player,
                ai.pos,
                ai_rot_rh,
                ai.forward,
                ai_right,
                ai_vel,
                Vec3::ZERO,
                0.70,
                1.05,
                100.0,
                1.1,
                0,
                true,
                now_ms,
                &mut self.last_bump_sfx_ms,
                &mut self.events,
            );
            if res.collided {
                ai.apply_bump_separation(res.other_sep, dt_s);
                if res.applied_impulse {
                    ai.on_collide(0, self.player.pos, self.player.vel, false, now_ms);
                    ai.speed = (ai_vel + res.other_dv).dot(ai.forward).clamp(0.0, ai.target_speed * 1.65);
                    self.bumped_last_step = true;
                }
            }
        }
        } // end !player_ghost

        // 3) Remote Human Peers vs AI Karts (`GoAiKart::onCollide` with `base_kick = 20.0`)
        const AI_HW: f32 = 0.72;
        const AI_HL: f32 = 1.08;
        for r in &self.remote_karts {
            if r.disconnected {
                continue;
            }
            let r_right = r.net.rot.x_axis;
            for ai in &mut self.ai_karts {
                if ai.is_stationary_target && ai.target_hit_done {
                    continue;
                }
                if (r.net.pos.z - ai.pos.z).abs() >= 1.85 {
                    continue;
                }
                if let Some((n_to_r, pen)) = obb2d_overlap(
                    r.net.pos,
                    r_right,
                    r.net.forward,
                    0.70,
                    1.05,
                    ai.pos,
                    ai.rot.x_axis,
                    ai.forward,
                    AI_HW,
                    AI_HL,
                ) {
                    ai.apply_bump_separation(-n_to_r * pen.min(0.45), dt_s);
                    if !ai.bounce_active || now_ms.saturating_sub(ai.bounce_start_ms) >= 160 {
                        ai.on_collide(1 + r.slot as u32, r.net.pos, r.net.vel, false, now_ms);
                    }
                }
            }
        }

        // 4) AI vs AI Bouncing Traffic (`GoAiKart::onCollide` `0x511f60` with `base_kick = 15.0`)
        let ai_len = self.ai_karts.len();
        for i in 0..ai_len {
            if self.ai_karts[i].is_stationary_target && self.ai_karts[i].target_hit_done {
                continue;
            }
            for j in (i + 1)..ai_len {
                if self.ai_karts[j].is_stationary_target && self.ai_karts[j].target_hit_done {
                    continue;
                }
                let pos_i = self.ai_karts[i].pos;
                let pos_j = self.ai_karts[j].pos;
                if (pos_i.z - pos_j.z).abs() >= 1.85 {
                    continue;
                }
                let dx = pos_i.x - pos_j.x;
                let dy = pos_i.y - pos_j.y;
                if dx * dx + dy * dy >= 3.8 * 3.8 {
                    continue;
                }
                let (right_i, fwd_i, vel_i) = (
                    self.ai_karts[i].rot.x_axis,
                    self.ai_karts[i].forward,
                    self.ai_karts[i].velocity,
                );
                let (right_j, fwd_j, vel_j) = (
                    self.ai_karts[j].rot.x_axis,
                    self.ai_karts[j].forward,
                    self.ai_karts[j].velocity,
                );
                if let Some((n_j_to_i, pen)) = obb2d_overlap(
                    pos_i, right_i, fwd_i, AI_HW, AI_HL, pos_j, right_j, fwd_j, AI_HW, AI_HL,
                ) {
                    let half_sep = n_j_to_i * (pen.min(0.45) * 0.5);
                    self.ai_karts[i].apply_bump_separation(half_sep, dt_s);
                    self.ai_karts[j].apply_bump_separation(-half_sep, dt_s);
                    let can_i = !self.ai_karts[i].bounce_active
                        || now_ms.saturating_sub(self.ai_karts[i].bounce_start_ms) >= 180;
                    let can_j = !self.ai_karts[j].bounce_active
                        || now_ms.saturating_sub(self.ai_karts[j].bounce_start_ms) >= 180;
                    if can_i {
                        self.ai_karts[i].on_collide(100 + j as u32, pos_j, vel_j, true, now_ms);
                    }
                    if can_j {
                        self.ai_karts[j].on_collide(100 + i as u32, pos_i, vel_i, true, now_ms);
                    }
                }
            }
        }
    }

    pub fn racer_summaries(&self) -> Vec<RacerSummary> {
        let mut out = Vec::with_capacity(self.total_racers());
        self.racer_summaries_into(&mut out);
        out
    }

    pub fn racer_summaries_into(&self, out: &mut Vec<RacerSummary>) {
        #[inline]
        fn write_summary(
            out: &mut Vec<RacerSummary>,
            slot_idx: usize,
            name: &str,
            summary: RacerSummary,
        ) {
            if let Some(existing) = out.get_mut(slot_idx) {
                let mut reused_name = std::mem::take(&mut existing.name);
                if reused_name != name {
                    reused_name.clear();
                    reused_name.push_str(name);
                }
                *existing = summary;
                existing.name = reused_name;
            } else {
                let mut s = summary;
                s.name.push_str(name);
                out.push(s);
            }
        }

        let total = self.total_racers();
        out.reserve(total.saturating_sub(out.len()));
        out.truncate(total);

        let local_n2o = if self.config.mode.is_item_mode() {
            self.player_inventory
                .slots
                .iter()
                .filter(|s| matches!(s, Some(ItemKind::Booster)))
                .count() as u8
        } else {
            self.player.n2o_stock
        };
        let live_projection = !matches!(self.phase, RacePhase::Finished);
        let is_speed_team = self.config.mode == GameMode::SpeedTeam;
        let p_rank = self.rank_of(0) + 1;
        let p_pts = if is_speed_team {
            speed_team_points_for_rank(p_rank, live_projection || self.player_finished)
        } else {
            0
        };
        let (p_rp, p_lucci) = self.racer_match_reward(0);
        write_summary(
            out,
            0,
            &self.config.player_name,
            RacerSummary {
                index: 0,
                name: String::new(),
                is_player: true,
                team: self.config.player_team,
                pos: self.player.pos,
                rot: self.player.rot,
                forward: self.player.forward,
                speed_kmh: self.player.speed_kmh,
                lap: self.player_progress.lap.clamp(1, self.course.total_laps),
                total_progress: self.racer_progress(0),
                rank: p_rank,
                finished: self.player_finished,
                finish_time_ms: self.player_finish_ms,
                is_wrong_way: self.player_progress.is_wrong_way,
                is_drifting: self.player.is_sliding_visually,
                is_boosting: self.player.is_boosting(),
                boost_kind: self.player.boost_kind,
                drift_gauge: self.player.drift_gauge,
                drift_gauge_pending: self.player.drift_gauge_pending,
                mini_boost_window_s: self.player.mini_boost_window_s,
                slots: self.player_inventory.slots,
                n2o_charges: local_n2o,
                n2o_slots: self.player.n2o_slots,
                team_points: p_pts,
                reward_rp: p_rp,
                reward_lucci: p_lucci,
                ping_ms: self.local_ping_ms,
                disconnected: self.local_disconnected,
                status: self.player_status.clone(),
            },
        );
        let mut cursor = 1usize;
        for (i, r) in self.remote_karts.iter().enumerate() {
            let idx = i + 1;
            let r_rank = self.rank_of(idx) + 1;
            let r_pts = if is_speed_team {
                speed_team_points_for_rank(r_rank, live_projection || r.finished)
            } else {
                0
            };
            let (r_rp, r_lucci) = self.racer_match_reward(idx);
            let mut r_n2o_slots = [N2oSlotKind::Empty; 3];
            for slot in r_n2o_slots.iter_mut().take((r.n2o_charges as usize).min(3)) {
                *slot = N2oSlotKind::Normal;
            }
            write_summary(
                out,
                cursor,
                &r.name,
                RacerSummary {
                    index: idx,
                    name: String::new(),
                    is_player: false,
                    team: r.team,
                    pos: r.net.pos,
                    rot: r.net.rot,
                    forward: r.net.forward,
                    speed_kmh: r.net.speed_kmh,
                    lap: r.progress.lap.clamp(1, self.course.total_laps),
                    total_progress: r.progress.total_progress,
                    rank: r_rank,
                    finished: r.finished,
                    finish_time_ms: r.finish_time_ms,
                    is_wrong_way: false,
                    is_drifting: r.net.is_drifting,
                    is_boosting: r.net.is_boosting,
                    boost_kind: boost_kind_from_u8(r.net.boost_state),
                    drift_gauge: 0.0,
                    drift_gauge_pending: 0.0,
                    mini_boost_window_s: 0.0,
                    slots: r.inventory.slots,
                    n2o_charges: r.n2o_charges,
                    n2o_slots: r_n2o_slots,
                    team_points: r_pts,
                    reward_rp: r_rp,
                    reward_lucci: r_lucci,
                    ping_ms: r.ping_ms,
                    disconnected: r.disconnected,
                    status: r.status.clone(),
                },
            );
            cursor += 1;
        }
        let ai_base = self.ai_base();
        for (i, ai) in self.ai_karts.iter().enumerate() {
            let idx = ai_base + i;
            let ai_n2o = if self.config.mode.is_item_mode() {
                ai.inventory
                    .slots
                    .iter()
                    .filter(|s| matches!(s, Some(ItemKind::Booster)))
                    .count() as u8
            } else {
                ai.n2o_stock
            };
            let ai_boost_kind = ai.active_boost_kind(self.now_ms);
            let a_rank = self.rank_of(idx) + 1;
            let a_pts = if is_speed_team {
                speed_team_points_for_rank(a_rank, live_projection || ai.finished)
            } else {
                0
            };
            let (a_rp, a_lucci) = self.racer_match_reward(idx);
            write_summary(
                out,
                cursor,
                &ai.name,
                RacerSummary {
                    index: idx,
                    name: String::new(),
                    is_player: false,
                    team: ai.team,
                    pos: ai.pos,
                    rot: ai.rot,
                    forward: ai.visual_forward,
                    speed_kmh: ai.speed * 3.6,
                    lap: ai.progress.lap.clamp(1, self.course.total_laps),
                    total_progress: ai.progress.total_progress,
                    rank: a_rank,
                    finished: ai.finished,
                    finish_time_ms: ai.finish_time_ms,
                    is_wrong_way: false,
                    is_drifting: ai.is_sliding_visually,
                    is_boosting: ai.is_boosting(self.now_ms),
                    boost_kind: ai_boost_kind,
                    drift_gauge: ai.drift_gauge,
                    drift_gauge_pending: ai.drift_gauge_pending,
                    mini_boost_window_s: 0.0,
                    slots: ai.inventory.slots,
                    n2o_charges: ai_n2o,
                    n2o_slots: ai.n2o_slots(),
                    team_points: a_pts,
                    reward_rp: a_rp,
                    reward_lucci: a_lucci,
                    ping_ms: 15,
                    disconnected: false,
                    status: ai.status.clone(),
                },
            );
            cursor += 1;
        }
    }

    pub fn drain_events(&mut self) -> Vec<RaceEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn drain_events_into(&mut self, out: &mut Vec<RaceEvent>) {
        out.clear();
        if !self.events.is_empty() {
            out.append(&mut self.events);
        }
    }

    /// Pre-decode all core race SFX clips into `AudioBank`'s PCM cache during track load so the
    /// very first drift, start boost, mini-boost, crash, or finish never stalls on OGG/FLAC decode.
    pub fn prewarm_audio_bank(&self, vfs: &Vfs, bank: &mut kr_audio::AudioBank) {
        let engine_family = if !self.engine_sound_family.is_empty() {
            self.engine_sound_family.as_str()
        } else if self.config.kart_id == 114 {
            "cotton6"
        } else {
            "pro"
        };
        for cue in [
            "motor",
            "booster",
            "boosterDrift",
            "boosterStart",
            "boosterZone",
            "boosterJumpZone",
            "boosterDelivery",
        ] {
            if let Some(p) = bank
                .resolve_kart_engine(engine_family, cue)
                .or_else(|| bank.resolve_kart_engine("pro", cue))
                .map(str::to_string)
            {
                let _ = bank.load(vfs, &p);
            }
        }
        for path in [
            "sound/fx/kart/engine_common/boosterZone",
            "sound/fx/kart/engine_common/boosterJumpZone",
            "sound/fx/kart/drift",
            "sound/fx/kart/crash",
            "sound/fx/kart/collide",
            "sound/fx/etc/count_n",
            "sound/fx/etc/count_go",
            "sound/fx/etc/lab_count",
            "sound/fx/etc/final_lab",
            "sound/fx/etc/race_over",
            "sound/fx/etc/wrongway",
            "sound/fx/etc/reset",
            "sound/fx/etc/slot_changer",
            "sound/fx/item/itemCube/eaten",
            "sound/fx/item/lucci/eaten",
            "sound/fx/item/rocket/aiming",
            "sound/fx/item/rocket/inrange",
            "sound/fx/item/rocket/ontarget",
            "sound/fx/item/rocket/misfire",
            "sound/fx/item/rocket/shooting",
            "sound/fx/item/rocket/exploding",
            "sound/fx/item/rocket/shield",
            "sound/fx/item/magnet/aiming",
            "sound/fx/item/magnet/inrange",
            "sound/fx/item/magnet/ontarget",
            "sound/fx/item/magnet/misfire",
            "sound/fx/item/magnet/using",
            "sound/fx/item/waterBomb/firing",
            "sound/fx/item/waterBomb/set",
            "sound/fx/item/waterBomb/trapped",
            "sound/fx/item/waterFly/firing",
            "sound/fx/item/waterFly/fired",
            "sound/fx/item/waterFly/shield",
            "sound/fx/item/shield/shield",
            "sound/fx/item/devil/using",
            "sound/fx/item/devil/affecting",
            "sound/fx/item/angel/using",
            "sound/fx/item/angel/affecting",
            "sound/fx/item/emp/using",
            "sound/fx/item/emp/affecting",
            "sound/fx/item/ufo/using",
            "sound/fx/item/ufo/affecting",
            "sound/fx/item/banana/firing",
            "sound/fx/item/banana/trapped",
            "sound/fx/item/cloud/born",
            "sound/fx/item/cloud/disappear",
            "sound/fx/item/timeBomb/firing",
            "sound/fx/item/timeBomb/set",
            "sound/fx/item/timeBomb/trapped",
            "sound/bgm/main/game_win",
            "sound/bgm/main/game_lose",
            "sound/bgm/main/game_result",
            "sound/bgm/main/game_result_victory",
            "sound/bgm/main/game_result_perfect",
        ] {
            let _ = bank.load(vfs, path);
        }
    }

    /// Translate race events and kart telemetry into `kr-audio` SFX/engine calls.
    pub fn dispatch_audio(
        &mut self,
        events: &[RaceEvent],
        vfs: &Vfs,
        bank: &mut kr_audio::AudioBank,
        mixer: &kr_audio::AudioMixer,
    ) {
        if self.config.replay_watch_mode && self.replay_paused {
            mixer.stop_engine();
            mixer.stop_drift();
            mixer.stop_booster();
            return;
        }
        // Cotton SR-X9 (`kart_id = 114`) uses `EngineSound="cotton6"` per `kart/cotton7/param@cn.bml`.
        let engine_family = if !self.engine_sound_family.is_empty() {
            self.engine_sound_family.as_str()
        } else if self.config.kart_id == 114 {
            "cotton6"
        } else {
            "pro"
        };
        if let Some(motor_path) = bank
            .resolve_kart_engine(engine_family, "motor")
            .or_else(|| bank.resolve_kart_engine("pro", "motor"))
            .map(str::to_string)
        {
            if let Ok(clip) = bank.load(vfs, &motor_path) {
                mixer.set_engine_loop(clip, self.player.speed_kmh, self.player.is_boosting());
            }
        }
        // Continuous looping drift tire screech (`sound/fx/kart/drift.ogg`) matching
        // `GoPlayKart::updateSound` (`0x006803bd..0x00680461` + `0x8fcd10` stopSound).
        if let Ok(drift_clip) = bank.load(vfs, "sound/fx/kart/drift") {
            let drift_active = (self.player.on_ground || self.player.is_on_rail())
                && !self.player_finished
                && self.phase == RacePhase::Racing
                && !self.player_status.is_immobilized(self.now_ms)
                && (self.player.is_drifting
                    || self.player.is_sliding_visually
                    || self.player.is_rail_drifting())
                && self.player.speed_kmh > 32.0;
            let slip_norm = (self.player.drift_slip_ratio / 0.85).clamp(0.25, 1.0);
            let speed_norm = (self.player.speed_kmh / 180.0).clamp(0.4, 1.15);
            mixer.set_drift_loop(
                drift_clip,
                drift_active,
                0.55 * slip_norm,
                0.85 + 0.25 * speed_norm,
            );
        }
        // State-driven tracked booster channel matching `GoPlayKart::updateSound`
        // (`0x00680650..0x00680adc`, `playSound(id, 0xc)` + `stopSound(handle)` `0x8fcd10`):
        // - Plays ONLY when `self.player.boost_kind` is actually active (never on rejected `Ctrl`!).
        // - Stops immediately the exact frame `boost_kind` ends, is cancelled (e.g. lifting `Up`),
        //   or changes (respawn, finish, immobilized, boost-to-boost transition).
        let boost_audio_spec: Option<(u8, &str, &str, f32)> = if self.player.is_boosting()
            && !self.player_finished
            && matches!(self.phase, RacePhase::Racing | RacePhase::FinishHold)
        {
            match self.player.boost_kind {
                BoostKind::Normal | BoostKind::Team | BoostKind::Animal => {
                    Some((1, "booster", "sound/fx/kart/engine_pro/booster", 0.90))
                }
                BoostKind::Mini => {
                    Some((2, "boosterDrift", "sound/fx/kart/engine_pro/boosterDrift", 0.85))
                }
                BoostKind::Start => {
                    Some((3, "boosterStart", "sound/fx/kart/engine_common/boosterStart", 0.95))
                }
                BoostKind::BoostPad => {
                    Some((4, "boosterZone", "sound/fx/kart/engine_common/boosterZone", 0.95))
                }
                BoostKind::JumpPad | BoostKind::DirectionalJump | BoostKind::TwistJump => Some((
                    5,
                    "boosterJumpZone",
                    "sound/fx/kart/engine_common/boosterJumpZone",
                    0.95,
                )),
                BoostKind::MovingZone => Some((
                    6,
                    "boosterDelivery",
                    "sound/fx/kart/engine_common/boosterZone",
                    0.95,
                )),
                BoostKind::None => None,
            }
        } else if self.player.is_on_rail()
            && !self.player_finished
            && matches!(self.phase, RacePhase::Racing | RacePhase::FinishHold)
        {
            Some((7, "boosterZone", "sound/fx/kart/engine_common/boosterZone", 0.85))
        } else {
            None
        };
        if let Some((slot_key, cue_name, fallback_path, gain)) = boost_audio_spec {
            let resolved = bank
                .resolve_kart_engine(engine_family, cue_name)
                .or_else(|| bank.resolve_kart_engine("pro", cue_name))
                .map(str::to_string)
                .unwrap_or_else(|| fallback_path.to_string());
            let clip = bank
                .load(vfs, &resolved)
                .or_else(|_| bank.load(vfs, fallback_path))
                .ok();
            mixer.sync_booster_sound(slot_key, self.player.boost_generation, clip, gain);
        } else {
            mixer.sync_booster_sound(0, 0, None, 0.0);
        }
        // State-driven looping Rocket/Magnet lock-on cue (`inrange.ogg` / `ontarget.ogg`) matching
        // `GoItemRocket::update` (`0x65d3c0`) & `GoItemMagnet::update` (`0x660550`):
        let aim_loop_spec: Option<(u8, &str)> = if !self.player_finished
            && self.phase == RacePhase::Racing
        {
            self.player_aim.and_then(|aim| match (aim.item, aim.lock_state) {
                (ItemKind::Rocket, 1) => Some((1, "sound/fx/item/rocket/inrange")),
                (ItemKind::Rocket, 2) => Some((2, "sound/fx/item/rocket/ontarget")),
                (ItemKind::Magnet, 1) => Some((3, "sound/fx/item/magnet/inrange")),
                (ItemKind::Magnet, 2) => Some((4, "sound/fx/item/magnet/ontarget")),
                _ => None,
            })
        } else {
            None
        };
        if let Some((key, path)) = aim_loop_spec {
            let clip = bank.load(vfs, path).ok();
            mixer.sync_aim_loop(key, clip, 0.82);
        } else {
            mixer.sync_aim_loop(0, None, 0.0);
        }
        for ev in events {
            match ev {
                RaceEvent::CountdownTick(_) => {
                    if !self.countdown_audio_scheduled {
                        let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/etc/count_n", 0.9, 0.0);
                    }
                }
                RaceEvent::RaceGo => {
                    if !self.countdown_audio_scheduled {
                        let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/etc/count_go", 1.0, 0.0);
                    }
                }
                RaceEvent::WallCrash {
                    racer_idx: 0,
                    impact_speed,
                } => {
                    let vol = (*impact_speed / 25.0).clamp(0.35, 0.95);
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/kart/crash", vol, 0.0);
                }
                RaceEvent::KartBump {
                    racer_idx: 0,
                    impact_speed,
                } => {
                    let vol = (*impact_speed / 20.0).clamp(0.35, 0.9);
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/kart/collide", vol, 0.0);
                }
                RaceEvent::N2oEarned { racer_idx: 0 } => {
                    // Authentic N2O bottle earned chime (`sound/fx/item/itemCube/eaten.ogg`),
                    // NOT the countdown beep (`count_n`)!
                    let _ = kr_audio::trigger_cue(
                        bank,
                        vfs,
                        mixer,
                        "sound/fx/item/itemCube/eaten",
                        0.72,
                        0.0,
                    );
                }
                RaceEvent::TeamBoosterReady { team } => {
                    if *team == self.config.player_team {
                        let _ = kr_audio::trigger_cue(
                            bank,
                            vfs,
                            mixer,
                            "sound/fx/etc/lab_count",
                            0.92,
                            0.0,
                        );
                    }
                }
                RaceEvent::LapAdvance {
                    racer_idx: 0,
                    is_final,
                    ..
                } => {
                    let cue = if *is_final {
                        "sound/fx/etc/final_lab"
                    } else {
                        "sound/fx/etc/lab_count"
                    };
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, cue, 0.95, 0.0);
                }
                RaceEvent::WrongWayChanged {
                    racer_idx: 0,
                    wrong_way: true,
                } => {
                    self.last_wrong_way_sfx_ms = self.now_ms;
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/etc/wrongway", 0.9, 0.0);
                }
                RaceEvent::Respawn { racer_idx: 0 } => {
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/etc/reset", 0.85, 0.0);
                }
                RaceEvent::RacerFinished {
                    racer_idx: 0,
                    ..
                } => {
                    // Authentic finish-line crossing audio (`FUN_0058f710`: `race_over` chime +
                    // `sound/bgm/main/game_win` / `game_lose` finish fanfare!).
                    // Mission runs play `missionSuccess@zz` / `missionFail@zz` via MissionPassed/Failed.
                    if self.mission.is_none() {
                        let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/etc/race_over", 0.95, 0.0);
                        let fanfare = if self.player_won_finish() {
                            "sound/bgm/main/game_win"
                        } else {
                            "sound/bgm/main/game_lose"
                        };
                        if let Ok(clip) = bank.load(vfs, fanfare) {
                            mixer.play_bgm_once(clip, 0.52);
                        }
                    }
                }
                RaceEvent::MissionStart => {
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/etc/mission_start", 0.9, 0.0);
                }
                RaceEvent::MissionCountdownTick(_) => {
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/etc/mission_count", 0.85, 0.0);
                }
                RaceEvent::MissionCheckpoint { .. } | RaceEvent::MissionTargetHit { .. } => {
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/etc/득점음", 0.9, 0.0);
                }
                RaceEvent::MissionCollision { .. } => {
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/etc/실점음", 0.9, 0.0);
                }
                RaceEvent::MissionPassed { .. } => {
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/etc/missionSuccess@zz", 0.95, 0.0);
                    if let Ok(clip) = bank.load(vfs, "sound/bgm/main/game_win") {
                        mixer.play_bgm_once(clip, 0.52);
                    }
                }
                RaceEvent::MissionFailed { .. } => {
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/etc/missionFail@zz", 0.95, 0.0);
                    if let Ok(clip) = bank.load(vfs, "sound/bgm/main/game_lose") {
                        mixer.play_bgm_once(clip, 0.52);
                    }
                }
                RaceEvent::RaceOver => {
                    if !self.player_finished {
                        let _ = kr_audio::trigger_cue(
                            bank,
                            vfs,
                            mixer,
                            "sound/fx/etc/race_over",
                            0.95,
                            0.0,
                        );
                        let fanfare = if self.player_won_finish() {
                            "sound/bgm/main/game_win"
                        } else {
                            "sound/bgm/main/game_lose"
                        };
                        if let Ok(clip) = bank.load(vfs, fanfare) {
                            mixer.play_bgm_once(clip, 0.52);
                        }
                    }
                }
                RaceEvent::ItemCubeBroken { racer_idx: 0, .. } => {
                    let _ = kr_audio::trigger_cue(
                        bank,
                        vfs,
                        mixer,
                        "sound/fx/item/itemCube/eaten",
                        0.82,
                        0.0,
                    );
                }
                RaceEvent::ItemAimStart { item } => {
                    let path = match item {
                        ItemKind::Magnet => "sound/fx/item/magnet/aiming",
                        _ => "sound/fx/item/rocket/aiming",
                    };
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, path, 0.85, 0.0);
                }
                RaceEvent::ItemMisfire { item } => {
                    let path = match item {
                        ItemKind::Magnet => "sound/fx/item/magnet/misfire",
                        _ => "sound/fx/item/rocket/misfire",
                    };
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, path, 0.88, 0.0);
                }
                RaceEvent::ItemSlotSwapped => {
                    let _ = kr_audio::trigger_cue(
                        bank,
                        vfs,
                        mixer,
                        "sound/fx/etc/slot_changer",
                        0.88,
                        0.0,
                    );
                }
                RaceEvent::CoinCollected { .. } => {
                    let _ = kr_audio::trigger_cue(
                        bank,
                        vfs,
                        mixer,
                        "sound/fx/item/lucci/eaten",
                        0.88,
                        0.0,
                    );
                }
                RaceEvent::IncomingWarning { item } => {
                    let path = match item {
                        ItemKind::WaterFly => "sound/fx/item/waterFly/firing",
                        _ => "sound/fx/item/rocket/ontarget",
                    };
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, path, 0.90, 0.0);
                }
                RaceEvent::WaterBombDetonate { pos, kind } => {
                    let dist = pos.distance(self.player.pos);
                    if dist <= 280.0 {
                        let gain = (0.92 * (1.0 - dist / 340.0)).clamp(0.45, 0.92);
                        let path = if *kind == ItemKind::TimeBomb {
                            "sound/fx/item/timeBomb/set"
                        } else {
                            "sound/fx/item/waterBomb/set"
                        };
                        let _ = kr_audio::trigger_cue(bank, vfs, mixer, path, gain, 0.0);
                    }
                }
                RaceEvent::EmpClearedUfo { caster_idx, target_idx } => {
                    if *caster_idx == 0 || *target_idx == 0 {
                        let _ = kr_audio::trigger_cue(
                            bank,
                            vfs,
                            mixer,
                            "sound/fx/item/emp/affecting",
                            0.92,
                            0.0,
                        );
                    }
                }
                RaceEvent::AngelAffect { caster_idx } => {
                    let same_team = self.config.mode.is_team_mode()
                        && self.racer_team(*caster_idx) == self.config.player_team;
                    if *caster_idx == 0 || same_team {
                        let _ = kr_audio::trigger_cue(
                            bank,
                            vfs,
                            mixer,
                            "sound/fx/item/angel/affecting",
                            0.86,
                            0.0,
                        );
                    }
                }
                RaceEvent::CloudDissipate { pos } => {
                    let dist = pos.distance(self.player.pos);
                    if dist <= 90.0 {
                        let _ = kr_audio::trigger_cue(
                            bank,
                            vfs,
                            mixer,
                            "sound/fx/item/cloud/disappear",
                            0.70,
                            0.0,
                        );
                    }
                }
                RaceEvent::ItemHit {
                    attacker_idx,
                    target_idx,
                    item,
                    blocked,
                } => {
                    if *attacker_idx != 0 && *target_idx != 0 {
                        continue;
                    }
                    let path = if *blocked {
                        match item {
                            ItemKind::Rocket => "sound/fx/item/rocket/shield",
                            ItemKind::WaterFly => "sound/fx/item/waterFly/shield",
                            _ => "sound/fx/item/shield/shield",
                        }
                    } else {
                        match item {
                            ItemKind::Rocket => "sound/fx/item/rocket/exploding",
                            ItemKind::WaterBomb => "sound/fx/item/waterBomb/trapped",
                            ItemKind::WaterFly => "sound/fx/item/waterFly/fired",
                            ItemKind::TimeBomb => "sound/fx/item/timeBomb/trapped",
                            ItemKind::Banana => "sound/fx/item/banana/trapped",
                            ItemKind::Ufo => "sound/fx/item/ufo/affecting",
                            ItemKind::Devil => "sound/fx/item/devil/affecting",
                            ItemKind::Magnet => continue, // `magnet/using` already triggered
                            _ => "sound/fx/kart/crash",
                        }
                    };
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, path, 0.92, 0.0);
                }
                RaceEvent::ItemUsed { racer_idx, item } => {
                    // `ItemKind::Booster` audio is driven 100% statefully by `sync_booster_sound`
                    // (`0x6806e9`), and `Shield` has no cast sound (`shield/shield.ogg` plays on block!).
                    if matches!(item, ItemKind::Booster | ItemKind::Shield) {
                        continue;
                    }
                    let gain = if *racer_idx == 0 {
                        0.88
                    } else if matches!(item, ItemKind::Devil | ItemKind::Ufo | ItemKind::Angel) {
                        0.55
                    } else {
                        continue;
                    };
                    let path = match item {
                        ItemKind::Rocket => "sound/fx/item/rocket/shooting",
                        ItemKind::WaterFly => "sound/fx/item/waterFly/firing",
                        ItemKind::WaterBomb => "sound/fx/item/waterBomb/firing",
                        ItemKind::Devil => "sound/fx/item/devil/using",
                        ItemKind::Emp => "sound/fx/item/emp/using",
                        ItemKind::Magnet => "sound/fx/item/magnet/using",
                        ItemKind::Ufo => "sound/fx/item/ufo/using",
                        ItemKind::Angel => "sound/fx/item/angel/using",
                        ItemKind::Cloud => "sound/fx/item/cloud/born",
                        ItemKind::Banana => "sound/fx/item/banana/firing",
                        ItemKind::TimeBomb => "sound/fx/item/timeBomb/firing",
                        ItemKind::Booster | ItemKind::Shield => unreachable!(),
                    };
                    let _ = kr_audio::trigger_cue(bank, vfs, mixer, path, gain, 0.0);
                }
                _ => {}
            }
        }
        // Match `Stage::update` (`0x4cdc88`): repeat non-overlapping `"sound/fx/etc/wrongway"`
        // chime while confirmed wrong-way remains active.
        if self.player_progress.is_wrong_way
            && !self.player_finished
            && self.now_ms.saturating_sub(self.last_wrong_way_sfx_ms) >= 1100
        {
            self.last_wrong_way_sfx_ms = self.now_ms;
            let _ = kr_audio::trigger_cue(bank, vfs, mixer, "sound/fx/etc/wrongway", 0.9, 0.0);
        }
    }
}

/// Construct an orthonormal `StartPose` (`right`, `forward`, `up`) from a world position and forward direction.
fn pose_from_pos_dir_up(
    name: impl Into<String>,
    pos: Vec3,
    forward: Vec3,
    up_hint: Vec3,
) -> StartPose {
    let fwd = forward.normalize_or(Vec3::Y);
    let up_ref = if up_hint.length_squared() > 1e-4 {
        up_hint.normalize()
    } else {
        Vec3::Z
    };
    let right_raw = fwd.cross(up_ref);
    let right = if right_raw.length_squared() > 1e-4 {
        right_raw.normalize()
    } else {
        fwd.cross(Vec3::X).normalize_or(Vec3::X)
    };
    let up = right.cross(fwd).normalize_or(Vec3::Z);
    StartPose {
        name: name.into(),
        pos,
        rot: Mat3::from_cols(right, fwd, up),
        right,
        forward: fwd,
        up,
    }
}

/// Probes the safe drivable lateral corridor `[min_lat, max_lat]` at `base.pos` along `±base.right`
/// so a single-row 8-kart starting line fits cleanly between guardrails with zero wall clipping.
fn probe_start_line_corridor(base: &StartPose, track: &TrackCollisionWorld) -> (f32, f32) {
    let mut scratch = Vec::new();
    let base_z = track
        .raycast_road_only_fast(
            base.pos + Vec3::Z * 10.0,
            Vec3::NEG_Z * 100.0,
            false,
            &mut scratch,
        )
        .map(|h| h.point.z)
        .unwrap_or(base.pos.z);
    let probe_origin = Vec3::new(base.pos.x, base.pos.y, base_z + 0.65);
    const MAX_PROBE: f32 = 12.0;
    const KART_WALL_MARGIN: f32 = 1.05;

    let measure_side = |dir: Vec3, scratch: &mut Vec<usize>| -> f32 {
        let wall_limit = track
            .raycast_lateral_wall_dist(probe_origin, dir, MAX_PROBE, scratch)
            .map(|d| (d - KART_WALL_MARGIN).max(0.0))
            .unwrap_or(MAX_PROBE);
        let mut safe_road = 0.0f32;
        let mut dist = 0.5f32;
        while dist <= wall_limit + 1e-3 {
            let p = base.pos + dir * dist;
            if let Some(hit) = track.raycast_road_only_fast(
                Vec3::new(p.x, p.y, base_z + 6.0),
                Vec3::NEG_Z * 16.0,
                false,
                scratch,
            ) && (hit.point.z - base_z).abs() <= 2.5
            {
                safe_road = dist;
                dist += 0.5;
            } else {
                break;
            }
        }
        (safe_road - 0.5).max(0.0).min(wall_limit)
    };

    let right_clear = measure_side(base.right, &mut scratch);
    let left_clear = measure_side(-base.right, &mut scratch);
    (-left_clear, right_clear)
}

/// Compute authentic single-row KartRider starting line pose matching `GoCourse` (`0x779cd0`):
/// ALL `1..=8` racers start abreast on the EXACT same starting line (`back = 0.0`), symmetrically
/// centered across the probed drivable road corridor with zero wall clipping and zero Frame-0 overlap.
fn grid_slot_pose(
    base: &StartPose,
    slot_idx: usize,
    active_slots: &[usize],
    corridor: (f32, f32),
    track: Option<&TrackCollisionWorld>,
) -> StartPose {
    let n = active_slots.len().max(1);
    let rank = active_slots
        .iter()
        .position(|&s| s == slot_idx)
        .unwrap_or(slot_idx);
    const IDEAL_STEP: f32 = 2.0;
    const MIN_STEP: f32 = 1.70; // > 2 * OBB half-width (1.656 m) -> zero Frame-0 kart overlap

    let lateral = if n <= 1 {
        0.0
    } else {
        let (min_lat, max_lat) = corridor;
        let usable_w = (max_lat - min_lat).max(0.0);
        let step = if usable_w >= 2.0 {
            (usable_w / (n - 1) as f32).clamp(MIN_STEP, IDEAL_STEP)
        } else {
            IDEAL_STEP
        };
        let half_span = 0.5 * (n - 1) as f32 * step;
        let center = if usable_w >= half_span * 2.0 {
            0.0f32.clamp(min_lat + half_span, max_lat - half_span)
        } else if usable_w >= 2.0 {
            0.5 * (min_lat + max_lat)
        } else {
            0.0
        };
        // Symmetric center-outward single-row ordering (`back = 0.0` for every slot):
        // - Odd  N (1,3,5,7): [0, +1, -1, +2, -2, +3, -3] * step
        // - Even N (2,4,6,8): [-0.5, +0.5, -1.5, +1.5, -2.5, +2.5, -3.5, +3.5] * step
        let unit_off = if n % 2 == 1 {
            if rank == 0 {
                0.0
            } else {
                let mag = ((rank + 1) / 2) as f32;
                if rank % 2 == 1 { mag } else { -mag }
            }
        } else {
            let mag = (rank / 2) as f32 + 0.5;
            if rank % 2 == 0 { -mag } else { mag }
        };
        center + unit_off * step
    };

    let mut pos = base.pos + base.right * lateral;
    if let Some(t) = track {
        let mut scratch = Vec::new();
        if let Some(hit) = t
            .raycast_road_only_fast(
                pos + Vec3::Z * 10.0,
                Vec3::NEG_Z * 100.0,
                false,
                &mut scratch,
            )
            .or_else(|| {
                t.raycast_track_fast(
                    pos + Vec3::Z * 10.0,
                    Vec3::NEG_Z * 100.0,
                    false,
                    &mut scratch,
                )
            })
        {
            pos = hit.point;
        }
    }
    StartPose {
        name: format!("grid_{slot_idx}"),
        pos,
        rot: base.rot,
        forward: base.forward,
        right: base.right,
        up: base.up,
    }
}

struct KartBumpResult {
    collided: bool,
    applied_impulse: bool,
    other_sep: Vec3,
    other_dv: Vec3,
    other_d_omega: Vec3,
    impact_speed: f32,
}

/// Exact decompiled high-ping collision attenuation (`0x4f3b40` / `0x67f1a0`):
/// full impulse up to `180 ms` RTT, decaying by `0.5^((ping - 180) * 0.025)` for severely lagging peers.
#[inline]
fn high_ping_collision_scale(ping_ms: u16) -> f32 {
    if ping_ms <= 180 {
        1.0
    } else {
        0.5_f32.powf((ping_ms - 180) as f32 * 0.025).clamp(0.15, 1.0)
    }
}

/// 2D Separating Axis Theorem (SAT) OBB-vs-OBB overlap test on the ground plane (`FUN_00785470`).
/// Returns `Some((normal_b_to_a, penetration_depth))` when the oriented kart footprints overlap.
fn obb2d_overlap(
    pos_a: Vec3,
    right_a: Vec3,
    fwd_a: Vec3,
    hw_a: f32,
    hl_a: f32,
    pos_b: Vec3,
    right_b: Vec3,
    fwd_b: Vec3,
    hw_b: f32,
    hl_b: f32,
) -> Option<(Vec3, f32)> {
    let norm2 = |v: Vec3, fallback: [f32; 2]| -> [f32; 2] {
        let len_sq = v.x * v.x + v.y * v.y;
        if len_sq > 1e-6 {
            let inv = 1.0 / len_sq.sqrt();
            [v.x * inv, v.y * inv]
        } else {
            fallback
        }
    };
    let ax0 = norm2(right_a, [1.0, 0.0]);
    let ax1 = norm2(fwd_a, [0.0, 1.0]);
    let bx0 = norm2(right_b, [1.0, 0.0]);
    let bx1 = norm2(fwd_b, [0.0, 1.0]);

    let d = [pos_a.x - pos_b.x, pos_a.y - pos_b.y];
    let axes = [ax0, ax1, bx0, bx1];
    let mut min_pen = f32::INFINITY;
    let mut best_axis = [1.0f32, 0.0];

    for axis in axes {
        let dot2 = |u: [f32; 2], v: [f32; 2]| u[0] * v[0] + u[1] * v[1];
        let ra = hw_a * dot2(ax0, axis).abs() + hl_a * dot2(ax1, axis).abs();
        let rb = hw_b * dot2(bx0, axis).abs() + hl_b * dot2(bx1, axis).abs();
        let dist = dot2(d, axis);
        let pen = (ra + rb) - dist.abs();
        if pen <= 0.0 {
            return None;
        }
        if pen < min_pen {
            min_pen = pen;
            best_axis = if dist >= 0.0 {
                axis
            } else {
                [-axis[0], -axis[1]]
            };
        }
    }
    Some((Vec3::new(best_axis[0], best_axis[1], 0.0), min_pen))
}

/// Exact decompiled KartRider rigid-body OBB kart-vs-kart contact resolution matching
/// `GoPlayKart::collideKart` (`FUN_0067cd00`) and `GoPlayKart::collideAiKart` (`FUN_0067dd60`):
/// - Box overlap test (`0x785470`, AI box scaled by `other_box_scale = 1.1` per `_DAT_009c3eb4`).
/// - Weighted contact point `P`, lever arms `r_a = P - pos_a`, `r_b = P - pos_b`.
/// - Center-to-center linear normal `n_lin = normalize(pos_b - pos_a)` (`A -> B`).
/// - Angular normal `n_ang = normalize(v_rel)` when `|v_rel|^2 >= 6.25` (`_DAT_009c3eb0`), else `n_lin`.
/// - Exact elastic impulses (`e = 0.4`, `0x3ecccccd`):
///   - `j_lin = -(1 + 0.4) * v_approach / (1/m_a + 1/m_b)`
///   - `j_ang = -(1 + 0.4) * (v_rel · n_ang) / (1/m_a + 1/m_b + (r_a × n_ang)·(I_a^-1 (r_a × n_ang)) + (r_b × n_ang)·(I_b^-1 (r_b × n_ang)))`
///   - `dv_a = (n_lin * j_lin) / m_a`, `d_omega_a = R_a^T * (I_a^-1 * (r_a × (n_ang * j_ang)) * 0.05)`.
/// - Disarms pending mini-boost (`0x70c = 0`) while preserving N2O gauge & pending drift gauge!
#[allow(clippy::too_many_arguments)]
fn bump_player_obb_against(
    player: &mut GoPlayKart,
    other_pos: Vec3,
    other_rot: Mat3,
    other_fwd: Vec3,
    other_right: Vec3,
    other_vel: Vec3,
    other_ang_vel: Vec3,
    other_hw: f32,
    other_hl: f32,
    other_mass: f32,
    other_box_scale: f32,
    peer_ping_ms: u16,
    allow_impulse: bool,
    now_ms: u32,
    last_bump_sfx_ms: &mut u32,
    events: &mut Vec<RaceEvent>,
) -> KartBumpResult {
    const RESTITUTION: f32 = 0.4; // `0x3ecccccd`
    const ANG_IMPULSE_SCALE: f32 = 0.05; // `0x3d4ccccd`
    const VEL_ALIGN_SQ_THRESH: f32 = 6.25; // `_DAT_009c3eb0` (`2.5^2`)
    let no_hit = KartBumpResult {
        collided: false,
        applied_impulse: false,
        other_sep: Vec3::ZERO,
        other_dv: Vec3::ZERO,
        other_d_omega: Vec3::ZERO,
        impact_speed: 0.0,
    };

    if (player.pos.z - other_pos.z).abs() >= 1.85 {
        return no_hit;
    }
    let hw_a = (player.half_width * 0.92).clamp(0.58, 0.92);
    let hl_a = (player.half_length * 0.96).clamp(0.88, 1.32);
    let hw_b = (other_hw * other_box_scale).clamp(0.58, 1.05);
    let hl_b = (other_hl * other_box_scale).clamp(0.88, 1.48);

    // Quick broadphase rejection before 4-axis SAT.
    let dx = player.pos.x - other_pos.x;
    let dy = player.pos.y - other_pos.y;
    let max_r = (hw_a + hl_a) + (hw_b + hl_b);
    if dx * dx + dy * dy >= max_r * max_r {
        return no_hit;
    }

    let Some((sat_n, pen)) = obb2d_overlap(
        player.pos,
        player.right,
        player.forward,
        hw_a,
        hl_a,
        other_pos,
        other_right,
        other_fwd,
        hw_b,
        hl_b,
    ) else {
        return no_hit;
    };

    // Bounded positional depenetration along SAT minimum translation vector (`B -> A`) prevents
    // karts from clipping through each other while staying smooth on network jitter.
    let sep = pen.min(0.48);
    player.pos += sat_n * (sep * 0.55);
    let other_sep = -sat_n * (sep * 0.45);

    if !allow_impulse {
        return KartBumpResult {
            collided: true,
            applied_impulse: false,
            other_sep,
            other_dv: Vec3::ZERO,
            other_d_omega: Vec3::ZERO,
            impact_speed: 0.0,
        };
    }

    // Exact `0x67ce29..0x67d0e9` weighted contact point `P` and center-to-center normal (`A -> B`).
    let r_a_diag = (hw_a * hw_a + hl_a * hl_a).sqrt();
    let r_b_diag = (hw_b * hw_b + hl_b * hl_b).sqrt();
    let contact_pt = (other_pos * r_a_diag + player.pos * r_b_diag) / (r_a_diag + r_b_diag).max(1e-3);
    let r_a = contact_pt - player.pos;
    let r_b = contact_pt - other_pos;

    let mut diff_ab = other_pos - player.pos;
    if diff_ab.z.abs() < 0.6 {
        diff_ab.z = 0.0;
    }
    let n_lin = if diff_ab.length_squared() > 1e-4 {
        diff_ab.normalize()
    } else {
        -sat_n
    };

    // World-space contact velocities: `v = vel + (R * ang_vel_local) x r`.
    let w_a_world = player.rot * player.ang_vel;
    let w_b_world = other_rot * other_ang_vel;
    let v_a = player.vel + w_a_world.cross(r_a);
    let v_b = other_vel + w_b_world.cross(r_b);
    let v_rel = v_a - v_b;
    let v_approach = v_rel.dot(n_lin);

    // Exact `0x67cd00` triggers whenever `v_approach > 0.0` (no deadzone!).
    // When two karts squeeze slowly side-by-side (`pen > 0.04` and `-1.0 < v_approach <= 0.0`),
    // impart a modest elastic separation bounce so karts visibly pop apart instead of grinding/gluing.
    let v_lin_eff = if v_approach > 0.0 {
        let min_sep_kick = if pen > 0.06 { (pen * 4.5).min(2.2) } else { 0.0 };
        v_approach.max(min_sep_kick)
    } else if pen > 0.04 && v_approach > -1.0 {
        (pen * 4.5).clamp(0.45, 2.0)
    } else {
        return KartBumpResult {
            collided: true,
            applied_impulse: false,
            other_sep,
            other_dv: Vec3::ZERO,
            other_d_omega: Vec3::ZERO,
            impact_speed: 0.0,
        };
    };

    let m_a = player.spec.mass.max(50.0);
    let m_b = other_mass.max(50.0);
    let inv_m_sum = 1.0 / m_a + 1.0 / m_b;

    // Exact linear impulse (`j_lin < 0`, pushes A along `-n_lin` and B along `+n_lin`).
    let j_lin = -(1.0 + RESTITUTION) * v_lin_eff / inv_m_sum;

    // Exact angular normal (`0x67cd00`: align to `v_rel` if `|v_rel|^2 >= 6.25`, else `n_lin`).
    let v_rel_sq = v_rel.length_squared();
    let n_ang = if v_rel_sq >= VEL_ALIGN_SQ_THRESH {
        v_rel / v_rel_sq.sqrt()
    } else {
        n_lin
    };

    // World-space inverse inertia tensors (`R * diag(I_inv) * R^T`).
    let inv_i_a = if player.inv_inertia.length_squared() > 1e-8 {
        player.inv_inertia
    } else {
        Vec3::splat(12.0 / m_a)
    };
    let inv_i_b = Vec3::splat(12.0 / m_b);
    let i_a_world = player.rot * Mat3::from_diagonal(inv_i_a) * player.rot.transpose();
    let i_b_world = other_rot * Mat3::from_diagonal(inv_i_b) * other_rot.transpose();

    let ra_x_n = r_a.cross(n_ang);
    let rb_x_n = r_b.cross(n_ang);
    let denom_ang =
        inv_m_sum + ra_x_n.dot(i_a_world * ra_x_n) + rb_x_n.dot(i_b_world * rb_x_n);
    let v_ang_eff = v_rel.dot(n_ang).max(0.0);
    let j_ang = -(1.0 + RESTITUTION) * v_ang_eff / denom_ang.max(1e-4);

    let ping_scale = high_ping_collision_scale(peer_ping_ms);

    let mut dv_a = (n_lin * (j_lin / m_a) * ping_scale).clamp_length_max(18.0);
    dv_a.z = dv_a.z.clamp(-2.0, 2.0);
    let mut dv_b = (-n_lin * (j_lin / m_b) * ping_scale).clamp_length_max(18.0);
    dv_b.z = dv_b.z.clamp(-2.0, 2.0);

    let d_omega_a_world = (i_a_world * r_a.cross(n_ang * j_ang)) * (ANG_IMPULSE_SCALE * ping_scale);
    let d_omega_a_raw = player.rot.transpose() * d_omega_a_world;
    let d_omega_a = Vec3::new(
        (d_omega_a_raw.x * 0.25).clamp(-0.6, 0.6),
        (d_omega_a_raw.y * 0.25).clamp(-0.6, 0.6),
        d_omega_a_raw.z.clamp(-2.2, 2.2),
    );

    let d_omega_b_world = (i_b_world * r_b.cross(-n_ang * j_ang)) * (ANG_IMPULSE_SCALE * ping_scale);
    let d_omega_b_raw = other_rot.transpose() * d_omega_b_world;
    let d_omega_b = Vec3::new(
        (d_omega_b_raw.x * 0.25).clamp(-0.6, 0.6),
        (d_omega_b_raw.y * 0.25).clamp(-0.6, 0.6),
        d_omega_b_raw.z.clamp(-2.2, 2.2),
    );

    player.vel += dv_a;
    player.ang_vel += d_omega_a;

    // Exact `0x67cd00` (`in_ECX + 0x70c = 0`): disarm pending mini-boost without wiping N2O gauge!
    let impact_speed = (j_lin.abs() / m_a) * ping_scale;
    player.mini_boost_armed = false;

    if impact_speed > 1.2 && (*last_bump_sfx_ms == 0 || now_ms.saturating_sub(*last_bump_sfx_ms) > 220) {
        *last_bump_sfx_ms = now_ms.max(1);
        events.push(RaceEvent::KartBump {
            racer_idx: 0,
            impact_speed,
        });
    }

    KartBumpResult {
        collided: true,
        applied_impulse: true,
        other_sep,
        other_dv: dv_b,
        other_d_omega: d_omega_b,
        impact_speed,
    }
}

fn quat_from_start_pose(start: &StartPose) -> Quat {
    let fwd = start.forward.normalize_or(Vec3::Y);
    let up = start.up.normalize_or(Vec3::Z);
    let left_geo = if start.right.length_squared() >= 0.5 {
        -start.right.normalize()
    } else {
        up.cross(fwd).normalize_or(Vec3::NEG_X)
    };
    let mut rot = Mat3::from_cols(left_geo, -fwd, up);
    if rot.determinant() <= 0.0 {
        rot = Mat3::IDENTITY;
    }
    Quat::from_mat3(&rot)
}

fn boost_kind_from_u8(v: u8) -> BoostKind {
    match v {
        1 => BoostKind::Normal,
        2 => BoostKind::Team,
        3 => BoostKind::Mini,
        4 => BoostKind::Animal,
        5 => BoostKind::BoostPad,
        6 => BoostKind::JumpPad,
        7 => BoostKind::Start,
        9 => BoostKind::DirectionalJump,
        10 => BoostKind::MovingZone,
        11 => BoostKind::TwistJump,
        _ => BoostKind::None,
    }
}

fn precompute_section_min_road_z(course: &CourseGraph, track: &TrackCollisionWorld) -> Vec<f32> {
    let mut out = Vec::with_capacity(course.sections.len());
    // Probe from `+1.4m` first (strictly underneath low tunnel ceilings!) before falling back to `+4.0m`
    // so tunnel roofs never corrupt a section's floor height.
    let probe_road_z = |p: Vec3| -> Option<f32> {
        for z_off in [1.4f32, 4.0f32] {
            if let Some(h) = track.raycast_track(
                Vec3::new(p.x, p.y, p.z + z_off),
                Vec3::new(0.0, 0.0, -(18.0 + z_off)),
                false,
            ) && h.surface != SurfaceKind::Reset
                && h.normal.z >= 0.65
                && h.point.z <= p.z + z_off
                && h.point.z >= p.z - 18.0
            {
                return Some(h.point.z);
            }
        }
        None
    };
    for sec in &course.sections {
        let mut min_z = f32::INFINITY;
        for i in 0..sec.waypoints.len() {
            let p = sec.waypoints[i];
            if let Some(z) = probe_road_z(p) {
                min_z = min_z.min(z);
            }
            if i + 1 < sec.waypoints.len() {
                let mid = 0.5 * (p + sec.waypoints[i + 1]);
                if let Some(z) = probe_road_z(mid) {
                    min_z = min_z.min(z);
                }
            }
        }
        out.push(min_z);
    }
    // Fill any pure mid-air gap section from its closest valid neighbor so fallback is always finite.
    if out.iter().any(|z| !z.is_finite()) {
        for pass in 0..4 {
            let _ = pass;
            for i in 0..out.len() {
                if out[i].is_finite() {
                    continue;
                }
                let mut nz = f32::INFINITY;
                for &p in &course.sections[i].prevs {
                    if p < out.len() && out[p].is_finite() {
                        nz = nz.min(out[p]);
                    }
                }
                for &nx in &course.sections[i].nexts {
                    if nx < out.len() && out[nx].is_finite() {
                        nz = nz.min(out[nx]);
                    }
                }
                if nz.is_finite() {
                    out[i] = nz;
                }
            }
        }
        for (i, z) in out.iter_mut().enumerate() {
            if !z.is_finite() {
                *z = course.sections[i]
                    .waypoints
                    .iter()
                    .map(|w| w.z)
                    .fold(f32::INFINITY, f32::min);
                if !z.is_finite() {
                    *z = track.bounds_min.z;
                }
            }
        }
    }
    out
}

#[inline]
fn flatten_dir(dir: Vec3, fallback: Vec3) -> Vec3 {
    let d = Vec3::new(dir.x, dir.y, 0.0);
    if d.length_squared() > 1e-4 {
        return d.normalize();
    }
    let f = Vec3::new(fallback.x, fallback.y, 0.0);
    if f.length_squared() > 1e-4 {
        f.normalize()
    } else {
        Vec3::Y
    }
}

fn try_validated_offsets(
    track: &TrackCollisionWorld,
    pt: Vec3,
    dir: Vec3,
    strict_footprint: bool,
) -> Option<Vec3> {
    if let Some(gp) = validate_respawn_spot(track, pt, dir, strict_footprint) {
        return Some(gp);
    }
    let right = Vec3::new(dir.y, -dir.x, 0.0).normalize_or_zero();
    if right.length_squared() > 0.5 {
        for lat in [-2.0f32, 2.0, -3.5, 3.5] {
            if let Some(gp) = validate_respawn_spot(track, pt + right * lat, dir, strict_footprint) {
                return Some(gp);
            }
        }
    }
    None
}

/// Validates that `pt` sits directly over safe, flat, non-`Reset`, non-jump-pad drivable road at
/// the course deck elevation (not a void gap, not a `"리셋"` floor, not a canyon 20m below).
/// When `strict_footprint` is true, also confirms solid road under the kart's left/right tires and
/// `2.5m` ahead so respawning never teeters on a broken bridge lip!
fn validate_respawn_spot(
    track: &TrackCollisionWorld,
    pt: Vec3,
    dir: Vec3,
    strict_footprint: bool,
) -> Option<Vec3> {
    // Probe from `+1.4m` first so respawning inside low-ceiling tunnels never snaps onto the roof,
    // falling back to `+3.5m` for uneven outdoor hills.
    let hit = track
        .raycast_track(
            Vec3::new(pt.x, pt.y, pt.z + 1.4),
            Vec3::new(0.0, 0.0, -12.4),
            false,
        )
        .filter(|h| h.normal.z >= 0.72)
        .or_else(|| {
            track.raycast_track(
                Vec3::new(pt.x, pt.y, pt.z + 3.5),
                Vec3::new(0.0, 0.0, -14.5),
                false,
            )
        })?;
    if hit.surface == SurfaceKind::Reset
        || matches!(
            hit.surface,
            SurfaceKind::JumpPad { .. } | SurfaceKind::DirectionalJump { .. }
        )
        || hit.normal.z < 0.72
        || hit.point.z > pt.z + 3.5
        || hit.point.z < pt.z - 11.0
    {
        return None;
    }

    if !strict_footprint {
        return Some(hit.point);
    }

    let fwd = flatten_dir(dir, Vec3::Y);
    let right = Vec3::new(fwd.y, -fwd.x, 0.0).normalize_or_zero();
    let probes = [
        hit.point - right * 0.95,
        hit.point + right * 0.95,
        hit.point + fwd * 2.5,
        hit.point - fwd * 1.2,
    ];
    for pr in probes {
        let ph = track.raycast_track(
            Vec3::new(pr.x, pr.y, hit.point.z + 2.5),
            Vec3::new(0.0, 0.0, -5.0),
            false,
        )?;
        if ph.surface == SurfaceKind::Reset
            || matches!(
                ph.surface,
                SurfaceKind::JumpPad { .. } | SurfaceKind::DirectionalJump { .. }
            )
            || ph.normal.z < 0.68
            || (ph.point.z - hit.point.z).abs() > 1.8
        {
            return None;
        }
    }
    // Reject respawn spots sitting directly underneath an overhead `Reset` plane (e.g. `village_I01`
    // underpass beneath `Plane03@s0` jump-pit reset plane) or directly facing a solid wall/building!
    if let Some(ceil) = track.raycast_track(
        hit.point + Vec3::Z * 0.5,
        Vec3::new(0.0, 0.0, 22.0),
        false,
    ) {
        if ceil.surface == SurfaceKind::Reset {
            return None;
        }
    }
    let mut wall_scratch = Vec::new();
    if track
        .raycast_lateral_wall_dist(hit.point + Vec3::Z * 0.65, fwd, 5.5, &mut wall_scratch)
        .is_some()
    {
        return None;
    }
    Some(hit.point)
}

#[cfg(test)]
mod collision_tests {
    use super::*;

    #[test]
    fn obb2d_matches_rectangular_kart_footprint() {
        let right = Vec3::X;
        let fwd = Vec3::Y;
        let hw = 0.70;
        let hl = 1.05;

        // Side-by-side at 1.65m (> 2 * 0.70 = 1.40m): must NOT collide in thin air!
        assert!(
            obb2d_overlap(
                Vec3::new(0.0, 0.0, 0.0), right, fwd, hw, hl,
                Vec3::new(1.65, 0.0, 0.0), right, fwd, hw, hl,
            ).is_none()
        );

        // Side-by-side at 1.25m (< 1.40m): must collide with X normal and 0.15m penetration.
        let (n, pen) = obb2d_overlap(
            Vec3::new(1.25, 0.0, 0.0), right, fwd, hw, hl,
            Vec3::new(0.0, 0.0, 0.0), right, fwd, hw, hl,
        ).expect("expected side-by-side OBB overlap");
        assert!(n.x > 0.99 && n.y.abs() < 1e-3, "unexpected normal {n:?}");
        assert!((pen - 0.15).abs() < 1e-3, "unexpected pen {pen}");

        // Nose-to-tail at 1.90m (< 2 * 1.05 = 2.10m): must collide cleanly at bumper!
        let (n2, pen2) = obb2d_overlap(
            Vec3::new(0.0, 1.90, 0.0), right, fwd, hw, hl,
            Vec3::new(0.0, 0.0, 0.0), right, fwd, hw, hl,
        ).expect("expected nose-to-tail OBB overlap");
        assert!(n2.y > 0.99 && n2.x.abs() < 1e-3, "unexpected normal {n2:?}");
        assert!((pen2 - 0.20).abs() < 1e-3, "unexpected pen {pen2}");
    }
}
