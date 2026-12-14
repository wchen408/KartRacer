//! Unified Mission Rules Engine for Story Mode (`故事模式`) and Driver License (`驾照考试`).
//!
//! Keeps standard Speed / Item / Time Attack / Multiplayer behavior 100% untouched when
//! `RaceWorld.mission` is `None`. When active, drives authentic KartRider mission rules:
//! - `DrivePractice` / `TimeAttack`: countdown timer, optional untimed novice practice
//! - `CheckPoint`: countdown timer with per-gate bonus refills (`checkPoint.bml`)
//! - `Delivery`: timed delivery with strict wall-collision budget (`collision` attribute)
//! - `RivalDuel` / `KnockOut`: beat named AI rivals / Shadow bosses in Speed or Item duels
//! - `Escape`: stay ahead of a pursuing rival (`startOffset`, `distance`)
//! - `Tracing`: stay within `distance` m of a fleeing rival (or catch/overtake them)
//! - `ItemSkill`: Driver License item/skill drills (item pickup, preloaded booster, rocket
//!   targets, waterbomb targets, shield block, magnet boost, slot changer, devil steering,
//!   waterbomb escape, drift practice, flag capture, boss chase, team EMP/item drills)

use std::fmt::Write as _;

use kr_store::{escape_json, json_i64, json_str, json_u32_array};

use crate::items::ItemKind;
use crate::stage::TeamId;

/// High-level mission archetype driving objective logic and HUD display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissionKind {
    DrivePractice,
    TimeAttack,
    CheckPoint,
    Delivery,
    RivalDuel,
    Escape,
    Tracing,
    KnockOut,
    ItemSkill,
}

impl MissionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DrivePractice => "drive_practice",
            Self::TimeAttack => "time_attack",
            Self::CheckPoint => "checkpoint",
            Self::Delivery => "delivery",
            Self::RivalDuel => "rival_duel",
            Self::Escape => "escape",
            Self::Tracing => "tracing",
            Self::KnockOut => "knockout",
            Self::ItemSkill => "item_skill",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "drive_practice" | "practice" => Self::DrivePractice,
            "checkpoint" => Self::CheckPoint,
            "delivery" => Self::Delivery,
            "rival_duel" | "shadow" | "aikart" | "duel" => Self::RivalDuel,
            "escape" => Self::Escape,
            "tracing" | "chase" => Self::Tracing,
            "knockout" => Self::KnockOut,
            "item_skill" | "item" => Self::ItemSkill,
            _ => Self::TimeAttack,
        }
    }

    pub fn label_cn(self) -> &'static str {
        match self {
            Self::DrivePractice => "驾驶练习",
            Self::TimeAttack => "计时挑战",
            Self::CheckPoint => "检查点竞速",
            Self::Delivery => "无损护送",
            Self::RivalDuel => "车手对决",
            Self::Escape => "极速逃脱",
            Self::Tracing => "紧密追踪",
            Self::KnockOut => "淘汰赛",
            Self::ItemSkill => "专项技能",
        }
    }
}

/// Named AI opponent or target dummy participating in a Story or License mission.
#[derive(Debug, Clone, PartialEq)]
pub struct MissionRivalSpec {
    pub name: String,
    pub char_name: String,
    pub kart_id: i16,
    /// Calibrated AI difficulty points (`10..=260`); `0` for stationary target dummies.
    pub difficulty_pt: u32,
    pub team: TeamId,
    /// Positive = starts ahead of player along spline (meters); negative = starts behind.
    pub start_lead_m: f32,
    /// True for license target dummies (`target0..target4`, `iron`, `target_brodi`).
    pub is_target_dummy: bool,
    /// Optional explicit world position override (e.g. from `ToDummy` target).
    pub dummy_name: Option<String>,
    /// Explicit AI cruise speed (m/s) from the original challenge data: the per-rival speed vector
    /// that `ChallengeItemStage` pushes (`0x738600`, e.g. 0x33 → 52.0). When `None`, the
    /// `difficulty_pt` mapping is used.
    pub explicit_speed_ms: Option<f32>,
}

impl Default for MissionRivalSpec {
    fn default() -> Self {
        Self {
            name: "Rival".into(),
            char_name: "bazzi".into(),
            kart_id: 1,
            difficulty_pt: 85,
            team: TeamId::Blue,
            start_lead_m: 0.0,
            is_target_dummy: false,
            dummy_name: None,
            explicit_speed_ms: None,
        }
    }
}

/// Complete launch specification for a Story episode or Driver License exam.
#[derive(Debug, Clone, PartialEq)]
pub struct MissionConfig {
    /// `"license"` or `"story"`.
    pub source_kind: String,
    /// License exam ID (`"0x00"`..`"0x46"`) or Story key (`"chapter1:1"`).
    pub mission_id: String,
    pub chapter_id: u8,
    pub step_id: u8,
    pub tier: u8,
    pub title: String,
    pub subtitle: String,
    pub objective_text: String,
    pub kind: MissionKind,
    pub track_id: String,
    pub laps: i32,
    /// `"speed"` | `"item"` | `"time"`.
    pub game_type: String,
    /// `0` = Rookie, `1` = L3/Normal, `2` = L2/Fast, `3` = L1/Fastest.
    pub speed_type: u8,
    /// `0` means untimed (no fail countdown).
    pub time_limit_ms: u32,
    /// Per-checkpoint bonus ms (`checkPoint.bml` `timeValue`).
    pub checkpoint_bonuses_ms: Vec<u32>,
    /// Optional fallback arch positions as loop fractions (`0..=1`). Normally left empty: the arches
    /// are read from the track geometry (`CourseGraph::collect_arch_gates`) and these fractions are
    /// only used to synthesize arches on tracks that have none placed.
    pub gate_progress: Vec<f32>,
    /// Number of arches the rider must drive through, in order. `0` = no gate requirement.
    pub gate_count: u8,
    /// The 3D guide arrow points at the next arch while fewer than this many arches have been
    /// dealt with (`challenge.xml` `disappearArrowIdx`); `0` = no guide arrow.
    pub arrow_gate_limit: u8,
    /// Maximum allowed wall collisions for `Delivery` (`0` = no collision cap unless Delivery).
    pub max_collisions: u32,
    /// Chase/escape gap threshold in meters (`Tracing` / `Escape`).
    pub distance_m: f32,
    /// Start offset in ms from BML (`<0` rival behind, `>0` rival ahead).
    pub start_offset_ms: i32,
    /// Optional fixed kart ID from mission BML (`isFixedKart`).
    pub fixed_kart_id: Option<i16>,
    pub fixed_kart_folder: Option<String>,
    /// Preloaded item slots (`itemslot0` / `itemslot1`).
    pub itemslot0: Option<String>,
    pub itemslot1: Option<String>,
    /// Restricted item cube drop pool (`cubeItem` / `item`).
    pub cube_items: Vec<String>,
    pub item_slot_cnt: u8,
    /// Required hits on targets/bosses for target drills (`0` = not required).
    pub target_hits_needed: u8,
    pub target_name: Option<String>,
    /// Special interactive drill script: `""`, `"shield_block"`, `"devil_run"`,
    /// `"waterbomb_escape"`, `"slot_changer"`, `"flag_run"`, `"chase_boss"`,
    /// `"item_pickup"`, `"drift_practice"`.
    pub special_drill: String,
    pub wrong_way_off: bool,
    pub hide_minimap: bool,
    pub rivals: Vec<MissionRivalSpec>,
}

impl Default for MissionConfig {
    fn default() -> Self {
        Self {
            source_kind: "license".into(),
            mission_id: "0x00".into(),
            chapter_id: 0,
            step_id: 0,
            tier: 1,
            title: "新手驾驶练习".into(),
            subtitle: "新手驾照".into(),
            objective_text: "驾驶赛车驶过终点线".into(),
            kind: MissionKind::DrivePractice,
            track_id: "village_C005".into(),
            laps: 1,
            game_type: "time".into(),
            speed_type: 1,
            time_limit_ms: 0,
            checkpoint_bonuses_ms: Vec::new(),
            gate_progress: Vec::new(),
            gate_count: 0,
            arrow_gate_limit: 0,
            max_collisions: 0,
            distance_m: 25.0,
            start_offset_ms: 0,
            fixed_kart_id: None,
            fixed_kart_folder: None,
            itemslot0: None,
            itemslot1: None,
            cube_items: Vec::new(),
            item_slot_cnt: 2,
            target_hits_needed: 0,
            target_name: None,
            special_drill: String::new(),
            wrong_way_off: false,
            hide_minimap: false,
            rivals: Vec::new(),
        }
    }
}

impl MissionConfig {
    pub fn parsed_itemslot0(&self) -> Option<ItemKind> {
        self.itemslot0
            .as_deref()
            .and_then(ItemKind::from_bml_name)
    }

    pub fn parsed_itemslot1(&self) -> Option<ItemKind> {
        self.itemslot1
            .as_deref()
            .and_then(ItemKind::from_bml_name)
    }

    pub fn parsed_cube_items(&self) -> Vec<ItemKind> {
        self.cube_items
            .iter()
            .filter_map(|s| ItemKind::from_bml_name(s))
            .collect()
    }

    /// Compact JSON representation sent to WebAssembly (`kr-web`) and UI.
    pub fn to_json(&self) -> String {
        let mut s = String::with_capacity(512);
        s.push('{');
        let _ = write!(
            s,
            "\"sourceKind\":\"{}\",\"missionId\":\"{}\",\"chapterId\":{},\"stepId\":{},\"tier\":{},",
            escape_json(&self.source_kind),
            escape_json(&self.mission_id),
            self.chapter_id,
            self.step_id,
            self.tier
        );
        let _ = write!(
            s,
            "\"title\":\"{}\",\"subtitle\":\"{}\",\"objectiveText\":\"{}\",\"kind\":\"{}\",",
            escape_json(&self.title),
            escape_json(&self.subtitle),
            escape_json(&self.objective_text),
            self.kind.as_str()
        );
        let _ = write!(
            s,
            "\"trackId\":\"{}\",\"laps\":{},\"gameType\":\"{}\",\"speedType\":{},\"timeLimitMs\":{},",
            escape_json(&self.track_id),
            self.laps,
            escape_json(&self.game_type),
            self.speed_type,
            self.time_limit_ms
        );
        s.push_str("\"checkpointBonusesMs\":[");
        for (i, b) in self.checkpoint_bonuses_ms.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(s, "{b}");
        }
        s.push_str("],");
        s.push_str("\"gateProgress\":[");
        for (i, g) in self.gate_progress.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(s, "{g:.4}");
        }
        s.push_str("],");
        let _ = write!(s, "\"gateCount\":{},", self.gate_count);
        let _ = write!(s, "\"arrowGateLimit\":{},", self.arrow_gate_limit);
        let _ = write!(
            s,
            "\"maxCollisions\":{},\"distanceM\":{:.1},\"startOffsetMs\":{},",
            self.max_collisions, self.distance_m, self.start_offset_ms
        );
        if let Some(k) = self.fixed_kart_id {
            let _ = write!(s, "\"fixedKartId\":{k},");
        }
        if let Some(ref kf) = self.fixed_kart_folder {
            let _ = write!(s, "\"fixedKartFolder\":\"{}\",", escape_json(kf));
        }
        if let Some(ref i0) = self.itemslot0 {
            let _ = write!(s, "\"itemslot0\":\"{}\",", escape_json(i0));
        }
        if let Some(ref i1) = self.itemslot1 {
            let _ = write!(s, "\"itemslot1\":\"{}\",", escape_json(i1));
        }
        s.push_str("\"cubeItems\":[");
        for (i, ci) in self.cube_items.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(s, "\"{}\"", escape_json(ci));
        }
        s.push_str("],");
        let _ = write!(
            s,
            "\"itemSlotCnt\":{},\"targetHitsNeeded\":{},\"specialDrill\":\"{}\",\"wrongWayOff\":{},\"hideMinimap\":{},",
            self.item_slot_cnt,
            self.target_hits_needed,
            escape_json(&self.special_drill),
            self.wrong_way_off,
            self.hide_minimap
        );
        if let Some(ref tn) = self.target_name {
            let _ = write!(s, "\"targetName\":\"{}\",", escape_json(tn));
        }
        s.push_str("\"rivals\":[");
        for (i, r) in self.rivals.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(
                s,
                "{{\"name\":\"{}\",\"charName\":\"{}\",\"kartId\":{},\"difficultyPt\":{},\"team\":{},\"startLeadM\":{:.1},\"isTargetDummy\":{}",
                escape_json(&r.name),
                escape_json(&r.char_name),
                r.kart_id,
                r.difficulty_pt,
                r.team.as_u8(),
                r.start_lead_m,
                r.is_target_dummy
            );
            if let Some(ref dn) = r.dummy_name {
                let _ = write!(s, ",\"dummyName\":\"{}\"", escape_json(dn));
            }
            s.push('}');
        }
        s.push_str("]}");
        s
    }

    /// Parse a `MissionConfig` produced by [`Self::to_json`] (used by `kr-web` WASM entry points).
    pub fn from_json(json: &str) -> Result<Self, String> {
        let track_id = json_str(json, "trackId")
            .ok_or_else(|| "mission json missing trackId".to_string())?;
        let mut cfg = Self {
            source_kind: json_str(json, "sourceKind").unwrap_or_else(|| "license".into()),
            mission_id: json_str(json, "missionId").unwrap_or_default(),
            chapter_id: json_i64(json, "chapterId").unwrap_or(0).clamp(0, 255) as u8,
            step_id: json_i64(json, "stepId").unwrap_or(0).clamp(0, 255) as u8,
            tier: json_i64(json, "tier").unwrap_or(0).clamp(0, 255) as u8,
            title: json_str(json, "title").unwrap_or_default(),
            subtitle: json_str(json, "subtitle").unwrap_or_default(),
            objective_text: json_str(json, "objectiveText").unwrap_or_default(),
            kind: json_str(json, "kind")
                .map(|s| MissionKind::from_str(&s))
                .unwrap_or(MissionKind::TimeAttack),
            track_id,
            laps: json_i64(json, "laps").unwrap_or(1).clamp(1, 9) as i32,
            game_type: json_str(json, "gameType").unwrap_or_else(|| "time".into()),
            speed_type: json_i64(json, "speedType").unwrap_or(1).clamp(0, 3) as u8,
            time_limit_ms: json_i64(json, "timeLimitMs").unwrap_or(0).max(0) as u32,
            checkpoint_bonuses_ms: json_u32_array(json, "checkpointBonusesMs"),
            gate_progress: parse_json_f32_array(json, "gateProgress"),
            gate_count: json_i64(json, "gateCount").unwrap_or(0).clamp(0, 255) as u8,
            arrow_gate_limit: json_i64(json, "arrowGateLimit").unwrap_or(0).clamp(0, 255) as u8,
            max_collisions: json_i64(json, "maxCollisions").unwrap_or(0).max(0) as u32,
            distance_m: parse_json_f32(json, "distanceM").unwrap_or(25.0),
            start_offset_ms: json_i64(json, "startOffsetMs").unwrap_or(0) as i32,
            fixed_kart_id: json_i64(json, "fixedKartId").map(|v| v as i16),
            fixed_kart_folder: json_str(json, "fixedKartFolder"),
            itemslot0: json_str(json, "itemslot0"),
            itemslot1: json_str(json, "itemslot1"),
            cube_items: parse_json_str_array(json, "cubeItems"),
            item_slot_cnt: json_i64(json, "itemSlotCnt").unwrap_or(2).clamp(1, 2) as u8,
            target_hits_needed: json_i64(json, "targetHitsNeeded").unwrap_or(0).clamp(0, 20) as u8,
            target_name: json_str(json, "targetName"),
            special_drill: json_str(json, "specialDrill").unwrap_or_default(),
            wrong_way_off: parse_json_bool(json, "wrongWayOff").unwrap_or(false),
            hide_minimap: parse_json_bool(json, "hideMinimap").unwrap_or(false),
            rivals: parse_rivals_array(json),
        };
        if cfg.laps < 1 {
            cfg.laps = 1;
        }
        Ok(cfg)
    }
}

/// Live outcome state for an active Story or License mission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MissionOutcome {
    Active,
    Passed,
    Failed(String),
}

impl MissionOutcome {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Passed => "passed",
            Self::Failed(_) => "failed",
        }
    }

    pub fn fail_reason(&self) -> &str {
        match self {
            Self::Failed(r) => r.as_str(),
            _ => "",
        }
    }
}

/// Runtime state tracked inside `RaceWorld` while a Story or License mission is running.
#[derive(Debug, Clone)]
pub struct ActiveMission {
    pub config: MissionConfig,
    pub outcome: MissionOutcome,
    pub elapsed_ms: u32,
    pub time_remaining_ms: Option<u32>,
    pub last_countdown_sec: u8,
    pub collisions: u32,
    pub last_collision_ms: u32,
    pub target_hits: u8,
    pub items_picked_up: u8,
    pub items_used: u8,
    pub booster_used: bool,
    pub drift_boost_used: bool,
    pub slot_swapped: bool,
    pub magnet_hits: u8,
    pub shield_blocked: bool,
    pub coins_collected: u16,
    pub coins_total: u16,
    pub coins_required: u16,
    pub flag_picked_up: bool,
    pub flag_delivered: bool,
    pub aim_active: bool,
    pub aim_item_name: &'static str,
    pub aim_lock_state: u8,
    pub incoming_alert: bool,
    pub drift_time_ms: u32,
    pub checkpoint_idx: usize,
    pub checkpoint_thresholds_m: Vec<f32>,
    /// Index of the next arch the rider must drive through (passed + missed so far).
    pub gate_idx: usize,
    /// Gate thresholds in meters along the primary loop, ascending.
    pub gate_thresholds_m: Vec<f32>,
    /// True once every arch has been driven through in order with none missed.
    pub gates_cleared: bool,
    /// True once any arch was skipped; the exam then fails at the finish.
    pub gate_missed: bool,
    /// How many arches were skipped.
    pub gates_missed_count: usize,
    pub last_bonus_ms: u32,
    pub last_bonus_at_ms: u32,
    pub rival_gap_m: Option<f32>,
    pub gap_violation_ms: u32,
    pub special_trigger_stage: u8,
    pub hint_banner: Option<String>,
    pub hint_until_ms: u32,
    pub mission_start_emitted: bool,
    pub finish_time_ms: Option<u32>,
}

impl ActiveMission {
    pub fn new(config: MissionConfig, total_race_distance_m: f32) -> Self {
        Self::new_with_coins(config, total_race_distance_m, 0)
    }

    pub fn new_with_coins(
        config: MissionConfig,
        total_race_distance_m: f32,
        coins_total: u16,
    ) -> Self {
        let initial_rem = if config.time_limit_ms > 0 {
            Some(config.time_limit_ms)
        } else {
            None
        };
        let mut checkpoint_thresholds_m = Vec::new();
        if config.kind == MissionKind::CheckPoint && !config.checkpoint_bonuses_ms.is_empty() {
            let n = config.checkpoint_bonuses_ms.len();
            let span = total_race_distance_m.max(400.0);
            for i in 0..n {
                let frac = (i as f32 + 1.0) / (n as f32 + 1.0);
                checkpoint_thresholds_m.push(span * frac);
            }
        }
        let coins_required = if config.special_drill == "lucci_coins" && coins_total > 0 {
            // Require collecting at least 20 of the 50 loop coins on `village_C101` (`0x05`)
            // (proportional if a custom track has fewer coins) so finishing with 0 coins fails!
            (coins_total * 2 / 5).max(1).min(coins_total)
        } else {
            0
        };
        // Provisional gate distances from fallback fractions; `RaceWorld` replaces them with the
        // arches found in the track geometry (`set_gate_distances`).
        let mut gate_thresholds_m: Vec<f32> = Vec::new();
        if config.gate_count > 0 && !config.gate_progress.is_empty() {
            let span = total_race_distance_m.max(400.0);
            let n = (config.gate_count as usize).min(config.gate_progress.len());
            for i in 0..n {
                let frac = config.gate_progress[i].clamp(0.0, 1.0);
                gate_thresholds_m.push(span * frac);
            }
        }
        Self {
            config,
            outcome: MissionOutcome::Active,
            elapsed_ms: 0,
            time_remaining_ms: initial_rem,
            last_countdown_sec: 11,
            collisions: 0,
            last_collision_ms: 0,
            target_hits: 0,
            items_picked_up: 0,
            items_used: 0,
            booster_used: false,
            drift_boost_used: false,
            slot_swapped: false,
            magnet_hits: 0,
            shield_blocked: false,
            coins_collected: 0,
            coins_total,
            coins_required,
            flag_picked_up: false,
            flag_delivered: false,
            aim_active: false,
            aim_item_name: "",
            aim_lock_state: 0,
            incoming_alert: false,
            drift_time_ms: 0,
            checkpoint_idx: 0,
            checkpoint_thresholds_m,
            gate_idx: 0,
            gate_thresholds_m,
            gates_cleared: false,
            gate_missed: false,
            gates_missed_count: 0,
            last_bonus_ms: 0,
            last_bonus_at_ms: 0,
            rival_gap_m: None,
            gap_violation_ms: 0,
            special_trigger_stage: 0,
            hint_banner: None,
            hint_until_ms: 0,
            mission_start_emitted: false,
            finish_time_ms: None,
        }
    }

    pub fn set_hint(&mut self, text: impl Into<String>, duration_ms: u32) {
        self.hint_banner = Some(text.into());
        self.hint_until_ms = self.elapsed_ms.saturating_add(duration_ms);
    }

    /// True when this mission enforces an ordered arch/gate sequence.
    #[inline]
    pub fn has_gates(&self) -> bool {
        !self.gate_thresholds_m.is_empty()
    }

    /// Replaces the gate list with the arches actually placed on the track (`dist_m` along the loop,
    /// ascending). Resets gate progress.
    pub fn set_gate_distances(&mut self, dists_m: Vec<f32>) {
        self.gate_thresholds_m = dists_m;
        self.gate_idx = 0;
        self.gates_cleared = false;
        self.gate_missed = false;
        self.gates_missed_count = 0;
    }

    /// The rider drove forward through the **next** arch: advance the ordered cursor.
    /// Returns `true` if a gate was newly passed.
    pub fn pass_next_gate(&mut self) -> bool {
        if !self.has_gates() || self.gate_idx >= self.gate_thresholds_m.len() {
            return false;
        }
        self.gate_idx += 1;
        self.gates_cleared = self.gate_idx >= self.gate_thresholds_m.len() && !self.gate_missed;
        true
    }

    /// The rider skipped the next arch (drove around it, or through a later one first): flag the
    /// miss and move the cursor past it so the HUD points at the following arch.
    /// A missed arch can never be made up, so the exam fails at the finish line.
    pub fn miss_next_gate(&mut self) {
        if !self.has_gates() || self.gate_idx >= self.gate_thresholds_m.len() {
            return;
        }
        self.gate_missed = true;
        self.gates_missed_count += 1;
        self.gate_idx += 1;
        self.gates_cleared = false;
    }

    /// Number of arches actually driven through (missed ones excluded).
    pub fn gates_passed(&self) -> usize {
        self.gate_idx.saturating_sub(self.gates_missed_count)
    }

    pub fn active_hint(&self) -> Option<&str> {
        if self.elapsed_ms <= self.hint_until_ms {
            self.hint_banner.as_deref()
        } else {
            None
        }
    }

    /// Serialize compact live HUD telemetry JSON for `kr-web` -> `web/app.js` HUD overlay.
    pub fn to_hud_json(&self) -> String {
        let mut s = String::with_capacity(384);
        s.push('{');
        let _ = write!(
            s,
            "\"active\":true,\"sourceKind\":\"{}\",\"missionId\":\"{}\",\"chapterId\":{},\"stepId\":{},\"tier\":{},",
            escape_json(&self.config.source_kind),
            escape_json(&self.config.mission_id),
            self.config.chapter_id,
            self.config.step_id,
            self.config.tier
        );
        let _ = write!(
            s,
            "\"title\":\"{}\",\"subtitle\":\"{}\",\"objectiveText\":\"{}\",\"kind\":\"{}\",\"kindLabel\":\"{}\",",
            escape_json(&self.config.title),
            escape_json(&self.config.subtitle),
            escape_json(&self.config.objective_text),
            self.config.kind.as_str(),
            self.config.kind.label_cn()
        );
        let _ = write!(s, "\"elapsedMs\":{},", self.elapsed_ms);
        match self.time_remaining_ms {
            Some(rem) => {
                let _ = write!(
                    s,
                    "\"timeRemainingMs\":{},\"lowTimeWarn\":{},",
                    rem,
                    rem <= 10_000
                );
            }
            None => {
                s.push_str("\"timeRemainingMs\":null,\"lowTimeWarn\":false,");
            }
        }
        let _ = write!(
            s,
            "\"timeLimitMs\":{},\"collisions\":{},\"maxCollisions\":{},\"targetHits\":{},\"targetsNeeded\":{},",
            self.config.time_limit_ms,
            self.collisions,
            self.config.max_collisions,
            self.target_hits,
            self.config.target_hits_needed
        );
        let _ = write!(
            s,
            "\"coinsCollected\":{},\"coinsTotal\":{},\"coinsRequired\":{},\"specialDrill\":\"{}\",\"itemsPickedUp\":{},\"itemsUsed\":{},\"shieldBlocked\":{},\"slotSwapped\":{},\"driftBoostUsed\":{},\"flagPickedUp\":{},\"aimActive\":{},\"aimItem\":\"{}\",\"aimLockState\":{},\"incomingAlert\":{},",
            self.coins_collected,
            self.coins_total,
            self.coins_required,
            escape_json(&self.config.special_drill),
            self.items_picked_up,
            self.items_used,
            self.shield_blocked,
            self.slot_swapped,
            self.drift_boost_used,
            self.flag_picked_up,
            self.aim_active,
            self.aim_item_name,
            self.aim_lock_state,
            self.incoming_alert
        );
        let _ = write!(
            s,
            "\"checkpointIdx\":{},\"checkpointsTotal\":{},\"lastBonusMs\":{},",
            self.checkpoint_idx,
            self.checkpoint_thresholds_m.len(),
            if self.elapsed_ms <= self.last_bonus_at_ms.saturating_add(2_000) {
                self.last_bonus_ms
            } else {
                0
            }
        );
        let _ = write!(
            s,
            "\"gateIdx\":{},\"gateTotal\":{},\"gatesCleared\":{},\"gateMissed\":{},",
            self.gate_idx,
            self.gate_thresholds_m.len(),
            self.gates_cleared,
            self.gate_missed
        );
        match self.rival_gap_m {
            Some(gap) => {
                let _ = write!(
                    s,
                    "\"rivalGapM\":{:.1},\"maxGapM\":{:.1},\"gapWarn\":{},",
                    gap,
                    self.config.distance_m,
                    self.gap_violation_ms > 0
                );
            }
            None => {
                let _ = write!(
                    s,
                    "\"rivalGapM\":null,\"maxGapM\":{:.1},\"gapWarn\":false,",
                    self.config.distance_m
                );
            }
        }
        if let Some(hint) = self.active_hint() {
            let _ = write!(s, "\"hintBanner\":\"{}\",", escape_json(hint));
        } else {
            s.push_str("\"hintBanner\":null,");
        }
        let _ = write!(
            s,
            "\"outcome\":\"{}\",\"failReason\":\"{}\",\"finishTimeMs\":{}",
            self.outcome.as_str(),
            escape_json(self.outcome.fail_reason()),
            self.finish_time_ms.unwrap_or(self.elapsed_ms)
        );
        s.push('}');
        s
    }
}

// ---------------------------------------------------------------------------
// Zero-dependency JSON micro-parsers (matching kr-store conventions)
// ---------------------------------------------------------------------------

fn parse_json_bool(json: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    let val = rest[colon + 1..].trim_start();
    if val.starts_with("true") {
        Some(true)
    } else if val.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn parse_json_f32(json: &str, key: &str) -> Option<f32> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    let val = rest[colon + 1..].trim_start();
    let end = val
        .find(|c: char| !matches!(c, '0'..='9' | '-' | '+' | '.' | 'e' | 'E'))
        .unwrap_or(val.len());
    val[..end].parse::<f32>().ok()
}

fn parse_json_f32_array(json: &str, key: &str) -> Vec<f32> {
    let needle = format!("\"{key}\"");
    let Some(pos) = json.find(&needle) else {
        return Vec::new();
    };
    let rest = &json[pos + needle.len()..];
    let Some(colon) = rest.find(':') else {
        return Vec::new();
    };
    let val = rest[colon + 1..].trim_start();
    let Some(open) = val.strip_prefix('[') else {
        return Vec::new();
    };
    let Some(close) = open.find(']') else {
        return Vec::new();
    };
    open[..close]
        .split(',')
        .filter_map(|s| s.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .collect()
}

fn parse_json_str_array(json: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\"");
    let Some(pos) = json.find(&needle) else {
        return Vec::new();
    };
    let rest = &json[pos + needle.len()..];
    let Some(colon) = rest.find(':') else {
        return Vec::new();
    };
    let val = rest[colon + 1..].trim_start();
    let Some(open) = val.strip_prefix('[') else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let bytes = open.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b']' {
            break;
        }
        if b == b'"' {
            i += 1;
            let mut s = String::new();
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 1;
                    s.push(bytes[i] as char);
                    i += 1;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    let ch = open[i..].chars().next().unwrap();
                    s.push(ch);
                    i += ch.len_utf8();
                }
            }
            out.push(s);
        } else {
            i += 1;
        }
    }
    out
}

fn parse_rivals_array(json: &str) -> Vec<MissionRivalSpec> {
    let Some(pos) = json.find("\"rivals\"") else {
        return Vec::new();
    };
    let rest = &json[pos + "\"rivals\"".len()..];
    let Some(colon) = rest.find(':') else {
        return Vec::new();
    };
    let val = rest[colon + 1..].trim_start();
    let Some(mut cur) = val.strip_prefix('[') else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while let Some(obj_start) = cur.find('{') {
        if let Some(arr_end) = cur.find(']') {
            if arr_end < obj_start {
                break;
            }
        }
        let body = &cur[obj_start..];
        let mut depth = 0i32;
        let mut in_str = false;
        let mut esc = false;
        let mut end_idx = None;
        for (idx, ch) in body.char_indices() {
            if in_str {
                if esc {
                    esc = false;
                } else if ch == '\\' {
                    esc = true;
                } else if ch == '"' {
                    in_str = false;
                }
            } else {
                match ch {
                    '"' => in_str = true,
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end_idx = Some(idx);
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        let Some(end) = end_idx else {
            break;
        };
        let obj = &body[..=end];
        out.push(MissionRivalSpec {
            name: json_str(obj, "name").unwrap_or_else(|| "Rival".into()),
            char_name: json_str(obj, "charName").unwrap_or_else(|| "bazzi".into()),
            kart_id: json_i64(obj, "kartId").unwrap_or(1) as i16,
            difficulty_pt: json_i64(obj, "difficultyPt").unwrap_or(85).max(0) as u32,
            team: TeamId::from_u8(json_i64(obj, "team").unwrap_or(1) as u8),
            start_lead_m: parse_json_f32(obj, "startLeadM").unwrap_or(0.0),
            is_target_dummy: parse_json_bool(obj, "isTargetDummy").unwrap_or(false),
            dummy_name: json_str(obj, "dummyName"),
            explicit_speed_ms: parse_json_f32(obj, "speedMs"),
        });
        cur = &body[end + 1..];
    }
    out
}

/// Maps numeric Story/Challenge BML `characterId` to playable VFS character folder
/// using `content/catalog/characters.json`.
pub fn char_name_from_bml_id(id: u32) -> &'static str {
    kr_store::character_catalog().bml_id_to_name(id)
}

/// Maps numeric Story/Challenge BML `kartId` to playable VFS kart folder
/// using `content/catalog/karts.json`.
pub fn kart_folder_from_bml_id(id: i16) -> Option<&'static str> {
    kr_store::kart_catalog_cfg().bml_folder(id)
}
