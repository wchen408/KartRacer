//! Decoded kart physical specifications matching `kart_specs_1001.bin`,
//! `SpeedTypeDelta` (`FUN_00414d60`), and `GoPlayKart::ApplySpec` (`FUN_00674f40`).
//!
//! Field offsets verified against `kartrider_unpacked.exe` disassembly (`0x674f40..0x6752b0`):
//! - `+0x08` -> `this+0x4b8`: `mass` (100.0)
//! - `+0x0c` -> `this+0x500`: `air_resist` (3.0)
//! - `+0x10` -> `this+0x50c`: `drag_factor` (0.67..0.75 + speed_delta)
//! - `+0x14` -> `this+0x4e8`: `forward_accel` (2160..2300 + speed_delta)
//! - `+0x18` -> `this+0x4f4`: `backward_accel` (1775..1835 + speed_delta)
//! - `+0x1c` -> `this+0x520`: `base_drive_drag` (2070 + speed_delta)
//! - `+0x20` -> `this+0x524`: `reverse_base_drag` (1415 + speed_delta)
//! - `+0x24` -> `this+0x518`: `base_steer_deg` (10.0 deg — read by `FUN_00681aa0`)
//! - `+0x28` -> `this+0x51c`: `steer_constraint` (22.25..25.25 + speed_delta — `exp(-|v/c|)`)
//! - `+0x2c` -> `this+0x558`: `front_grip` (5.0)
//! - `+0x30` -> `this+0x55c`: `rear_grip` (5.0)
//! - `+0x34` -> `this+0x528`: `drift_trigger_factor` (0.20)
//! - `+0x38` -> `this+0x52c`: `drift_trigger_time` (0.20 s)
//! - `+0x3c` -> `this+0x530`: `drift_slip_factor` (0.20 — multiplies both tire lateral forces in drift)
//! - `+0x40` -> `this+0x53c`: `drift_escape_force` (2600..4400 + speed_delta)
//! - `+0x44` -> `this+0x554`: `corner_draw_factor` (0.18..0.26 + speed_delta)
//! - `+0x48` -> `this+0x548`: `drift_lean_factor` (0.07)
//! - `+0x4c` -> `this+0x54c`: `steer_lean_factor` (0.01)
//! - `+0x50` -> `this+0x550`: `drift_max_gauge` (3730..4300 + speed_delta)
//! - `+0x54..+0x64` -> booster times & factors

use std::collections::HashMap;
use std::path::Path;

use kr_proto::kart_spec::{
    KART_SPEC_COUNT, KART_SPEC_STRIDE, KART_SPECS_RAW, RIDER_SCHOOL_FLOATS, SpeedTypeDelta,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SpeedType {
    Rookie = 0,
    RookieAlt = 1,
    L3 = 2,
    L2 = 3,
    L2Alt = 4,
    Pro = 5,
}

impl SpeedType {
    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Complete physical specification applied to a [`crate::kart::GoPlayKart`].
#[derive(Debug, Clone, Copy)]
pub struct KartPhysSpec {
    pub kart_id: i16,
    pub speed_type: u8,
    pub item_slots: u8,
    pub speed_slots: u8,
    pub use_transform_booster: bool,
    pub use_drift_slip: bool,
    pub mass: f32,
    pub air_resist: f32,
    pub drag_factor: f32,
    pub forward_accel: f32,
    pub backward_accel: f32,
    pub base_drive_drag: f32,
    pub reverse_base_drag: f32,
    /// Base max steering angle in degrees (`this + 0x518`, typically `10.0`, read by `0x681aa0`).
    pub base_steer_deg: f32,
    /// Speed attenuation denominator for steering (`this + 0x51c`, typically `24.0..26.0`).
    pub steer_constraint: f32,
    pub front_grip: f32,
    pub rear_grip: f32,
    /// Tail-kick multiplier during the initial `drift_trigger_time` (`this + 0x528`, `0.20`).
    pub drift_trigger_factor: f32,
    /// Duration of the initial rear tail-kick impulse (`this + 0x52c`, `0.20 s`).
    pub drift_trigger_time: f32,
    /// Lateral grip multiplier applied to BOTH front & rear tires while drifting (`this + 0x530`, `0.20`).
    pub drift_slip_factor: f32,
    /// Forward exit acceleration force while `drift_entry_flag` is set (`this + 0x53c`, `2750..5500 N`).
    pub drift_escape_force: f32,
    /// Forward draw multiplier proportional to `|f_lat_f + f_lat_r|` during normal grip (`this + 0x554`).
    pub corner_draw_factor: f32,
    /// Chassis body roll torque factor during drift (`this + 0x548`, `0.07`).
    pub drift_lean_factor: f32,
    /// Chassis body roll torque factor during normal grip (`this + 0x54c`, `0.01`).
    pub steer_lean_factor: f32,
    /// Drift gauge threshold required to earn 1 N2O bottle (`this + 0x550`, `3730..6000`).
    pub drift_max_gauge: f32,
    pub normal_booster_time_ms: f32,
    pub team_booster_time_ms: f32,
    pub animal_booster_time_ms: f32,
    pub normal_booster_factor: f32,
    pub team_booster_factor: f32,
    pub trans_accel_factor: f32,
    pub start_booster_time_ms: f32,
    pub start_forward_accel: f32,
    pub anti_collide_balance: f32,
}

impl KartPhysSpec {
    /// Decodes a kart spec from `kart_specs_1001.bin` adjusted by `speed_type` (`0..=5`).
    pub fn from_kart_id(kart_id: i16, speed_type: u8) -> Option<Self> {
        let delta = SpeedTypeDelta::for_speed_type(speed_type)?;
        if kart_id < 0 || (kart_id as usize) >= KART_SPEC_COUNT {
            return None;
        }
        let base = kart_id as usize * KART_SPEC_STRIDE;
        let rec = &KART_SPECS_RAW[base..base + KART_SPEC_STRIDE];
        Some(Self::from_raw_record(kart_id, speed_type, rec, delta))
    }

    /// Decodes the baseline Rider School kart spec adjusted by `speed_type` (`0..=5`).
    pub fn rider_school(speed_type: u8) -> Option<Self> {
        let delta = SpeedTypeDelta::for_speed_type(speed_type)?;
        let f = &RIDER_SCHOOL_FLOATS;
        let normal_bf = delta.f824 + f[22];
        Some(Self {
            kart_id: -1,
            speed_type,
            item_slots: 2,
            speed_slots: 2,
            use_transform_booster: false,
            use_drift_slip: false,
            mass: f[0],
            air_resist: f[1],
            drag_factor: delta.f800 + f[2],
            forward_accel: delta.f804 + f[3],
            backward_accel: delta.f808 + f[4],
            base_drive_drag: delta.f80c + f[5],
            reverse_base_drag: delta.f810 + f[6],
            base_steer_deg: f[7],
            steer_constraint: delta.f814 + f[8],
            front_grip: f[9],
            rear_grip: f[10],
            drift_trigger_factor: f[11],
            drift_trigger_time: f[12],
            drift_slip_factor: f[13],
            drift_escape_force: delta.f818 + f[14],
            corner_draw_factor: delta.f81c + f[15],
            drift_lean_factor: f[16],
            steer_lean_factor: f[17],
            drift_max_gauge: delta.f820 + f[18],
            normal_booster_time_ms: f[19],
            team_booster_time_ms: f[20],
            animal_booster_time_ms: f[21],
            normal_booster_factor: normal_bf,
            team_booster_factor: delta.f828 + f[23],
            trans_accel_factor: normal_bf,
            start_booster_time_ms: f[24],
            start_forward_accel: delta.f82c + f[26],
            anti_collide_balance: 1.5,
        })
    }

    /// Applies optional per-kart `<BodyParam .../>` overrides from `kart/<name>/param.bml`.
    pub fn apply_body_param_bml(&mut self, root: &kr_rho::BinXmlNode) {
        fn find_body<'a>(n: &'a kr_rho::BinXmlNode) -> Option<&'a kr_rho::BinXmlNode> {
            if n.tag.eq_ignore_ascii_case("BodyParam") {
                return Some(n);
            }
            for c in &n.children {
                if let Some(hit) = find_body(c) {
                    return Some(hit);
                }
            }
            None
        }
        let Some(bp) = find_body(root) else {
            return;
        };
        let get_f = |k: &str| -> Option<f32> {
            bp.attrs
                .iter()
                .find(|(ak, _)| ak.eq_ignore_ascii_case(k))
                .and_then(|(_, v)| v.trim().parse::<f32>().ok())
        };
        if let Some(v) = get_f("ForwardAccelForce") {
            self.forward_accel += v;
        }
        if let Some(v) = get_f("BackwardAccelForce") {
            self.backward_accel += v;
        }
        if let Some(v) = get_f("DragFactor") {
            self.drag_factor = (self.drag_factor + v).max(0.45);
        }
        if let Some(v) = get_f("SteerConstraint") {
            self.steer_constraint = (self.steer_constraint + v).max(10.0);
        }
        if let Some(v) = get_f("CornerDrawFactor") {
            self.corner_draw_factor = (self.corner_draw_factor + v).max(0.0);
        }
        if let Some(v) = get_f("DriftEscapeForce") {
            self.drift_escape_force += v;
        }
        if let Some(v) = get_f("BoostAccelFactor") {
            if v > 1.0 {
                self.normal_booster_factor = self.normal_booster_factor.max(v);
            }
        }
        if let Some(v) = get_f("TransAccelFactor") {
            if v > 1.0 {
                self.trans_accel_factor = v;
                self.use_transform_booster = true;
            }
        }
        if let Some(v) = get_f("StartBoosterTime") {
            if v > 0.0 {
                self.start_booster_time_ms = v;
            }
        }
        if let Some(v) = get_f("StartForwardAccelFactor") {
            if v > 0.5 {
                self.start_forward_accel = self.forward_accel * v;
            }
        }
    }

    fn from_raw_record(kart_id: i16, speed_type: u8, rec: &[u8], delta: SpeedTypeDelta) -> Self {
        let f = |off: usize| -> f32 { f32::from_le_bytes(rec[off..off + 4].try_into().unwrap()) };
        let normal_bf = delta.f824 + f(0x60);
        Self {
            kart_id,
            speed_type,
            item_slots: rec[0],
            speed_slots: rec[1],
            use_transform_booster: rec[3] != 0,
            // Exact `GoPlayKart::applySpec` (`0x674fa5`): ONLY `rec[4]` (`spec+0x09`) maps to
            // `+0x4e5` (motorbike drift/lean physics); `rec[0x7c]` is a Z7+/HT non-bike flag!
            use_drift_slip: rec[4] != 0,
            mass: f(0x08).max(1.0),
            air_resist: f(0x0c),
            drag_factor: delta.f800 + f(0x10),
            forward_accel: delta.f804 + f(0x14),
            backward_accel: delta.f808 + f(0x18),
            base_drive_drag: delta.f80c + f(0x1c),
            reverse_base_drag: delta.f810 + f(0x20),
            base_steer_deg: f(0x24).max(1.0),
            steer_constraint: (delta.f814 + f(0x28)).max(5.0),
            front_grip: f(0x2c),
            rear_grip: f(0x30),
            drift_trigger_factor: f(0x34),
            drift_trigger_time: f(0x38),
            drift_slip_factor: f(0x3c),
            drift_escape_force: delta.f818 + f(0x40),
            corner_draw_factor: delta.f81c + f(0x44),
            drift_lean_factor: f(0x48),
            steer_lean_factor: f(0x4c),
            drift_max_gauge: (delta.f820 + f(0x50)).max(500.0),
            normal_booster_time_ms: f(0x54),
            team_booster_time_ms: f(0x58),
            animal_booster_time_ms: f(0x5c),
            normal_booster_factor: normal_bf,
            team_booster_factor: delta.f828 + f(0x64),
            // Exact `applySpec` (`0x6751d2`): `0x5d0` stores `rec[0x60] + delta.f824`.
            trans_accel_factor: normal_bf,
            start_booster_time_ms: f(0x68),
            start_forward_accel: delta.f82c + f(0x70),
            anti_collide_balance: f(0x80).clamp(0.5, 4.0),
        }
    }

    /// Applies any specified fields from a user/per-kart [`KartPhysOverride`].
    pub fn apply_override(&mut self, ov: &KartPhysOverride) {
        if let Some(v) = ov.item_slots { self.item_slots = v; }
        if let Some(v) = ov.speed_slots { self.speed_slots = v; }
        if let Some(v) = ov.use_transform_booster { self.use_transform_booster = v; }
        if let Some(v) = ov.use_drift_slip { self.use_drift_slip = v; }
        if let Some(v) = ov.mass { self.mass = v.max(1.0); }
        if let Some(v) = ov.air_resist { self.air_resist = v.max(0.0); }
        if let Some(v) = ov.drag_factor { self.drag_factor = v.max(0.1); }
        if let Some(v) = ov.forward_accel { self.forward_accel = v.max(100.0); }
        if let Some(v) = ov.backward_accel { self.backward_accel = v.max(100.0); }
        if let Some(v) = ov.base_drive_drag { self.base_drive_drag = v.max(0.0); }
        if let Some(v) = ov.reverse_base_drag { self.reverse_base_drag = v.max(0.0); }
        if let Some(v) = ov.base_steer_deg { self.base_steer_deg = v.clamp(1.0, 45.0); }
        if let Some(v) = ov.steer_constraint { self.steer_constraint = v.max(5.0); }
        if let Some(v) = ov.front_grip { self.front_grip = v.max(0.1); }
        if let Some(v) = ov.rear_grip { self.rear_grip = v.max(0.1); }
        if let Some(v) = ov.drift_trigger_factor { self.drift_trigger_factor = v.max(0.01); }
        if let Some(v) = ov.drift_trigger_time { self.drift_trigger_time = v.clamp(0.02, 1.0); }
        if let Some(v) = ov.drift_slip_factor { self.drift_slip_factor = v.clamp(0.02, 1.0); }
        if let Some(v) = ov.drift_escape_force { self.drift_escape_force = v.max(100.0); }
        if let Some(v) = ov.corner_draw_factor { self.corner_draw_factor = v.max(0.0); }
        if let Some(v) = ov.drift_lean_factor { self.drift_lean_factor = v; }
        if let Some(v) = ov.steer_lean_factor { self.steer_lean_factor = v; }
        if let Some(v) = ov.drift_max_gauge { self.drift_max_gauge = v.max(500.0); }
        if let Some(v) = ov.normal_booster_time_ms { self.normal_booster_time_ms = v.max(200.0); }
        if let Some(v) = ov.team_booster_time_ms { self.team_booster_time_ms = v.max(200.0); }
        if let Some(v) = ov.animal_booster_time_ms { self.animal_booster_time_ms = v.max(200.0); }
        if let Some(v) = ov.normal_booster_factor { self.normal_booster_factor = v.max(1.0); }
        if let Some(v) = ov.team_booster_factor { self.team_booster_factor = v.max(1.0); }
        if let Some(v) = ov.trans_accel_factor { self.trans_accel_factor = v.max(1.0); }
        if let Some(v) = ov.start_booster_time_ms { self.start_booster_time_ms = v.max(100.0); }
        if let Some(v) = ov.start_forward_accel { self.start_forward_accel = v.max(100.0); }
        if let Some(v) = ov.anti_collide_balance { self.anti_collide_balance = v.clamp(0.5, 4.0); }
    }

    /// Exports this kart's complete physical configuration as ready-to-edit per-kart JSON.
    pub fn to_pretty_json(&self, kart_key: &str) -> String {
        format!(
            "{{\n  \"{kart_key}\": {{\n    \"kart_id\": {},\n    \"speed_type\": {},\n    \"item_slots\": {},\n    \"speed_slots\": {},\n    \"use_transform_booster\": {},\n    \"use_drift_slip\": {},\n    \"mass\": {:.4},\n    \"air_resist\": {:.4},\n    \"drag_factor\": {:.6},\n    \"forward_accel\": {:.4},\n    \"backward_accel\": {:.4},\n    \"base_drive_drag\": {:.4},\n    \"reverse_base_drag\": {:.4},\n    \"base_steer_deg\": {:.4},\n    \"steer_constraint\": {:.4},\n    \"front_grip\": {:.4},\n    \"rear_grip\": {:.4},\n    \"drift_trigger_factor\": {:.4},\n    \"drift_trigger_time\": {:.4},\n    \"drift_slip_factor\": {:.4},\n    \"drift_escape_force\": {:.4},\n    \"corner_draw_factor\": {:.6},\n    \"drift_lean_factor\": {:.4},\n    \"steer_lean_factor\": {:.4},\n    \"drift_max_gauge\": {:.4},\n    \"normal_booster_time_ms\": {:.2},\n    \"team_booster_time_ms\": {:.2},\n    \"animal_booster_time_ms\": {:.2},\n    \"normal_booster_factor\": {:.6},\n    \"team_booster_factor\": {:.6},\n    \"trans_accel_factor\": {:.6},\n    \"start_booster_time_ms\": {:.2},\n    \"start_forward_accel\": {:.4},\n    \"anti_collide_balance\": {:.4}\n  }}\n}}\n",
            self.kart_id,
            self.speed_type,
            self.item_slots,
            self.speed_slots,
            self.use_transform_booster,
            self.use_drift_slip,
            self.mass,
            self.air_resist,
            self.drag_factor,
            self.forward_accel,
            self.backward_accel,
            self.base_drive_drag,
            self.reverse_base_drag,
            self.base_steer_deg,
            self.steer_constraint,
            self.front_grip,
            self.rear_grip,
            self.drift_trigger_factor,
            self.drift_trigger_time,
            self.drift_slip_factor,
            self.drift_escape_force,
            self.corner_draw_factor,
            self.drift_lean_factor,
            self.steer_lean_factor,
            self.drift_max_gauge,
            self.normal_booster_time_ms,
            self.team_booster_time_ms,
            self.animal_booster_time_ms,
            self.normal_booster_factor,
            self.team_booster_factor,
            self.trans_accel_factor,
            self.start_booster_time_ms,
            self.start_forward_accel,
            self.anti_collide_balance,
        )
    }
}

/// Optional per-kart physics overrides loaded from JSON (`--kart-config <path>` or `kart_config.json`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KartPhysOverride {
    pub item_slots: Option<u8>,
    pub speed_slots: Option<u8>,
    pub use_transform_booster: Option<bool>,
    pub use_drift_slip: Option<bool>,
    pub mass: Option<f32>,
    pub air_resist: Option<f32>,
    pub drag_factor: Option<f32>,
    pub forward_accel: Option<f32>,
    pub backward_accel: Option<f32>,
    pub base_drive_drag: Option<f32>,
    pub reverse_base_drag: Option<f32>,
    pub base_steer_deg: Option<f32>,
    pub steer_constraint: Option<f32>,
    pub front_grip: Option<f32>,
    pub rear_grip: Option<f32>,
    pub drift_trigger_factor: Option<f32>,
    pub drift_trigger_time: Option<f32>,
    pub drift_slip_factor: Option<f32>,
    pub drift_escape_force: Option<f32>,
    pub corner_draw_factor: Option<f32>,
    pub drift_lean_factor: Option<f32>,
    pub steer_lean_factor: Option<f32>,
    pub drift_max_gauge: Option<f32>,
    pub normal_booster_time_ms: Option<f32>,
    pub team_booster_time_ms: Option<f32>,
    pub animal_booster_time_ms: Option<f32>,
    pub normal_booster_factor: Option<f32>,
    pub team_booster_factor: Option<f32>,
    pub trans_accel_factor: Option<f32>,
    pub start_booster_time_ms: Option<f32>,
    pub start_forward_accel: Option<f32>,
    pub anti_collide_balance: Option<f32>,
}

impl KartPhysOverride {
    pub fn set_field(&mut self, key: &str, raw_val: &str) -> Result<(), String> {
        let v = raw_val.trim();
        let pf = || -> Result<f32, String> {
            v.parse::<f32>()
                .map_err(|_| format!("invalid float for '{key}': {v}"))
        };
        let pb = || -> Result<bool, String> {
            match v.to_ascii_lowercase().as_str() {
                "true" | "1" => Ok(true),
                "false" | "0" => Ok(false),
                _ => Err(format!("invalid bool for '{key}': {v}")),
            }
        };
        let pu8 = || -> Result<u8, String> {
            v.parse::<u8>()
                .map_err(|_| format!("invalid u8 for '{key}': {v}"))
        };
        match key.to_ascii_lowercase().as_str() {
            "kart_id" | "speed_type" | "comment" | "name" => {}
            "item_slots" | "itemslots" => self.item_slots = Some(pu8()?),
            "speed_slots" | "speedslots" => self.speed_slots = Some(pu8()?),
            "use_transform_booster" | "usetransformbooster" => self.use_transform_booster = Some(pb()?),
            "use_drift_slip" | "usedriftslip" => self.use_drift_slip = Some(pb()?),
            "mass" => self.mass = Some(pf()?),
            "air_resist" | "airresist" => self.air_resist = Some(pf()?),
            "drag_factor" | "dragfactor" => self.drag_factor = Some(pf()?),
            "forward_accel" | "forwardaccelforce" => self.forward_accel = Some(pf()?),
            "backward_accel" | "backwardaccelforce" => self.backward_accel = Some(pf()?),
            "base_drive_drag" | "basedrivedrag" => self.base_drive_drag = Some(pf()?),
            "reverse_base_drag" | "reversebasedrag" => self.reverse_base_drag = Some(pf()?),
            "base_steer_deg" | "basesteerdeg" => self.base_steer_deg = Some(pf()?),
            "steer_constraint" | "steerconstraint" => self.steer_constraint = Some(pf()?),
            "front_grip" | "frontgrip" | "frontgripfactor" => self.front_grip = Some(pf()?),
            "rear_grip" | "reargrip" | "reargripfactor" => self.rear_grip = Some(pf()?),
            "drift_trigger_factor" | "drifttriggerfactor" => self.drift_trigger_factor = Some(pf()?),
            "drift_trigger_time" | "drifttriggertime" => self.drift_trigger_time = Some(pf()?),
            "drift_slip_factor" | "driftslipfactor" => self.drift_slip_factor = Some(pf()?),
            "drift_escape_force" | "driftescapeforce" => self.drift_escape_force = Some(pf()?),
            "corner_draw_factor" | "cornerdrawfactor" => self.corner_draw_factor = Some(pf()?),
            "drift_lean_factor" | "driftleanfactor" => self.drift_lean_factor = Some(pf()?),
            "steer_lean_factor" | "steerleanfactor" => self.steer_lean_factor = Some(pf()?),
            "drift_max_gauge" | "driftmaxgauge" => self.drift_max_gauge = Some(pf()?),
            "normal_booster_time_ms" | "normalboostertime" => self.normal_booster_time_ms = Some(pf()?),
            "team_booster_time_ms" | "teamboostertime" => self.team_booster_time_ms = Some(pf()?),
            "animal_booster_time_ms" | "animalboostertime" => self.animal_booster_time_ms = Some(pf()?),
            "normal_booster_factor" | "normalboosterfactor" => self.normal_booster_factor = Some(pf()?),
            "team_booster_factor" | "teamboosterfactor" => self.team_booster_factor = Some(pf()?),
            "trans_accel_factor" | "transaccelfactor" => self.trans_accel_factor = Some(pf()?),
            "start_booster_time_ms" | "startboostertime" => self.start_booster_time_ms = Some(pf()?),
            "start_forward_accel" | "startforwardaccel" => self.start_forward_accel = Some(pf()?),
            "anti_collide_balance" | "anticollidebalance" => self.anti_collide_balance = Some(pf()?),
            _ => return Err(format!("unknown kart config key '{key}'")),
        }
        Ok(())
    }

    pub fn merge_from(&mut self, other: &Self) {
        macro_rules! m { ($f:ident) => { if other.$f.is_some() { self.$f = other.$f; } }; }
        m!(item_slots); m!(speed_slots); m!(use_transform_booster); m!(use_drift_slip);
        m!(mass); m!(air_resist); m!(drag_factor); m!(forward_accel); m!(backward_accel);
        m!(base_drive_drag); m!(reverse_base_drag); m!(base_steer_deg); m!(steer_constraint);
        m!(front_grip); m!(rear_grip); m!(drift_trigger_factor); m!(drift_trigger_time);
        m!(drift_slip_factor); m!(drift_escape_force); m!(corner_draw_factor);
        m!(drift_lean_factor); m!(steer_lean_factor); m!(drift_max_gauge);
        m!(normal_booster_time_ms); m!(team_booster_time_ms); m!(animal_booster_time_ms);
        m!(normal_booster_factor); m!(team_booster_factor); m!(trans_accel_factor);
        m!(start_booster_time_ms); m!(start_forward_accel); m!(anti_collide_balance);
    }
}

/// Table of per-kart JSON physics overrides keyed by lowercase folder name (`"cotton7"`),
/// numeric `kart_id` (`"114"`), or `"default"`.
#[derive(Debug, Clone, Default)]
pub struct KartConfigTable {
    pub entries: HashMap<String, KartPhysOverride>,
}

impl KartConfigTable {
    pub fn load_file(path: &Path) -> Result<Self, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = path;
            Err("kart config file I/O is unavailable on wasm32".into())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let text = std::fs::read_to_string(path)
                .map_err(|e| format!("read kart config {}: {e}", path.display()))?;
            Self::from_json_str(&text)
        }
    }

    /// Parses either a nested per-kart map `{ "cotton7": { "mass": 100.0 }, "114": { ... } }`
    /// or a flat single-kart JSON object `{ "mass": 100.0, ... }` (stored under `"default"`).
    pub fn from_json_str(text: &str) -> Result<Self, String> {
        let mut p = JsonScan::new(text);
        p.skip_ws();
        p.expect_byte(b'{')?;
        let mut entries: HashMap<String, KartPhysOverride> = HashMap::new();
        let mut flat = KartPhysOverride::default();
        let mut has_flat = false;

        loop {
            p.skip_ws();
            if p.peek() == Some(b'}') {
                break;
            }
            let key = p.read_string()?;
            p.skip_ws();
            p.expect_byte(b':')?;
            p.skip_ws();
            if p.peek() == Some(b'{') {
                let ov = parse_override_object(&mut p)?;
                entries.insert(key.to_ascii_lowercase(), ov);
            } else {
                let val = p.read_scalar()?;
                flat.set_field(&key, &val)?;
                has_flat = true;
            }
            p.skip_ws();
            if p.peek() == Some(b',') {
                p.pos += 1;
            }
        }
        if has_flat {
            entries
                .entry("default".to_string())
                .and_modify(|e| e.merge_from(&flat))
                .or_insert(flat);
        }
        Ok(Self { entries })
    }

    /// Resolves combined override for `(kart_id, kart_folder)`: `default` -> `kart_id` -> `kart_folder`.
    pub fn resolve(&self, kart_id: i16, kart_folder: &str) -> Option<KartPhysOverride> {
        let mut out = KartPhysOverride::default();
        let mut matched = false;
        for key in [
            "default".to_string(),
            "*".to_string(),
            kart_id.to_string(),
            kart_folder.to_ascii_lowercase(),
        ] {
            if let Some(ov) = self.entries.get(&key) {
                out.merge_from(ov);
                matched = true;
            }
        }
        matched.then_some(out)
    }

    pub fn apply_for(&self, spec: &mut KartPhysSpec, kart_folder: &str) -> bool {
        if let Some(ov) = self.resolve(spec.kart_id, kart_folder) {
            spec.apply_override(&ov);
            true
        } else {
            false
        }
    }
}

struct JsonScan<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> JsonScan<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            b: s.as_bytes(),
            pos: 0,
        }
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.pos).copied()
    }
    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_ascii_whitespace() {
                self.pos += 1;
            } else if c == b'/' && self.b.get(self.pos + 1) == Some(&b'/') {
                // Allow `//` line comments for user convenience in `kart_config.json`.
                while let Some(cc) = self.peek() {
                    self.pos += 1;
                    if cc == b'\n' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }
    fn expect_byte(&mut self, want: u8) -> Result<(), String> {
        match self.peek() {
            Some(c) if c == want => {
                self.pos += 1;
                Ok(())
            }
            other => Err(format!(
                "JSON parse error at byte {}: expected '{}', got {:?}",
                self.pos,
                want as char,
                other.map(|c| c as char)
            )),
        }
    }
    fn read_string(&mut self) -> Result<String, String> {
        self.expect_byte(b'"')?;
        let mut out = String::new();
        while let Some(c) = self.peek() {
            self.pos += 1;
            if c == b'"' {
                return Ok(out);
            }
            if c == b'\\' {
                if let Some(esc) = self.peek() {
                    self.pos += 1;
                    out.push(esc as char);
                }
            } else {
                out.push(c as char);
            }
        }
        Err("unterminated JSON string".into())
    }
    fn read_scalar(&mut self) -> Result<String, String> {
        self.skip_ws();
        if self.peek() == Some(b'"') {
            return self.read_string();
        }
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c == b',' || c == b'}' || c == b']' || c.is_ascii_whitespace() {
                break;
            }
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.pos])
            .map_err(|_| "invalid UTF-8 in JSON scalar".to_string())?;
        if s.is_empty() {
            return Err(format!("empty JSON value at byte {start}"));
        }
        Ok(s.to_string())
    }
}

fn parse_override_object(p: &mut JsonScan<'_>) -> Result<KartPhysOverride, String> {
    p.expect_byte(b'{')?;
    let mut ov = KartPhysOverride::default();
    loop {
        p.skip_ws();
        if p.peek() == Some(b'}') {
            p.pos += 1;
            break;
        }
        let k = p.read_string()?;
        p.skip_ws();
        p.expect_byte(b':')?;
        p.skip_ws();
        let v = p.read_scalar()?;
        ov.set_field(&k, &v)?;
        p.skip_ws();
        if p.peek() == Some(b',') {
            p.pos += 1;
        }
    }
    Ok(ov)
}
