//! Unified 3D scene + physics + audio + 1080p HUD session controller with seated animated
//! characters (`ReToonSkinned` + `CharSequence`), spinning/steering wheels, 3D booster exhaust
//! flames, 3D drift sparks, and damped KartRider chase camera.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use kr_audio::{AudioBank, AudioMixer, AudioOutput};
use kr_game::{
    GameMode, KartCatalog, RaceConfig, RaceEvent, RacePhase, RaceWorld, RacerSummary, TrackCatalog,
};
#[cfg(not(target_arch = "wasm32"))]
use kr_launcher::profile::load_rider_state;
use kr_physics::{BoostKind, KartConfigTable, KartInput, KartKey, KartKeyEvent};
use kr_render::camera::{CLASSIC_ASPECT, Camera, fit_classic_4_3_viewport};
#[cfg(not(target_arch = "wasm32"))]
use kr_render::camera::{RENDER_HEIGHT, RENDER_WIDTH};
use kr_render::overlay::{OverlayRenderer, UiQuad, UiTexId, UiTexMeta};
use kr_render::renderer::{Frustum, GpuScene, KrGpu, RenderOptions};
use kr_render::scene::{
    AnimatedKartModule, CharEvalScratch, CharacterClip, CompiledKartParts, CompiledScene,
    DrawBatch, KartPortAnchor, LiveCharacterRig, MaterialState, MeshVertex,
    clone_face_scene_with_texture, compile_character_parts, compile_character_scene,
    compile_kart_parts_with_transform, compile_scene,
};
use kr_render::track_anim::{TrackAnimator, compile_animated_scene};
use kr_rho::{BinXmlNode, ReObject, Vfs, parse_reobject};

use crate::bml_hud::ParsedHud;
use crate::menu_ui::{MenuScreen, MenuState, RoomModal, append_race_pause_popup_quads, build_menu_quads};
pub use crate::overlay_builder::{
    AwardPodiumState, MissionHudAction, PodiumAction, PodiumEntry, TachometerKind,
};
use crate::overlay_builder::{
    HudCameraContext, ReplayBarHit, StackStr, UiTextures, append_award_podium_overlay_quads,
    build_race_hud_quads_with_summaries, mission_hud_hit_test, replay_bar_drag_fraction,
    replay_bar_hit_test,
};

/// Instanced animated `.1s` prop slot (e.g. corkscrew `item/rocket/item01.1s` or `item02.1s` explosion).
#[derive(Debug, Clone)]
struct AnimatedPropSlot {
    static_group: Option<usize>,
    animator: TrackAnimator,
}

impl AnimatedPropSlot {
    fn set_visible(&self, gpu_scene: &mut GpuScene, visible: bool) {
        if let Some(sg) = self.static_group {
            gpu_scene.set_group_visible(sg, visible);
        }
        self.animator.set_all_visible(gpu_scene, visible);
    }

    fn apply(
        &mut self,
        queue: &wgpu::Queue,
        gpu_scene: &mut GpuScene,
        parent_world: Mat4,
        cam_eye_up: Option<(Vec3, Vec3)>,
        elapsed_ms: f32,
    ) {
        if let Some(sg) = self.static_group {
            gpu_scene.set_group_visible(sg, true);
            gpu_scene.set_group_transform(queue, sg, parent_world);
        }
        self.animator
            .apply_with_parent(queue, gpu_scene, parent_world, cam_eye_up, elapsed_ms);
    }
}

/// Active native 3D rocket impact explosion (`item/rocket/item02.1s`, `1500 ms` `Affect` state).
#[derive(Debug, Clone, Copy)]
struct ActiveRocketExplosion {
    pos: Vec3,
    started_at_ms: u32,
    duration_ms: u32,
}

/// Active native 3D floating water balloon trap (`waterBomb/fired02.1s`, `waterFly/fired01.1s`,
/// or `timeBomb/fired02.1s`). Lifts the trapped target/kart via its `"firedkart"` animated bone
/// while scaling the balloon `5.0x` on `0x11` (`0x739dde`) and `1.0x` on regular karts.
#[derive(Debug, Clone, Copy)]
struct ActiveWaterBalloon {
    target_idx: usize,
    kind: kr_game::TrappedKind,
    is_stationary_target: bool,
    anchor_pos: Vec3,
    anchor_rot: Mat3,
    scale: f32,
    started_at_ms: u32,
    duration_ms: u32,
}

/// Active native 3D kart flip/spinout (`rocket/fired02.1s` `1500 ms` airborne tumble or
/// `banana/fired02.1s` `2000 ms` 360° spinout) driving the victim kart via `"firedkart"`.
#[derive(Debug, Clone, Copy)]
struct ActiveSpinFx {
    target_idx: usize,
    kind: kr_game::SpinKind,
    anchor_pos: Vec3,
    anchor_rot: Mat3,
    started_at_ms: u32,
    duration_ms: u32,
}

/// Generic one-shot world-space 3D FX (`itemCube/fired01.1s` shatter, `waterFly/item01.1s` splash).
#[derive(Debug, Clone, Copy)]
struct ActiveWorldTimedFx {
    pos: Vec3,
    rot: Mat3,
    started_at_ms: u32,
    duration_ms: u32,
}

/// Complete native 3D `.1s` Item Mode visual FX pools covering all 13 classic items + ItemCube shatter.
/// Only instantiated when `cfg.mode.is_item_mode()`; all unused slots are hidden (`0` draw calls).
#[derive(Default)]
struct ItemFxPools {
    cube_shatter_slots: Vec<AnimatedPropSlot>,
    active_cube_shatters: Vec<ActiveWorldTimedFx>,
    wf_missile_slots: Vec<AnimatedPropSlot>,
    wf_splash_slots: Vec<AnimatedPropSlot>,
    active_wf_splashes: Vec<ActiveWorldTimedFx>,
    wf_balloon_slots: Vec<AnimatedPropSlot>,
    tb_dome_slots: Vec<AnimatedPropSlot>,
    tb_balloon_slots: Vec<AnimatedPropSlot>,
    tb_fuse_slots: Vec<AnimatedPropSlot>,
    rocket_flip_slots: Vec<AnimatedPropSlot>,
    banana_toss_slots: Vec<AnimatedPropSlot>,
    banana_peel_slots: Vec<AnimatedPropSlot>,
    banana_spin_slots: Vec<AnimatedPropSlot>,
    active_spins: Vec<ActiveSpinFx>,
    cloud_grow_slots: Vec<AnimatedPropSlot>,
    cloud_wall_slots: Vec<AnimatedPropSlot>,
    cloud_fade_slots: Vec<AnimatedPropSlot>,
    ufo_in_slots: Vec<AnimatedPropSlot>,
    ufo_hover_slots: Vec<AnimatedPropSlot>,
    ufo_out_slots: Vec<AnimatedPropSlot>,
    emp_zap_slots: Vec<AnimatedPropSlot>,
    devil_pre_slots: Vec<AnimatedPropSlot>,
    devil_act_slots: Vec<AnimatedPropSlot>,
    devil_esc_slots: Vec<AnimatedPropSlot>,
    shield_dome_slots: Vec<AnimatedPropSlot>,
    shield_burst_slots: Vec<AnimatedPropSlot>,
    angel_wing_slots: Vec<AnimatedPropSlot>,
    angel_defend_slots: Vec<AnimatedPropSlot>,
    magnet_beam_slots: Vec<AnimatedPropSlot>,
}

impl ItemFxPools {
    fn load(
        vfs: &Vfs,
        owned_scenes: &mut Vec<(CompiledScene, Option<String>, Option<String>, Vec<String>)>,
    ) -> Self {
        let dirs = |folder: &str| -> Vec<String> {
            vec![format!("KartRider/item/{folder}"), format!("item/{folder}")]
        };
        let wf = dirs("waterFly");
        let tb = dirs("timeBomb");
        let rk = dirs("rocket");
        let bn = dirs("banana");
        let cl = dirs("cloud");
        let uf = dirs("ufo");
        let em = dirs("emp");
        let dv = dirs("devil");
        let sh = dirs("shield");
        let an = dirs("angel");
        let mg = dirs("magnet");
        let ic = dirs("itemCube");

        Self {
            cube_shatter_slots: push_animated_prop_slots(vfs, "item/itemCube/fired01.1s", &ic, 4, owned_scenes),
            active_cube_shatters: Vec::with_capacity(4),
            wf_missile_slots: push_animated_prop_slots(vfs, "item/waterFly/item00.1s", &wf, 4, owned_scenes),
            wf_splash_slots: push_animated_prop_slots(vfs, "item/waterFly/item01.1s", &wf, 4, owned_scenes),
            active_wf_splashes: Vec::with_capacity(4),
            wf_balloon_slots: push_animated_prop_slots(vfs, "item/waterFly/fired01.1s", &wf, 6, owned_scenes),
            tb_dome_slots: push_animated_prop_slots(vfs, "item/timeBomb/item01.1s", &tb, 3, owned_scenes),
            tb_balloon_slots: push_animated_prop_slots(vfs, "item/timeBomb/fired02.1s", &tb, 6, owned_scenes),
            tb_fuse_slots: push_animated_prop_slots(vfs, "item/timeBomb/item02.1s", &tb, 3, owned_scenes),
            rocket_flip_slots: push_animated_prop_slots(vfs, "item/rocket/fired02.1s", &rk, 4, owned_scenes),
            banana_toss_slots: push_animated_prop_slots(vfs, "item/banana/item00.1s", &bn, 3, owned_scenes),
            banana_peel_slots: push_animated_prop_slots(vfs, "item/banana/item01.1s", &bn, 10, owned_scenes),
            banana_spin_slots: push_animated_prop_slots(vfs, "item/banana/fired02.1s", &bn, 4, owned_scenes),
            active_spins: Vec::with_capacity(6),
            cloud_grow_slots: push_animated_prop_slots(vfs, "item/cloud/item00.1s", &cl, 3, owned_scenes),
            cloud_wall_slots: push_animated_prop_slots(vfs, "item/cloud/item01.1s", &cl, 6, owned_scenes),
            cloud_fade_slots: push_animated_prop_slots(vfs, "item/cloud/item02.1s", &cl, 3, owned_scenes),
            ufo_in_slots: push_animated_prop_slots(vfs, "item/ufo/fired00.1s", &uf, 3, owned_scenes),
            ufo_hover_slots: push_animated_prop_slots(vfs, "item/ufo/fired01.1s", &uf, 3, owned_scenes),
            ufo_out_slots: push_animated_prop_slots(vfs, "item/ufo/fired02.1s", &uf, 3, owned_scenes),
            emp_zap_slots: push_animated_prop_slots(vfs, "item/emp/fired01.1s", &em, 3, owned_scenes),
            devil_pre_slots: push_animated_prop_slots(vfs, "item/devil/fired01.1s", &dv, 4, owned_scenes),
            devil_act_slots: push_animated_prop_slots(vfs, "item/devil/fired02.1s", &dv, 6, owned_scenes),
            devil_esc_slots: push_animated_prop_slots(vfs, "item/devil/fired03.1s", &dv, 4, owned_scenes),
            shield_dome_slots: push_animated_prop_slots(vfs, "item/shield/firing00.1s", &sh, 6, owned_scenes),
            shield_burst_slots: push_animated_prop_slots(vfs, "item/shield/firing01.1s", &sh, 4, owned_scenes),
            angel_wing_slots: push_animated_prop_slots(vfs, "item/angel/fired01.1s", &an, 8, owned_scenes),
            angel_defend_slots: push_animated_prop_slots(vfs, "item/angel/firing02.1s", &an, 4, owned_scenes),
            magnet_beam_slots: push_animated_prop_slots(vfs, "item/magnet/item01.1s", &mg, 4, owned_scenes),
        }
    }

    fn hide_all(&self, gpu_scene: &mut GpuScene) {
        let all: [&[AnimatedPropSlot]; 26] = [
            &self.cube_shatter_slots,
            &self.wf_missile_slots,
            &self.wf_splash_slots,
            &self.wf_balloon_slots,
            &self.tb_dome_slots,
            &self.tb_balloon_slots,
            &self.tb_fuse_slots,
            &self.rocket_flip_slots,
            &self.banana_toss_slots,
            &self.banana_peel_slots,
            &self.banana_spin_slots,
            &self.cloud_grow_slots,
            &self.cloud_wall_slots,
            &self.cloud_fade_slots,
            &self.ufo_in_slots,
            &self.ufo_hover_slots,
            &self.ufo_out_slots,
            &self.emp_zap_slots,
            &self.devil_pre_slots,
            &self.devil_act_slots,
            &self.devil_esc_slots,
            &self.shield_dome_slots,
            &self.shield_burst_slots,
            &self.angel_wing_slots,
            &self.angel_defend_slots,
            &self.magnet_beam_slots,
        ];
        for list in all {
            for slot in list {
                slot.set_visible(gpu_scene, false);
            }
        }
    }
}

#[inline]
fn level_horizontal_rot(rot: Mat3) -> Mat3 {
    let col2 = Vec3::Z;
    let col1 = Vec3::new(rot.y_axis.x, rot.y_axis.y, 0.0).normalize_or(-Vec3::Y);
    let col0 = col1.cross(col2).normalize_or(Vec3::X);
    Mat3::from_cols(col0, col1, col2)
}

#[inline]
fn level_rot_from_forward(fwd: Vec3) -> Mat3 {
    let col2 = Vec3::Z;
    let col1 = Vec3::new(-fwd.x, -fwd.y, 0.0).normalize_or(-Vec3::Y);
    let col0 = col1.cross(col2).normalize_or(Vec3::X);
    Mat3::from_cols(col0, col1, col2)
}

/// Maximum discrete press/release transitions buffered per frame (`0x5aa680` DirectInput FIFO = 32).
/// Guide arrow placement over the player kart (world units) and size relative to the shipped model.
const GUIDE_ARROW_LIFT: f32 = 3.2;
const GUIDE_ARROW_AHEAD: f32 = 1.5;
const GUIDE_ARROW_SCALE: f32 = 0.8;

const MAX_KEY_EVENTS: usize = 32;

#[derive(Debug, Clone, Copy)]
pub struct InputState {
    pub throttle: bool,
    pub brake: bool,
    pub left: bool,
    pub right: bool,
    /// Active steering direction (`-1` = left, `+1` = right, `0` = neutral) matching `0x836c50`.
    pub last_steer_dir: i8,
    pub drift: bool,
    pub item_or_boost: bool,
    pub reset: bool,
    /// Bitmasks for dual-bound physical keys (e.g. `ArrowUp`/`KeyW`, `ShiftLeft`/`ShiftRight`) so
    /// releasing one physical key while the alternate binding stays held never drops input.
    #[doc(hidden)]
    pub throttle_mask: u8,
    #[doc(hidden)]
    pub brake_mask: u8,
    #[doc(hidden)]
    pub left_mask: u8,
    #[doc(hidden)]
    pub right_mask: u8,
    #[doc(hidden)]
    pub drift_mask: u8,
    #[doc(hidden)]
    pub item_mask: u8,
    /// Latched rising edge for `Ctrl`/`Space` so fast `<16 ms` taps are never dropped between frames.
    #[doc(hidden)]
    pub item_press_pending: bool,
    /// Latched falling edge for `Ctrl`/`Space` so quick hold-and-release missile shots never drop.
    #[doc(hidden)]
    pub item_release_pending: bool,
    /// Chronological DirectInput-style discrete event FIFO replayed in exact order by `GoPlayKart`.
    #[doc(hidden)]
    pub key_events: [KartKeyEvent; MAX_KEY_EVENTS],
    #[doc(hidden)]
    pub key_event_len: u8,
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            throttle: false,
            brake: false,
            left: false,
            right: false,
            last_steer_dir: 0,
            drift: false,
            item_or_boost: false,
            reset: false,
            throttle_mask: 0,
            brake_mask: 0,
            left_mask: 0,
            right_mask: 0,
            drift_mask: 0,
            item_mask: 0,
            item_press_pending: false,
            item_release_pending: false,
            key_events: [KartKeyEvent {
                key: KartKey::Accel,
                down: false,
            }; MAX_KEY_EVENTS],
            key_event_len: 0,
        }
    }
}

impl InputState {
    #[inline]
    fn push_event(&mut self, key: KartKey, down: bool) {
        let len = self.key_event_len as usize;
        if len < MAX_KEY_EVENTS {
            self.key_events[len] = KartKeyEvent { key, down };
            self.key_event_len = (len + 1) as u8;
        }
    }

    #[inline]
    pub fn events(&self) -> &[KartKeyEvent] {
        &self.key_events[..self.key_event_len as usize]
    }

    #[inline]
    pub fn clear_events(&mut self) {
        self.key_event_len = 0;
        self.item_press_pending = false;
        self.item_release_pending = false;
    }

    #[inline]
    pub fn set_throttle(&mut self, down: bool) {
        if self.throttle != down {
            self.throttle = down;
            self.push_event(KartKey::Accel, down);
        }
    }

    #[inline]
    pub fn set_throttle_bit(&mut self, bit: u8, down: bool) {
        if down {
            self.throttle_mask |= bit;
        } else {
            self.throttle_mask &= !bit;
        }
        self.set_throttle(self.throttle_mask != 0);
    }

    #[inline]
    pub fn set_brake(&mut self, down: bool) {
        if self.brake != down {
            self.brake = down;
            self.push_event(KartKey::Brake, down);
        }
    }

    #[inline]
    pub fn set_brake_bit(&mut self, bit: u8, down: bool) {
        if down {
            self.brake_mask |= bit;
        } else {
            self.brake_mask &= !bit;
        }
        self.set_brake(self.brake_mask != 0);
    }

    #[inline]
    pub fn set_drift(&mut self, down: bool) {
        if self.drift != down {
            self.drift = down;
            self.push_event(KartKey::Shift, down);
        }
    }

    #[inline]
    pub fn set_drift_bit(&mut self, bit: u8, down: bool) {
        if down {
            self.drift_mask |= bit;
        } else {
            self.drift_mask &= !bit;
        }
        self.set_drift(self.drift_mask != 0);
    }

    #[inline]
    pub fn set_item_bit(&mut self, bit: u8, down: bool) {
        let bit_was_down = (self.item_mask & bit) != 0;
        if down {
            self.item_mask |= bit;
        } else {
            self.item_mask &= !bit;
        }
        self.item_or_boost = self.item_mask != 0;
        // Fire on each distinct physical key press (even if a sibling key like Space/R-Ctrl
        // had a dropped keyup), so a stale bit in `item_mask` can never kill Ctrl N2O.
        if down && !bit_was_down {
            self.item_press_pending = true;
        } else if !down && !self.item_or_boost && bit_was_down {
            self.item_release_pending = true;
        }
    }

    pub fn set_left(&mut self, down: bool) {
        if self.left == down {
            return;
        }
        self.left = down;
        if down {
            self.last_steer_dir = -1;
        } else if self.last_steer_dir == -1 || (!self.left && !self.right) {
            // `0x836c9f`: releasing the active steer key drops to neutral (`steerKey(0)`)
            // even if the opposite arrow key stayed held.
            self.last_steer_dir = 0;
        }
        self.push_event(KartKey::Left, down);
    }

    #[inline]
    pub fn set_left_bit(&mut self, bit: u8, down: bool) {
        if down {
            self.left_mask |= bit;
        } else {
            self.left_mask &= !bit;
        }
        self.set_left(self.left_mask != 0);
    }

    pub fn set_right(&mut self, down: bool) {
        if self.right == down {
            return;
        }
        self.right = down;
        if down {
            self.last_steer_dir = 1;
        } else if self.last_steer_dir == 1 || (!self.left && !self.right) {
            self.last_steer_dir = 0;
        }
        self.push_event(KartKey::Right, down);
    }

    #[inline]
    pub fn set_right_bit(&mut self, bit: u8, down: bool) {
        if down {
            self.right_mask |= bit;
        } else {
            self.right_mask &= !bit;
        }
        self.set_right(self.right_mask != 0);
    }

    pub fn to_kart_input(self) -> KartInput {
        KartInput {
            throttle: if self.throttle { 1.0 } else { 0.0 },
            brake: if self.brake { 1.0 } else { 0.0 },
            steer: if !self.left && !self.right {
                0.0
            } else {
                self.last_steer_dir.clamp(-1, 1) as f32
            },
            left_down: Some(self.left),
            right_down: Some(self.right),
            drift: self.drift,
            trigger_booster: false,
        }
    }
}

/// Animated booster transformation module instance (`mod1..mod6` driven verbatim by `f00.1s`+`f01.1s`).
#[derive(Debug, Clone)]
pub struct TransformModInstance {
    pub group: usize,
    pub module: AnimatedKartModule,
}

/// Oriented exhaust/fire port GPU group riding its owning transformation module.
#[derive(Debug, Clone)]
pub struct FlamePortInstance {
    pub anchor: KartPortAnchor,
    pub group: usize,
}

/// Persistent world-space tire skid-mark quad segment (`effect/skidMark/skidMark.png`).
#[derive(Debug, Clone, Copy)]
struct SkidQuad {
    p0: Vec3,
    p1: Vec3,
    right: Vec3,
    up: Vec3,
    born_s: f32,
}

/// Camera-facing drift smoke particle (`effect/drift/drift.png`).
#[derive(Debug, Clone, Copy)]
struct DriftSmokePuff {
    pos: Vec3,
    vel: Vec3,
    born_s: f32,
    life_s: f32,
    size0: f32,
}

/// Visual sub-pool for one sprayed 3D heart particle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeartSpriteKind {
    /// Glossy 3D solid pink heart (`effect/booster/lovelove1/발렌타인-부스터4.png`, alpha-blended).
    SolidPink,
    /// Radiant neon-pink glowing heart (`effect/boosterFlare/heart/heart_f1@zz.png`, additive).
    GlowPink,
    /// Radiant electric-blue Team Boost heart (`effect/boosterFlare/heart/heart_f2@zz.png`, additive).
    GlowBlue,
}

/// Camera-facing 3D heart booster particle sprayed from `BoosterStyle::HeartSpray` karts
/// (`effect/booster/lovelove1/발렌타인-부스터4.png` + `effect/boosterFlare/heart/heart_f1@zz.png` / `heart_f2@zz.png`).
#[derive(Debug, Clone, Copy)]
struct HeartSprayParticle {
    pos: Vec3,
    vel: Vec3,
    born_s: f32,
    life_s: f32,
    size0: f32,
    size1: f32,
    roll0: f32,
    roll_amp: f32,
    sway_phase: f32,
    sway_amp: f32,
    tint: [f32; 3],
    kind: HeartSpriteKind,
}

/// Per-kart booster visual family resolved directly from `kart/<folder>/param.bml` `BoosterType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoosterStyle {
    /// Classic KartRider flame / thermal-corona exhaust (`cotton6`, `default`, `plasma*`, etc.).
    Standard,
    /// Heart-spraying exhaust (`lovelove1`, `lovelove10`, `heart` — 摇篮车 `couple1` / `couple2` /
    /// `loveme_z7`, Valentine `lovelove1..12`, `whiteAngel`, `bike24`, `sweepi2`).
    HeartSpray,
    /// Z7-generation supersonic plasma exhaust (`BoosterType="zero5"`, e.g. `Brutus_Z7`,
    /// `cotton11`, `cotton12`, `justice_Z7`, `lodi6_Z7ventus`, `bike22..26`, `HelloKitty_S`).
    ZeroZ7,
}

/// Classifies a kart's booster VFX family from its `param.bml` `BoosterType` / `BoosterType0..4`.
pub fn booster_style_for(booster_type: &str, all_types: &[String]) -> BoosterStyle {
    let is_heart = |s: &str| {
        let low = s.trim().to_ascii_lowercase();
        low.starts_with("lovelove") || low == "heart"
    };
    let is_zero_z7 = |s: &str| s.trim().to_ascii_lowercase().starts_with("zero");
    if is_heart(booster_type) || all_types.iter().any(|t| is_heart(t)) {
        BoosterStyle::HeartSpray
    } else if is_zero_z7(booster_type) || all_types.iter().any(|t| is_zero_z7(t)) {
        BoosterStyle::ZeroZ7
    } else {
        BoosterStyle::Standard
    }
}

const MAX_SKID_QUADS: usize = 360;
const MAX_SMOKE_PUFFS: usize = 42;
const MAX_HEART_SPRAY: usize = 96;
const MAX_HEART_GLOW: usize = 48;
const MAX_CONFETTI_STARS: usize = 48;
const MAX_CONFETTI_TRIS: usize = 48;
/// Authentic KartRider character scale inside cockpit (`0x008b38c0` + `0x006418b0`: `s = [1, 1, 1]`).
const CHAR_SEATED_SCALE: f32 = 1.0;

/// Dynamic GPU scene group handles for one animated kart + seated driver + exhaust/drift FX.
#[derive(Debug, Clone)]
pub struct KartVisualRig {
    pub body_group: usize,
    pub shadow_group: usize,
    pub wheel_groups: [Option<(Vec3, usize)>; 4],
    pub handle_group: Option<(Vec3, usize)>,
    pub transform_mods: Vec<TransformModInstance>,
    pub transform_duration_ms: f32,
    pub booster_style: BoosterStyle,
    pub tachometer_kind: TachometerKind,
    pub char_group: Option<usize>,
    pub char_face_group: Option<usize>,
    pub char_face_win_group: Option<usize>,
    pub char_face_lose_group: Option<usize>,
    /// Mini / Start boost additive flame jets anchored at closed `Port0..1` (`mod1c`, `mod1d`).
    pub flame_mini_groups: Vec<FlamePortInstance>,
    /// Transformed N2O booster blazing torch / Z7 plasma plumes anchored at `FirePort0..4`.
    pub flame_fire_groups: Vec<FlamePortInstance>,
    /// True camera-facing incandescent nozzle flare billboards (`6buster001.png` / `nova_red.png`) on `FirePort0..4`.
    pub flame_flare_groups: Vec<FlamePortInstance>,
    /// Z7 Team N2O electric cyan-blue plasma plumes (`effect/booster/zero5/booster_line_blue.png`).
    pub flame_fire_team_groups: Vec<FlamePortInstance>,
    /// Z7 Team N2O electric cyan-blue plasma ring flares (`effect/boosterFlare/zero5/buster_blue.png`).
    pub flame_flare_team_groups: Vec<FlamePortInstance>,
    /// Iconic Cotton SR-X9 central 3D blazing heart-shaped torch uniting the 3 center exhausts.
    pub flame_heart_group: Option<usize>,
    /// Large camera-facing incandescent central bloom at the heart-torch mouth.
    pub flame_heart_flare_group: Option<usize>,
    /// Expanding Nitro ignition shockwave ring (`부스터링01.png` or Z7 `boosterwave_red.png`).
    pub boost_ring_group: Option<usize>,
    /// Z7 Team N2O electric blue shockwave ring (`effect/boosterWave/boosterwave3.png`).
    pub boost_ring_team_group: Option<usize>,
    pub spark_group: usize,
    pub seat_pos: Vec3,
    pub rear_wheel_ground: [Vec3; 2],
    pub z_lift: f32,
    pub half_width: f32,
    pub half_length: f32,
}

#[derive(Debug, Clone, Copy)]
struct KartRenderPose {
    pos: Vec3,
    forward: Vec3,
    up: Vec3,
}

impl KartRenderPose {
    #[inline]
    fn lerp_guarded(prev: Self, curr: Self, alpha: f32) -> Self {
        let a = alpha.clamp(0.0, 1.0);
        if a >= 0.999 || prev.pos.distance_squared(curr.pos) > 16.0 {
            return curr;
        }
        Self {
            pos: prev.pos.lerp(curr.pos, a),
            forward: prev.forward.lerp(curr.forward, a).normalize_or(curr.forward),
            up: prev.up.lerp(curr.up, a).normalize_or(curr.up),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ActiveBgmState {
    None,
    LobbyRoom,
    Track(String),
    AwardPodium,
}

pub struct KartRiderSession {
    pub vfs: Arc<Vfs>,
    pub catalog: TrackCatalog,
    pub kart_catalog: KartCatalog,
    pub kart_config_table: KartConfigTable,
    pub menu: MenuState,
    pub world: RaceWorld,
    pub hud: ParsedHud,
    pub render_opts: RenderOptions,
    pub camera: Camera,
    pub gpu_scene: GpuScene,
    pub player_group: usize,
    pub remote_groups: Vec<usize>,
    pub ai_groups: Vec<usize>,
    pub player_rig: Option<KartVisualRig>,
    pub player_char_rig: Option<LiveCharacterRig>,
    char_eval_scratch: CharEvalScratch,
    char_verts_scratch: Vec<MeshVertex>,
    mod_states_scratch: Vec<(Mat4, bool)>,
    player_mod_states_scratch: Vec<(Mat4, bool)>,
    skid_ray_scratch: Vec<usize>,
    events_scratch: Vec<RaceEvent>,
    summaries_scratch: RefCell<Vec<RacerSummary>>,
    overlay_quads_scratch: RefCell<Vec<UiQuad>>,
    pub remote_rigs: Vec<KartVisualRig>,
    pub ai_rigs: Vec<KartVisualRig>,
    pub ghost_rig: Option<KartVisualRig>,
    pub cube_groups: Vec<usize>,
    /// Authentic 3D `ToLucci` gold coins (`item/lucci/item00.1s`, spinning at 4s period per `0x596350`).
    pub lucci_groups: Vec<usize>,
    /// Pool of 3D in-flight Rocket/WaterFly projectiles (`item/rocket/item01.1s`, corkscrew + flames).
    pub missile_groups: Vec<usize>,
    missile_slots: Vec<AnimatedPropSlot>,
    /// Pool of 3D rocket impact explosions (`item/rocket/item02.1s`, `1500 ms` `Affect` state).
    explosion_slots: Vec<AnimatedPropSlot>,
    active_explosions: Vec<ActiveRocketExplosion>,
    /// Latest interpolated 3D camera + crosshair target anchors for `build_overlay_quads_into`.
    last_hud_cam_ctx: Option<HudCameraContext>,
    /// Pool of animated 3D WaterBomb launch/skyfall orbs (`item/waterBomb/item00.1s`, `Use` `1000 ms`).
    wb_launch_slots: Vec<AnimatedPropSlot>,
    /// Pool of animated 3D WaterBomb erupting water domes (`item/waterBomb/item01.1s`, `Set` `1000 ms`).
    wb_dome_slots: Vec<AnimatedPropSlot>,
    /// Pool of animated 3D WaterBomb floating water balloons (`item/waterBomb/fired02.1s`, `Affect` `2000 ms`).
    wb_balloon_slots: Vec<AnimatedPropSlot>,
    active_water_balloons: Vec<ActiveWaterBalloon>,
    /// Complete native 3D `.1s` FX pools for all remaining classic items + ItemCube shatter.
    item_fx: ItemFxPools,
    /// True when `cube_groups` uses native VFS `itemCube/<theme>/zz/itemCube.1s` (already Z-lifted).
    cube_is_native_1s: bool,
    /// 3D Red Flag & Scoring Zone beacon (`item/teamFlag/{RedFlag,zoneFlag}.1s`) for `0x26`.
    pub flag_group: Option<usize>,
    pub flag_zone_group: Option<usize>,
    /// Original 3D guide arrow (`stage/challengeL1/arrow.1s`) that floats over the kart and points at
    /// the next check-point arch (`0x44` `arrow='true'`), with the model's local centre.
    pub guide_arrow_group: Option<(usize, Vec3)>,
    /// Per-AI native target dummy 3D model group + Z lift (`stage/challengeItem/{target2,target,iron,scaver,brodi}.1s`).
    pub target_dummy_groups: Vec<Option<(usize, f32)>>,
    pub kart_z_lifts: Vec<f32>,
    skid_mark_group: Option<usize>,
    skid_quads: VecDeque<SkidQuad>,
    skid_verts_scratch: Vec<MeshVertex>,
    skid_uploaded_nonempty: bool,
    skid_dirty: bool,
    last_skid_upload_s: f32,
    prev_skid_pair: Option<[Vec3; 2]>,
    drift_smoke_group: Option<usize>,
    smoke_puffs: Vec<DriftSmokePuff>,
    smoke_verts_scratch: Vec<MeshVertex>,
    smoke_uploaded_nonempty: bool,
    last_smoke_spawn_s: f32,
    last_exhaust_puff_s: f32,
    /// Dynamic glossy 3D pink heart spray pool (`effect/booster/lovelove1/발렌타인-부스터4.png`).
    heart_spray_group: Option<usize>,
    /// Dynamic glowing neon pink heart halo pool (`effect/boosterFlare/heart/heart_f1@zz.png`).
    heart_glow_group: Option<usize>,
    /// Dynamic glowing electric-blue Team Boost heart pool (`effect/boosterFlare/heart/heart_f2@zz.png`).
    heart_team_group: Option<usize>,
    heart_particles: Vec<HeartSprayParticle>,
    heart_verts_scratch: Vec<MeshVertex>,
    heart_glow_verts_scratch: Vec<MeshVertex>,
    heart_team_verts_scratch: Vec<MeshVertex>,
    heart_uploaded_nonempty: bool,
    heart_glow_uploaded_nonempty: bool,
    heart_team_uploaded_nonempty: bool,
    player_last_heart_spawn_s: f32,
    prev_n2o_active: bool,
    n2o_ignite_s: f32,
    /// Smoothed live FPS and render/frame time in ms updated by the native window loop.
    pub live_fps: f32,
    pub live_frame_ms: f32,
    pub overlay: OverlayRenderer,
    pub ui_tex: UiTextures,
    pub bank: AudioBank,
    pub mixer: AudioMixer,
    pub _audio_out: Option<AudioOutput>,
    active_bgm: ActiveBgmState,
    active_bgm_path: Option<String>,
    /// When `true` (e.g. Campaign/Story/License overlay open or mission pack download in progress),
    /// `sync_bgm_for_stage()` is strictly suppressed so Lobby/Track BGM can NEVER overlap external BGM!
    pub bgm_suppressed: bool,
    prev_item_pressed: bool,
    prev_reset_pressed: bool,
    last_brake_input: f32,
    // Sub-step render interpolation state (`prev` -> `curr` over the final `2 ms` physics tick)
    prev_player_pose: Option<KartRenderPose>,
    prev_ai_poses: Vec<KartRenderPose>,
    prev_remote_poses: Vec<KartRenderPose>,
    prev_ghost_pose: Option<KartRenderPose>,
    render_interp_alpha: f32,
    // Smooth character & kart transformation animation state
    player_transform_t: f32,
    char_steer_smooth: f32,
    char_boost_smooth: f32,
    char_reverse_smooth: f32,
    last_char_skin_s: f32,
    char_pose_initialized: bool,
    char_prev_flags: u8,
    char_prev_pose: [f32; 4],
    last_char_head_local: Mat4,
    // Exact `DriveCameraman` (`0x568b10`) state
    cam_initialized: bool,
    cam_ever_airborne: bool,
    cam_quat: Quat,
    // Exact `MiniMap` (`0x749cf0..0x74b940`) camera slerp (`1500ms`) & `C`-key whole-track toggle
    minimap_cam_quat: Quat,
    minimap_whole_map: bool,
    cam_speed_smooth: f32,
    cam_z_smooth: f32,
    cam_hfov_43_deg: f32,
    cam_last_airborne_ms: u32,
    cam_last_grounded_ms: u32,
    pub finish_cam_elapsed_ms: f32,
    remote_anim: Vec<OpponentAnimState>,
    ai_anim: Vec<OpponentAnimState>,
    ghost_anim: OpponentAnimState,
    pub menu_anim_s: f32,
    menu_anim_last_s: f32,
    menu_anim_rr_cursor: usize,
    rider_anim_previews: HashMap<String, AnimatedRiderPreview>,
    chat_clips: HashMap<u8, CharacterClip>,
    // Dedicated post-race 3D Award Pedestal Stage (`GameFinalIndiStage` / `GameFinalTeamStage`)
    pub award_podium: Option<AwardPodiumState>,
    sky_group: Option<usize>,
    track_group: Option<usize>,
    sky_animator: TrackAnimator,
    track_animator: TrackAnimator,
    track_anim_elapsed_ms: f32,
    award_pedestal_group: Option<usize>,
    award_confetti_star_group: Option<usize>,
    award_confetti_tri_group: Option<usize>,
    award_slot_positions: Vec<(String, Vec3)>,
    award_pedestal_min_z: f32,
    confetti_star_verts_scratch: Vec<MeshVertex>,
    confetti_tri_verts_scratch: Vec<MeshVertex>,
    saved_race_sun_dir: Option<[f32; 3]>,
    /// Original KartRider rear-view mirror (`백미러`): small offscreen camera looking back from the
    /// player kart, shown bottom-left while another racer is close behind.
    rear_mirror: Option<RearMirrorTarget>,
    rear_mirror_visible: bool,
    /// 0..=1 panel alpha: the original fades the mirror in over ~0.35 s and holds it briefly
    /// after the rider leaves the trigger window (so it doesn't blink).
    rear_mirror_alpha: f32,
    rear_mirror_hold_until_ms: u32,
    rear_mirror_last_ms: u32,
    /// True while dragging the Time Attack watch-mode playback scrubber bar.
    pub replay_scrubbing: bool,
}

/// Offscreen colour/depth target for the rear-view mirror HUD.
struct RearMirrorTarget {
    tex_id: UiTexId,
    view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
}

/// Original rear-view mirror geometry (KartRider Q&A: sees 3 kart lengths behind, 1.5 kart widths wide).
const REAR_MIRROR_KART_LEN_M: f32 = 4.5;
const REAR_MIRROR_BEHIND_M: f32 = 3.0 * REAR_MIRROR_KART_LEN_M;
// The Q&A's "1.5 车位距" is in the same unit as the 3 车位距 distance: car lengths
// (not car widths — that made the window 2.4x too narrow and caused flicker).
const REAR_MIRROR_HALF_WIDTH_M: f32 = 0.75 * REAR_MIRROR_KART_LEN_M;
/// Timing measured from 30 fps original footage: ~0.35 s alpha fade-in, quick fade-out.
const REAR_MIRROR_FADE_IN_MS: f32 = 350.0;
const REAR_MIRROR_FADE_OUT_MS: f32 = 120.0;
/// Short grace period after leaving the window (prevents the mirror blinking).
const REAR_MIRROR_HOLD_MS: u32 = 500;
/// Mirror panel geometry measured from the original (4:3 game content, 960x720 inside a
/// 1280x720 recording with blurred side bars): 169x204 px box at x=9 (9 px from the left edge),
/// y=484 (ratio 0.828) — it hugs the lower-left corner.
const REAR_MIRROR_X_FRAC: f32 = 9.0 / 720.0;
const REAR_MIRROR_Y_FRAC: f32 = 484.0 / 720.0;
const REAR_MIRROR_W_FRAC: f32 = 169.0 / 720.0;
const REAR_MIRROR_H_FRAC: f32 = 204.0 / 720.0;
const REAR_MIRROR_BORDER_FRAC: f32 = 2.5 / 720.0;
const REAR_MIRROR_TEX_W: u32 = 254;
const REAR_MIRROR_TEX_H: u32 = 307;

struct OpponentAnimState {
    wheel_spin: f32,
    transform_t: f32,
    char_rig: Option<LiveCharacterRig>,
    steer_smooth: f32,
    boost_smooth: f32,
    last_skin_s: f32,
    skin_stagger_slot: u8,
    pose_initialized: bool,
    last_head_local: Mat4,
    prev_skid_pair: Option<[Vec3; 2]>,
    last_smoke_s: f32,
    last_heart_spawn_s: f32,
    finish_anim_ms: f32,
}

impl OpponentAnimState {
    fn new(char_rig: Option<LiveCharacterRig>, skin_stagger_slot: u8) -> Self {
        Self {
            wheel_spin: 0.0,
            transform_t: 0.0,
            char_rig,
            steer_smooth: 0.0,
            boost_smooth: 0.0,
            last_skin_s: -1.0,
            skin_stagger_slot,
            pose_initialized: false,
            last_head_local: Mat4::IDENTITY,
            prev_skid_pair: None,
            last_smoke_s: -1.0,
            last_heart_spawn_s: -1.0,
            finish_anim_ms: 0.0,
        }
    }
}

struct AnimatedRiderPreview {
    gpu_scene: GpuScene,
    depth_view: wgpu::TextureView,
    wheel_xforms: Vec<(usize, Vec3)>,
    handle_xform: Option<(usize, Vec3)>,
    char_grp: Option<(usize, Vec3)>,
    char_face_grp: Option<usize>,
    char_rig: Option<LiveCharacterRig>,
    char_eval_scratch: CharEvalScratch,
    char_verts_scratch: Vec<MeshVertex>,
    head_local: Mat4,
    was_chatting: bool,
    camera: Camera,
    opts: RenderOptions,
    meta: UiTexMeta,
    phase: f32,
}

impl KartRiderSession {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(
        gpu: &KrGpu,
        data_dir: &Path,
        initial_cfg: RaceConfig,
        with_audio_output: bool,
    ) -> Result<Self, String> {
        let vfs = Arc::new(Vfs::open_data_dir(data_dir).map_err(|e| format!("open Vfs: {e}"))?);
        Self::boot(
            gpu,
            vfs,
            data_dir.parent(),
            initial_cfg,
            RENDER_WIDTH as f32 / RENDER_HEIGHT as f32,
            with_audio_output,
        )
    }

    /// Lighter single-Vfs constructor used cleanly by both binary & tests.
    pub fn boot(
        gpu: &KrGpu,
        vfs: Arc<Vfs>,
        profile_dir: Option<&Path>,
        initial_cfg: RaceConfig,
        aspect: f32,
        with_audio_output: bool,
    ) -> Result<Self, String> {
        Self::boot_with_kart_configs(
            gpu,
            vfs,
            profile_dir,
            initial_cfg,
            KartConfigTable::default(),
            aspect,
            with_audio_output,
        )
    }

    /// Boots a full session with an optional per-kart JSON override table (`--kart-config`),
    /// immediately compiling `initial_cfg` into GPU buffers.
    pub fn boot_with_kart_configs(
        gpu: &KrGpu,
        vfs: Arc<Vfs>,
        profile_dir: Option<&Path>,
        initial_cfg: RaceConfig,
        kart_config_table: KartConfigTable,
        aspect: f32,
        with_audio_output: bool,
    ) -> Result<Self, String> {
        Self::boot_with_kart_configs_opt(
            gpu,
            vfs,
            profile_dir,
            initial_cfg,
            kart_config_table,
            aspect,
            with_audio_output,
            true,
        )
    }

    /// Like [`Self::boot_with_kart_configs`], but lets callers that open straight into the 2D
    /// Lobby (`load_initial_race = false`) skip compiling & upscaling a throwaway 3D track at
    /// boot — saving ~100 MB of idle VRAM and cutting login-to-lobby load time.
    #[allow(clippy::too_many_arguments)]
    pub fn boot_with_kart_configs_opt(
        gpu: &KrGpu,
        vfs: Arc<Vfs>,
        profile_dir: Option<&Path>,
        initial_cfg: RaceConfig,
        kart_config_table: KartConfigTable,
        aspect: f32,
        with_audio_output: bool,
        load_initial_race: bool,
    ) -> Result<Self, String> {
        let catalog = TrackCatalog::load(&vfs);
        let kart_catalog = KartCatalog::load(&vfs);
        #[cfg(not(target_arch = "wasm32"))]
        let rider = profile_dir
            .map(|d| d.join("rider_profile.json"))
            .filter(|p| p.exists())
            .map(|p| load_rider_state(&p));
        #[cfg(target_arch = "wasm32")]
        let rider = {
            let _ = profile_dir;
            None
        };
        let mut menu = MenuState::from_catalog_vfs(&catalog, &kart_catalog, rider.as_ref(), Some(&vfs));
        if let Some(pos) = menu
            .track_ids
            .iter()
            .position(|t| t.eq_ignore_ascii_case(&initial_cfg.track_id))
        {
            menu.track_idx = pos;
        }
        menu.speed_type = initial_cfg.speed_type;
        menu.ai_count = initial_cfg.ai_count;
        if let Some(folder) = &initial_cfg.kart_folder {
            menu.select_kart_folder(folder);
        } else {
            menu.select_kart_id(initial_cfg.kart_id);
        }

        gpu.load_boost_blur_mask(&vfs);

        let mut overlay =
            OverlayRenderer::new_with_msaa(&gpu.device, &gpu.queue, gpu.target_format, gpu.msaa_samples);
        let ui_tex = UiTextures::load(&gpu.device, &gpu.queue, &mut overlay, &vfs);
        let bank = AudioBank::from_vfs(&vfs);
        let mixer = AudioMixer::new();
        let _audio_out = if with_audio_output {
            AudioOutput::open_default(mixer.clone()).ok()
        } else {
            None
        };

        let world = RaceWorld::from_vfs(&vfs, initial_cfg.clone())?;
        let hud = ParsedHud::load_for_mode(&vfs, initial_cfg.mode);
        let empty_scene = gpu.upload_scenes(&vfs, &[]);
        let mut chat_clips = HashMap::new();
        for idx in [1u8, 2, 3, 4, 6, 21, 49] {
            if let Some(clip) = load_character_clip(&vfs, "common", idx as u32) {
                chat_clips.insert(idx, clip);
            }
        }

        let mut this = Self {
            vfs,
            catalog,
            kart_catalog,
            kart_config_table,
            menu,
            world,
            hud,
            render_opts: RenderOptions::default(),
            camera: Camera {
                aspect,
                ..Default::default()
            },
            gpu_scene: empty_scene,
            player_group: 0,
            remote_groups: Vec::new(),
            ai_groups: Vec::new(),
            player_rig: None,
            player_char_rig: None,
            char_eval_scratch: CharEvalScratch::default(),
            char_verts_scratch: Vec::with_capacity(2048),
            mod_states_scratch: Vec::with_capacity(16),
            player_mod_states_scratch: Vec::with_capacity(16),
            skid_ray_scratch: Vec::with_capacity(64),
            events_scratch: Vec::with_capacity(16),
            summaries_scratch: RefCell::new(Vec::with_capacity(16)),
            overlay_quads_scratch: RefCell::new(Vec::with_capacity(512)),
            remote_rigs: Vec::new(),
            ai_rigs: Vec::new(),
            ghost_rig: None,
            cube_groups: Vec::new(),
            lucci_groups: Vec::new(),
            missile_groups: Vec::new(),
            missile_slots: Vec::new(),
            explosion_slots: Vec::new(),
            active_explosions: Vec::with_capacity(4),
            last_hud_cam_ctx: None,
            wb_launch_slots: Vec::new(),
            wb_dome_slots: Vec::new(),
            wb_balloon_slots: Vec::new(),
            active_water_balloons: Vec::with_capacity(8),
            item_fx: ItemFxPools::default(),
            cube_is_native_1s: false,
            flag_group: None,
            flag_zone_group: None,
            guide_arrow_group: None,
            target_dummy_groups: Vec::new(),
            kart_z_lifts: Vec::new(),
            skid_mark_group: None,
            skid_quads: VecDeque::with_capacity(MAX_SKID_QUADS),
            skid_verts_scratch: Vec::with_capacity(MAX_SKID_QUADS * 4),
            skid_uploaded_nonempty: false,
            skid_dirty: false,
            last_skid_upload_s: -1.0,
            prev_skid_pair: None,
            drift_smoke_group: None,
            smoke_puffs: Vec::with_capacity(MAX_SMOKE_PUFFS),
            smoke_verts_scratch: Vec::with_capacity(MAX_SMOKE_PUFFS * 4),
            smoke_uploaded_nonempty: false,
            last_smoke_spawn_s: -1.0,
            last_exhaust_puff_s: -1.0,
            heart_spray_group: None,
            heart_glow_group: None,
            heart_team_group: None,
            heart_particles: Vec::with_capacity(MAX_HEART_SPRAY + MAX_HEART_GLOW),
            heart_verts_scratch: Vec::with_capacity(MAX_HEART_SPRAY * 4),
            heart_glow_verts_scratch: Vec::with_capacity(MAX_HEART_GLOW * 4),
            heart_team_verts_scratch: Vec::with_capacity(MAX_HEART_GLOW * 4),
            heart_uploaded_nonempty: false,
            heart_glow_uploaded_nonempty: false,
            heart_team_uploaded_nonempty: false,
            player_last_heart_spawn_s: -1.0,
            prev_n2o_active: false,
            n2o_ignite_s: -10.0,
            live_fps: 0.0,
            live_frame_ms: 0.0,
            overlay,
            ui_tex,
            bank,
            mixer,
            _audio_out,
            active_bgm: ActiveBgmState::None,
            active_bgm_path: None,
            bgm_suppressed: false,
            prev_item_pressed: false,
            prev_reset_pressed: false,
            last_brake_input: 0.0,
            prev_player_pose: None,
            prev_ai_poses: Vec::with_capacity(8),
            prev_remote_poses: Vec::with_capacity(8),
            prev_ghost_pose: None,
            render_interp_alpha: 1.0,
            player_transform_t: 0.0,
            char_steer_smooth: 0.0,
            char_boost_smooth: 0.0,
            char_reverse_smooth: 0.0,
            last_char_skin_s: -1.0,
            char_pose_initialized: false,
            char_prev_flags: 0,
            char_prev_pose: [0.0; 4],
            last_char_head_local: Mat4::IDENTITY,
            cam_initialized: false,
            cam_ever_airborne: false,
            cam_quat: Quat::IDENTITY,
            minimap_cam_quat: Quat::IDENTITY,
            minimap_whole_map: false,
            cam_speed_smooth: 0.0,
            cam_z_smooth: 0.0,
            cam_hfov_43_deg: 75.0,
            cam_last_airborne_ms: 0,
            cam_last_grounded_ms: 0,
            finish_cam_elapsed_ms: 0.0,
            remote_anim: Vec::new(),
            ai_anim: Vec::new(),
            ghost_anim: OpponentAnimState::new(None, 0),
            menu_anim_s: 0.0,
            menu_anim_last_s: -1.0,
            menu_anim_rr_cursor: 0,
            rider_anim_previews: HashMap::new(),
            chat_clips,
            award_podium: None,
            sky_group: None,
            track_group: None,
            sky_animator: TrackAnimator::default(),
            track_animator: TrackAnimator::default(),
            track_anim_elapsed_ms: 0.0,
            award_pedestal_group: None,
            award_confetti_star_group: None,
            award_confetti_tri_group: None,
            award_slot_positions: Vec::new(),
            award_pedestal_min_z: 0.0,
            confetti_star_verts_scratch: Vec::with_capacity(MAX_CONFETTI_STARS * 4),
            confetti_tri_verts_scratch: Vec::with_capacity(MAX_CONFETTI_TRIS * 4),
            saved_race_sun_dir: None,
            rear_mirror: None,
            rear_mirror_visible: false,
            rear_mirror_alpha: 0.0,
            rear_mirror_hold_until_ms: 0,
            rear_mirror_last_ms: 0,
            replay_scrubbing: false,
        };
        if load_initial_race {
            this.reload_race(gpu, initial_cfg, aspect)?;
        } else {
            // Pre-decode Lobby BGM behind the login overlay so unmasking on Lobby frame 2 never
            // stalls on synchronous Ogg Vorbis decoding.
            this.prewarm_lobby_bgm();
        }
        Ok(this)
    }

    /// Releases the 3D race `GpuScene` and all per-race rig/group indices when returning to 2D
    /// menus (Lobby / Waiting Room / Time Attack) so ~100 MB of track + kart textures do not sit
    /// resident in VRAM while idle in menus.
    pub fn release_race_scene(&mut self, gpu: &KrGpu) {
        self.gpu_scene = gpu.upload_scenes(&self.vfs, &[]);
        self.player_group = 0;
        self.remote_groups.clear();
        self.ai_groups.clear();
        self.player_rig = None;
        self.player_char_rig = None;
        self.remote_rigs.clear();
        self.ai_rigs.clear();
        self.ghost_rig = None;
        self.cube_groups.clear();
        self.lucci_groups.clear();
        self.missile_groups.clear();
        self.missile_slots.clear();
        self.explosion_slots.clear();
        self.active_explosions.clear();
        self.wb_launch_slots.clear();
        self.wb_dome_slots.clear();
        self.wb_balloon_slots.clear();
        self.active_water_balloons.clear();
        self.item_fx = ItemFxPools::default();
        self.flag_group = None;
        self.flag_zone_group = None;
        self.guide_arrow_group = None;
        self.target_dummy_groups.clear();
        self.skid_mark_group = None;
        self.drift_smoke_group = None;
        self.heart_spray_group = None;
        self.heart_glow_group = None;
        self.heart_team_group = None;
        self.sky_group = None;
        self.track_group = None;
        self.sky_animator = TrackAnimator::default();
        self.track_animator = TrackAnimator::default();
        self.award_pedestal_group = None;
        self.award_confetti_star_group = None;
        self.award_confetti_tri_group = None;
        self.award_slot_positions.clear();
        self.last_hud_cam_ctx = None;
        self.replay_scrubbing = false;
    }

    /// Unlocks/starts audio output safely (used on browsers after the first user interaction).
    pub fn start_audio(&mut self) {
        if self._audio_out.is_none() {
            self._audio_out = AudioOutput::open_default(self.mixer.clone()).ok();
            self.sync_bgm_for_stage();
        }
    }

    /// Returns the currently active BGM asset path (e.g. `sound/bgm/main/multi.ogg` in Lobby/Room
    /// or `sound/bgm/village/village_01.ogg` on Village tracks).
    pub fn active_bgm_path(&self) -> Option<&str> {
        self.active_bgm_path.as_deref()
    }

    /// Forces the next `sync_bgm_for_stage()` call to start BGM from the beginning (used on race
    /// reload / retry so track music restarts cleanly at 0:00).
    pub fn reset_bgm_state(&mut self) {
        self.active_bgm = ActiveBgmState::None;
        self.active_bgm_path = None;
    }

    /// Authoritatively suppresses or resumes stage BGM playback so Campaign overlays & transitions
    /// can NEVER overlap with Lobby or Race BGM.
    pub fn set_bgm_suppressed(&mut self, suppressed: bool) {
        self.bgm_suppressed = suppressed;
        if suppressed {
            self.mixer.stop_bgm();
            self.reset_bgm_state();
        } else {
            self.sync_bgm_for_stage();
        }
    }

    /// Resolves the dedicated soundtrack for a race track (e.g. `village_R01` -> `village_01.ogg`,
    /// `maple_R03` with `bgmTheme='maple_2'` -> `sound/bgm/maple_2/...`, etc.).
    pub fn resolve_track_bgm_path(&self, track_id: &str) -> Option<String> {
        let meta = self.catalog.get(track_id);
        let folder = meta.map(|m| m.folder.as_str()).unwrap_or(track_id);
        let theme = infer_theme(folder);
        let bgms = meta
            .and_then(|m| m.bgm_theme.as_deref())
            .map(|bt| self.bank.bgm_tracks_for_theme(bt))
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| self.bank.bgm_tracks_for_theme(&theme));
        if bgms.is_empty() {
            return None;
        }
        // Deterministically map track index (`R01` -> 1, `R02` -> 2, `I03` -> 3...) onto the
        // theme's shipped soundtracks so `village_R01` plays the iconic `village_01.ogg` and
        // sibling tracks rotate through `village_02..04.ogg` cleanly.
        let suffix_num = track_id
            .rsplit(|c: char| !c.is_ascii_digit())
            .find(|s| !s.is_empty())
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(1);
        let idx = suffix_num.saturating_sub(1) % bgms.len();
        Some(bgms[idx].clone())
    }

    /// Decodes Lobby BGM into `self.bank`'s PCM cache without starting playback.
    pub fn prewarm_lobby_bgm(&mut self) {
        let lobby_key = self
            .bank
            .resolve_path("sound/bgm/main/multi")
            .or_else(|| self.bank.resolve_path("sound/bgm/main/title"))
            .map(str::to_string);
        if let Some(path) = lobby_key {
            let _ = self.bank.load(&self.vfs, &path);
        }
    }

    /// Resolves the active race/mission BGM VFS path (without decoding).
    pub fn resolve_active_race_bgm_path(&self) -> Option<String> {
        let track_id = self.world.config.track_id.clone();
        let mission_bgm = self.world.mission.as_ref().and_then(|m| {
            if m.config.source_kind == "license" {
                let slot = ((m.config.tier.saturating_sub(1)) % 3) + 1;
                self.bank
                    .resolve_path(&format!("sound/bgm/single/single_0{slot}"))
                    .or_else(|| self.bank.resolve_path("sound/bgm/single/single_01"))
                    .map(str::to_string)
            } else {
                None
            }
        });
        mission_bgm.or_else(|| self.resolve_track_bgm_path(&track_id))
    }

    /// Decodes the active race / mission track BGM into `self.bank`'s PCM cache without starting
    /// playback so unmasking audio on `3-2-1-GO!` has zero synchronous Vorbis decode stall.
    pub fn prewarm_race_bgm(&mut self) {
        if let Some(path) = self.resolve_active_race_bgm_path() {
            let _ = self.bank.load(&self.vfs, &path);
        }
    }

    /// Caches a clip produced by incremental BGM decoding and starts playback iff the session is
    /// still actively racing on `expected_track_id` with audio unsuppressed.
    pub fn apply_decoded_race_bgm(
        &mut self,
        path: &str,
        expected_track_id: &str,
        clip: Arc<kr_audio::AudioClip>,
    ) {
        self.bank.insert_cached(path, Arc::clone(&clip));
        if self.bgm_suppressed
            || self.menu.open
            || self.award_podium.is_some()
            || self.world.player_finished
            || self.world.phase == RacePhase::Finished
            || self.world.config.track_id != expected_track_id
        {
            return;
        }
        if matches!(&self.active_bgm, ActiveBgmState::Track(id) if id == expected_track_id) {
            return;
        }
        self.mixer.play_bgm(clip, 0.45);
        self.active_bgm = ActiveBgmState::Track(expected_track_id.to_string());
        self.active_bgm_path = Some(path.to_string());
    }

    /// Keeps BGM cleanly synchronized with the active stage using zero per-frame allocations:
    /// - Lobby & Waiting Room (`menu.open == true`): plays classic KartRider lobby music
    ///   (`sound/bgm/main/multi.ogg`, fallback `sound/bgm/main/title.ogg`).
    /// - Active Race (`menu.open == false`): plays the current track's dedicated theme soundtrack
    ///   (e.g. `sound/bgm/village/village_01.ogg`), without interrupting `game_win`/`game_lose`
    ///   finish fanfares once the player crosses the finish line.
    pub fn sync_bgm_for_stage(&mut self) {
        if self.bgm_suppressed {
            return;
        }
        if self.menu.open {
            if self.active_bgm == ActiveBgmState::LobbyRoom {
                return;
            }
            self.mixer.stop_engine();
            self.mixer.stop_drift();
            self.mixer.stop_booster();
            let lobby_key = self
                .bank
                .resolve_path("sound/bgm/main/multi")
                .or_else(|| self.bank.resolve_path("sound/bgm/main/title"))
                .map(str::to_string);
            if let Some(path) = lobby_key {
                if let Ok(clip) = self.bank.load(&self.vfs, &path) {
                    self.mixer.play_bgm(clip, 0.42);
                    self.active_bgm = ActiveBgmState::LobbyRoom;
                    self.active_bgm_path = Some(path);
                }
            }
            return;
        }

        if self.award_podium.is_some()
            || self.world.player_finished
            || self.world.phase == RacePhase::Finished
        {
            return;
        }
        if matches!(&self.active_bgm, ActiveBgmState::Track(id) if id == &self.world.config.track_id)
        {
            return;
        }
        let track_id = self.world.config.track_id.clone();
        let mission_bgm = self.world.mission.as_ref().and_then(|m| {
            if m.config.source_kind == "license" {
                let slot = ((m.config.tier.saturating_sub(1)) % 3) + 1;
                self.bank
                    .resolve_path(&format!("sound/bgm/single/single_0{slot}"))
                    .or_else(|| self.bank.resolve_path("sound/bgm/single/single_01"))
                    .map(str::to_string)
            } else {
                None
            }
        });
        if let Some(path) = mission_bgm.or_else(|| self.resolve_track_bgm_path(&track_id)) {
            if let Ok(clip) = self.bank.load(&self.vfs, &path) {
                self.mixer.play_bgm(clip, 0.45);
                self.active_bgm = ActiveBgmState::Track(track_id);
                self.active_bgm_path = Some(path);
            }
        }
    }

    /// Mounts additional `.rho` pack bytes into `vfs` when no external `Arc<Vfs>` clone is held.
    pub fn mount_pack_bytes(&mut self, file_name: &str, bytes: Vec<u8>) -> Result<bool, String> {
        let vfs = Arc::get_mut(&mut self.vfs)
            .ok_or_else(|| "cannot mutate shared Vfs while extra Arc references exist".to_string())?;
        let mounted = vfs
            .mount_pack_bytes(file_name, bytes)
            .map_err(|e| format!("mount {file_name}: {e}"))?;
        if mounted {
            self.bank.index_vfs(vfs);
        }
        Ok(mounted)
    }

    /// Returns manifest `.rho`/`.krp` filenames needed for `track_id` (3D track + theme geometry
    /// & textures only — excluding music packs so 3D streaming gets 100% of loading bandwidth).
    pub fn missing_packs_for_track(&self, track_id: &str) -> Vec<String> {
        missing_packs_for_track_in_vfs(&self.vfs, &self.catalog, track_id)
    }

    /// Returns manifest BGM `.rho`/`.krp` packs needed for `cfg` that are not yet mounted in `vfs`,
    /// intended to stream asynchronously AFTER critical 3D track/rider packs finish loading.
    pub fn missing_bgm_packs_for_race(&self, cfg: &RaceConfig) -> Vec<String> {
        let mut needed = missing_bgm_packs_for_track_in_vfs(&self.vfs, &self.catalog, &cfg.track_id);
        if cfg.mission.is_some() {
            for arch in &self.vfs.manifest().archives {
                if arch.file_name.eq_ignore_ascii_case("sound_bgm_single.rho")
                    && !self.vfs.has_pack(&arch.file_name)
                    && !needed.iter().any(|x| x.eq_ignore_ascii_case(&arch.file_name))
                {
                    needed.push(arch.file_name.clone());
                }
            }
        }
        needed
    }

    /// Returns manifest `.rho` filenames needed for `cfg` (track, theme, BGM, and all seated
    /// characters — local player, remote room peers, and active Time Attack ghost) that are not
    /// yet mounted in `vfs`.
    /// Builds a ready-to-launch [`RaceConfig`] from a Story Mode or Driver License [`kr_game::MissionConfig`].
    pub fn race_config_from_mission(&self, mcfg: kr_game::MissionConfig) -> RaceConfig {
        let mode = match mcfg.game_type.as_str() {
            "item" => {
                if mcfg.special_drill == "team_item" {
                    GameMode::ItemTeam
                } else {
                    GameMode::ItemIndi
                }
            }
            "speed" => GameMode::SpeedIndi,
            _ => GameMode::TimeAttack,
        };
        let valid_kart_folder = |folder: &str| -> bool {
            self.vfs
                .contains(&format!("KartRider/kart/{folder}/model.1s"))
                || self.vfs.contains(&format!("kart/{folder}/model.1s"))
                || self.kart_catalog.by_folder(folder).is_some()
        };
        let (kart_id, kart_folder) = if mcfg.source_kind == "license" {
            // Native `ChallengeReadyStage::onEnter` (`0x4d9404` & `0x4d9c0f..0x4d9c29`)
            // unconditionally enforces `kart_id = 0` (Practice Kart / 板车) with tier-matched
            // `practice0..4` (or `practiceblack0..4` once bonus exam `0x17` is cleared).
            let tier_lvl = mcfg.tier.saturating_sub(1).min(4);
            let default_practice = format!("practice{tier_lvl}");
            let chosen = mcfg
                .fixed_kart_folder
                .as_deref()
                .filter(|kf| {
                    let low = kf.to_ascii_lowercase();
                    low.starts_with("practice") && valid_kart_folder(kf)
                })
                .map(str::to_string)
                .or_else(|| valid_kart_folder(&default_practice).then_some(default_practice))
                .or_else(|| valid_kart_folder("practice0").then(|| "practice0".to_string()));
            (0i16, chosen)
        } else {
            let kart_id = mcfg
                .fixed_kart_id
                .unwrap_or_else(|| self.menu.current_kart_id());
            let kart_folder = mcfg
                .fixed_kart_folder
                .as_deref()
                .filter(|kf| valid_kart_folder(kf))
                .map(str::to_string)
                .or_else(|| {
                    mcfg.fixed_kart_id.and_then(|kid| {
                        self.kart_catalog
                            .by_id(kid)
                            .map(|e| e.folder.clone())
                            .or_else(|| {
                                valid_kart_folder("practice0").then(|| "practice0".to_string())
                            })
                    })
                })
                .or_else(|| Some(self.menu.current_kart_dir().to_string()));
            (kart_id, kart_folder)
        };
        RaceConfig {
            track_id: mcfg.track_id.clone(),
            mode,
            speed_type: mcfg.speed_type,
            kart_id,
            kart_folder,
            kart_override: None,
            ai_count: mcfg.rivals.len(),
            ai_difficulty_pt: 85,
            laps_override: Some(mcfg.laps.max(1)),
            skip_countdown: false,
            local_slot: 0,
            player_team: kr_game::TeamId::Red,
            player_name: self.menu.rider_name.clone(),
            char_name: self.menu.current_char_name().to_string(),
            remote_racers: Vec::new(),
            ghost_track: None,
            ghost_is_server_record: false,
            replay_watch_mode: false,
            replay_watch_rank: 0,
            db_best_time_ms: None,
            mission: Some(mcfg),
        }
    }

    pub fn missing_packs_for_race(&self, cfg: &RaceConfig) -> Vec<String> {
        let mut needed = self.missing_packs_for_track(&cfg.track_id);
        let mut char_names: Vec<&str> = Vec::new();
        if !cfg.char_name.is_empty() {
            char_names.push(cfg.char_name.as_str());
        }
        for r in &cfg.remote_racers {
            if !r.char_name.is_empty() {
                char_names.push(r.char_name.as_str());
            }
        }
        if let Some(ref gt) = cfg.ghost_track {
            if !gt.char_name.is_empty() {
                char_names.push(gt.char_name.as_str());
            }
        }
        if let Some(ref m) = cfg.mission {
            for r in &m.rivals {
                if !r.char_name.is_empty() {
                    char_names.push(r.char_name.as_str());
                }
            }
            for extra_pack in [
                "stage_challengeItem.rho",
                "stage_challengeFlag.rho",
                "stage_challengeL1.rho",
            ] {
                for arch in &self.vfs.manifest().archives {
                    if arch.file_name.eq_ignore_ascii_case(extra_pack)
                        && !self.vfs.has_pack(&arch.file_name)
                        && !needed.iter().any(|x| x.eq_ignore_ascii_case(&arch.file_name))
                    {
                        needed.push(arch.file_name.clone());
                    }
                }
            }
        }
        for ch in char_names {
            let pack = format!("character_{}.rho", ch.to_ascii_lowercase());
            for arch in &self.vfs.manifest().archives {
                if arch.file_name.eq_ignore_ascii_case(&pack)
                    && !self.vfs.has_pack(&arch.file_name)
                    && !needed.iter().any(|x| x.eq_ignore_ascii_case(&arch.file_name))
                {
                    needed.push(arch.file_name.clone());
                }
            }
        }
        needed
    }

    /// Loads the active room track card previews (`xt_trackCard.png`) plus on-demand offscreen-rendered
    /// 3D kart (`kart:<folder>`) and seated character riding kart (`rider:<char>:<kart>`) previews.
    /// Resolves the preview folder key for a track ID: prefers `track_id` when it ships its own
    /// preview pack (e.g. `desert_R05` has `track_desert_R05.rho` with its own `xt_trackCard.png`),
    /// otherwise falls back to `meta.folder` (e.g. `village_R07` -> `village_A07`).
    fn preview_folder_for<'a>(&'a self, track_id: &'a str) -> &'a str {
        let folder = self
            .catalog
            .get(track_id)
            .map(|m| m.folder.as_str())
            .unwrap_or(track_id);
        if !folder.eq_ignore_ascii_case(track_id) {
            let own_card = format!("track/{track_id}/xt_trackCard.png");
            let own_rho = format!("track_{track_id}.rho");
            let own_krp = format!("track_{track_id}.krp");
            let has_own = self.vfs.contains(&own_card)
                || self.vfs.manifest().archives.iter().any(|a| {
                    a.file_name.eq_ignore_ascii_case(&own_rho)
                        || a.file_name.eq_ignore_ascii_case(&own_krp)
                });
            if has_own {
                return track_id;
            }
        }
        folder
    }

    pub fn ensure_menu_preview(&mut self, gpu: &KrGpu) {
        for glove_asset in self.menu.visible_glove_assets() {
            self.ui_tex.ensure_glove_texture(
                &gpu.device,
                &gpu.queue,
                &mut self.overlay,
                &self.vfs,
                glove_asset,
            );
        }
        for track_id in self.menu.visible_preview_track_ids() {
            let preview_key = self.preview_folder_for(&track_id).to_string();
            self.ui_tex.ensure_track_preview(
                &gpu.device,
                &gpu.queue,
                &mut self.overlay,
                &self.vfs,
                &preview_key,
            );
        }
        for kart_dir in self.menu.visible_preview_kart_dirs() {
            self.render_3d_preview(gpu, &kart_dir, None, false, 480, 270);
        }
        for (ch_name, kart_dir, straight_front) in self.menu.visible_preview_rider_combos_oriented() {
            // Size Waiting Room straight-front slot cards (`320x368`, still >2x physical Retina
            // pixel density on a 1080p slot!) & hero showcase (`448x512`) so 4x MSAA preview
            // updates stay razor-sharp while cutting Lobby GPU fill-rate by ~2x!
            let (pw, ph) = if straight_front {
                (320, 368)
            } else {
                (448, 512)
            };
            self.render_3d_preview(gpu, &kart_dir, Some(&ch_name), straight_front, pw, ph);
        }
    }

    /// Returns deduplicated track folders currently visible in the Waiting Room / Track Picker
    /// whose preview textures (`xt_trackCard.png`) are not yet loaded in `ui_tex.thumbs`
    /// (used on Web to lazy-fetch ~15 KB PNG previews from `/api/tracks/<folder>/preview.png`).
    pub fn missing_preview_track_folders(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for track_id in self.menu.visible_preview_track_ids() {
            let folder = self.preview_folder_for(&track_id);
            let lower = folder.to_ascii_lowercase();
            if !self.ui_tex.thumbs.contains_key(&lower)
                && !out.iter().any(|f| f.eq_ignore_ascii_case(folder))
            {
                out.push(folder.to_string());
            }
        }
        out
    }

    /// Uploads raw PNG preview bytes fetched from the server directly into `ui_tex.thumbs`.
    pub fn register_track_preview_bytes(
        &mut self,
        gpu: &KrGpu,
        track_folder: &str,
        bytes: &[u8],
    ) -> bool {
        self.ui_tex.register_track_preview_bytes(
            &gpu.device,
            &gpu.queue,
            &mut self.overlay,
            track_folder,
            bytes,
        )
    }

    /// Gently animates visible seated Waiting Room / Picker 3D riders (subtle engine suspension bob,
    /// steering wheel wiggle, cheerful rider head/torso breathing sway, AND live 24-bone skeletal
    /// talking/hand-wave animations from `character/common/f10.1s` & `f01..f06.1s` when chatting!).
    pub fn step_menu_preview_animations(&mut self, gpu: &KrGpu, dt_ms: u32) {
        let dt_s = dt_ms.clamp(1, 50) as f32 * 0.001;
        self.menu.step_chat_bubbles(dt_s);
        self.menu_anim_s += dt_s;
        if self.menu_anim_s - self.menu_anim_last_s < 0.033 {
            return;
        }
        self.menu_anim_last_s = self.menu_anim_s;
        let combos = self.menu.visible_preview_rider_combos_oriented();
        if combos.is_empty() {
            return;
        }
        // Stagger idle Waiting Room 3D rider previews (max 2 idle riders per frame in round-robin,
        // while any actively chatting/waving rider ALWAYS renders at full 30 Hz!) so the GPU never
        // takes 8 simultaneous 4x MSAA render passes in one frame (cuts Lobby gpuDone ~32ms -> ~4ms!).
        const MAX_IDLE_PER_TICK: usize = 2;
        let total = combos.len();
        let start_idx = self.menu_anim_rr_cursor % total;
        let mut idle_rendered = 0usize;
        let mut active_keys: Vec<String> = Vec::with_capacity(MAX_IDLE_PER_TICK + 2);
        for offset in 0..total {
            let (ref ch_name, ref kart_dir, straight_front) = combos[(start_idx + offset) % total];
            let prefix = if straight_front { "rider_front" } else { "rider" };
            let map_key = format!(
                "{prefix}:{}:{}",
                ch_name.to_ascii_lowercase(),
                kart_dir.to_ascii_lowercase()
            );
            let chat_anim = self.menu.active_chat_anim_for_rider(ch_name, straight_front);
            let Some(anim) = self.rider_anim_previews.get_mut(&map_key) else {
                continue;
            };
            let urgent = chat_anim.is_some() || anim.was_chatting;
            if !urgent {
                if idle_rendered >= MAX_IDLE_PER_TICK {
                    continue;
                }
                idle_rendered += 1;
            }
            let t = self.menu_anim_s + anim.phase;
            let bob = (t * 3.1).sin() * 0.013;
            let pitch = (t * 2.1).cos() * 0.012;
            let chassis = Mat4::from_translation(Vec3::Z * bob) * Mat4::from_rotation_x(pitch);
            anim.gpu_scene.set_group_transform(&gpu.queue, 0, chassis);
            for &(grp, pivot) in &anim.wheel_xforms {
                let wm = Mat4::from_translation(pivot + Vec3::Z * (bob * 0.35));
                anim.gpu_scene.set_group_transform(&gpu.queue, grp, wm);
            }
            if let Some((grp, pivot)) = anim.handle_xform {
                let hm = chassis
                    * Mat4::from_translation(pivot)
                    * Mat4::from_rotation_z((t * 1.65).sin() * 0.08);
                anim.gpu_scene.set_group_transform(&gpu.queue, grp, hm);
            }
            if let Some((grp, seat_pos)) = anim.char_grp {
                let is_chatting = chat_anim.is_some();
                let (yaw, cpitch, croll, char_bob) = if is_chatting {
                    (
                        (t * 2.2).sin() * 0.06,
                        (t * 3.8).cos() * 0.025,
                        (t * 1.8).sin() * 0.02,
                        (t * 3.8).sin() * 0.012,
                    )
                } else {
                    (
                        (t * 1.35).sin() * 0.12,
                        (t * 2.7).cos() * 0.042,
                        (t * 0.95).sin() * 0.035,
                        (t * 2.7).sin() * 0.016,
                    )
                };
                let cm = chassis
                    * Mat4::from_translation(seat_pos + Vec3::Z * char_bob)
                    * Mat4::from_rotation_z(yaw)
                    * Mat4::from_rotation_x(cpitch)
                    * Mat4::from_rotation_y(croll)
                    * Mat4::from_scale(Vec3::splat(CHAR_SEATED_SCALE));
                anim.gpu_scene.set_group_transform(&gpu.queue, grp, cm);

                if let Some(ref rig) = anim.char_rig {
                    if let Some((anim_idx, elapsed_s, dur_s)) = chat_anim {
                        let clip = self
                            .chat_clips
                            .get(&anim_idx)
                            .or_else(|| self.chat_clips.get(&21));
                        // `f21.1s` (authentic Waiting Room right-hand greeting wave) raises and
                        // waves the right arm/hand during `0..2.30s`, then lowers smoothly onto
                        // the wheel. Emotion clips (`f01..f06`, `f49`) animate up to `3.2s`.
                        let gesture_dur = if anim_idx == 21 {
                            2.45f32.min(dur_s)
                        } else {
                            3.25f32.min(dur_s)
                        };
                        let w = if elapsed_s >= gesture_dur {
                            0.0
                        } else {
                            let fade_in = (elapsed_s / 0.14).clamp(0.0, 1.0);
                            let fade_out = ((gesture_dur - elapsed_s) / 0.28).clamp(0.0, 1.0);
                            fade_in.min(fade_out)
                        };
                        let w_smooth = w * w * (3.0 - 2.0 * w);
                        let head_local = rig.evaluate_clip_with_scratch(
                            clip,
                            elapsed_s * 1000.0,
                            w_smooth,
                            &mut anim.char_eval_scratch,
                            &mut anim.char_verts_scratch,
                        );
                        anim.head_local = head_local;
                        anim.gpu_scene.update_group_opaque_vertices(
                            &gpu.queue,
                            grp,
                            0,
                            &anim.char_verts_scratch,
                        );
                        anim.was_chatting = true;
                    } else if anim.was_chatting {
                        let head_local = rig.evaluate_clip_with_scratch(
                            None,
                            0.0,
                            0.0,
                            &mut anim.char_eval_scratch,
                            &mut anim.char_verts_scratch,
                        );
                        anim.head_local = head_local;
                        anim.gpu_scene.update_group_opaque_vertices(
                            &gpu.queue,
                            grp,
                            0,
                            &anim.char_verts_scratch,
                        );
                        anim.was_chatting = false;
                    }
                }
                if let Some(fgrp) = anim.char_face_grp {
                    anim.gpu_scene
                        .set_group_transform(&gpu.queue, fgrp, cm * anim.head_local);
                }
            }
            active_keys.push(map_key);
        }
        self.menu_anim_rr_cursor = (start_idx + MAX_IDLE_PER_TICK) % total;
        if !active_keys.is_empty() {
            let batch_items: Vec<_> = active_keys
                .iter()
                .filter_map(|k| self.rider_anim_previews.get(k))
                .map(|a| (a.meta, &a.gpu_scene, &a.camera, &a.opts, &a.depth_view))
                .collect();
            gpu.render_previews_batched(&self.overlay, &batch_items);
        }
    }

    fn render_3d_preview(
        &mut self,
        gpu: &KrGpu,
        kart_dir: &str,
        char_name: Option<&str>,
        straight_front: bool,
        width: u32,
        height: u32,
    ) {
        let kart_low = kart_dir.to_ascii_lowercase();
        let (map_key, tex_key) = match char_name {
            Some(ch) => {
                let c_low = ch.to_ascii_lowercase();
                let (mp, tp) = if straight_front {
                    ("rider_front", "__preview_rider_front")
                } else {
                    ("rider", "__preview_rider")
                };
                (
                    format!("{mp}:{c_low}:{kart_low}"),
                    format!("{tp}_{c_low}_{kart_low}"),
                )
            }
            None => (
                format!("kart:{kart_low}"),
                format!("__preview_kart_{kart_low}"),
            ),
        };
        if self.ui_tex.previews.contains_key(&map_key) {
            return;
        }
        if let Some(ch) = char_name {
            if self
                .vfs
                .read(&format!("KartRider/character/{ch}/model.1s"))
                .is_err()
            {
                return;
            }
        }
        let Ok((mut parts, _, _, _, _)) = load_kart_parts(&self.vfs, kart_dir) else {
            return;
        };
        parts.body.merge_static_batches();
        let kart_extra = vec![format!("KartRider/kart/{kart_dir}")];

        let seated_seq = if char_name.is_some() {
            self.vfs
                .read("KartRider/character/common/f00.1s")
                .ok()
                .and_then(|b| parse_reobject(&b).ok())
        } else {
            None
        };
        let live_parts = char_name
            .and_then(|ch| load_live_character_parts(&self.vfs, ch, seated_seq.as_ref()));
        let fallback_char_scene = if char_name.is_some() && live_parts.is_none() {
            char_name.and_then(|ch| load_seated_character(&self.vfs, ch, seated_seq.as_ref()))
        } else {
            None
        };
        if char_name.is_some() && live_parts.is_none() && fallback_char_scene.is_none() {
            return;
        }

        let mut owned: Vec<(CompiledScene, Option<String>, Option<String>, Vec<String>)> = Vec::new();
        let mut xforms: Vec<(usize, Mat4)> = Vec::new();
        let mut wheel_pivots: Vec<(usize, Vec3)> = Vec::new();
        let mut handle_pivot: Option<(usize, Vec3)> = None;
        let mut char_grp: Option<(usize, Vec3)> = None;
        let mut char_face_grp: Option<usize> = None;
        let mut char_rig: Option<LiveCharacterRig> = None;
        let mut init_head_local = Mat4::IDENTITY;
        let mut bmin = parts.body.bounds_min;
        let mut bmax = parts.body.bounds_max;

        let extend_bounds = |scene: &CompiledScene, m: Mat4, bmin: &mut Vec3, bmax: &mut Vec3| {
            let smin = scene.bounds_min;
            let smax = scene.bounds_max;
            for sx in [smin.x, smax.x] {
                for sy in [smin.y, smax.y] {
                    for sz in [smin.z, smax.z] {
                        let p = m.transform_point3(Vec3::new(sx, sy, sz));
                        *bmin = bmin.min(p);
                        *bmax = bmax.max(p);
                    }
                }
            }
        };

        owned.push((parts.body, None, None, kart_extra.clone()));
        for (pivot, mut wscene) in parts.wheels.into_iter().flatten() {
            wscene.merge_static_batches();
            let m = Mat4::from_translation(pivot);
            extend_bounds(&wscene, m, &mut bmin, &mut bmax);
            let grp = owned.len();
            owned.push((wscene, None, None, kart_extra.clone()));
            xforms.push((grp, m));
            wheel_pivots.push((grp, pivot));
        }
        if let Some((pivot, mut hscene)) = parts.handle {
            hscene.merge_static_batches();
            let m = Mat4::from_translation(pivot);
            extend_bounds(&hscene, m, &mut bmin, &mut bmax);
            let grp = owned.len();
            owned.push((hscene, None, None, kart_extra));
            xforms.push((grp, m));
            handle_pivot = Some((grp, pivot));
        }
        if let Some(ch) = char_name {
            let m = Mat4::from_translation(parts.seat_pos)
                * Mat4::from_scale(Vec3::splat(CHAR_SEATED_SCALE));
            let char_dir = vec![format!("KartRider/character/{ch}")];
            if let Some((bscene, fscene, rig)) = live_parts {
                extend_bounds(&bscene, m, &mut bmin, &mut bmax);
                let bgrp = owned.len();
                owned.push((bscene, None, None, char_dir.clone()));
                xforms.push((bgrp, m));
                char_grp = Some((bgrp, parts.seat_pos));
                let mut eval_s = CharEvalScratch::default();
                let mut tmp_v = Vec::new();
                init_head_local = rig.evaluate_clip_with_scratch(None, 0.0, 0.0, &mut eval_s, &mut tmp_v);
                if let Some(mut fs) = fscene {
                    fs.merge_static_batches();
                    let fgrp = owned.len();
                    owned.push((fs, None, None, char_dir));
                    xforms.push((fgrp, m * init_head_local));
                    char_face_grp = Some(fgrp);
                }
                char_rig = Some(rig);
            } else if let Some(mut cscene) = fallback_char_scene {
                cscene.merge_static_batches();
                extend_bounds(&cscene, m, &mut bmin, &mut bmax);
                let grp = owned.len();
                owned.push((cscene, None, None, char_dir));
                xforms.push((grp, m));
                char_grp = Some((grp, parts.seat_pos));
            }
        }

        if !bmin.is_finite() || !bmax.is_finite() {
            bmin = Vec3::new(-0.9, -1.2, 0.0);
            bmax = Vec3::new(0.9, 1.2, 1.4);
        }
        let center = (bmin + bmax) * 0.5;
        let radius = ((bmax - bmin) * 0.5).length().max(0.75);

        let refs: Vec<(&CompiledScene, Option<&str>, Option<&str>, Vec<&str>)> = owned
            .iter()
            .map(|(sc, t, th, ex)| {
                (
                    sc,
                    t.as_deref(),
                    th.as_deref(),
                    ex.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        let mut gpu_scene = gpu.upload_scenes(&self.vfs, &refs);
        for (grp, m) in xforms {
            gpu_scene.set_group_transform(&gpu.queue, grp, m);
        }

        // Kart nose points along `-Y`, up `+Z`.
        // Hero/CharPicker use classic slight-3/4 showcase angle; other 7 room slots face straight forward.
        let (dir, fov_y_deg, scale_k, target) = if char_name.is_some() {
            let dir = if straight_front {
                Vec3::new(0.0, -0.985, 0.175).normalize()
            } else {
                Vec3::new(-0.34, -0.92, 0.21).normalize()
            };
            (dir, 26.0f32, 0.72f32, center - Vec3::Z * 0.02)
        } else {
            (
                Vec3::new(-0.62, -0.72, 0.32).normalize(),
                28.0f32,
                0.80f32,
                center,
            )
        };
        let dist = (radius / (fov_y_deg * 0.5).to_radians().sin()) * scale_k;
        let cam = Camera {
            eye: target + dir * dist,
            target,
            up: Vec3::Z,
            fovy_rad: fov_y_deg.to_radians(),
            aspect: width as f32 / height as f32,
            near: 0.1,
            far: 40.0,
        };
        let opts = RenderOptions {
            clear_color: [0.0, 0.0, 0.0, 0.0],
            sun_dir: [-0.45, -0.68, 0.72],
            ambient: 0.62,
            left_handed_world: false,
            boost_blur_strength: 0.0,
            ..Default::default()
        };
        let meta =
            gpu.render_preview_to_overlay(&mut self.overlay, &tex_key, &gpu_scene, &cam, &opts, width, height);
        self.ui_tex.previews.insert(map_key.clone(), meta);
        if char_name.is_some() {
            let phase = (map_key
                .bytes()
                .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32))
                % 628) as f32
                * 0.01;
            self.rider_anim_previews.insert(
                map_key,
                AnimatedRiderPreview {
                    gpu_scene,
                    depth_view: gpu.create_depth_texture_view(width, height),
                    wheel_xforms: wheel_pivots,
                    handle_xform: handle_pivot,
                    char_grp,
                    char_face_grp,
                    char_rig,
                    char_eval_scratch: CharEvalScratch::default(),
                    char_verts_scratch: Vec::new(),
                    head_local: init_head_local,
                    was_chatting: false,
                    camera: cam,
                    opts,
                    meta,
                    phase,
                },
            );
        }
    }

    pub fn reload_race(&mut self, gpu: &KrGpu, mut cfg: RaceConfig, aspect: f32) -> Result<(), String> {
        let meta = self.catalog.get(&cfg.track_id).cloned();
        let folder = meta
            .as_ref()
            .map(|m| m.folder.clone())
            .unwrap_or_else(|| cfg.track_id.clone());
        let theme = infer_theme(&folder);

        // Lock 3D kart folder and numeric `kart_id` cleanly together via `KartCatalog`!
        if let Some(ref f) = cfg.kart_folder {
            if let Some(entry) = self.kart_catalog.by_folder(f) {
                cfg.kart_id = entry.kart_id;
                cfg.kart_folder = Some(entry.folder.clone());
            }
        } else if let Some(entry) = self.kart_catalog.by_id(cfg.kart_id) {
            cfg.kart_folder = Some(entry.folder.clone());
        }
        let player_dir = cfg
            .kart_folder
            .clone()
            .unwrap_or_else(|| self.menu.current_kart_dir().to_string());
        if cfg.mission.is_none() {
            self.menu.select_track_id(&cfg.track_id);
            self.menu.select_kart_folder(&player_dir);
        }

        // Merge any user per-kart JSON overrides (`--kart-config` / `kart_config.json`) cleanly,
        // except during Driver License exams where authentic Practice Kart physics must remain locked.
        let is_license_exam = cfg
            .mission
            .as_ref()
            .is_some_and(|m| m.source_kind == "license");
        if !is_license_exam {
            if let Some(mut table_ov) = self.kart_config_table.resolve(cfg.kart_id, &player_dir) {
                if let Some(ref explicit) = cfg.kart_override {
                    table_ov.merge_from(explicit);
                }
                cfg.kart_override = Some(table_ov);
            }
        }

        self.world = RaceWorld::from_vfs(&self.vfs, cfg.clone())?;
        self.hud = ParsedHud::load_for_mode(&self.vfs, cfg.mode);
        self.ui_tex
            .ensure_track_assets(&gpu.device, &gpu.queue, &mut self.overlay, &self.vfs, &folder);

        // Pre-decode core SFX (drift, boost, start boost, countdown, finish) during load so racing
        // has zero SFX decode stalls. Skip BGM decoding/playback while loading is suppressed so
        // music never starts prematurely during the race loading phase!
        self.world.prewarm_audio_bank(&self.vfs, &mut self.bank);
        self.reset_bgm_state();
        if !self.bgm_suppressed {
            let _ = self.bank.load(&self.vfs, "sound/bgm/main/multi");
            if let Some(track_bgm) = self.resolve_track_bgm_path(&self.world.config.track_id) {
                let _ = self.bank.load(&self.vfs, &track_bgm);
            }
            self.sync_bgm_for_stage();
        }

        let track_obj = ["track.1s", "track_cn.1s"]
            .iter()
            .find_map(|f| self.vfs.read(&format!("KartRider/track/{folder}/{f}")).ok())
            .and_then(|b| parse_reobject(&b).ok())
            .ok_or_else(|| format!("missing track 1s for {folder}"))?;
        let mut compiled_track = compile_animated_scene(&track_obj, Mat4::IDENTITY);
        compiled_track.static_scene.merge_static_batches();
        let track_scene = compiled_track.static_scene;
        let track_dyn_scenes = compiled_track.dynamic_scenes;
        let mut track_animator = compiled_track.animator;

        let compiled_sky = ["skydome.1s", "skydome_cn.1s"]
            .iter()
            .find_map(|f| self.vfs.read(&format!("KartRider/track/{folder}/{f}")).ok())
            .and_then(|b| parse_reobject(&b).ok())
            .map(|o| {
                let mut c = compile_animated_scene(&o, Mat4::IDENTITY);
                c.static_scene.merge_static_batches();
                c
            });
        let (sky_scene, sky_dyn_scenes, mut sky_animator) = match compiled_sky {
            Some(c) => (Some(c.static_scene), c.dynamic_scenes, c.animator),
            None => (None, Vec::new(), TrackAnimator::default()),
        };

        // Shared seated-driving character skeleton clip (`character/common/f00.1s`).
        let seated_seq = self
            .vfs
            .read("KartRider/character/common/f00.1s")
            .ok()
            .and_then(|b| parse_reobject(&b).ok());

        let all_kart_dirs: Vec<String> = self
            .menu
            .karts
            .iter()
            .map(|k| k.folder.clone())
            .collect();
        let ai_palette = build_ai_kart_palette(&all_kart_dirs, &player_dir);
        let ai_chars = ["bazzi", "dizni", "marid", "mos", "ethi", "uni", "kaphae"];

        let track_tex_dirs: Vec<String> = meta
            .as_ref()
            .map(|m| {
                m.tex_themes
                    .iter()
                    .map(|t| format!("KartRider/theme/{t}/texture"))
                    .collect()
            })
            .unwrap_or_default();
        let mut owned_scenes: Vec<(CompiledScene, Option<String>, Option<String>, Vec<String>)> =
            Vec::new();
        let sky_group = if let Some(sky) = sky_scene {
            let idx = owned_scenes.len();
            owned_scenes.push((
                sky,
                Some(folder.clone()),
                Some(theme.clone()),
                track_tex_dirs.clone(),
            ));
            Some(idx)
        } else {
            None
        };
        let track_group = owned_scenes.len();
        owned_scenes.push((
            track_scene,
            Some(folder.clone()),
            Some(theme.clone()),
            track_tex_dirs.clone(),
        ));
        let static_world_groups = owned_scenes.len();

        // Append animated `.1s` skydome & track groups AFTER `static_world_groups` so the immutable
        // static world stays inside `static_opaque_bundle` while animated props/pads/waterfalls tick live!
        let sky_anim_base = owned_scenes.len();
        for sc in sky_dyn_scenes {
            owned_scenes.push((
                sc,
                Some(folder.clone()),
                Some(theme.clone()),
                track_tex_dirs.clone(),
            ));
        }
        sky_animator.bind_base_group(sky_anim_base);

        let track_anim_base = owned_scenes.len();
        for sc in track_dyn_scenes {
            owned_scenes.push((
                sc,
                Some(folder.clone()),
                Some(theme.clone()),
                track_tex_dirs.clone(),
            ));
        }
        track_animator.bind_base_group(track_anim_base);

        let push_rig = |vfs: &Vfs,
                            kdir: &str,
                            char_name: &str,
                            is_player: bool,
                            animate_char: bool,
                            owned: &mut Vec<(
                                CompiledScene,
                                Option<String>,
                                Option<String>,
                                Vec<String>,
                            )>|
         -> Result<(KartVisualRig, Option<LiveCharacterRig>), String> {
            let (mut parts, booster_type, all_booster_types, engine_sound, tachometer_name) =
                load_kart_parts(vfs, kdir)?;
            let booster_style = booster_style_for(&booster_type, &all_booster_types);
            let tachometer_kind = TachometerKind::from_bml_name(&tachometer_name);
            parts.body.merge_static_batches();
            for tm in &mut parts.transform_modules {
                tm.scene.merge_static_batches();
            }
            let half_width = (parts.phys_bounds_max.x - parts.phys_bounds_min.x) * 0.5;
            let half_length = (parts.phys_bounds_max.y - parts.phys_bounds_min.y) * 0.5;
            let kart_extra = vec![format!("KartRider/kart/{kdir}")];

            let body_group = owned.len();
            owned.push((
                parts.body,
                Some(folder.clone()),
                Some(theme.clone()),
                kart_extra.clone(),
            ));

            // Ground contact shadow quad underneath kart (`kart/<kdir>/shadow.png`, fallback `cotton7/shadow.png`).
            let shadow_group = owned.len();
            let shadow_extra = if vfs.read(&format!("KartRider/kart/{kdir}/shadow.png")).is_ok() {
                vec![format!("KartRider/kart/{kdir}")]
            } else {
                vec!["KartRider/kart/cotton7".to_string()]
            };
            owned.push((build_kart_shadow_scene(), None, None, shadow_extra));

            let mut wheel_groups: [Option<(Vec3, usize)>; 4] = [None, None, None, None];
            for (wi, wopt) in parts.wheels.into_iter().enumerate() {
                if let Some((pivot, mut wscene)) = wopt {
                    wscene.merge_static_batches();
                    let grp = owned.len();
                    owned.push((
                        wscene,
                        Some(folder.clone()),
                        Some(theme.clone()),
                        kart_extra.clone(),
                    ));
                    wheel_groups[wi] = Some((pivot, grp));
                }
            }

            let handle_group = if let Some((pivot, mut hscene)) = parts.handle {
                hscene.merge_static_batches();
                let grp = owned.len();
                owned.push((
                    hscene,
                    Some(folder.clone()),
                    Some(theme.clone()),
                    kart_extra.clone(),
                ));
                Some((pivot, grp))
            } else {
                None
            };

            // Transforming booster modules (`mod1..mod6` driven verbatim by `kart/<kdir>/f00.1s` + `f01.1s`)!
            let transform_duration_ms = parts.transform_duration_ms;
            let mut transform_mods = Vec::with_capacity(parts.transform_modules.len());
            for mut tm in parts.transform_modules {
                let grp = owned.len();
                let scene = std::mem::replace(
                    &mut tm.scene,
                    CompiledScene {
                        name: String::new(),
                        batches: Vec::new(),
                        toon_outlines: Vec::new(),
                        dummies: Vec::new(),
                        bounds_min: Vec3::ZERO,
                        bounds_max: Vec3::ZERO,
                        fog: None,
                    },
                );
                owned.push((
                    scene,
                    Some(folder.clone()),
                    Some(theme.clone()),
                    kart_extra.clone(),
                ));
                transform_mods.push(TransformModInstance {
                    group: grp,
                    module: tm,
                });
            }

            let mut live_char_rig: Option<LiveCharacterRig> = None;
            let mut char_face_group: Option<usize> = None;
            let mut char_face_win_group: Option<usize> = None;
            let mut char_face_lose_group: Option<usize> = None;
            let char_group = if animate_char {
                let loaded_char =
                    load_live_character_parts_tinted(vfs, char_name, char_name, seated_seq.as_ref())
                        .map(|p| (char_name, p))
                        .or_else(|| {
                            load_live_character_parts_tinted(vfs, "dao", char_name, seated_seq.as_ref())
                                .map(|p| ("dao", p))
                        });
                if let Some((eff_char, (bscene, fscene, mut rig))) = loaded_char {
                    // Load authentic finish-line WIN (`f49.1s`, motion `0x0c`) and LOSE
                    // (`f50.1s`, motion `0x0d`) animations + corresponding facial expressions
                    // (`f01.png` cheering smile vs `f03.png` disappointed teardrop).
                    let win_clip = load_character_clip(vfs, eff_char, 49);
                    let lose_clip = load_character_clip(vfs, eff_char, 50);
                    let win_face_idx = win_clip.as_ref().map(|c| c.face_idx).unwrap_or(1);
                    let lose_face_idx = lose_clip.as_ref().map(|c| c.face_idx).unwrap_or(3);
                    rig.set_finish_clips(win_clip, lose_clip);

                    let char_dir = format!("KartRider/character/{eff_char}");
                    let bgrp = owned.len();
                    owned.push((bscene, None, None, vec![char_dir.clone()]));
                    if let Some(mut fs) = fscene {
                        fs.merge_static_batches();
                        if let Some(win_tex) = resolve_character_face_tex(vfs, eff_char, win_face_idx) {
                            let wgrp = owned.len();
                            owned.push((
                                clone_face_scene_with_texture(&fs, &win_tex),
                                None,
                                None,
                                vec![char_dir.clone()],
                            ));
                            char_face_win_group = Some(wgrp);
                        }
                        if let Some(lose_tex) = resolve_character_face_tex(vfs, eff_char, lose_face_idx) {
                            let lgrp = owned.len();
                            owned.push((
                                clone_face_scene_with_texture(&fs, &lose_tex),
                                None,
                                None,
                                vec![char_dir.clone()],
                            ));
                            char_face_lose_group = Some(lgrp);
                        }
                        let fgrp = owned.len();
                        owned.push((fs, None, None, vec![char_dir]));
                        char_face_group = Some(fgrp);
                    }
                    live_char_rig = Some(rig);
                    Some(bgrp)
                } else {
                    None
                }
            } else if let Some(mut cscene) = load_seated_character(vfs, char_name, seated_seq.as_ref())
            {
                cscene.merge_static_batches();
                let grp = owned.len();
                owned.push((
                    cscene,
                    None,
                    None,
                    vec![format!("KartRider/character/{char_name}")],
                ));
                Some(grp)
            } else {
                None
            };

            // Per-kart booster VFX driven directly from `param.bml`'s `BoosterType`:
            // - `Standard`: blazing multi-layered torch plumes + sun-core flares + Cotton SR-X9 thermal corona
            // - `HeartSpray` (`lovelove1` / `lovelove10` / `heart` — 摇篮车 `couple1`/`couple2`/`loveme_z7` etc.):
            //   rosy-magenta nozzle glow + glowing heart flares (`heart_f1@zz.png`) + cascading 3D sprayed hearts!
            // - `ZeroZ7` (`zero5` — `Brutus_Z7`, `cotton11`, `cotton12`, `justice_Z7`, `lodi6_Z7ventus`, etc.):
            //   supersonic streaked plasma jets (`booster_line*.png`) + solar/plasma nova rings (`nova_red.png` / `buster_blue.png`)!
            let (flame_scene_n2o, flame_extra) =
                build_native_booster_flame_scene(vfs, &booster_type, booster_style, true, false);
            let (flame_scene_mini, flame_mini_extra) =
                build_native_booster_flame_scene(vfs, &booster_type, booster_style, false, false);
            let (flare_scene, flare_extra) =
                build_booster_flare_billboard_scene(&booster_type, booster_style, false);

            let mut flame_mini_groups = Vec::with_capacity(parts.exhaust_ports.len());
            for anchor in &parts.exhaust_ports {
                let fgrp = owned.len();
                owned.push((flame_scene_mini.clone(), None, None, flame_mini_extra.clone()));
                flame_mini_groups.push(FlamePortInstance {
                    anchor: anchor.clone(),
                    group: fgrp,
                });
            }

            let fire_anchors = if !parts.fire_ports.is_empty() {
                parts.fire_ports.clone()
            } else {
                parts.exhaust_ports.clone()
            };
            let mut flame_fire_groups = Vec::with_capacity(fire_anchors.len());
            let mut flame_flare_groups = Vec::with_capacity(fire_anchors.len());
            let mut flame_fire_team_groups = Vec::new();
            let mut flame_flare_team_groups = Vec::new();
            let z7_team_scenes = if booster_style == BoosterStyle::ZeroZ7 {
                Some((
                    build_native_booster_flame_scene(vfs, &booster_type, booster_style, true, true),
                    build_booster_flare_billboard_scene(&booster_type, booster_style, true),
                ))
            } else {
                None
            };
            for anchor in fire_anchors {
                let fgrp = owned.len();
                owned.push((flame_scene_n2o.clone(), None, None, flame_extra.clone()));
                flame_fire_groups.push(FlamePortInstance {
                    anchor: anchor.clone(),
                    group: fgrp,
                });
                let flgrp = owned.len();
                owned.push((flare_scene.clone(), None, None, flare_extra.clone()));
                flame_flare_groups.push(FlamePortInstance {
                    anchor: anchor.clone(),
                    group: flgrp,
                });
                if let Some(((ref tf_scene, ref tf_extra), (ref tfl_scene, ref tfl_extra))) =
                    z7_team_scenes
                {
                    let tfgrp = owned.len();
                    owned.push((tf_scene.clone(), None, None, tf_extra.clone()));
                    flame_fire_team_groups.push(FlamePortInstance {
                        anchor: anchor.clone(),
                        group: tfgrp,
                    });
                    let tflgrp = owned.len();
                    owned.push((tfl_scene.clone(), None, None, tfl_extra.clone()));
                    flame_flare_team_groups.push(FlamePortInstance {
                        anchor,
                        group: tflgrp,
                    });
                }
            }

            // Iconic SR-X9 / multi-port blazing 3D Heart-Shaped Central Torch (Standard flame karts only;
            // HeartSpray sprays real 3D hearts, and ZeroZ7 fires sleek supersonic plasma jets!).
            let has_heart_torch = booster_style == BoosterStyle::Standard
                && (is_player
                    || kdir.to_ascii_lowercase().starts_with("cotton")
                    || parts.fire_ports.len() >= 3);
            let (flame_heart_group, flame_heart_flare_group) = if has_heart_torch {
                let (heart_scene, heart_extra) = build_heart_torch_scene(&booster_type);
                let hgrp = owned.len();
                owned.push((heart_scene, None, None, heart_extra));
                let hfgrp = owned.len();
                owned.push((flare_scene, None, None, flare_extra));
                (Some(hgrp), Some(hfgrp))
            } else {
                (None, None)
            };
            let (boost_ring_group, boost_ring_team_group) = if is_player {
                let (ring_scene, ring_extra) =
                    build_booster_wave_ring_scene(booster_style, false);
                let rg = owned.len();
                owned.push((ring_scene, None, None, ring_extra));
                let rgt = if booster_style == BoosterStyle::ZeroZ7 {
                    let (t_scene, t_extra) = build_booster_wave_ring_scene(booster_style, true);
                    let id = owned.len();
                    owned.push((t_scene, None, None, t_extra));
                    Some(id)
                } else {
                    None
                };
                (Some(rg), rgt)
            } else {
                (None, None)
            };

            let spark_group = owned.len();
            owned.push((
                build_drift_sparks_scene(&parts.rear_wheel_ground),
                None,
                None,
                vec![],
            ));

            let _ = engine_sound;
            Ok((
                KartVisualRig {
                    body_group,
                    shadow_group,
                    wheel_groups,
                    handle_group,
                    transform_mods,
                    transform_duration_ms,
                    booster_style,
                    tachometer_kind,
                    char_group,
                    char_face_group,
                    char_face_win_group,
                    char_face_lose_group,
                    flame_mini_groups,
                    flame_fire_groups,
                    flame_flare_groups,
                    flame_fire_team_groups,
                    flame_flare_team_groups,
                    flame_heart_group,
                    flame_heart_flare_group,
                    boost_ring_group,
                    boost_ring_team_group,
                    spark_group,
                    seat_pos: parts.seat_pos,
                    rear_wheel_ground: parts.rear_wheel_ground,
                    z_lift: parts.z_lift,
                    half_width,
                    half_length,
                },
                live_char_rig,
            ))
        };

        self.kart_z_lifts.clear();
        let player_char = if cfg.char_name.is_empty() {
            "dao"
        } else {
            cfg.char_name.as_str()
        };
        let (player_rig, player_char_rig) =
            push_rig(&self.vfs, &player_dir, player_char, true, true, &mut owned_scenes)
                .or_else(|_| push_rig(&self.vfs, &player_dir, "dao", true, true, &mut owned_scenes))?;
        // Feed real compiled chassis extents & transform anim duration into `GoPlayKart`
        // (`0x674d30` / `0x8b4e00`) so wheel contact corners, roll inertia, and SR/Z7 2-stage
        // booster transformation (`变身二段加速`) stay frame-locked to the kart's real 3D rig!
        self.world
            .player
            .set_chassis_extents(player_rig.half_width, player_rig.half_length);
        self.world.player.transform_duration_ms = player_rig.transform_duration_ms.max(150.0);
        self.kart_z_lifts.push(player_rig.z_lift);
        let player_group = player_rig.body_group;

        let mut remote_rigs = Vec::with_capacity(self.world.remote_karts.len());
        let mut remote_groups = Vec::with_capacity(self.world.remote_karts.len());
        let mut remote_anim = Vec::with_capacity(self.world.remote_karts.len());
        for r in &self.world.remote_karts {
            let kdir = if r.kart_folder.is_empty() {
                player_dir.as_str()
            } else {
                r.kart_folder.as_str()
            };
            let ch = if r.char_name.is_empty() {
                "dao"
            } else {
                r.char_name.as_str()
            };
            let (rig, crig) = push_rig(&self.vfs, kdir, ch, false, true, &mut owned_scenes)
                .or_else(|_| push_rig(&self.vfs, &player_dir, ch, false, true, &mut owned_scenes))?;
            self.kart_z_lifts.push(rig.z_lift);
            remote_groups.push(rig.body_group);
            remote_rigs.push(rig);
            remote_anim.push(OpponentAnimState::new(crig, remote_anim.len() as u8));
        }

        let mut ai_rigs = Vec::with_capacity(self.world.ai_karts.len());
        let mut ai_groups = Vec::with_capacity(self.world.ai_karts.len());
        let mut ai_anim = Vec::with_capacity(self.world.ai_karts.len());
        for i in 0..self.world.ai_karts.len() {
            let kdir = &ai_palette[i % ai_palette.len()];
            let ch = if !self.world.ai_karts[i].char_name.is_empty() {
                self.world.ai_karts[i].char_name.as_str()
            } else {
                ai_chars[i % ai_chars.len()]
            };
            let (rig, crig) = push_rig(&self.vfs, kdir, ch, false, true, &mut owned_scenes)
                .or_else(|_| push_rig(&self.vfs, &player_dir, ch, false, true, &mut owned_scenes))
                .or_else(|_| push_rig(&self.vfs, &player_dir, "bazzi", false, true, &mut owned_scenes))?;
            self.kart_z_lifts.push(rig.z_lift);
            ai_groups.push(rig.body_group);
            ai_rigs.push(rig);
            ai_anim.push(OpponentAnimState::new(
                crig,
                (remote_anim.len() + ai_anim.len()) as u8,
            ));
        }

        // Time Attack (`计时赛`) translucent holographic Shadow / Ghost racer rig!
        // Skipped in `replay_watch_mode` because the solid `player_rig` IS the recorded racer.
        let mut ghost_rig: Option<KartVisualRig> = None;
        let mut ghost_group_range: Option<std::ops::Range<usize>> = None;
        if !self.world.config.replay_watch_mode {
            if let Some(ref gt) = self.world.active_ghost {
            let g_start = owned_scenes.len();
            let g_kdir = if gt.kart_folder.is_empty() {
                player_dir.as_str()
            } else {
                gt.kart_folder.as_str()
            };
            let g_char = if gt.char_name.is_empty() {
                "dao"
            } else {
                gt.char_name.as_str()
            };
            if let Ok((rig, _)) = push_rig(&self.vfs, g_kdir, g_char, false, false, &mut owned_scenes)
                .or_else(|_| push_rig(&self.vfs, &player_dir, g_char, false, false, &mut owned_scenes))
                .or_else(|_| push_rig(&self.vfs, &player_dir, "dao", false, false, &mut owned_scenes))
            {
                let g_end = owned_scenes.len();
                // Convert solid kart/wheel/handle/mod/character groups of the shadow racer to a
                // translucent holographic pass. Keep `shadow_group`, `spark_group`, and additive
                // exhaust flames on their native blend modes, and set `ignore_tex_alpha = true`
                // on originally-opaque kart meshes (whose paint/gloss texture channel can be 0!).
                let mut ghost_solid_groups: Vec<usize> = Vec::with_capacity(16);
                ghost_solid_groups.push(rig.body_group);
                for w in rig.wheel_groups.iter().flatten() {
                    ghost_solid_groups.push(w.1);
                }
                if let Some((_, h)) = rig.handle_group {
                    ghost_solid_groups.push(h);
                }
                for m in &rig.transform_mods {
                    ghost_solid_groups.push(m.group);
                }
                if let Some(c) = rig.char_group {
                    ghost_solid_groups.push(c);
                }
                for &grp in &ghost_solid_groups {
                    if let Some((sc, _, _, _)) = owned_scenes.get_mut(grp) {
                        sc.toon_outlines.clear();
                        for b in &mut sc.batches {
                            // All 420 KartRider karts & bikes carry `alpha_test = true, alpha_ref = 127`
                            // (for `#FF00FF` floor/spoke cutouts) while their solid body texture alpha
                            // stores gloss/specular masks (`128..255`). Keep `alpha_test` active so
                            // cutouts stay discarded (tested pre-tint in `shader.wgsl`), and set
                            // `ignore_tex_alpha = true` for all non-alpha-blended solid/cutout meshes
                            // so every passing pixel renders at clean uniform holographic opacity!
                            let was_non_blended = !b.material.alpha_blend;
                            b.material.alpha_blend = true;
                            b.material.src_blend = 5; // D3DBLEND_SRCALPHA
                            b.material.dst_blend = 6; // D3DBLEND_INVSRCALPHA
                            b.material.z_write = false;
                            b.material.depth_prepass = true;
                            if was_non_blended && !b.material.paint_blend {
                                b.material.ignore_tex_alpha = true;
                            }
                        }
                    }
                }
                ghost_rig = Some(rig);
                ghost_group_range = Some(g_start..g_end);
            }
        }
        }

        // Dynamic soft drift/exhaust smoke (`smoke.png`) BEFORE persistent tire skid marks
        // (`skidMark.png`): placing the small smoke pool adjacent to skinned riders keeps the
        // 67.5 KB mostly-empty skid-mark tail at the end of `dyn_vbuf` instead of splitting active
        // dirty vertex spans every frame.
        let drift_smoke_group = owned_scenes.len();
        owned_scenes.push((
            build_dynamic_quad_pool_scene("fx_drift_smoke", "smoke.png", MAX_SMOKE_PUFFS, false),
            None,
            None,
            vec![
                "KartRider/effect/smoke".to_string(),
                "KartRider/effect/exhaust".to_string(),
            ],
        ));
        let skid_mark_group = owned_scenes.len();
        owned_scenes.push((
            build_dynamic_quad_pool_scene("fx_skid_marks", "skidMark.png", MAX_SKID_QUADS, false),
            None,
            None,
            vec!["KartRider/effect/skidMark".to_string()],
        ));
        // Glossy 3D floating pink heart spray pool (`effect/booster/lovelove1/발렌타인-부스터4.png`)
        // + sparkling neon heart halo pool (`effect/boosterFlare/heart/heart_f1@zz.png`) for 摇篮车 & love karts!
        let heart_spray_group = owned_scenes.len();
        owned_scenes.push((
            build_dynamic_quad_pool_scene(
                "fx_heart_spray",
                "발렌타인-부스터4.png",
                MAX_HEART_SPRAY,
                false,
            ),
            None,
            None,
            vec!["KartRider/effect/booster/lovelove1".to_string()],
        ));
        let heart_glow_group = owned_scenes.len();
        owned_scenes.push((
            build_dynamic_quad_pool_scene(
                "fx_heart_glow",
                "heart_f1@zz.png",
                MAX_HEART_GLOW,
                true,
            ),
            None,
            None,
            vec!["KartRider/effect/boosterFlare/heart".to_string()],
        ));
        let heart_team_group = owned_scenes.len();
        owned_scenes.push((
            build_dynamic_quad_pool_scene(
                "fx_heart_team",
                "heart_f2@zz.png",
                MAX_HEART_GLOW,
                true,
            ),
            None,
            None,
            vec!["KartRider/effect/boosterFlare/heart".to_string()],
        ));

        let (cube_template, cube_dirs, cube_is_native_1s) = if cfg.mode.is_item_mode() {
            load_themed_item_cube_scene(&self.vfs, &cfg.track_id)
        } else {
            (build_item_cube_scene(), Vec::new(), false)
        };
        let cube_start = owned_scenes.len();
        if cfg.mode.is_item_mode() {
            for _ in 0..self.world.cubes.len() {
                owned_scenes.push((cube_template.clone(), None, None, cube_dirs.clone()));
            }
        }
        let cube_groups: Vec<usize> = (cube_start..owned_scenes.len()).collect();

        // Authentic 3D Track Lucci Gold Coins (`ToLucci` -> `item/lucci/item00.1s`, `0x596350`)!
        let lucci_start = owned_scenes.len();
        if !self.world.luccis.is_empty() {
            let coin_template = load_vfs_1s_prop(&self.vfs, "item/lucci/item00.1s")
                .map(|(sc, _)| sc)
                .unwrap_or_else(build_fallback_coin_scene);
            let coin_dirs = vec![
                "KartRider/item/lucci".to_string(),
                "item/lucci".to_string(),
            ];
            for _ in 0..self.world.luccis.len() {
                owned_scenes.push((coin_template.clone(), None, None, coin_dirs.clone()));
            }
        }
        let lucci_groups: Vec<usize> = (lucci_start..owned_scenes.len()).collect();

        // Pool of 4 animated 3D Rocket / WaterFly projectiles (`item/rocket/item01.1s` with native
        // 3-turn corkscrew spiral `PRSTontroller` & 30 FPS exhaust flame UV flipbooks) +
        // 4 native 3D Rocket impact explosions (`item/rocket/item02.1s`, `1500 ms` `Affect` state)
        // and 6 3D WaterBomb spheres (`item/waterBomb/item00.1s`).
        let mut missile_slots = Vec::new();
        let mut explosion_slots = Vec::new();
        if cfg.mode.is_item_mode() {
            let r_dirs = vec![
                "KartRider/item/rocket".to_string(),
                "item/rocket".to_string(),
            ];
            missile_slots = push_animated_prop_slots(
                &self.vfs,
                "item/rocket/item01.1s",
                &r_dirs,
                4,
                &mut owned_scenes,
            );
            explosion_slots = push_animated_prop_slots(
                &self.vfs,
                "item/rocket/item02.1s",
                &r_dirs,
                4,
                &mut owned_scenes,
            );
        }
        let missile_groups: Vec<usize> = missile_slots
            .iter()
            .filter_map(|s| {
                s.static_group
                    .or_else(|| (!s.animator.is_empty()).then_some(s.animator.base_group()))
            })
            .collect();

        let mut wb_launch_slots = Vec::new();
        let mut wb_dome_slots = Vec::new();
        let mut wb_balloon_slots = Vec::new();
        let item_fx = if cfg.mode.is_item_mode() {
            let wb_dirs = vec![
                "KartRider/item/waterBomb".to_string(),
                "item/waterBomb".to_string(),
            ];
            wb_launch_slots = push_animated_prop_slots(
                &self.vfs,
                "item/waterBomb/item00.1s",
                &wb_dirs,
                6,
                &mut owned_scenes,
            );
            wb_dome_slots = push_animated_prop_slots(
                &self.vfs,
                "item/waterBomb/item01.1s",
                &wb_dirs,
                6,
                &mut owned_scenes,
            );
            wb_balloon_slots = push_animated_prop_slots(
                &self.vfs,
                "item/waterBomb/fired02.1s",
                &wb_dirs,
                8,
                &mut owned_scenes,
            );
            ItemFxPools::load(&self.vfs, &mut owned_scenes)
        } else {
            ItemFxPools::default()
        };

        // Authentic 3D Flag & Scoring Zone beacon (`item/teamFlag/{RedFlag,zoneFlag}.1s`) for `0x26`.
        let mut flag_group = None;
        let mut flag_zone_group = None;
        if self.world.flag_state.is_some() {
            let flag_dirs = vec![
                "KartRider/item/teamFlag".to_string(),
                "item/teamFlag".to_string(),
            ];
            if let Some((f_sc, _)) = load_vfs_1s_prop(&self.vfs, "item/teamFlag/RedFlag.1s") {
                flag_group = Some(owned_scenes.len());
                owned_scenes.push((f_sc, None, None, flag_dirs.clone()));
            }
            if let Some((z_sc, _)) = load_vfs_1s_prop(&self.vfs, "item/teamFlag/zoneFlag.1s") {
                flag_zone_group = Some(owned_scenes.len());
                owned_scenes.push((z_sc, None, None, flag_dirs));
            }
        }

        // Original 3D guide arrow for ordered check-point arches (`0x44`, `stage/challengeL1/arrow.1s`).
        let mut guide_arrow_group = None;
        if self
            .world
            .mission
            .as_ref()
            .is_some_and(|m| m.config.arrow_gate_limit > 0)
            && !self.world.arch_gates.is_empty()
        {
            if let Some((sc, _)) = load_vfs_1s_prop(&self.vfs, "stage/challengeL1/arrow.1s") {
                let centre = (sc.bounds_min + sc.bounds_max) * 0.5;
                guide_arrow_group = Some((owned_scenes.len(), centre));
                owned_scenes.push((
                    sc,
                    None,
                    None,
                    vec![
                        "KartRider/stage/challengeL1".to_string(),
                        "stage/challengeL1".to_string(),
                    ],
                ));
            }
        }

        // Authentic native 3D target dummies (`stage/challengeItem/{target2,target,iron,scaver,brodi}.1s`)
        // for stationary Driver License item exam targets (`0x04`, `0x11`, `0x14`, `0x16`, `0x17`, `0x31`)!
        let mut target_dummy_groups: Vec<Option<(usize, f32)>> =
            Vec::with_capacity(self.world.ai_karts.len());
        let target_dirs = vec![
            "KartRider/stage/challengeItem".to_string(),
            "stage/challengeItem".to_string(),
            "KartRider/stage/challengeFlag".to_string(),
        ];
        for ai in &self.world.ai_karts {
            if let Some(ref stem) = ai.target_model_name {
                let vfs_path = format!("stage/challengeItem/{stem}.1s");
                if let Some((sc, min_z)) = load_vfs_1s_prop(&self.vfs, &vfs_path) {
                    let grp = owned_scenes.len();
                    let z_lift = (-min_z).clamp(-0.5, 2.5);
                    owned_scenes.push((sc, None, None, target_dirs.clone()));
                    target_dummy_groups.push(Some((grp, z_lift)));
                    continue;
                }
            }
            target_dummy_groups.push(None);
        }

        // Pre-upload authentic shipped 3D Award Pedestal (`award_indi.1s` / `award_team.1s`)
        // and dual celebration confetti sprite pools (`별알파.png` stars + `세모알파.png` triangles
        // matching `ob_award_efect_a.1s`) — kept invisible during the race (zero GPU draw cost)
        // and placed directly inside the live race track on its Start/Finish road on race end!
        let (pedestal_scene, award_slot_positions, award_pedestal_min_z) =
            load_award_pedestal_scene(&self.vfs, cfg.mode.is_team_mode());
        let award_pedestal_group = owned_scenes.len();
        owned_scenes.push((
            pedestal_scene,
            None,
            None,
            vec![
                "KartRider/zeta/cn/ppl/result/default".to_string(),
                "zeta/cn/ppl/result/default".to_string(),
            ],
        ));
        let award_confetti_star_group = owned_scenes.len();
        owned_scenes.push((
            build_dynamic_quad_pool_scene(
                "fx_award_confetti_star",
                "별알파",
                MAX_CONFETTI_STARS,
                false,
            ),
            None,
            None,
            vec![
                "KartRider/stuff/award/effect".to_string(),
                "stuff/award/effect".to_string(),
            ],
        ));
        let award_confetti_tri_group = owned_scenes.len();
        owned_scenes.push((
            build_dynamic_quad_pool_scene(
                "fx_award_confetti_tri",
                "세모알파",
                MAX_CONFETTI_TRIS,
                false,
            ),
            None,
            None,
            vec![
                "KartRider/stuff/award/effect".to_string(),
                "stuff/award/effect".to_string(),
            ],
        ));

        let refs: Vec<(&CompiledScene, Option<&str>, Option<&str>, Vec<&str>)> = owned_scenes
            .iter()
            .map(|(sc, t, th, ed)| {
                (
                    sc,
                    t.as_deref(),
                    th.as_deref(),
                    ed.iter().map(String::as_str).collect(),
                )
            })
            .collect();

        let mut sky_groups: Vec<usize> = Vec::new();
        if let Some(sg) = sky_group {
            sky_groups.push(sg);
        }
        sky_groups.extend(sky_anim_base..track_anim_base);
        self.gpu_scene = gpu.upload_scenes_with_static_world_and_sky(
            &self.vfs,
            &refs,
            static_world_groups,
            &sky_groups,
        );
        if let Some(ref g_range) = ghost_group_range {
            let spectral_tint = if self.world.ghost_is_server_record {
                [1.0, 0.92, 0.52, 0.50] // Golden translucent tint for #1 Server/Friend Record
            } else {
                [0.72, 0.94, 1.0, 0.48] // Crisp translucent tint for Personal Best Shadow
            };
            let shadow_grp = ghost_rig.as_ref().map(|r| r.shadow_group);
            for grp in g_range.clone() {
                if Some(grp) == shadow_grp {
                    self.gpu_scene.set_group_visible(grp, false);
                } else {
                    self.gpu_scene.set_group_tint(&gpu.queue, grp, spectral_tint);
                }
            }
        }
        self.gpu_scene
            .update_group_transparent_quad_verts(&gpu.queue, skid_mark_group, &[], 0);
        self.gpu_scene
            .update_group_transparent_quad_verts(&gpu.queue, drift_smoke_group, &[], 0);
        self.gpu_scene
            .update_group_transparent_quad_verts(&gpu.queue, heart_spray_group, &[], 0);
        self.gpu_scene
            .update_group_transparent_quad_verts(&gpu.queue, heart_glow_group, &[], 0);
        self.gpu_scene
            .update_group_transparent_quad_verts(&gpu.queue, heart_team_group, &[], 0);
        self.gpu_scene.update_group_transparent_quad_verts(
            &gpu.queue,
            award_confetti_star_group,
            &[],
            0,
        );
        self.gpu_scene.update_group_transparent_quad_verts(
            &gpu.queue,
            award_confetti_tri_group,
            &[],
            0,
        );
        self.gpu_scene.set_group_visible(award_pedestal_group, false);
        self.gpu_scene
            .set_group_visible(award_confetti_star_group, false);
        self.gpu_scene
            .set_group_visible(award_confetti_tri_group, false);
        self.award_podium = None;
        self.saved_race_sun_dir = None;
        self.sky_group = sky_group;
        self.track_group = Some(track_group);
        self.sky_animator = sky_animator;
        self.track_animator = track_animator;
        self.track_anim_elapsed_ms = 0.0;
        self.sky_animator
            .apply(&gpu.queue, &mut self.gpu_scene, 0.0);
        self.track_animator
            .apply(&gpu.queue, &mut self.gpu_scene, 0.0);
        self.award_pedestal_group = Some(award_pedestal_group);
        self.award_confetti_star_group = Some(award_confetti_star_group);
        self.award_confetti_tri_group = Some(award_confetti_tri_group);
        self.award_slot_positions = award_slot_positions;
        self.award_pedestal_min_z = award_pedestal_min_z;
        self.player_group = player_group;
        self.remote_groups = remote_groups;
        self.ai_groups = ai_groups;
        self.player_rig = Some(player_rig);
        self.player_char_rig = player_char_rig;
        self.remote_rigs = remote_rigs;
        self.ai_rigs = ai_rigs;
        self.ghost_rig = ghost_rig;
        self.ghost_anim = OpponentAnimState::new(None, 0);
        self.cube_groups = cube_groups;
        self.lucci_groups = lucci_groups;
        self.missile_groups = missile_groups;
        self.missile_slots = missile_slots;
        self.explosion_slots = explosion_slots;
        self.active_explosions.clear();
        self.last_hud_cam_ctx = None;
        self.wb_launch_slots = wb_launch_slots;
        self.wb_dome_slots = wb_dome_slots;
        self.wb_balloon_slots = wb_balloon_slots;
        self.active_water_balloons.clear();
        self.item_fx = item_fx;
        self.cube_is_native_1s = cube_is_native_1s;
        self.flag_group = flag_group;
        self.flag_zone_group = flag_zone_group;
        self.guide_arrow_group = guide_arrow_group;
        for slot in &self.missile_slots {
            slot.set_visible(&mut self.gpu_scene, false);
        }
        for slot in &self.explosion_slots {
            slot.set_visible(&mut self.gpu_scene, false);
        }
        for slot in &self.wb_launch_slots {
            slot.set_visible(&mut self.gpu_scene, false);
        }
        for slot in &self.wb_dome_slots {
            slot.set_visible(&mut self.gpu_scene, false);
        }
        for slot in &self.wb_balloon_slots {
            slot.set_visible(&mut self.gpu_scene, false);
        }
        self.item_fx.hide_all(&mut self.gpu_scene);
        for (i, td) in target_dummy_groups.iter().enumerate() {
            if td.is_some() {
                if let Some(rig) = self.ai_rigs.get(i) {
                    set_rig_visible(&mut self.gpu_scene, rig, false);
                }
            }
        }
        self.target_dummy_groups = target_dummy_groups;
        self.skid_mark_group = Some(skid_mark_group);
        self.skid_quads.clear();
        self.skid_uploaded_nonempty = false;
        self.skid_dirty = false;
        self.last_skid_upload_s = -1.0;
        self.prev_skid_pair = None;
        self.replay_scrubbing = false;
        self.prev_item_pressed = false;
        self.prev_reset_pressed = false;
        self.last_brake_input = 0.0;
        self.drift_smoke_group = Some(drift_smoke_group);
        self.smoke_puffs.clear();
        self.smoke_uploaded_nonempty = false;
        self.last_smoke_spawn_s = -1.0;
        self.last_exhaust_puff_s = -1.0;
        self.heart_spray_group = Some(heart_spray_group);
        self.heart_glow_group = Some(heart_glow_group);
        self.heart_team_group = Some(heart_team_group);
        self.heart_particles.clear();
        self.heart_uploaded_nonempty = false;
        self.heart_glow_uploaded_nonempty = false;
        self.heart_team_uploaded_nonempty = false;
        self.player_last_heart_spawn_s = -1.0;
        self.prev_n2o_active = false;
        self.n2o_ignite_s = -10.0;
        self.prev_player_pose = None;
        self.prev_ai_poses.clear();
        self.prev_remote_poses.clear();
        self.prev_ghost_pose = None;
        self.render_interp_alpha = 1.0;
        self.player_transform_t = 0.0;
        self.char_steer_smooth = 0.0;
        self.char_boost_smooth = 0.0;
        self.char_reverse_smooth = 0.0;
        self.last_char_skin_s = -1.0;
        self.char_pose_initialized = false;
        self.char_prev_flags = 0;
        self.char_prev_pose = [0.0; 4];
        self.last_char_head_local = Mat4::IDENTITY;
        self.render_opts.boost_blur_strength = 0.0;
        self.render_opts.sun_dir = RenderOptions::default().sun_dir;
        self.remote_anim = remote_anim;
        self.ai_anim = ai_anim;
        let _ = aspect;
        self.camera.aspect = CLASSIC_ASPECT;
        self.cam_initialized = false;
        self.cam_ever_airborne = false;
        self.cam_speed_smooth = 0.0;
        self.cam_hfov_43_deg = 75.0;
        self.cam_last_airborne_ms = 0;
        self.cam_last_grounded_ms = 0;
        self.finish_cam_elapsed_ms = 0.0;
        self.sync_transforms_and_camera(&gpu.queue, 0.016);
        // Pre-warm all Metal pipelines (including Nitro radial blur) during race load so frame 1
        // and the first Nitro activation never stall on shader compilation or texture allocation!
        // On wasm32, `kr-web` owns the canvas dimensions and calls `ensure_blur_target(w, h)` right
        // after `reload_race`, so pass `(0, 0)` here to avoid allocating an unused 1440x1080 target.
        #[cfg(target_arch = "wasm32")]
        let (prewarm_w, prewarm_h) = (0u32, 0u32);
        #[cfg(not(target_arch = "wasm32"))]
        let (prewarm_w, prewarm_h) = (RENDER_WIDTH, RENDER_HEIGHT);
        gpu.prewarm_pipelines(
            &self.gpu_scene,
            &self.camera,
            &self.render_opts,
            &self.overlay,
            prewarm_w,
            prewarm_h,
        );
        // If this theme's BGM pack is already mounted (e.g. repeat races), decode it now behind the
        // loading overlay so `3-2-1-GO!` never stalls on synchronous Ogg Vorbis decoding.
        self.prewarm_race_bgm();
        self.menu.race_pause_open = false;
        Ok(())
    }

    /// True when this race has only 1 human player (solo/offline or 1-member room).
    pub fn is_single_player_race(&self) -> bool {
        self.world.config.remote_racers.is_empty()
            && self
                .menu
                .room_snapshot
                .as_ref()
                .is_none_or(|s| s.active_racer_count() <= 1)
    }

    fn snapshot_prev_render_poses(&mut self) {
        self.prev_player_pose = Some(KartRenderPose {
            pos: self.world.player.pos,
            forward: self.world.player.forward,
            up: self.world.player.up,
        });
        self.prev_ai_poses.clear();
        for ai in &self.world.ai_karts {
            self.prev_ai_poses.push(KartRenderPose {
                pos: ai.pos,
                forward: ai.visual_forward,
                up: ai.rot.z_axis.normalize_or(Vec3::Z),
            });
        }
        self.prev_remote_poses.clear();
        for r in &self.world.remote_karts {
            self.prev_remote_poses.push(KartRenderPose {
                pos: r.net.pos,
                forward: r.net.forward,
                up: r.net.up,
            });
        }
        self.prev_ghost_pose = self.world.ghost_pose.map(|gp| {
            let g_mat = Mat3::from_quat(gp.rot);
            KartRenderPose {
                pos: gp.pos,
                forward: (-g_mat.y_axis).normalize_or(Vec3::Y),
                up: g_mat.z_axis.normalize_or(Vec3::Z),
            }
        });
    }

    pub fn step_frame(&mut self, dt_ms: u32, input_state: InputState, gpu: &KrGpu) {
        let clamped_ms = dt_ms.clamp(1, 50);
        self.step_frame_paced(
            clamped_ms,
            clamped_ms as f32 * 0.001,
            1.0,
            input_state,
            gpu,
        );
    }

    /// Paced simulation + smooth sub-step render interpolation (`prev` -> `curr` over the final
    /// `2 ms` physics tick). Used by the VSync PLL pacer to eliminate 20/40 Hz micro-jitter when
    /// `60/75/90/120/144 Hz` frames don't divide evenly into `2 ms` physics ticks.
    pub fn step_frame_paced(
        &mut self,
        sim_dt_ms: u32,
        render_dt_s: f32,
        interp_alpha: f32,
        input_state: InputState,
        gpu: &KrGpu,
    ) {
        self.sync_bgm_for_stage();
        if self.menu.open {
            let menu_dt_ms = (render_dt_s * 1000.0).round().clamp(1.0, 50.0) as u32;
            self.step_menu_preview_animations(gpu, menu_dt_ms);
            return;
        }
        if self.award_podium.is_some() {
            let dt_s = render_dt_s.clamp(0.0002, 0.1);
            if let Some(ref mut podium) = self.award_podium {
                podium.elapsed_s += dt_s;
                if let Some(ref mut rem) = podium.auto_return_s {
                    *rem = (*rem - dt_s).max(0.0);
                }
            }
            self.sync_award_podium_visuals(&gpu.queue, dt_s);
            return;
        }
        if self.menu.race_pause_open && self.is_single_player_race() {
            self.mixer.stop_aim_loop();
            return;
        }
        if self.world.config.replay_watch_mode && (self.world.replay_paused || self.replay_scrubbing)
        {
            self.mixer.stop_engine();
            self.mixer.stop_drift();
            self.mixer.stop_booster();
            self.mixer.stop_aim_loop();
            self.render_interp_alpha = 1.0;
            self.sync_transforms_and_camera(&gpu.queue, render_dt_s.clamp(0.0002, 0.1));
            self.update_rear_mirror(gpu);
            return;
        }
        let clamped_ms = sim_dt_ms.min(100);
        if clamped_ms > 0 {
            let item_edge =
                input_state.item_press_pending || (input_state.item_or_boost && !self.prev_item_pressed);
            let item_release = input_state.item_release_pending
                || (!input_state.item_or_boost && self.prev_item_pressed);
            let item_held = input_state.item_or_boost;
            let reset_edge = input_state.reset && !self.prev_reset_pressed;
            self.prev_item_pressed = input_state.item_or_boost;
            self.prev_reset_pressed = input_state.reset;
            let kart_input = input_state.to_kart_input();
            let key_events = input_state.events();
            self.last_brake_input = kart_input.brake;

            // `GoPlayKart::update_with_events` internally substeps player physics at exact `<= 2 ms`
            // (`500 Hz`) while replaying chronological key events! Running 1 pre-step (`clamped_ms - 2`)
            // + `snapshot_prev_render_poses` + 1 final `2 ms` interpolation tick cuts AI/bump/ranking
            // calls from 5x/frame -> 2x/frame with IDENTICAL 500 Hz player physics & 2 ms interpolation!
            let final_step = clamped_ms.min(2);
            let pre_ms = clamped_ms - final_step;
            let mut first = true;
            self.events_scratch.clear();
            if pre_ms > 0 {
                self.world.step_with_events_and_hold(
                    pre_ms,
                    kart_input,
                    key_events,
                    item_edge,
                    item_held,
                    item_release,
                    reset_edge,
                );
                first = false;
                if !self.world.events.is_empty() {
                    self.events_scratch.append(&mut self.world.events);
                }
            }
            self.snapshot_prev_render_poses();
            self.world.step_with_events_and_hold(
                final_step,
                kart_input,
                if first { key_events } else { &[] },
                first && item_edge,
                item_held,
                first && item_release,
                first && reset_edge,
            );
            if !self.world.events.is_empty() {
                self.events_scratch.append(&mut self.world.events);
            }
            self.world
                .dispatch_audio(&self.events_scratch, &self.vfs, &mut self.bank, &self.mixer);
            self.spawn_visual_fx_from_events();
        }
        self.render_interp_alpha = interp_alpha.clamp(0.0, 1.0);
        self.sync_transforms_and_camera(&gpu.queue, render_dt_s.clamp(0.0002, 0.1));
        self.update_rear_mirror(gpu);
    }

    fn spawn_visual_fx_from_events(&mut self) {
        if self.events_scratch.is_empty()
            || (self.explosion_slots.is_empty()
                && self.wb_balloon_slots.is_empty()
                && self.item_fx.cube_shatter_slots.is_empty())
        {
            return;
        }
        let now_ms = self.world.now_ms;
        let total = self.world.total_racers();
        let ai_base = self.world.ai_base();
        let racer_anchor = |target_idx: usize, world: &RaceWorld| -> (Vec3, Mat3, bool, f32) {
            if target_idx == 0 {
                (
                    world.player.pos,
                    level_rot_from_forward(world.player.forward),
                    false,
                    1.0,
                )
            } else if target_idx < ai_base {
                let r = &world.remote_karts[target_idx - 1];
                (r.net.pos, level_rot_from_forward(r.net.forward), false, 1.0)
            } else {
                let ai = &world.ai_karts[target_idx - ai_base];
                if ai.is_stationary_target {
                    (ai.pos, level_horizontal_rot(ai.rot), true, 5.0)
                } else {
                    (ai.pos, level_rot_from_forward(ai.visual_forward), false, 1.0)
                }
            }
        };
        for ev in &self.events_scratch {
            match *ev {
                RaceEvent::ItemCubeBroken { pos, .. } => {
                    if !self.item_fx.cube_shatter_slots.is_empty() {
                        if self.item_fx.active_cube_shatters.len()
                            >= self.item_fx.cube_shatter_slots.len()
                        {
                            self.item_fx.active_cube_shatters.remove(0);
                        }
                        self.item_fx.active_cube_shatters.push(ActiveWorldTimedFx {
                            pos,
                            rot: Mat3::IDENTITY,
                            started_at_ms: now_ms,
                            duration_ms: 500,
                        });
                    }
                }
                RaceEvent::ItemHit {
                    target_idx,
                    item: kr_game::ItemKind::Rocket,
                    blocked: false,
                    ..
                } => {
                    if target_idx < total {
                        if !self.explosion_slots.is_empty() {
                            if self.active_explosions.len() >= self.explosion_slots.len() {
                                self.active_explosions.remove(0);
                            }
                            self.active_explosions.push(ActiveRocketExplosion {
                                pos: self.world.racer_pos(target_idx),
                                started_at_ms: now_ms,
                                duration_ms: 1500,
                            });
                        }
                        let (anchor_pos, anchor_rot, is_stationary, _) =
                            racer_anchor(target_idx, &self.world);
                        if !is_stationary && !self.item_fx.rocket_flip_slots.is_empty() {
                            self.item_fx
                                .active_spins
                                .retain(|s| s.target_idx != target_idx);
                            if self.item_fx.active_spins.len() >= 6 {
                                self.item_fx.active_spins.remove(0);
                            }
                            self.item_fx.active_spins.push(ActiveSpinFx {
                                target_idx,
                                kind: kr_game::SpinKind::Rocket,
                                anchor_pos,
                                anchor_rot,
                                started_at_ms: now_ms,
                                duration_ms: 1500,
                            });
                        }
                    }
                }
                RaceEvent::ItemHit {
                    target_idx,
                    item: kr_game::ItemKind::Banana,
                    blocked: false,
                    ..
                } => {
                    if target_idx < total && !self.item_fx.banana_spin_slots.is_empty() {
                        let (anchor_pos, anchor_rot, is_stationary, _) =
                            racer_anchor(target_idx, &self.world);
                        if !is_stationary {
                            self.item_fx
                                .active_spins
                                .retain(|s| s.target_idx != target_idx);
                            if self.item_fx.active_spins.len() >= 6 {
                                self.item_fx.active_spins.remove(0);
                            }
                            self.item_fx.active_spins.push(ActiveSpinFx {
                                target_idx,
                                kind: kr_game::SpinKind::Banana,
                                anchor_pos,
                                anchor_rot,
                                started_at_ms: now_ms,
                                duration_ms: 2000,
                            });
                        }
                    }
                }
                RaceEvent::ItemHit {
                    target_idx,
                    item:
                        item @ (kr_game::ItemKind::WaterBomb
                        | kr_game::ItemKind::TimeBomb
                        | kr_game::ItemKind::WaterFly),
                    blocked: false,
                    ..
                } => {
                    if target_idx < total && !self.wb_balloon_slots.is_empty() {
                        let (anchor_pos, anchor_rot, is_stationary_target, scale) =
                            racer_anchor(target_idx, &self.world);
                        let (kind, dur_ms) = match item {
                            kr_game::ItemKind::WaterFly => (kr_game::TrappedKind::WaterFly, 3000),
                            kr_game::ItemKind::TimeBomb => (kr_game::TrappedKind::TimeBomb, 2000),
                            _ => (kr_game::TrappedKind::WaterBomb, 2000),
                        };
                        if item == kr_game::ItemKind::WaterFly
                            && !self.item_fx.wf_splash_slots.is_empty()
                        {
                            if self.item_fx.active_wf_splashes.len()
                                >= self.item_fx.wf_splash_slots.len()
                            {
                                self.item_fx.active_wf_splashes.remove(0);
                            }
                            self.item_fx.active_wf_splashes.push(ActiveWorldTimedFx {
                                pos: anchor_pos,
                                rot: anchor_rot,
                                started_at_ms: now_ms,
                                duration_ms: 1000,
                            });
                        }
                        self.active_water_balloons
                            .retain(|b| b.target_idx != target_idx);
                        if self.active_water_balloons.len() >= self.wb_balloon_slots.len() {
                            self.active_water_balloons.remove(0);
                        }
                        self.active_water_balloons.push(ActiveWaterBalloon {
                            target_idx,
                            kind,
                            is_stationary_target,
                            anchor_pos,
                            anchor_rot,
                            scale,
                            started_at_ms: now_ms,
                            duration_ms: dur_ms,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    /// Advances pure simulation in `<= 2ms` substeps without updating GPU scene transforms.
    /// Useful when simulation runs decoupled at high rate between rendered frames.
    pub fn step_physics_substepped(&mut self, dt_ms: u32, input_state: InputState) {
        if self.menu.open
            || self.award_podium.is_some()
            || (self.menu.race_pause_open && self.is_single_player_race())
        {
            self.mixer.stop_aim_loop();
            return;
        }
        if self.world.config.replay_watch_mode && (self.world.replay_paused || self.replay_scrubbing)
        {
            self.mixer.stop_engine();
            self.mixer.stop_drift();
            self.mixer.stop_booster();
            self.mixer.stop_aim_loop();
            return;
        }
        let clamped_ms = dt_ms.clamp(1, 50);
        let item_edge =
            input_state.item_press_pending || (input_state.item_or_boost && !self.prev_item_pressed);
        let item_release = input_state.item_release_pending
            || (!input_state.item_or_boost && self.prev_item_pressed);
        let item_held = input_state.item_or_boost;
        let reset_edge = input_state.reset && !self.prev_reset_pressed;
        self.prev_item_pressed = input_state.item_or_boost;
        self.prev_reset_pressed = input_state.reset;
        let kart_input = input_state.to_kart_input();
        let key_events = input_state.events();
        self.last_brake_input = kart_input.brake;

        self.events_scratch.clear();
        self.world.step_with_events_and_hold(
            clamped_ms,
            kart_input,
            key_events,
            item_edge,
            item_held,
            item_release,
            reset_edge,
        );
        if !self.world.events.is_empty() {
            self.events_scratch.append(&mut self.world.events);
        }
        self.world
            .dispatch_audio(&self.events_scratch, &self.vfs, &mut self.bank, &self.mixer);
        self.spawn_visual_fx_from_events();
    }

    pub fn sync_transforms_and_camera(&mut self, queue: &wgpu::Queue, dt_sec: f32) {
        if self.award_podium.is_some() {
            self.sync_award_podium_visuals(queue, dt_sec);
            return;
        }
        if self.world.camera_snap_requested {
            self.cam_initialized = false;
            self.prev_player_pose = None;
            self.world.camera_snap_requested = false;
        }
        let alpha = self.render_interp_alpha.clamp(0.0, 1.0);
        let t_sec = ((self.world.now_ms as f32) - (1.0 - alpha) * 2.0).max(0.0) * 0.001;
        let dt_safe = dt_sec.clamp(0.0002, 0.1);

        let Self {
            ref world,
            ref mut gpu_scene,
            ref player_rig,
            ref player_char_rig,
            ref mut char_eval_scratch,
            ref mut char_verts_scratch,
            ref mut mod_states_scratch,
            ref mut player_mod_states_scratch,
            ref mut skid_ray_scratch,
            ref mut smoke_puffs,
            ref mut heart_particles,
            ref mut player_last_heart_spawn_s,
            ref mut skid_quads,
            ref mut skid_dirty,
            ref mut prev_skid_pair,
            ref mut last_smoke_spawn_s,
            ref mut last_exhaust_puff_s,
            ref mut prev_n2o_active,
            ref mut n2o_ignite_s,
            ref mut player_transform_t,
            ref mut char_steer_smooth,
            ref mut char_boost_smooth,
            ref mut char_reverse_smooth,
            ref mut last_char_skin_s,
            ref mut char_pose_initialized,
            ref mut char_prev_flags,
            ref mut char_prev_pose,
            ref mut last_char_head_local,
            ref prev_player_pose,
            ref prev_ai_poses,
            ref prev_remote_poses,
            ref prev_ghost_pose,
            ref mut render_opts,
            ref remote_rigs,
            ref ai_rigs,
            ref ghost_rig,
            ref mut remote_anim,
            ref mut ai_anim,
            ref mut ghost_anim,
            ref cube_groups,
            ref lucci_groups,
            ref mut missile_slots,
            ref mut explosion_slots,
            ref mut active_explosions,
            ref mut last_hud_cam_ctx,
            ref mut wb_launch_slots,
            ref mut wb_dome_slots,
            ref mut wb_balloon_slots,
            ref mut active_water_balloons,
            ref mut item_fx,
            cube_is_native_1s,
            flag_group,
            flag_zone_group,
            guide_arrow_group,
            ref target_dummy_groups,
            ref mut camera,
            ref mut cam_initialized,
            ref mut cam_ever_airborne,
            ref mut cam_quat,
            ref mut minimap_cam_quat,
            minimap_whole_map,
            ref mut cam_speed_smooth,
            ref mut cam_z_smooth,
            ref mut cam_hfov_43_deg,
            ref mut cam_last_airborne_ms,
            ref mut cam_last_grounded_ms,
            ref mut finish_cam_elapsed_ms,
            ref mut sky_animator,
            ref mut track_animator,
            ref mut track_anim_elapsed_ms,
            last_brake_input,
            ..
        } = *self;

        let dt_ms = (dt_sec * 1000.0).clamp(0.0, 100.0);
        // Lock track/skydome visual animations to the exact interpolated `world.now_ms` clock
        // so moving obstacles (auto-closing doors, hydraulic presses, bridges) stay 1:1 synced
        // with `TrackCollisionWorld::update_dynamic_obstacles(world.now_ms)` with zero drift.
        // Track & sky animators apply right after camera finalization so off-frustum animated
        // groups (e.g. china_R05's 162 dynamic props/waterfalls) skip `draw_u_buf` writes.
        *track_anim_elapsed_ms = t_sec * 1000.0;
        let player_finished = world.player_finished;
        let race_finished = player_finished || world.phase == RacePhase::Finished;
        let player_won = race_finished && world.player_won_finish();
        if race_finished {
            *finish_cam_elapsed_ms += dt_ms;
        } else {
            *finish_cam_elapsed_ms = 0.0;
        }

        let p_curr_pose = KartRenderPose {
            pos: world.player.pos,
            forward: world.player.forward,
            up: world.player.up,
        };
        let p_pose = match *prev_player_pose {
            Some(prev) => KartRenderPose::lerp_guarded(prev, p_curr_pose, alpha),
            None => p_curr_pose,
        };

        // Pre-evaluate active floating water balloons (`waterBomb/fired02.1s`, `waterFly/fired01.1s`,
        // `timeBomb/fired02.1s`) AND active Rocket/Banana impact spins (`rocket/fired02.1s`,
        // `banana/fired02.1s`) to obtain each affected racer's exact `"firedkart"` rigid pose before
        // syncing kart rigs (`GoItem::attach` `0x7a5c8c`).
        let now_ms = world.now_ms;
        let ai_base = world.ai_base();
        let total_racers = world.total_racers();
        let interp_racer_pose = |r_idx: usize| -> (Vec3, Mat3) {
            if r_idx == 0 {
                (p_pose.pos, level_rot_from_forward(p_pose.forward))
            } else if r_idx < ai_base {
                if let Some(r) = world.remote_karts.get(r_idx - 1) {
                    let curr = KartRenderPose {
                        pos: r.net.pos,
                        forward: r.net.forward,
                        up: r.net.up,
                    };
                    let pose = prev_remote_poses
                        .get(r_idx - 1)
                        .copied()
                        .map_or(curr, |prev| KartRenderPose::lerp_guarded(prev, curr, alpha));
                    (pose.pos, level_rot_from_forward(pose.forward))
                } else {
                    (Vec3::ZERO, Mat3::IDENTITY)
                }
            } else if let Some(ai) = world.ai_karts.get(r_idx - ai_base) {
                let curr = KartRenderPose {
                    pos: ai.pos,
                    forward: ai.visual_forward,
                    up: ai.rot.z_axis.normalize_or(Vec3::Z),
                };
                let pose = prev_ai_poses
                    .get(r_idx - ai_base)
                    .copied()
                    .map_or(curr, |prev| KartRenderPose::lerp_guarded(prev, curr, alpha));
                (pose.pos, level_rot_from_forward(pose.forward))
            } else {
                (Vec3::ZERO, Mat3::IDENTITY)
            }
        };

        active_water_balloons.retain(|b| {
            if now_ms >= b.started_at_ms.saturating_add(b.duration_ms) {
                return false;
            }
            if b.is_stationary_target {
                return true;
            }
            b.target_idx < total_racers && now_ms < world.status_ref(b.target_idx).trapped_until_ms
        });
        item_fx.active_spins.retain(|s| {
            s.target_idx < total_racers
                && now_ms < s.started_at_ms.saturating_add(s.duration_ms)
                && now_ms < world.status_ref(s.target_idx).spin_until_ms
        });

        let mut balloon_fk: [Option<(usize, Vec3, Quat)>; 16] = [None; 16];
        let mut fk_len = 0usize;
        let mut wb_eval_i = 0usize;
        let mut wf_eval_i = 0usize;
        let mut tb_eval_i = 0usize;
        for b in active_water_balloons.iter_mut() {
            if !b.is_stationary_target {
                let (pos, rot) = interp_racer_pose(b.target_idx);
                b.anchor_pos = pos;
                b.anchor_rot = rot;
            }
            let slot_opt = match b.kind {
                kr_game::TrappedKind::WaterFly => {
                    let s = item_fx.wf_balloon_slots.get(wf_eval_i);
                    wf_eval_i += 1;
                    s
                }
                kr_game::TrappedKind::TimeBomb => {
                    let s = item_fx.tb_balloon_slots.get(tb_eval_i);
                    tb_eval_i += 1;
                    s
                }
                kr_game::TrappedKind::WaterBomb => {
                    let s = wb_balloon_slots.get(wb_eval_i);
                    wb_eval_i += 1;
                    s
                }
            };
            if let Some(slot) = slot_opt {
                let elapsed_ms = ((now_ms.saturating_sub(b.started_at_ms)) as f32
                    - (1.0 - alpha) * 2.0)
                    .max(0.0);
                // WaterFly stays in its bubble across `Affect (1000) + EscapeAffect (2000)` -> clamp
                // animation time softly near peak buoyancy until escape/pop.
                let anim_ms = if b.kind == kr_game::TrappedKind::WaterFly {
                    elapsed_ms.min(1850.0)
                } else {
                    elapsed_ms
                };
                let parent_m = Mat4::from_translation(b.anchor_pos)
                    * Mat4::from_mat3(b.anchor_rot)
                    * Mat4::from_scale(Vec3::splat(b.scale));
                if let Some(fk_world) =
                    slot.animator
                        .eval_node_world_by_name("firedkart", parent_m, anim_ms)
                {
                    let (_, fk_rot, fk_pos) = fk_world.to_scale_rotation_translation();
                    if fk_len < balloon_fk.len() {
                        balloon_fk[fk_len] = Some((b.target_idx, fk_pos, fk_rot));
                        fk_len += 1;
                    }
                }
            }
        }
        let mut rk_spin_i = 0usize;
        let mut bn_spin_i = 0usize;
        for s in item_fx.active_spins.iter_mut() {
            let (pos, rot) = interp_racer_pose(s.target_idx);
            s.anchor_pos = pos;
            s.anchor_rot = rot;
            let slot_opt = match s.kind {
                kr_game::SpinKind::Rocket => {
                    let sl = item_fx.rocket_flip_slots.get(rk_spin_i);
                    rk_spin_i += 1;
                    sl
                }
                kr_game::SpinKind::Banana => {
                    let sl = item_fx.banana_spin_slots.get(bn_spin_i);
                    bn_spin_i += 1;
                    sl
                }
            };
            if let Some(slot) = slot_opt {
                let elapsed_ms = ((now_ms.saturating_sub(s.started_at_ms)) as f32
                    - (1.0 - alpha) * 2.0)
                    .max(0.0);
                let parent_m = Mat4::from_translation(s.anchor_pos) * Mat4::from_mat3(s.anchor_rot);
                if let Some(fk_world) =
                    slot.animator
                        .eval_node_world_by_name("firedkart", parent_m, elapsed_ms)
                {
                    let (_, fk_rot, fk_pos) = fk_world.to_scale_rotation_translation();
                    if fk_len < balloon_fk.len() {
                        balloon_fk[fk_len] = Some((s.target_idx, fk_pos, fk_rot));
                        fk_len += 1;
                    }
                }
            }
        }
        let lookup_trapped = |racer_idx: usize| -> Option<(Vec3, Quat)> {
            balloon_fk[..fk_len]
                .iter()
                .flatten()
                .find(|&&(idx, _, _)| idx == racer_idx)
                .map(|&(_, p, q)| (p, q))
        };

        // 1) Update Player Kart + Contact Shadow + Transforming Booster Modules + Live Skinned Dao +
        //    Native Additive Exhaust Flames + Drift Sparks + Persistent Skid Marks & Drift Smoke
        if let Some(rig) = player_rig.as_ref() {
            let p = &world.player;
            let up = p_pose.up.normalize_or(Vec3::Z);
            let base_mat = if let Some((fk_pos, fk_rot)) = lookup_trapped(0) {
                Mat4::from_rotation_translation(fk_rot, fk_pos)
                    * Mat4::from_translation(Vec3::Z * rig.z_lift)
            } else {
                kart_model_matrix(p_pose.pos + up * rig.z_lift, p_pose.forward, up)
            };

            // Chassis already inherits `GoPlayKart`'s authentic physical roll (`p.up`) via `base_mat`;
            // add only subtle engine vibration & boost/brake nose pitch (no double roll!).
            let vib_z = if p.is_boosting() {
                (t_sec * 55.0).sin() * 0.010
            } else {
                (t_sec * 24.0).sin() * 0.003 * (p.speed_kmh / 180.0).clamp(0.15, 1.0)
            };
            let chassis_local = Mat4::from_translation(Vec3::new(0.0, 0.0, vib_z))
                * Mat4::from_rotation_x(p.visual_body_pitch_rad * 0.55);
            let chassis_world = base_mat * chassis_local;
            gpu_scene.set_group_transform(queue, rig.body_group, chassis_world);

            // Ground contact shadow flush to road surface (`kart/cotton7/shadow.png`)!
            let road_up = if p.on_ground && p.contact_normal_sum.length_squared() > 0.25 {
                p.contact_normal_sum.normalize()
            } else {
                Vec3::Z
            };
            let shadow_mat = kart_model_matrix(p_pose.pos + road_up * 0.025, p_pose.forward, road_up);
            gpu_scene.set_group_visible(rig.shadow_group, p.on_ground);
            gpu_scene.set_group_transform(queue, rig.shadow_group, shadow_mat);

            // Spinning & steering wheels (`wheel0..1` front steer+spin, `wheel2..3` rear spin + suspension bounce).
            for (wi, wopt) in rig.wheel_groups.iter().enumerate() {
                if let Some((pivot, grp)) = *wopt {
                    let susp_z = p.wheel_visual_offset[wi] * 0.55;
                    let steer_z = if wi < 2 { p.visual_steer_rad } else { 0.0 };
                    let w_mat = base_mat
                        * Mat4::from_translation(pivot + Vec3::new(0.0, 0.0, susp_z))
                        * Mat4::from_rotation_z(steer_z)
                        * Mat4::from_rotation_x(p.wheel_spin_rad);
                    gpu_scene.set_group_transform(queue, grp, w_mat);
                }
            }

            // Steering wheel (`handle`) visibly rotates with steering input!
            if let Some((pivot, grp)) = rig.handle_group {
                let h_mat = chassis_world
                    * Mat4::from_translation(pivot)
                    * Mat4::from_rotation_y(-p.visual_steer_rad * 1.5);
                gpu_scene.set_group_transform(queue, grp, h_mat);
            }

            // Kart Booster Transformation (`UseTransformBooster="true"`, `kart/cotton7/f00.1s`+`f01.1s`):
            // Evaluates exact native keyframes frame-locked with `GoPlayKart::transform_progress` (`0x8b4e00`),
            // syncing visual pod opening/closing with the SR/Z7 Stage-2 `trans_accel_factor` kick!
            if p.spec.use_transform_booster {
                *player_transform_t = p.transform_progress;
            } else {
                let wants_open = p.is_boosting()
                    && matches!(
                        p.boost_kind,
                        BoostKind::Normal | BoostKind::Team | BoostKind::Animal
                    );
                let step_t = (dt_safe * 1000.0) / rig.transform_duration_ms.max(150.0);
                if wants_open {
                    *player_transform_t = (*player_transform_t + step_t).min(1.0);
                } else {
                    *player_transform_t = (*player_transform_t - step_t * 1.15).max(0.0);
                }
            }
            let anim_ms = *player_transform_t * rig.transform_duration_ms;
            Self::update_transform_modules_into(
                gpu_scene,
                queue,
                &rig.transform_mods,
                chassis_world,
                anim_ms,
                player_mod_states_scratch,
            );

            // Live Animated Seated Character (`Dao`):
            // Mounted directly at `rig.seat_pos` (`scale = 1.0`) with live per-frame CPU skinning
            // driving head turn, arm/hand steering, torso drift lean, boost duck, and reverse look-back!
            let target_steer = p.visual_steer_rad;
            let target_boost = if p.is_boosting() { 1.0 } else { 0.0 };
            let target_rev = if p.is_reversing(last_brake_input) {
                1.0
            } else {
                0.0
            };
            let char_steer_a = 1.0 - (-14.0 * dt_safe).exp();
            let char_boost_a = 1.0 - (-8.0 * dt_safe).exp();
            let char_rev_a = 1.0 - (-9.0 * dt_safe).exp();
            *char_steer_smooth += (target_steer - *char_steer_smooth) * char_steer_a;
            *char_boost_smooth += (target_boost - *char_boost_smooth) * char_boost_a;
            *char_reverse_smooth += (target_rev - *char_reverse_smooth) * char_rev_a;

            if let Some(cgrp) = rig.char_group {
                let char_mat = chassis_world
                    * Mat4::from_translation(rig.seat_pos)
                    * Mat4::from_scale(Vec3::splat(CHAR_SEATED_SCALE));
                gpu_scene.set_group_transform(queue, cgrp, char_mat);

                if let Some(char_rig) = player_char_rig {
                    let drift_slip_signed = if p.is_sliding_visually {
                        p.drift_slip_angle.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    };
                    let cur_pose = [
                        *char_steer_smooth,
                        *char_boost_smooth,
                        *char_reverse_smooth,
                        drift_slip_signed,
                    ];
                    let skin_flags = ((target_boost > 0.5) as u8)
                        | (((target_rev > 0.5) as u8) << 1)
                        | ((p.is_sliding_visually as u8) << 2)
                        | ((race_finished as u8) << 3)
                        | ((player_won as u8) << 4);
                    #[cfg(target_arch = "wasm32")]
                    let min_skin_interval = {
                        let delta = (cur_pose[0] - char_prev_pose[0])
                            .abs()
                            .max((cur_pose[1] - char_prev_pose[1]).abs())
                            .max((cur_pose[2] - char_prev_pose[2]).abs())
                            .max((cur_pose[3] - char_prev_pose[3]).abs());
                        if delta < 0.010 {
                            1.0 / 24.0
                        } else {
                            1.0 / 40.0
                        }
                    };
                    #[cfg(not(target_arch = "wasm32"))]
                    let min_skin_interval = 1.0 / 120.0;
                    let need_skin = !*char_pose_initialized
                        || skin_flags != *char_prev_flags
                        || race_finished
                        || t_sec < *last_char_skin_s
                        || (t_sec - *last_char_skin_s) >= min_skin_interval;
                    if need_skin {
                        *char_pose_initialized = true;
                        *char_prev_flags = skin_flags;
                        *char_prev_pose = cur_pose;
                        *last_char_skin_s = t_sec;
                        let head_local = if race_finished {
                            char_rig.evaluate_finish_with_scratch(
                                player_won,
                                *finish_cam_elapsed_ms,
                                char_eval_scratch,
                                char_verts_scratch,
                            )
                        } else {
                            char_rig.evaluate_with_scratch(
                                t_sec,
                                *char_steer_smooth,
                                drift_slip_signed,
                                *char_boost_smooth,
                                *char_reverse_smooth,
                                char_eval_scratch,
                                char_verts_scratch,
                            )
                        };
                        *last_char_head_local = head_local;
                        gpu_scene.update_group_opaque_vertices(
                            queue,
                            cgrp,
                            0,
                            char_verts_scratch,
                        );
                    }
                    let active_face_grp = if race_finished {
                        if player_won {
                            rig.char_face_win_group.or(rig.char_face_group)
                        } else {
                            rig.char_face_lose_group.or(rig.char_face_group)
                        }
                    } else {
                        rig.char_face_group
                    };
                    for fgrp_opt in [
                        rig.char_face_group,
                        rig.char_face_win_group,
                        rig.char_face_lose_group,
                    ] {
                        if let Some(fgrp) = fgrp_opt {
                            let vis = active_face_grp == Some(fgrp);
                            gpu_scene.set_group_visible(fgrp, vis);
                            if vis {
                                gpu_scene.set_group_transform(
                                    queue,
                                    fgrp,
                                    char_mat * *last_char_head_local,
                                );
                            }
                        }
                    }
                }
            }

            // Track N2O ignition rising edge for the expanding booster shockwave ring.
            let player_n2o_now = p.is_boosting()
                && !matches!(p.boost_kind, BoostKind::Mini | BoostKind::Start);
            if player_n2o_now && !*prev_n2o_active {
                *n2o_ignite_s = t_sec;
            }
            *prev_n2o_active = player_n2o_now;

            // 3D Drift Tire Sparks behind rear wheels whenever sliding (crisp white outer shards matching `kr_race_2.png`)!
            let show_sparks = (p.is_sliding_visually || p.is_rail_drifting())
                && (p.on_ground || p.is_on_rail())
                && p.speed_kmh > 35.0;
            gpu_scene.set_group_visible(rig.spark_group, show_sparks);
            if show_sparks {
                let slip_yaw = (-p.drift_slip_angle * 0.55).clamp(-0.65, 0.65);
                let pulse = 0.85 + 0.35 * (t_sec * 52.0).sin().abs();
                let spark_len = (0.85 + p.drift_slip_ratio * 1.15) * pulse;
                let spark_mat = base_mat
                    * Mat4::from_rotation_z(slip_yaw)
                    * Mat4::from_scale(Vec3::new(1.0, spark_len, 0.92 + 0.25 * pulse));
                gpu_scene.set_group_transform(queue, rig.spark_group, spark_mat);
                let spark_tint = if p.drift_gauge_pending > 800.0 {
                    [0.72, 0.96, 1.0, 0.98]
                } else {
                    [1.0, 0.98, 0.92, 0.98]
                };
                gpu_scene.set_group_tint(queue, rig.spark_group, spark_tint);
            }

            // Subtle twin white exhaust puffs under rear bumper while driving (matching `verify_town_drive.png` & `kr_race_2.png`)!
            if !world.replay_paused
                && p.on_ground
                && p.speed_kmh > 28.0
                && !p.is_boosting()
                && (t_sec - *last_exhaust_puff_s) >= 0.135
            {
                *last_exhaust_puff_s = t_sec;
                for sx in [-0.26f32, 0.26f32] {
                    if smoke_puffs.len() >= MAX_SMOKE_PUFFS {
                        smoke_puffs.remove(0);
                    }
                    let puff_pos = base_mat.transform_point3(Vec3::new(sx, 1.06, 0.20));
                    smoke_puffs.push(DriftSmokePuff {
                        pos: puff_pos,
                        vel: -p.forward * 1.6 + road_up * 0.35,
                        born_s: t_sec,
                        life_s: 0.34,
                        size0: 0.14,
                    });
                }
            }

            // Persistent Tire Skid Marks (`effect/skidMark/skidMark.png`) gated by `tire_marks_active`
            // (so `断胎` / jumps leave authentic breaks on the asphalt!) + Drift Smoke Puffs!
            let leaving_marks =
                !world.replay_paused && p.tire_marks_active && p.on_ground && p.speed_kmh > 24.0;
            let spawn_smoke =
                !world.replay_paused && show_sparks && (t_sec - *last_smoke_spawn_s) >= 0.055;
            if leaving_marks || spawn_smoke {
                let rear_l_world = base_mat.transform_point3(rig.rear_wheel_ground[0]);
                let rear_r_world = base_mat.transform_point3(rig.rear_wheel_ground[1]);
                let track_ref = &world.track;
                let mut snap_to_road = |pt: Vec3| -> Vec3 {
                    if let Some(hit) = track_ref.raycast_track_fast(
                        pt + Vec3::Z * 1.2,
                        Vec3::NEG_Z * 3.0,
                        false,
                        skid_ray_scratch,
                    ) {
                        hit.point + hit.normal.normalize_or(Vec3::Z) * 0.05
                    } else {
                        pt + road_up * 0.05
                    }
                };
                let cur_skid_pair = [snap_to_road(rear_l_world), snap_to_road(rear_r_world)];
                if leaving_marks {
                    if let Some(prev) = *prev_skid_pair {
                        let dist = prev[0].distance(cur_skid_pair[0]);
                        if dist >= 0.22 && dist < 8.0 {
                            for k in 0..2 {
                                let seg_dir = (cur_skid_pair[k] - prev[k]).normalize_or(p.forward);
                                let side = seg_dir.cross(road_up).normalize_or(p.right);
                                if skid_quads.len() >= MAX_SKID_QUADS {
                                    skid_quads.pop_front();
                                }
                                skid_quads.push_back(SkidQuad {
                                    p0: prev[k],
                                    p1: cur_skid_pair[k],
                                    right: side,
                                    up: road_up,
                                    born_s: t_sec,
                                });
                            }
                            *skid_dirty = true;
                            *prev_skid_pair = Some(cur_skid_pair);
                        } else if dist >= 8.0 {
                            *prev_skid_pair = Some(cur_skid_pair);
                        }
                    } else {
                        *prev_skid_pair = Some(cur_skid_pair);
                    }
                } else {
                    *prev_skid_pair = None;
                }
                if spawn_smoke {
                    *last_smoke_spawn_s = t_sec;
                    for (k, &wp) in cur_skid_pair.iter().enumerate() {
                        if smoke_puffs.len() >= MAX_SMOKE_PUFFS {
                            smoke_puffs.remove(0);
                        }
                        let side_kick = if k == 0 { 0.6 } else { -0.6 };
                        smoke_puffs.push(DriftSmokePuff {
                            pos: wp + road_up * 0.14,
                            vel: -p.forward * 2.2 + p.right * side_kick + road_up * 1.15,
                            born_s: t_sec,
                            life_s: 0.48,
                            size0: 0.28,
                        });
                    }
                }
            } else {
                // Clean break in tire marks (`断胎` or airborne)!
                *prev_skid_pair = None;
            }
            // Radial boost motion blur (`0x7e2080`): strong on N2O, crisp on `小喷` mini-boost
            // and high-speed transport rails (`300..350 km/h`), cleared cleanly after finishing.
            let target_blur = if !race_finished && p.is_boosting() {
                match p.boost_kind {
                    BoostKind::Mini | BoostKind::Start => 0.46,
                    _ => 0.85,
                }
            } else if !race_finished && p.is_on_rail() && p.speed_kmh > 220.0 {
                0.68
            } else {
                0.0
            };
            let blur_rate = if target_blur > render_opts.boost_blur_strength {
                7.5
            } else {
                4.5
            };
            render_opts.boost_blur_strength +=
                (target_blur - render_opts.boost_blur_strength)
                    * (1.0 - (-dt_safe * blur_rate).exp());
        }

        // 2) Update Remote Network Peers & AI Karts with full live skeleton animation,
        //    turning front wheels & steering wheel, chassis roll/pitch, smooth booster
        //    transformation wings, 3D drift sparks, persistent skid marks, and drift smoke!
        let now_ms = world.now_ms;
        for (i, r) in world.remote_karts.iter().enumerate() {
            if let (Some(rig), Some(anim)) = (remote_rigs.get(i), remote_anim.get_mut(i)) {
                let curr = KartRenderPose {
                    pos: r.net.pos,
                    forward: r.net.forward,
                    up: r.net.up,
                };
                let pose = prev_remote_poses
                    .get(i)
                    .copied()
                    .map_or(curr, |prev| KartRenderPose::lerp_guarded(prev, curr, alpha));
                let speed_ms = r.net.vel.length();
                let v_fwd = r.net.vel.dot(pose.forward);
                let v_right = r.net.vel.dot(r.net.rot.x_axis);
                let slip_angle = if r.net.is_drifting && speed_ms > 6.0 {
                    v_right.atan2(v_fwd.abs().max(0.5)).clamp(-0.85, 0.85)
                } else {
                    0.0
                };
                let slip_ratio = if r.net.is_drifting && speed_ms > 6.0 {
                    (v_right.abs() / speed_ms).clamp(0.25, 1.0)
                } else {
                    0.0
                };
                let steer_rad = (r.steer_angle * 2.2).clamp(-0.48, 0.48);
                let roll_rad = if r.net.is_drifting {
                    (v_right / 45.0).clamp(-1.0, 1.0) * 0.14
                } else {
                    (-steer_rad * (speed_ms / 45.0).clamp(0.0, 1.0) * 0.22).clamp(-0.09, 0.09)
                };
                let pitch_rad = if r.net.is_boosting { 0.05 } else { 0.0 };
                let won = r.finished && world.rank_of(1 + i) == 0;
                let (r_pos, r_fwd, r_up) = if let Some((fk_pos, fk_rot)) = lookup_trapped(1 + i) {
                    let fm = Mat3::from_quat(fk_rot);
                    (
                        fk_pos,
                        (-fm.y_axis).normalize_or(pose.forward),
                        fm.z_axis.normalize_or(Vec3::Z),
                    )
                } else {
                    (pose.pos, pose.forward, pose.up)
                };
                Self::sync_opponent_rig(
                    gpu_scene,
                    queue,
                    rig,
                    anim,
                    char_eval_scratch,
                    char_verts_scratch,
                    mod_states_scratch,
                    skid_quads,
                    skid_dirty,
                    smoke_puffs,
                    heart_particles,
                    r_pos,
                    r_fwd,
                    r_up,
                    speed_ms,
                    steer_rad,
                    roll_rad,
                    pitch_rad,
                    r.net.is_drifting,
                    slip_angle,
                    slip_ratio,
                    false,
                    true,
                    r.net.is_boosting,
                    r.boost_kind(),
                    r.finished,
                    won,
                    dt_sec,
                    t_sec,
                    t_sec + i as f32 * 0.5,
                    camera.eye,
                    camera.target,
                    camera.up,
                );
            }
        }
        for (i, ai) in world.ai_karts.iter().enumerate() {
            // Native 3D stationary target dummy (`target2.1s`, `target.1s`, `iron.1s`, `scaver.1s`, `brodi.1s`)
            if let Some(Some((tgrp, tz_lift))) = target_dummy_groups.get(i) {
                if let Some(rig) = ai_rigs.get(i) {
                    set_rig_visible(gpu_scene, rig, false);
                }
                let trapped_xf = lookup_trapped(ai_base + i);
                let visible = !ai.target_hit_done || trapped_xf.is_some();
                gpu_scene.set_group_visible(*tgrp, visible);
                if visible {
                    // Exact `ChallengeItemStage::spawnTarget` (`0x739aa7`) orientation: `ai.rot` carries
                    // the native `ToDummy.rot_3x3` basis; while trapped in a WaterBomb (`0x11`), mount
                    // Captain Lodumani at 1.0x scale onto `fired02.1s`'s `"firedkart"` bone (`0x7a5c8c`)!
                    let m = if let Some((fk_pos, fk_rot)) = trapped_xf {
                        Mat4::from_rotation_translation(fk_rot, fk_pos)
                            * Mat4::from_translation(Vec3::Z * *tz_lift)
                    } else {
                        Mat4::from_translation(ai.pos + Vec3::Z * *tz_lift)
                            * Mat4::from_mat3(ai.rot)
                    };
                    gpu_scene.set_group_transform(queue, *tgrp, m);
                }
                continue;
            }
            if let (Some(rig), Some(anim)) = (ai_rigs.get(i), ai_anim.get_mut(i)) {
                let up = ai.rot.z_axis.normalize_or(Vec3::Z);
                let curr = KartRenderPose {
                    pos: ai.pos,
                    forward: ai.visual_forward,
                    up,
                };
                let pose = prev_ai_poses
                    .get(i)
                    .copied()
                    .map_or(curr, |prev| KartRenderPose::lerp_guarded(prev, curr, alpha));
                let ai_boost = ai.is_boosting(now_ms);
                let ai_boost_kind = ai.active_boost_kind(now_ms);
                let won = ai.finished && world.rank_of(ai_base + i) == 0;
                let (a_pos, a_fwd, a_up) =
                    if let Some((fk_pos, fk_rot)) = lookup_trapped(ai_base + i) {
                        let fm = Mat3::from_quat(fk_rot);
                        (
                            fk_pos,
                            (-fm.y_axis).normalize_or(pose.forward),
                            fm.z_axis.normalize_or(Vec3::Z),
                        )
                    } else {
                        (pose.pos, pose.forward, pose.up)
                    };
                Self::sync_opponent_rig(
                    gpu_scene,
                    queue,
                    rig,
                    anim,
                    char_eval_scratch,
                    char_verts_scratch,
                    mod_states_scratch,
                    skid_quads,
                    skid_dirty,
                    smoke_puffs,
                    heart_particles,
                    a_pos,
                    a_fwd,
                    a_up,
                    ai.speed,
                    ai.visual_steer_rad,
                    ai.visual_body_roll_rad,
                    ai.visual_body_pitch_rad,
                    ai.is_sliding_visually,
                    ai.drift_slip_angle,
                    ai.drift_slip_ratio,
                    ai.drift_gauge_pending > 750.0,
                    ai.grounded,
                    ai_boost,
                    ai_boost_kind,
                    ai.finished,
                    won,
                    dt_sec,
                    t_sec,
                    t_sec + i as f32 * 0.7,
                    camera.eye,
                    camera.target,
                    camera.up,
                );
            }
        }

        // 2b) Time Attack translucent holographic Shadow / Ghost racer!
        // `GoPlayKart::rot` stores `(right, -forward, up)` (`self.forward = -self.rot.y_axis`),
        // so negate `y_axis` when unpacking `gp.rot` to match the kart's true forward heading,
        // and blend `prev_ghost_pose -> curr` with `alpha` just like the player/AI/remote karts!
        if let (Some(rig), Some(gp)) = (ghost_rig.as_ref(), world.ghost_pose) {
            let g_mat = Mat3::from_quat(gp.rot);
            let curr = KartRenderPose {
                pos: gp.pos,
                forward: (-g_mat.y_axis).normalize_or(Vec3::Y),
                up: g_mat.z_axis.normalize_or(Vec3::Z),
            };
            let pose = prev_ghost_pose
                .map_or(curr, |prev| KartRenderPose::lerp_guarded(prev, curr, alpha));
            let speed_mps = gp.speed_kmh / 3.6;
            let bkind = if gp.transformed {
                BoostKind::Normal
            } else if gp.boosting {
                BoostKind::Mini
            } else {
                BoostKind::None
            };
            Self::sync_opponent_rig(
                gpu_scene,
                queue,
                rig,
                ghost_anim,
                char_eval_scratch,
                char_verts_scratch,
                mod_states_scratch,
                skid_quads,
                skid_dirty,
                smoke_puffs,
                heart_particles,
                pose.pos,
                pose.forward,
                pose.up,
                speed_mps,
                gp.steer,
                0.0,
                if gp.boosting { 0.04 } else { 0.0 },
                false,
                0.0,
                0.0,
                false,
                false,
                gp.boosting,
                bkind,
                false,
                false,
                dt_sec,
                t_sec,
                t_sec + 0.3,
                camera.eye,
                camera.target,
                camera.up,
            );
        }

        // 3) Spinning 3D Item Cubes (skip distant off-horizon cubes so `draw_u_buf` stays clean)
        for (i, &grp) in cube_groups.iter().enumerate() {
            if let Some(cube) = world.cubes.get(i) {
                let active = cube.is_active(now_ms);
                gpu_scene.set_group_visible(grp, active);
                if active && cube.pos.distance_squared(p_pose.pos) <= 180.0 * 180.0 {
                    let phase = t_sec * 1.9 + i as f32 * 0.7;
                    let m = if cube_is_native_1s {
                        let bob = 0.25 + 0.22 * phase.sin();
                        Mat4::from_translation(cube.pos + Vec3::Z * bob)
                            * Mat4::from_rotation_z(phase)
                    } else {
                        let bob = 1.15 + 0.22 * phase.sin();
                        Mat4::from_translation(cube.pos + Vec3::Z * bob)
                            * Mat4::from_rotation_z(phase)
                            * Mat4::from_rotation_x(0.32)
                    };
                    gpu_scene.set_group_transform(queue, grp, m);
                }
            }
        }

        // 3b) Authentic Spinning 3D `ToLucci` Gold Coins (`item/lucci/item00.1s`, 4s spin period per `0x596350`)
        let lucci_spin = ((now_ms % 4000) as f32 / 4000.0) * std::f32::consts::TAU;
        for (i, &grp) in lucci_groups.iter().enumerate() {
            if let Some(coin) = world.luccis.get(i) {
                let active = !coin.collected;
                gpu_scene.set_group_visible(grp, active);
                if active && coin.pos.distance_squared(p_pose.pos) <= 220.0 * 220.0 {
                    let bob = 1.15 + 0.18 * (t_sec * 2.4 + i as f32 * 0.5).sin();
                    let m = Mat4::from_translation(coin.pos + Vec3::Z * bob)
                        * Mat4::from_rotation_z(lucci_spin + i as f32 * 0.35);
                    gpu_scene.set_group_transform(queue, grp, m);
                }
            }
        }

        // 3c) Live 3D Homing Projectiles:
        //     - `Rocket`: `item/rocket/item01.1s` corkscrew + flames (`0x65d3c0`)
        //     - `WaterFly`: `item/waterFly/item00.1s` buzzing blue water-fly creature (`0x74e260`)
        let mut rk_m_slot = 0usize;
        let mut wf_m_slot = 0usize;
        for mis in &world.active_missiles {
            let dir = mis.dir.normalize_or(Vec3::Y);
            let col1 = -dir;
            let col0 = col1.cross(Vec3::Z).normalize_or(Vec3::X);
            let col2 = col0.cross(col1).normalize_or(Vec3::Z);
            let mis_pos = mis.prev_pos.lerp(mis.pos, alpha);
            let parent_m = Mat4::from_translation(mis_pos)
                * Mat4::from_mat3(Mat3::from_cols(col0, col1, col2));
            let elapsed_ms = ((now_ms.saturating_sub(mis.started_at_ms)) as f32
                - (1.0 - alpha) * 2.0)
                .max(0.0);
            if mis.kind == kr_game::ItemKind::WaterFly {
                if let Some(slot) = item_fx.wf_missile_slots.get_mut(wf_m_slot) {
                    slot.apply(queue, gpu_scene, parent_m, None, elapsed_ms);
                    wf_m_slot += 1;
                }
            } else if let Some(slot) = missile_slots.get_mut(rk_m_slot) {
                slot.apply(queue, gpu_scene, parent_m, None, elapsed_ms);
                rk_m_slot += 1;
            }
        }
        for slot in &mut missile_slots[rk_m_slot..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.wf_missile_slots[wf_m_slot..] {
            slot.set_visible(gpu_scene, false);
        }

        // 3d) Original 3D guide arrow floating over the kart, pointing at the next arch to drive
        //     through (`0x44` `arrow='true'`; hidden from `disappearArrowIdx` on).
        if let Some((agrp, centre)) = guide_arrow_group {
            match world.guide_arrow_target() {
                Some(target) => {
                    gpu_scene.set_group_visible(agrp, true);
                    let to = target - p_pose.pos;
                    let fwd = p_pose.forward;
                    let dir = if to.truncate().length_squared() > 1e-3 { to } else { fwd };
                    // The model's tip points along its local -Y (the narrow +Y end is the handle).
                    let yaw = dir.x.atan2(-dir.y);
                    let bob = 0.15 * (t_sec * 3.0).sin();
                    let m = Mat4::from_translation(
                        p_pose.pos + Vec3::Z * (GUIDE_ARROW_LIFT + bob) + fwd * GUIDE_ARROW_AHEAD,
                    ) * Mat4::from_rotation_z(yaw)
                        * Mat4::from_scale(Vec3::splat(GUIDE_ARROW_SCALE))
                        * Mat4::from_translation(-centre);
                    gpu_scene.set_group_transform(queue, agrp, m);
                }
                None => gpu_scene.set_group_visible(agrp, false),
            }
        }

        // 3e) 3D Flag & Scoring Zone Beacon (`0x26` `village_C113`, `item/teamFlag/{RedFlag,zoneFlag}.1s`)
        if let Some(ref fs) = world.flag_state {
            if let Some(fgrp) = flag_group {
                let show_flag = !fs.delivered;
                gpu_scene.set_group_visible(fgrp, show_flag);
                if show_flag {
                    let m = Mat4::from_translation(fs.pos + Vec3::Z * 0.4)
                        * Mat4::from_rotation_z(t_sec * 1.8);
                    gpu_scene.set_group_transform(queue, fgrp, m);
                }
            }
            if let Some(zgrp) = flag_zone_group {
                gpu_scene.set_group_visible(zgrp, true);
                let m = Mat4::from_translation(fs.portal_pos)
                    * Mat4::from_rotation_z(t_sec * 0.8);
                gpu_scene.set_group_transform(queue, zgrp, m);
            }
        }

        // 4) Exact `DriveCameraman` (`0x568b10`) + `SurroundCameraman` (`0x56e320` / `0x56ebc0`):
        let p = &world.player;

        let mut slerp_tau_ms = 400.0f32;
        if !p.on_ground {
            *cam_ever_airborne = true;
            if *cam_initialized {
                let since_g = now_ms.saturating_sub(*cam_last_grounded_ms);
                if since_g < 700 {
                    slerp_tau_ms = 400.0 + (700 - since_g) as f32 * 0.5;
                }
            }
            *cam_last_airborne_ms = now_ms;
        } else {
            if *cam_initialized && *cam_ever_airborne {
                let since_a = now_ms.saturating_sub(*cam_last_airborne_ms);
                if since_a < 700 {
                    slerp_tau_ms = 400.0 + (700 - since_a) as f32 * 0.5;
                }
            }
            *cam_last_grounded_ms = now_ms;
        }

        let fwd = p_pose.forward.normalize_or(Vec3::Y);
        let mut target_up = p_pose.up.normalize_or(Vec3::Z);
        // `0x568b10:167-212`: `DriveCameraman` only blends `0.5` toward surface normal on bikes
        // (`use_drift_slip == true`); 4-wheel karts track unblended suspension roll.
        if p.on_ground && p.spec.use_drift_slip {
            let slope_n = if p.contact_normal_sum.length_squared() > 0.25 {
                p.contact_normal_sum.normalize()
            } else {
                Vec3::Z
            };
            target_up = target_up.lerp(slope_n, 0.5).normalize_or(Vec3::Z);
        }
        if target_up.z < 0.2 {
            target_up.z = 0.2;
            target_up = target_up.normalize_or(Vec3::Z);
        }
        let target_left = target_up.cross(fwd).normalize_or(p.right);
        let target_up_orth = fwd.cross(target_left).normalize_or(Vec3::Z);
        let target_rot = Mat3::from_cols(target_left, -fwd, target_up_orth);
        let q_target = Quat::from_mat3(&target_rot).normalize();

        let speed_now = p.speed_ms;
        if !*cam_initialized {
            *cam_quat = q_target;
            *minimap_cam_quat = q_target;
            *cam_speed_smooth = speed_now;
            *cam_hfov_43_deg = 75.0;
        } else {
            let q_from = if cam_quat.dot(q_target) < 0.0 {
                -*cam_quat
            } else {
                *cam_quat
            };
            let t_rot = 1.0 - (-dt_ms / slerp_tau_ms.max(1.0)).exp();
            *cam_quat = q_from.slerp(q_target, t_rot).normalize();

            // Exact `MiniMap::updateCam` (`0x74b644..0x74b755`): `t = min(dt_ms / 1500.0, 1.0)` slerp.
            let mq_from = if minimap_cam_quat.dot(q_target) < 0.0 {
                -*minimap_cam_quat
            } else {
                *minimap_cam_quat
            };
            let t_mm = (dt_ms / 1500.0).clamp(0.0, 1.0);
            *minimap_cam_quat = mq_from.slerp(q_target, t_mm).normalize();

            let tau_spd = if *cam_speed_smooth <= speed_now {
                10000.0
            } else {
                100.0
            };
            let t_spd = 1.0 - (-dt_ms / tau_spd).exp();
            *cam_speed_smooth =
                speed_now * t_spd + *cam_speed_smooth * (1.0 - t_spd);
        }

        let cam_rot = Mat3::from_quat(*cam_quat);
        let cam_fwd = (-cam_rot.y_axis).normalize_or(Vec3::Y);
        let cam_up = cam_rot.z_axis.normalize_or(Vec3::Z);

        let v_pos = cam_speed_smooth.max(0.0);
        let dist = (5.5 + v_pos * 0.045).max(5.5);
        let height = 3.0 + v_pos / 60.0;
        let desired_eye = p_pose.pos - cam_fwd * dist + cam_up * height;

        if !*cam_initialized {
            *cam_z_smooth = desired_eye.z;
            *cam_initialized = true;
        } else {
            let tz = 1.0 - (-dt_ms / 100.0).exp();
            *cam_z_smooth = desired_eye.z * tz + *cam_z_smooth * (1.0 - tz);
        }
        let drive_eye = Vec3::new(desired_eye.x, desired_eye.y, *cam_z_smooth);
        let pitch_rad = 0.25 + v_pos / 400.0;
        let (sp, cp) = pitch_rad.sin_cos();
        let drive_look_dir = (cam_fwd * cp - cam_up * sp).normalize_or(cam_fwd);
        let drive_target = drive_eye + drive_look_dir * 20.0;
        let drive_up = (cam_fwd * sp + cam_up * cp).normalize_or(cam_up);

        // `SurroundCameraman::reset(0)` (`0x56e320` + `0x56ebc0`):
        // - After finish or retire (`race_finished`): exact binary orbit around the front of the kart
        //   focusing on the driver (`dist = 8.0`, `yaw` 6000 ms loop `π-1.32 -> π+1.20 -> π-1.32`,
        //   `pitch` 5000 ms loop `0.50 -> 0.25 -> 0.50`, `focus = pos + (0,0,1)`, `hfov = 75°`).
        // - During `Init` / `Countdown`: intro pan from front-left 3/4 smoothly behind the kart.
        let in_warp_cutscene = world.player_warp.use_cutscene_camera();
        let watching_explosion =
            !active_explosions.is_empty() && world.phase == RacePhase::FinishHold;
        let in_intro_pan = !race_finished
            && !world.config.skip_countdown
            && matches!(world.phase, RacePhase::Init | RacePhase::Countdown(_));
        if in_warp_cutscene {
            // Exact `0x83a54a..0x83a61d` (`warpnextcamera_cam`): static scenic ski-lift overlook
            // camera (`ice_R01` 冰山滑雪场 cable-car slope), with clean elevated midpoint fallback.
            if let Some(rig) = world.course.warp_camera {
                camera.eye = rig.eye;
                camera.target = rig.eye + rig.look_dir * 60.0;
                camera.up = rig.up;
            } else {
                let mid = 0.5 * (world.player_warp.entry_pos + world.player_warp.target_pos);
                let span = (world.player_warp.target_pos - world.player_warp.entry_pos).length();
                let side = Vec3::new(
                    -(world.player_warp.target_pos.y - world.player_warp.entry_pos.y),
                    world.player_warp.target_pos.x - world.player_warp.entry_pos.x,
                    0.0,
                )
                .normalize_or(Vec3::X);
                camera.eye = mid + side * (span * 0.35).clamp(24.0, 95.0) + Vec3::Z * 35.0;
                camera.target = mid;
                camera.up = Vec3::Z;
            }
        } else if race_finished && !watching_explosion {
            let surround_dist = 8.0f32;
            let yaw = eval_surround_loop(
                *finish_cam_elapsed_ms,
                3000.0,
                std::f32::consts::PI - 1.32,
                std::f32::consts::PI + 1.20,
            );
            let pitch = eval_surround_loop(*finish_cam_elapsed_ms, 2500.0, 0.50, 0.25);
            let surround_rot =
                cam_rot * Mat3::from_rotation_z(yaw) * Mat3::from_rotation_x(pitch);
            let look_dir = (-surround_rot.y_axis).normalize_or(-cam_fwd);
            let focus = p_pose.pos + Vec3::new(0.0, 0.0, 1.0);
            camera.eye = focus - look_dir * surround_dist;
            camera.target = focus;
            camera.up = surround_rot.z_axis.normalize_or(Vec3::Z);
        } else if in_intro_pan {
            let u = (t_sec / 7.0).clamp(0.0, 1.0);
            let smooth = u * u * (3.0 - 2.0 * u);
            // Sweep azimuth from -110° (open left-front 3/4) -> 0° (exact rear chase view)
            let azim = -(1.0 - smooth) * 110.0f32.to_radians();
            let orbit_r = 5.4 + smooth * (dist - 5.4);
            let orbit_h = 2.55 + smooth * (height - 2.55);
            let right_axis = cam_fwd.cross(cam_up).normalize_or(Vec3::X);
            let back_dir = (-cam_fwd * azim.cos() + right_axis * azim.sin()).normalize_or(-cam_fwd);
            let intro_eye = p_pose.pos + back_dir * orbit_r + cam_up * orbit_h;
            let intro_target = p_pose.pos + cam_fwd * (1.2 + smooth * 6.5) + right_axis * (0.9 * (1.0 - smooth)) + cam_up * 1.15;
            // Blend seamlessly into exact `DriveCameraman` during final 25% of countdown
            let handoff = ((smooth - 0.72) / 0.28).clamp(0.0, 1.0);
            let handoff_s = handoff * handoff * (3.0 - 2.0 * handoff);
            camera.eye = intro_eye.lerp(drive_eye, handoff_s);
            camera.target = intro_target.lerp(drive_target, handoff_s);
            camera.up = cam_up.lerp(drive_up, handoff_s).normalize_or(Vec3::Z);
        } else {
            camera.eye = drive_eye;
            camera.target = drive_target;
            camera.up = drive_up;
        }

        // Classic 4:3 `DriveCameraman` (`0x568b10:396-449`) & `SurroundCameraman` (`0x56eeaa`):
        // Normal driving & finish celebration keep exact 75° 4:3 hFOV (`60.2°` vFOV); N2O widens to `100°`.
        let boosting = !race_finished && p.is_boosting();
        let (target_hfov_43, fov_tau_ms) = if race_finished {
            (75.0f32, 300.0f32)
        } else if boosting {
            match p.boost_kind {
                BoostKind::Mini | BoostKind::Start => (84.0f32, 650.0f32),
                _ => (100.0f32, 950.0f32),
            }
        } else {
            (75.0f32, 1400.0f32)
        };
        let tf = 1.0 - (-dt_ms / fov_tau_ms).exp();
        *cam_hfov_43_deg += (target_hfov_43 - *cam_hfov_43_deg) * tf;
        if in_warp_cutscene {
            let cut_fov_deg = world
                .course
                .warp_camera
                .map(|r| r.fov_deg)
                .unwrap_or(45.0)
                .clamp(22.0, 90.0);
            camera.fovy_rad = cut_fov_deg.to_radians();
        } else {
            let eff_hfov = world
                .player_warp
                .fairy_fov_override(*cam_hfov_43_deg)
                .unwrap_or(*cam_hfov_43_deg);
            let half_h = 0.5 * eff_hfov.to_radians();
            camera.fovy_rad = 2.0 * (half_h.tan() / (4.0 / 3.0)).atan();
        }

        // 4a0) Animated skydome + frustum-culled animated track props/waterfalls/fog (applied right
        //      after camera finalization so off-screen animated groups skip `draw_u_buf` uploads!).
        sky_animator.apply(queue, gpu_scene, *track_anim_elapsed_ms);
        let anim_frustum =
            Frustum::from_view_proj(camera.view_proj(render_opts.left_handed_world));
        track_animator.apply_with_frustum(queue, gpu_scene, *track_anim_elapsed_ms, &anim_frustum);

        // 4a) Live 3D Rocket Impact Explosions (`item/rocket/item02.1s`, `1500 ms` `Affect` state)
        //     updated right after camera finalization so `Plane01` (`ro-boom-2`) billboard faces `camera.eye`!
        active_explosions.retain(|e| now_ms < e.started_at_ms.saturating_add(e.duration_ms));
        for (i, slot) in explosion_slots.iter_mut().enumerate() {
            if let Some(exp) = active_explosions.get(i) {
                let elapsed_ms = ((now_ms.saturating_sub(exp.started_at_ms)) as f32
                    - (1.0 - alpha) * 2.0)
                    .max(0.0);
                slot.apply(
                    queue,
                    gpu_scene,
                    Mat4::from_translation(exp.pos),
                    Some((camera.eye, camera.up)),
                    elapsed_ms,
                );
            } else {
                slot.set_visible(gpu_scene, false);
            }
        }

        // 4a1) Live Native 3D `.1s` Item Effects across ALL 13 Classic Items + ItemCube Shatter!
        //      Updated after camera finalization so every `ReBillboard` glow/droplet faces `camera.eye`.
        let cam_eu = Some((camera.eye, camera.up));

        // 1) ItemCube shatter shards (`item/itemCube/fired01.1s`, `500 ms`)
        item_fx
            .active_cube_shatters
            .retain(|fx| now_ms < fx.started_at_ms.saturating_add(fx.duration_ms));
        for (i, slot) in item_fx.cube_shatter_slots.iter_mut().enumerate() {
            if let Some(fx) = item_fx.active_cube_shatters.get(i) {
                let elapsed_ms = ((now_ms.saturating_sub(fx.started_at_ms)) as f32
                    - (1.0 - alpha) * 2.0)
                    .max(0.0);
                slot.apply(queue, gpu_scene, Mat4::from_translation(fx.pos), cam_eu, elapsed_ms);
            } else {
                slot.set_visible(gpu_scene, false);
            }
        }

        // 2) WaterFly impact splash (`item/waterFly/item01.1s`, `1000 ms`)
        item_fx
            .active_wf_splashes
            .retain(|fx| now_ms < fx.started_at_ms.saturating_add(fx.duration_ms));
        for (i, slot) in item_fx.wf_splash_slots.iter_mut().enumerate() {
            if let Some(fx) = item_fx.active_wf_splashes.get(i) {
                let elapsed_ms = ((now_ms.saturating_sub(fx.started_at_ms)) as f32
                    - (1.0 - alpha) * 2.0)
                    .max(0.0);
                let pm = Mat4::from_translation(fx.pos) * Mat4::from_mat3(fx.rot);
                slot.apply(queue, gpu_scene, pm, cam_eu, elapsed_ms);
            } else {
                slot.set_visible(gpu_scene, false);
            }
        }

        // 3) Hazards: WaterBomb (item00/item01), TimeBomb (live caster fuse + 15 m item01 dome),
        //    Banana (item00 toss + item01 peel), Cloud (item00 grow + 20m item01 wall + item02 fade)!
        let mut launch_slot = 0usize;
        let mut dome_slot = 0usize;
        let mut tb_dome_i = 0usize;
        let mut tb_fuse_i = 0usize;
        let mut bn_toss_i = 0usize;
        let mut bn_peel_i = 0usize;
        let mut cl_grow_i = 0usize;
        let mut cl_wall_i = 0usize;
        let mut cl_fade_i = 0usize;
        for h in &world.hazards {
            match h.kind {
                kr_game::HazardKind::WaterBomb => {
                    if now_ms < h.activate_at_ms {
                        if let Some(slot) = wb_launch_slots.get_mut(launch_slot) {
                            let total_use_ms =
                                h.activate_at_ms.saturating_sub(h.launched_at_ms).max(1) as f32;
                            let elapsed_ms = ((now_ms.saturating_sub(h.launched_at_ms)) as f32
                                - (1.0 - alpha) * 2.0)
                                .clamp(0.0, total_use_ms);
                            let (root_pos, root_rot) = if elapsed_ms <= total_use_ms * 0.5 {
                                (
                                    h.launch_pos + h.launch_fwd * (2.0 + elapsed_ms * 0.02),
                                    level_rot_from_forward(h.launch_fwd),
                                )
                            } else {
                                (h.pos, level_rot_from_forward(h.drop_fwd))
                            };
                            let parent_m =
                                Mat4::from_translation(root_pos) * Mat4::from_mat3(root_rot);
                            let anim_ms = (elapsed_ms / total_use_ms) * 1000.0;
                            slot.apply(queue, gpu_scene, parent_m, cam_eu, anim_ms);
                            launch_slot += 1;
                        }
                    } else if now_ms < h.expires_at_ms {
                        if let Some(slot) = wb_dome_slots.get_mut(dome_slot) {
                            let elapsed_ms = ((now_ms.saturating_sub(h.activate_at_ms)) as f32
                                - (1.0 - alpha) * 2.0)
                                .max(0.0);
                            let parent_m = Mat4::from_translation(h.pos)
                                * Mat4::from_mat3(level_rot_from_forward(h.drop_fwd));
                            slot.apply(queue, gpu_scene, parent_m, cam_eu, elapsed_ms);
                            dome_slot += 1;
                        }
                    }
                }
                kr_game::HazardKind::TimeBomb => {
                    if now_ms < h.activate_at_ms {
                        // Accelerating blinking warning beacon riding ON the caster's live kart (`0x4ac19a`)!
                        if let Some(slot) = item_fx.tb_fuse_slots.get_mut(tb_fuse_i) {
                            let (rpos, rrot) = h
                                .attached_to_racer
                                .filter(|&ci| ci < total_racers)
                                .map(interp_racer_pose)
                                .unwrap_or((h.pos, level_rot_from_forward(h.drop_fwd)));
                            let elapsed_ms = now_ms.saturating_sub(h.launched_at_ms) as f32;
                            let rem_frac =
                                (h.activate_at_ms.saturating_sub(now_ms) as f32 / 3000.0).clamp(0.0, 1.0);
                            let freq = 4.0 + (1.0 - rem_frac) * 18.0;
                            let pulse = 0.85 + 0.45 * (elapsed_ms * 0.001 * freq * std::f32::consts::TAU).sin().abs();
                            let pm = Mat4::from_translation(rpos + Vec3::Z * 0.35)
                                * Mat4::from_mat3(rrot)
                                * Mat4::from_scale(Vec3::splat(1.35 * pulse));
                            slot.apply(queue, gpu_scene, pm, cam_eu, elapsed_ms % 1000.0);
                            tb_fuse_i += 1;
                        }
                    } else if now_ms < h.expires_at_ms {
                        // Giant `15.0 m` TimeBomb water dome (`item/timeBomb/item01.1s`)!
                        if let Some(slot) = item_fx.tb_dome_slots.get_mut(tb_dome_i) {
                            let elapsed_ms = ((now_ms.saturating_sub(h.activate_at_ms)) as f32
                                - (1.0 - alpha) * 2.0)
                                .max(0.0);
                            let pm = Mat4::from_translation(h.pos)
                                * Mat4::from_mat3(level_rot_from_forward(h.drop_fwd))
                                * Mat4::from_scale(Vec3::splat(1.45));
                            slot.apply(queue, gpu_scene, pm, cam_eu, elapsed_ms);
                            tb_dome_i += 1;
                        }
                    }
                }
                kr_game::HazardKind::Banana => {
                    if now_ms < h.activate_at_ms {
                        if let Some(slot) = item_fx.banana_toss_slots.get_mut(bn_toss_i) {
                            let elapsed_ms = ((now_ms.saturating_sub(h.launched_at_ms)) as f32
                                - (1.0 - alpha) * 2.0)
                                .max(0.0);
                            let t = (elapsed_ms / 500.0).clamp(0.0, 1.0);
                            let p = h.launch_pos.lerp(h.pos, t) + Vec3::Z * (4.0 * t * (1.0 - t) * 1.4);
                            let pm = Mat4::from_translation(p)
                                * Mat4::from_mat3(level_rot_from_forward(h.drop_fwd));
                            slot.apply(queue, gpu_scene, pm, cam_eu, elapsed_ms);
                            bn_toss_i += 1;
                        }
                    } else if now_ms < h.expires_at_ms {
                        if let Some(slot) = item_fx.banana_peel_slots.get_mut(bn_peel_i) {
                            let pm = Mat4::from_translation(h.pos + Vec3::Z * 0.08)
                                * Mat4::from_mat3(level_rot_from_forward(h.drop_fwd));
                            slot.apply(queue, gpu_scene, pm, cam_eu, 0.0);
                            bn_peel_i += 1;
                        }
                    }
                }
                kr_game::HazardKind::Cloud => {
                    let pm = Mat4::from_translation(h.pos)
                        * Mat4::from_mat3(level_rot_from_forward(h.drop_fwd));
                    if h.remove_started_ms > 0 {
                        if let Some(slot) = item_fx.cloud_fade_slots.get_mut(cl_fade_i) {
                            let elapsed_ms = now_ms.saturating_sub(h.remove_started_ms) as f32;
                            slot.apply(queue, gpu_scene, pm, cam_eu, elapsed_ms);
                            cl_fade_i += 1;
                        }
                    } else if now_ms < h.activate_at_ms {
                        if let Some(slot) = item_fx.cloud_grow_slots.get_mut(cl_grow_i) {
                            let elapsed_ms = now_ms.saturating_sub(h.launched_at_ms) as f32;
                            slot.apply(queue, gpu_scene, pm, cam_eu, elapsed_ms);
                            cl_grow_i += 1;
                        }
                    } else if now_ms < h.expires_at_ms {
                        if let Some(slot) = item_fx.cloud_wall_slots.get_mut(cl_wall_i) {
                            let elapsed_ms = now_ms.saturating_sub(h.activate_at_ms) as f32;
                            slot.apply(queue, gpu_scene, pm, cam_eu, elapsed_ms);
                            cl_wall_i += 1;
                        }
                    }
                }
            }
        }
        for slot in &mut wb_launch_slots[launch_slot..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut wb_dome_slots[dome_slot..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.tb_fuse_slots[tb_fuse_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.tb_dome_slots[tb_dome_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.banana_toss_slots[bn_toss_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.banana_peel_slots[bn_peel_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.cloud_grow_slots[cl_grow_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.cloud_wall_slots[cl_wall_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.cloud_fade_slots[cl_fade_i..] {
            slot.set_visible(gpu_scene, false);
        }

        // 4) Trapped Water Balloons: native `waterBomb/fired02.1s`, `waterFly/fired01.1s`, `timeBomb/fired02.1s`!
        let mut wb_b_i = 0usize;
        let mut wf_b_i = 0usize;
        let mut tb_b_i = 0usize;
        for b in active_water_balloons.iter() {
            let elapsed_ms = ((now_ms.saturating_sub(b.started_at_ms)) as f32
                - (1.0 - alpha) * 2.0)
                .max(0.0);
            let anim_ms = if b.kind == kr_game::TrappedKind::WaterFly {
                elapsed_ms.min(1850.0)
            } else {
                elapsed_ms
            };
            let parent_m = Mat4::from_translation(b.anchor_pos)
                * Mat4::from_mat3(b.anchor_rot)
                * Mat4::from_scale(Vec3::splat(b.scale));
            match b.kind {
                kr_game::TrappedKind::WaterFly => {
                    if let Some(slot) = item_fx.wf_balloon_slots.get_mut(wf_b_i) {
                        slot.apply(queue, gpu_scene, parent_m, cam_eu, anim_ms);
                        wf_b_i += 1;
                    }
                }
                kr_game::TrappedKind::TimeBomb => {
                    if let Some(slot) = item_fx.tb_balloon_slots.get_mut(tb_b_i) {
                        slot.apply(queue, gpu_scene, parent_m, cam_eu, anim_ms);
                        tb_b_i += 1;
                    }
                }
                kr_game::TrappedKind::WaterBomb => {
                    if let Some(slot) = wb_balloon_slots.get_mut(wb_b_i) {
                        slot.apply(queue, gpu_scene, parent_m, cam_eu, anim_ms);
                        wb_b_i += 1;
                    }
                }
            }
        }
        for slot in &mut wb_balloon_slots[wb_b_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.wf_balloon_slots[wf_b_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.tb_balloon_slots[tb_b_i..] {
            slot.set_visible(gpu_scene, false);
        }

        // 5) Rocket victim blast/flip FX (`rocket/fired02.1s`) — renders impact billboards alongside `"firedkart"` flip!
        let mut rk_f_i = 0usize;
        for s in &item_fx.active_spins {
            if s.kind == kr_game::SpinKind::Rocket {
                if let Some(slot) = item_fx.rocket_flip_slots.get_mut(rk_f_i) {
                    let elapsed_ms = ((now_ms.saturating_sub(s.started_at_ms)) as f32
                        - (1.0 - alpha) * 2.0)
                        .max(0.0);
                    let pm = Mat4::from_translation(s.anchor_pos) * Mat4::from_mat3(s.anchor_rot);
                    slot.apply(queue, gpu_scene, pm, cam_eu, elapsed_ms);
                    rk_f_i += 1;
                }
            }
        }
        for slot in &mut item_fx.rocket_flip_slots[rk_f_i..] {
            slot.set_visible(gpu_scene, false);
        }

        // 6) Per-Racer Attached Status & Defense FX: Shield, Angel, UFO (Use/Affect/Exit), EMP Zap, Devil (Pre/Act/Esc)!
        let mut sh_dome_i = 0usize;
        let mut sh_burst_i = 0usize;
        let mut an_wing_i = 0usize;
        let mut an_def_i = 0usize;
        let mut ufo_in_i = 0usize;
        let mut ufo_hov_i = 0usize;
        let mut ufo_out_i = 0usize;
        let mut emp_z_i = 0usize;
        let mut dv_pre_i = 0usize;
        let mut dv_act_i = 0usize;
        let mut dv_esc_i = 0usize;
        for r_idx in 0..total_racers {
            let st = world.status_ref(r_idx);
            let (rpos, rrot) = interp_racer_pose(r_idx);
            let pm = Mat4::from_translation(rpos) * Mat4::from_mat3(rrot);

            // Shield dome (`firing00.1s`) + block shatter (`firing01.1s`)
            if now_ms < st.shield_until_ms {
                if let Some(slot) = item_fx.shield_dome_slots.get_mut(sh_dome_i) {
                    let em = now_ms.saturating_sub(st.shield_started_ms) as f32;
                    slot.apply(queue, gpu_scene, pm, cam_eu, em);
                    sh_dome_i += 1;
                }
            }
            if st.shield_block_at_ms > 0 && now_ms < st.shield_block_at_ms.saturating_add(500) {
                if let Some(slot) = item_fx.shield_burst_slots.get_mut(sh_burst_i) {
                    let em = now_ms.saturating_sub(st.shield_block_at_ms) as f32;
                    slot.apply(queue, gpu_scene, pm, cam_eu, em);
                    sh_burst_i += 1;
                }
            }
            // Angel floating golden angel & halo (`fired01.1s`) + defend flash (`firing02.1s`)
            if now_ms < st.angel_until_ms {
                if let Some(slot) = item_fx.angel_wing_slots.get_mut(an_wing_i) {
                    let em = now_ms.saturating_sub(st.angel_cast_ms) as f32;
                    slot.apply(queue, gpu_scene, pm, cam_eu, em);
                    an_wing_i += 1;
                }
            }
            if st.angel_defend_at_ms > 0 && now_ms < st.angel_defend_at_ms.saturating_add(500) {
                if let Some(slot) = item_fx.angel_defend_slots.get_mut(an_def_i) {
                    let em = now_ms.saturating_sub(st.angel_defend_at_ms) as f32;
                    slot.apply(queue, gpu_scene, pm, cam_eu, em);
                    an_def_i += 1;
                }
            }
            // UFO 3-stage (`fired00` swoop-in -> `fired01` hover+beam -> `fired02` fly-away)
            if now_ms < st.ufo_until_ms {
                if now_ms < st.ufo_affect_start_ms {
                    if let Some(slot) = item_fx.ufo_in_slots.get_mut(ufo_in_i) {
                        let em = now_ms.saturating_sub(st.ufo_cast_ms) as f32;
                        slot.apply(queue, gpu_scene, pm, cam_eu, em);
                        ufo_in_i += 1;
                    }
                } else if let Some(slot) = item_fx.ufo_hover_slots.get_mut(ufo_hov_i) {
                    let em = now_ms.saturating_sub(st.ufo_affect_start_ms) as f32;
                    slot.apply(queue, gpu_scene, pm, cam_eu, em);
                    ufo_hov_i += 1;
                }
            } else if now_ms < st.ufo_exit_until_ms && st.ufo_until_ms > 0 {
                if let Some(slot) = item_fx.ufo_out_slots.get_mut(ufo_out_i) {
                    let em = now_ms.saturating_sub(st.ufo_until_ms) as f32;
                    slot.apply(queue, gpu_scene, pm, cam_eu, em);
                    ufo_out_i += 1;
                }
            }
            // EMP zapped falling UFO (`emp/fired01.1s`, `1500 ms`)
            if now_ms < st.emp_zap_until_ms && st.emp_zap_started_ms > 0 {
                if let Some(slot) = item_fx.emp_zap_slots.get_mut(emp_z_i) {
                    let em = now_ms.saturating_sub(st.emp_zap_started_ms) as f32;
                    slot.apply(queue, gpu_scene, pm, cam_eu, em);
                    emp_z_i += 1;
                }
            }
            // Devil 3-stage (`fired01` Preaffect -> `fired02` Affect -> `fired03` Escape)
            if now_ms < st.devil_until_ms {
                if now_ms < st.devil_affect_start_ms {
                    if let Some(slot) = item_fx.devil_pre_slots.get_mut(dv_pre_i) {
                        let em = now_ms.saturating_sub(st.devil_preaffect_ms) as f32;
                        slot.apply(queue, gpu_scene, pm, cam_eu, em);
                        dv_pre_i += 1;
                    }
                } else if let Some(slot) = item_fx.devil_act_slots.get_mut(dv_act_i) {
                    let em = now_ms.saturating_sub(st.devil_affect_start_ms) as f32;
                    slot.apply(queue, gpu_scene, pm, cam_eu, em);
                    dv_act_i += 1;
                }
            } else if now_ms < st.devil_escape_until_ms && st.devil_until_ms > 0 {
                if let Some(slot) = item_fx.devil_esc_slots.get_mut(dv_esc_i) {
                    let em = now_ms.saturating_sub(st.devil_until_ms) as f32;
                    slot.apply(queue, gpu_scene, pm, cam_eu, em);
                    dv_esc_i += 1;
                }
            }
        }
        for slot in &mut item_fx.shield_dome_slots[sh_dome_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.shield_burst_slots[sh_burst_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.angel_wing_slots[an_wing_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.angel_defend_slots[an_def_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.ufo_in_slots[ufo_in_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.ufo_hover_slots[ufo_hov_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.ufo_out_slots[ufo_out_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.emp_zap_slots[emp_z_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.devil_pre_slots[dv_pre_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.devil_act_slots[dv_act_i..] {
            slot.set_visible(gpu_scene, false);
        }
        for slot in &mut item_fx.devil_esc_slots[dv_esc_i..] {
            slot.set_visible(gpu_scene, false);
        }

        // 7) Magnet 3D glowing magnetic tether/vortex (`item/magnet/item01.1s`, `3000 ms`)
        let mut mg_i = 0usize;
        for mag in &world.active_magnets {
            if now_ms < mag.until_ms && mag.caster_idx < total_racers && mag.target_idx < total_racers {
                if let Some(slot) = item_fx.magnet_beam_slots.get_mut(mg_i) {
                    let (cpos, _) = interp_racer_pose(mag.caster_idx);
                    let (tpos, _) = interp_racer_pose(mag.target_idx);
                    let dir = (tpos - cpos).normalize_or(Vec3::Y);
                    let pm = Mat4::from_translation(cpos)
                        * Mat4::from_mat3(level_rot_from_forward(dir));
                    let em = now_ms.saturating_sub(mag.started_at_ms) as f32;
                    slot.apply(queue, gpu_scene, pm, cam_eu, em);
                    mg_i += 1;
                }
            }
        }
        for slot in &mut item_fx.magnet_beam_slots[mg_i..] {
            slot.set_visible(gpu_scene, false);
        }

        // 4a2) Exact `GoItemRocket::render` (`0x65e3b0`) & `GoItemMagnet::render` (`0x660fc0`) 3D
        //      crosshair anchor points using interpolated render poses so the reticle sticks dead-on
        //      with zero sub-frame lag!
        let p_fwd = p_pose.forward.normalize_or(Vec3::Y);
        let p_up = p_pose.up.normalize_or(Vec3::Z);
        let caster_aim_world = p_pose.pos + p_fwd * 2.0 + p_up * 1.5;
        let victim_alert_world = p_pose.pos - p_fwd * 2.0 + p_up * 1.5;
        let target_aim_world = world.player_aim.and_then(|aim| {
            let t_idx = aim.target_idx?;
            if t_idx >= world.total_racers() {
                return None;
            }
            let (t_pos, t_rot) = if t_idx == 0 {
                let right = p_fwd.cross(p_up).normalize_or(Vec3::X);
                (p_pose.pos, Mat3::from_cols(right, -p_fwd, p_up))
            } else if t_idx < ai_base {
                let ri = t_idx - 1;
                let r = &world.remote_karts[ri];
                let curr = KartRenderPose {
                    pos: r.net.pos,
                    forward: r.net.forward,
                    up: r.net.up,
                };
                let pose = prev_remote_poses
                    .get(ri)
                    .copied()
                    .map_or(curr, |prev| KartRenderPose::lerp_guarded(prev, curr, alpha));
                let f = pose.forward.normalize_or(Vec3::Y);
                let u = pose.up.normalize_or(Vec3::Z);
                let right = f.cross(u).normalize_or(Vec3::X);
                (pose.pos, Mat3::from_cols(right, -f, u))
            } else {
                let ai_i = t_idx - ai_base;
                let ai = &world.ai_karts[ai_i];
                if ai.is_stationary_target {
                    let lift = target_dummy_groups
                        .get(ai_i)
                        .and_then(|x| x.map(|(_, l)| l))
                        .unwrap_or(0.0);
                    (ai.pos + Vec3::Z * lift, ai.rot)
                } else {
                    let u = ai.rot.z_axis.normalize_or(Vec3::Z);
                    let curr = KartRenderPose {
                        pos: ai.pos,
                        forward: ai.visual_forward,
                        up: u,
                    };
                    let pose = prev_ai_poses
                        .get(ai_i)
                        .copied()
                        .map_or(curr, |prev| KartRenderPose::lerp_guarded(prev, curr, alpha));
                    let f = pose.forward.normalize_or(Vec3::Y);
                    let pu = pose.up.normalize_or(Vec3::Z);
                    let right = f.cross(pu).normalize_or(Vec3::X);
                    (pose.pos, Mat3::from_cols(right, -f, pu))
                }
            };
            // Exact `0x65e54e..0x65e5fe`: `target.pos + 2.0 * target.rot.col(1) + 1.5 * target.rot.col(2)`.
            Some(t_pos + t_rot.y_axis * 2.0 + t_rot.z_axis * 1.5)
        });
        let mm_rot = Mat3::from_quat(*minimap_cam_quat);
        let mm_dir = Vec2::new(-mm_rot.y_axis.x, -mm_rot.y_axis.y)
            .try_normalize()
            .unwrap_or(Vec2::Y);
        *last_hud_cam_ctx = Some(HudCameraContext {
            view_proj: camera.view_proj(render_opts.left_handed_world),
            caster_aim_world,
            target_aim_world,
            victim_alert_world,
            minimap_cam_dir: Some(mm_dir),
            minimap_whole_map,
            player_marker_color: [0.075, 0.475, 0.859, 1.0],
        });

        // 4b) Update player booster torches, SR-X9 Heart Torch & camera-facing sun-core nozzle flares
        //     right after camera update so billboards align with zero 1-frame lag!
        if let Some(rig) = player_rig.as_ref() {
            let p = &world.player;
            let up = p_pose.up.normalize_or(Vec3::Z);
            let base_mat = kart_model_matrix(p_pose.pos + up * rig.z_lift, p_pose.forward, up);
            let vib_z = if p.is_boosting() {
                (t_sec * 55.0).sin() * 0.010
            } else {
                (t_sec * 24.0).sin() * 0.003 * (p.speed_kmh / 180.0).clamp(0.15, 1.0)
            };
            let nose_pitch = if p.is_boosting() {
                0.022
            } else if last_brake_input > 0.5 {
                -0.020
            } else {
                0.0
            };
            let chassis_world = base_mat
                * Mat4::from_translation(Vec3::new(0.0, 0.0, vib_z))
                * Mat4::from_rotation_x(nose_pitch);
            let anim_ms = *player_transform_t * rig.transform_duration_ms;
            Self::update_exhaust_flames(
                gpu_scene,
                queue,
                rig,
                chassis_world,
                p_pose.forward.normalize_or(Vec3::Y),
                up,
                p.speed_kmh / 3.6,
                player_mod_states_scratch,
                p.boost_kind,
                p.is_boosting(),
                anim_ms,
                t_sec,
                *n2o_ignite_s,
                camera.eye,
                camera.up,
                heart_particles,
                player_last_heart_spawn_s,
                0.0,
            );
        }

        // 5) Rebuild & stream dynamic persistent tire skid marks & camera-facing drift smoke puffs!
        self.upload_skid_marks_and_smoke(queue, t_sec, dt_safe);
    }

    fn upload_skid_marks_and_smoke(&mut self, queue: &wgpu::Queue, t_sec: f32, dt_sec: f32) {
        // Expire skid marks older than 9 seconds so tracks stay clean across laps.
        while let Some(front) = self.skid_quads.front() {
            if t_sec - front.born_s > 9.0 {
                self.skid_quads.pop_front();
                self.skid_dirty = true;
            } else {
                break;
            }
        }
        if let Some(sgrp) = self.skid_mark_group {
            let need_clear = self.skid_quads.is_empty() && self.skid_uploaded_nonempty;
            let (fade_interval, dirty_interval) = (0.05f32, 0.0f32);
            let since_skid = t_sec - self.last_skid_upload_s;
            let time_reset = t_sec < self.last_skid_upload_s || !self.skid_uploaded_nonempty;
            let fade_tick =
                !self.skid_quads.is_empty() && (time_reset || since_skid >= fade_interval);
            let dirty_ready = self.skid_dirty && (time_reset || since_skid >= dirty_interval);
            if dirty_ready || need_clear || fade_tick {
                self.skid_dirty = false;
                self.last_skid_upload_s = t_sec;
                self.skid_verts_scratch.clear();
                // Authentic wide rough-textured rubber treads (`effect/skidMark/skidMark.png`, `kr_race_2.png`).
                let half_w = 0.255f32;
                let mut v_acc = 0.0f32;
                for sq in &self.skid_quads {
                    let age = (t_sec - sq.born_s).max(0.0);
                    let fade = (1.0 - (age / 9.0)).clamp(0.0, 1.0);
                    let alpha = 0.88 * fade * fade;
                    let col = [0.30, 0.21, 0.17, alpha];
                    let seg_len = sq.p1.distance(sq.p0).max(0.15);
                    let v0 = v_acc;
                    let v1 = v_acc + seg_len * 1.4;
                    v_acc = v1;
                    let n = sq.up.to_array();
                    self.skid_verts_scratch.push(MeshVertex {
                        pos: (sq.p0 - sq.right * half_w).to_array(),
                        normal: n,
                        uv: [0.0, v0],
                        color: col,
                    });
                    self.skid_verts_scratch.push(MeshVertex {
                        pos: (sq.p0 + sq.right * half_w).to_array(),
                        normal: n,
                        uv: [1.0, v0],
                        color: col,
                    });
                    self.skid_verts_scratch.push(MeshVertex {
                        pos: (sq.p1 + sq.right * half_w).to_array(),
                        normal: n,
                        uv: [1.0, v1],
                        color: col,
                    });
                    self.skid_verts_scratch.push(MeshVertex {
                        pos: (sq.p1 - sq.right * half_w).to_array(),
                        normal: n,
                        uv: [0.0, v1],
                        color: col,
                    });
                }
                self.gpu_scene.update_group_transparent_quad_verts(
                    queue,
                    sgrp,
                    &self.skid_verts_scratch,
                    self.skid_quads.len() * 6,
                );
                self.skid_uploaded_nonempty = !self.skid_quads.is_empty();
            }
        }

        // Update & render expanding billboard drift smoke puffs (`effect/drift/drift.png`).
        self.smoke_puffs.retain_mut(|pf| {
            pf.pos += pf.vel * dt_sec;
            pf.vel *= (1.0 - dt_sec * 2.2).max(0.1);
            (t_sec - pf.born_s) < pf.life_s
        });
        if let Some(dgrp) = self.drift_smoke_group {
            let need_clear = self.smoke_puffs.is_empty() && self.smoke_uploaded_nonempty;
            let smoke_due = !self.smoke_puffs.is_empty();
            if smoke_due || need_clear {
                self.smoke_verts_scratch.clear();
                let cam_dir = (self.camera.target - self.camera.eye).normalize_or(Vec3::Y);
                let cam_right = cam_dir.cross(self.camera.up).normalize_or(Vec3::X);
                let cam_up = cam_right.cross(cam_dir).normalize_or(Vec3::Z);
                for pf in &self.smoke_puffs {
                    let u = ((t_sec - pf.born_s) / pf.life_s).clamp(0.0, 1.0);
                    let sz = pf.size0 * (1.0 + u * 2.1);
                    let alpha = (1.0 - u) * (1.0 - u) * 0.56;
                    let col = [0.92, 0.94, 0.97, alpha];
                    let n = (-cam_dir).to_array();
                    self.smoke_verts_scratch.push(MeshVertex {
                        pos: (pf.pos - cam_right * sz - cam_up * sz).to_array(),
                        normal: n,
                        uv: [0.0, 1.0],
                        color: col,
                    });
                    self.smoke_verts_scratch.push(MeshVertex {
                        pos: (pf.pos + cam_right * sz - cam_up * sz).to_array(),
                        normal: n,
                        uv: [1.0, 1.0],
                        color: col,
                    });
                    self.smoke_verts_scratch.push(MeshVertex {
                        pos: (pf.pos + cam_right * sz + cam_up * sz).to_array(),
                        normal: n,
                        uv: [1.0, 0.0],
                        color: col,
                    });
                    self.smoke_verts_scratch.push(MeshVertex {
                        pos: (pf.pos - cam_right * sz + cam_up * sz).to_array(),
                        normal: n,
                        uv: [0.0, 0.0],
                        color: col,
                    });
                }
                self.gpu_scene.update_group_transparent_quad_verts(
                    queue,
                    dgrp,
                    &self.smoke_verts_scratch,
                    self.smoke_puffs.len() * 6,
                );
                self.smoke_uploaded_nonempty = !self.smoke_puffs.is_empty();
            }
        }

        // Update & render floating 3D heart-spray booster particles (`lovelove1/발렌타인-부스터4.png`
        // glossy pink 3D hearts + `boosterFlare/heart/heart_f1@zz.png` sparkling neon heart halos)!
        self.heart_particles.retain_mut(|hp| {
            hp.pos += hp.vel * dt_sec;
            // Gentle upward buoyancy so hearts billow playfully upward behind the exhausts.
            hp.vel.z += 0.65 * dt_sec;
            (t_sec - hp.born_s) < hp.life_s
        });
        let need_heart_clear = self.heart_particles.is_empty()
            && (self.heart_uploaded_nonempty
                || self.heart_glow_uploaded_nonempty
                || self.heart_team_uploaded_nonempty);
        let heart_due = !self.heart_particles.is_empty();
        if heart_due || need_heart_clear {
            self.heart_verts_scratch.clear();
            self.heart_glow_verts_scratch.clear();
            self.heart_team_verts_scratch.clear();
            let cam_dir = (self.camera.target - self.camera.eye).normalize_or(Vec3::Y);
            let cam_right = cam_dir.cross(self.camera.up).normalize_or(Vec3::X);
            let cam_up = cam_right.cross(cam_dir).normalize_or(Vec3::Z);
            let n = (-cam_dir).to_array();
            let mut solid_count = 0usize;
            let mut glow_count = 0usize;
            let mut team_count = 0usize;
            for hp in &self.heart_particles {
                let age = (t_sec - hp.born_s).max(0.0);
                let u = (age / hp.life_s).clamp(0.0, 1.0);
                // Crisp arcade pop-in (`0..0.16`), buoyant hold (`0.16..0.70`), gentle fade-out (`0.70..1.0`).
                let pop = (u / 0.16).min(1.0);
                let pop_ease = 1.0 - (1.0 - pop) * (1.0 - pop);
                let tail = if u > 0.70 {
                    1.0 - ((u - 0.70) / 0.30).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let sz = (hp.size0 + (hp.size1 - hp.size0) * pop_ease) * (0.72 + 0.28 * tail);
                let alpha = match hp.kind {
                    HeartSpriteKind::SolidPink => pop_ease * (tail * (2.0 - tail)) * 0.96,
                    HeartSpriteKind::GlowPink | HeartSpriteKind::GlowBlue => {
                        pop_ease * tail * tail * 0.92
                    }
                };
                // Playful gentle side-to-side flutter & upright wobble (stays right-side-up as a heart!).
                let sway = (age * 7.2 + hp.sway_phase).sin() * hp.sway_amp * u;
                let center = hp.pos + cam_right * sway;
                let roll = (hp.roll0 + (age * 4.6 + hp.sway_phase).sin() * hp.roll_amp).clamp(-0.46, 0.46);
                let (sr, cr) = roll.sin_cos();
                let r_axis = (cam_right * cr + cam_up * sr) * sz;
                let u_axis = (-cam_right * sr + cam_up * cr) * sz;
                let col = [hp.tint[0], hp.tint[1], hp.tint[2], alpha];
                let dst = match hp.kind {
                    HeartSpriteKind::SolidPink => {
                        if solid_count >= MAX_HEART_SPRAY {
                            continue;
                        }
                        solid_count += 1;
                        &mut self.heart_verts_scratch
                    }
                    HeartSpriteKind::GlowPink => {
                        if glow_count >= MAX_HEART_GLOW {
                            continue;
                        }
                        glow_count += 1;
                        &mut self.heart_glow_verts_scratch
                    }
                    HeartSpriteKind::GlowBlue => {
                        if team_count >= MAX_HEART_GLOW {
                            continue;
                        }
                        team_count += 1;
                        &mut self.heart_team_verts_scratch
                    }
                };
                dst.push(MeshVertex {
                    pos: (center - r_axis - u_axis).to_array(),
                    normal: n,
                    uv: [0.0, 1.0],
                    color: col,
                });
                dst.push(MeshVertex {
                    pos: (center + r_axis - u_axis).to_array(),
                    normal: n,
                    uv: [1.0, 1.0],
                    color: col,
                });
                dst.push(MeshVertex {
                    pos: (center + r_axis + u_axis).to_array(),
                    normal: n,
                    uv: [1.0, 0.0],
                    color: col,
                });
                dst.push(MeshVertex {
                    pos: (center - r_axis + u_axis).to_array(),
                    normal: n,
                    uv: [0.0, 0.0],
                    color: col,
                });
            }
            if let Some(hgrp) = self.heart_spray_group {
                self.gpu_scene.update_group_transparent_quad_verts(
                    queue,
                    hgrp,
                    &self.heart_verts_scratch,
                    solid_count * 6,
                );
                self.heart_uploaded_nonempty = solid_count > 0;
            }
            if let Some(ggrp) = self.heart_glow_group {
                self.gpu_scene.update_group_transparent_quad_verts(
                    queue,
                    ggrp,
                    &self.heart_glow_verts_scratch,
                    glow_count * 6,
                );
                self.heart_glow_uploaded_nonempty = glow_count > 0;
            }
            if let Some(tgrp) = self.heart_team_group {
                self.gpu_scene.update_group_transparent_quad_verts(
                    queue,
                    tgrp,
                    &self.heart_team_verts_scratch,
                    team_count * 6,
                );
                self.heart_team_uploaded_nonempty = team_count > 0;
            }
        }
    }

    /// Returns the active player kart's data-driven booster VFX family (`Standard`, `HeartSpray`, or `ZeroZ7`).
    pub fn player_booster_style(&self) -> Option<BoosterStyle> {
        self.player_rig.as_ref().map(|r| r.booster_style)
    }

    /// Returns the active player kart's data-driven speedometer family (`Classic`, `Cotton`, `Bike`, `Pylon`, or `Angel`).
    pub fn player_tachometer_kind(&self) -> TachometerKind {
        self.player_rig
            .as_ref()
            .map(|r| r.tachometer_kind)
            .unwrap_or(TachometerKind::Classic)
    }

    /// Returns the number of live sprayed 3D heart particles currently billowing behind karts.
    pub fn active_heart_particle_count(&self) -> usize {
        self.heart_particles.len()
    }

    #[allow(clippy::too_many_arguments)]
    fn sync_opponent_rig(
        gpu_scene: &mut GpuScene,
        queue: &wgpu::Queue,
        rig: &KartVisualRig,
        anim: &mut OpponentAnimState,
        char_eval_scratch: &mut CharEvalScratch,
        char_verts_scratch: &mut Vec<MeshVertex>,
        mod_states: &mut Vec<(Mat4, bool)>,
        skid_quads: &mut VecDeque<SkidQuad>,
        skid_dirty: &mut bool,
        smoke_puffs: &mut Vec<DriftSmokePuff>,
        heart_particles: &mut Vec<HeartSprayParticle>,
        pos: Vec3,
        forward: Vec3,
        up: Vec3,
        speed_ms: f32,
        steer_rad: f32,
        body_roll_rad: f32,
        body_pitch_rad: f32,
        is_drifting: bool,
        drift_slip_angle: f32,
        drift_slip_ratio: f32,
        high_charge_sparks: bool,
        grounded: bool,
        is_boosting: bool,
        boost_kind: BoostKind,
        finished: bool,
        won: bool,
        dt_sec: f32,
        t_sec: f32,
        phase_sec: f32,
        cam_eye: Vec3,
        cam_target: Vec3,
        cam_up: Vec3,
    ) {
        anim.wheel_spin =
            (anim.wheel_spin + (speed_ms / 0.34) * dt_sec).rem_euclid(std::f32::consts::TAU);
        let spin = anim.wheel_spin;
        // Advance smooth animation state even when off-screen so re-entering view has zero pop.
        let wants_open = is_boosting && matches!(boost_kind, BoostKind::Normal | BoostKind::Team);
        let step_t = (dt_sec * 1000.0) / rig.transform_duration_ms.max(150.0);
        if wants_open {
            anim.transform_t = (anim.transform_t + step_t).min(1.0);
        } else {
            anim.transform_t = (anim.transform_t - step_t * 1.15).max(0.0);
        }
        let steer_a = 1.0 - (-14.0 * dt_sec).exp();
        let boost_a = 1.0 - (-8.0 * dt_sec).exp();
        anim.steer_smooth += (steer_rad - anim.steer_smooth) * steer_a;
        anim.boost_smooth += ((if is_boosting { 1.0 } else { 0.0 }) - anim.boost_smooth) * boost_a;
        if finished {
            anim.finish_anim_ms += dt_sec * 1000.0;
        } else {
            anim.finish_anim_ms = 0.0;
        }

        let dist_sq_cam = pos.distance_squared(cam_eye);
        let cam_look = (cam_target - cam_eye).normalize_or(Vec3::Y);
        let behind_camera = dist_sq_cam > 18.0 * 18.0 && (pos - cam_eye).dot(cam_look) < -8.0;
        if behind_camera && anim.pose_initialized {
            // Opponent is well behind the camera: hide its rig WITHOUT dirtying ~15-20 `draw_u_buf`
            // transform slots per kart (slashing `writeBuffer` IPC payload in 8-kart races).
            set_rig_visible(gpu_scene, rig, false);
            anim.prev_skid_pair = None;
            return;
        }
        // Restore core rig parts when returning from behind-camera culling (conditional subparts
        // such as shadow, transform_mods, face, flames, and sparks set visibility below).
        gpu_scene.set_group_visible(rig.body_group, true);
        for w in rig.wheel_groups.iter().flatten() {
            gpu_scene.set_group_visible(w.1, true);
        }
        if let Some((_, grp)) = rig.handle_group {
            gpu_scene.set_group_visible(grp, true);
        }
        if let Some(grp) = rig.char_group {
            gpu_scene.set_group_visible(grp, true);
        }

        let up = up.normalize_or(Vec3::Z);
        let fwd = forward.normalize_or(Vec3::Y);
        let base_mat = kart_model_matrix(pos + up * rig.z_lift, fwd, up);

        // Chassis micro-vibration, boost/brake pitch, and corner/drift roll (matching player kart!).
        let vib_z = if is_boosting {
            (phase_sec * 55.0).sin() * 0.009
        } else {
            (phase_sec * 24.0).sin() * 0.0025 * (speed_ms / 50.0).clamp(0.15, 1.0)
        };
        let chassis_world = base_mat
            * Mat4::from_translation(Vec3::new(0.0, 0.0, vib_z))
            * Mat4::from_rotation_x(body_pitch_rad * 0.55)
            * Mat4::from_rotation_y(body_roll_rad * 0.85);
        gpu_scene.set_group_transform(queue, rig.body_group, chassis_world);

        let shadow_mat = kart_model_matrix(pos + up * 0.025, fwd, up);
        gpu_scene.set_group_visible(rig.shadow_group, grounded);
        gpu_scene.set_group_transform(queue, rig.shadow_group, shadow_mat);

        // Smooth booster transformation wings (`mod1..6`) opening & closing cleanly on Normal/Team N2O!
        let anim_ms = anim.transform_t * rig.transform_duration_ms;
        Self::update_transform_modules_into(
            gpu_scene,
            queue,
            &rig.transform_mods,
            chassis_world,
            anim_ms,
            mod_states,
        );

        // Turning & spinning front/rear wheels!
        for (wi, wopt) in rig.wheel_groups.iter().enumerate() {
            if let Some((pivot, grp)) = *wopt {
                let steer_z = if wi < 2 { steer_rad } else { 0.0 };
                let w_mat = base_mat
                    * Mat4::from_translation(pivot)
                    * Mat4::from_rotation_z(steer_z)
                    * Mat4::from_rotation_x(spin);
                gpu_scene.set_group_transform(queue, grp, w_mat);
            }
        }
        // Steering wheel rotates authentically around its steering column (`Y` shaft)!
        if let Some((pivot, grp)) = rig.handle_group {
            let h_mat = chassis_world
                * Mat4::from_translation(pivot)
                * Mat4::from_rotation_y(-steer_rad * 1.5);
            gpu_scene.set_group_transform(queue, grp, h_mat);
        }

        // Live skinned character driver (head turn, steering arms, drift torso lean, boost crouch, win/lose)!
        if let Some(cgrp) = rig.char_group {
            let c_mat = chassis_world
                * Mat4::from_translation(rig.seat_pos)
                * Mat4::from_scale(Vec3::splat(CHAR_SEATED_SCALE));
            gpu_scene.set_group_transform(queue, cgrp, c_mat);

            if let Some(ref char_rig) = anim.char_rig {
                #[cfg(target_arch = "wasm32")]
                let skin_interval = if dist_sq_cam < 35.0 * 35.0 {
                    1.0 / 30.0
                } else {
                    1.0 / 16.0
                };
                #[cfg(not(target_arch = "wasm32"))]
                let skin_interval = if dist_sq_cam < 35.0 * 35.0 {
                    1.0 / 30.0
                } else {
                    1.0 / 20.0
                };

                let near_cam = !behind_camera && dist_sq_cam < 130.0 * 130.0;
                let first_pose = !anim.pose_initialized;
                let need_skin = first_pose
                    || (near_cam
                        && (t_sec < anim.last_skin_s
                            || (t_sec - anim.last_skin_s) >= skin_interval));
                if need_skin {
                    anim.pose_initialized = true;
                    // Stagger opponent skinning across 3 frame buckets so 7 AI racers never
                    // evaluate CPU skinning and upload `dyn_vbuf` in lockstep on the same frame.
                    anim.last_skin_s = if first_pose {
                        let bucket = (anim.skin_stagger_slot % 3) as f32;
                        t_sec - bucket * (skin_interval / 3.0)
                    } else {
                        t_sec
                    };
                    let drift_slip_signed = if is_drifting {
                        drift_slip_angle.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    };
                    let head_local = if finished {
                        char_rig.evaluate_finish_with_scratch(
                            won,
                            anim.finish_anim_ms,
                            char_eval_scratch,
                            char_verts_scratch,
                        )
                    } else {
                        char_rig.evaluate_with_scratch(
                            phase_sec,
                            anim.steer_smooth,
                            drift_slip_signed,
                            anim.boost_smooth,
                            0.0,
                            char_eval_scratch,
                            char_verts_scratch,
                        )
                    };
                    anim.last_head_local = head_local;
                    gpu_scene.update_group_opaque_vertices(queue, cgrp, 0, char_verts_scratch);
                }
                let active_face_grp = if finished {
                    if won {
                        rig.char_face_win_group.or(rig.char_face_group)
                    } else {
                        rig.char_face_lose_group.or(rig.char_face_group)
                    }
                } else {
                    rig.char_face_group
                };
                for fgrp_opt in [
                    rig.char_face_group,
                    rig.char_face_win_group,
                    rig.char_face_lose_group,
                ] {
                    if let Some(fgrp) = fgrp_opt {
                        let vis = active_face_grp == Some(fgrp);
                        gpu_scene.set_group_visible(fgrp, vis);
                        if vis {
                            gpu_scene.set_group_transform(
                                queue,
                                fgrp,
                                c_mat * anim.last_head_local,
                            );
                        }
                    }
                }
            }
        }

        // Authentic N2O / Mini / Start exhaust flames (or heart spray for 摇篮车 & lovelove karts)!
        Self::update_exhaust_flames(
            gpu_scene,
            queue,
            rig,
            chassis_world,
            fwd,
            up,
            speed_ms,
            mod_states,
            boost_kind,
            is_boosting,
            anim_ms,
            t_sec,
            -10.0,
            cam_eye,
            cam_up,
            heart_particles,
            &mut anim.last_heart_spawn_s,
            phase_sec - t_sec,
        );

        // Live 3D Drift Tire Sparks behind rear wheels whenever an opponent drifts!
        let show_sparks = !behind_camera && is_drifting && grounded && speed_ms > 10.0;
        gpu_scene.set_group_visible(rig.spark_group, show_sparks);
        if show_sparks {
            let slip_yaw = (-drift_slip_angle * 0.55).clamp(-0.65, 0.65);
            let pulse = 0.85 + 0.35 * (phase_sec * 52.0).sin().abs();
            let spark_len = (0.85 + drift_slip_ratio * 1.15) * pulse;
            let spark_mat = base_mat
                * Mat4::from_rotation_z(slip_yaw)
                * Mat4::from_scale(Vec3::new(1.0, spark_len, 0.92 + 0.25 * pulse));
            gpu_scene.set_group_transform(queue, rig.spark_group, spark_mat);
            let spark_tint = if high_charge_sparks {
                [0.72, 0.96, 1.0, 0.98]
            } else {
                [1.0, 0.98, 0.92, 0.98]
            };
            gpu_scene.set_group_tint(queue, rig.spark_group, spark_tint);
        }

        // Persistent tire skid marks & billowing drift smoke puffs for nearby drifting opponents!
        if show_sparks && dist_sq_cam < 95.0 * 95.0 {
            let right = fwd.cross(up).normalize_or(Vec3::X);
            let cur_pair = [
                base_mat.transform_point3(rig.rear_wheel_ground[0]) + up * 0.04,
                base_mat.transform_point3(rig.rear_wheel_ground[1]) + up * 0.04,
            ];
            if let Some(prev_pair) = anim.prev_skid_pair {
                for w in 0..2 {
                    let d_sq = cur_pair[w].distance_squared(prev_pair[w]);
                    if d_sq > 0.14 * 0.14 && d_sq < 6.0 * 6.0 {
                        if skid_quads.len() >= MAX_SKID_QUADS {
                            skid_quads.pop_front();
                        }
                        skid_quads.push_back(SkidQuad {
                            p0: prev_pair[w],
                            p1: cur_pair[w],
                            right,
                            up,
                            born_s: t_sec,
                        });
                        *skid_dirty = true;
                    }
                }
                if cur_pair[0].distance_squared(prev_pair[0]) > 0.14 * 0.14 {
                    anim.prev_skid_pair = Some(cur_pair);
                }
            } else {
                anim.prev_skid_pair = Some(cur_pair);
            }

            if (t_sec - anim.last_smoke_s) >= 0.065 || t_sec < anim.last_smoke_s {
                anim.last_smoke_s = t_sec;
                let side_idx = ((phase_sec * 16.0) as usize) & 1;
                if smoke_puffs.len() >= MAX_SMOKE_PUFFS {
                    smoke_puffs.remove(0);
                }
                smoke_puffs.push(DriftSmokePuff {
                    pos: cur_pair[side_idx] + up * 0.16,
                    vel: -fwd * (speed_ms * 0.12) + up * 1.15,
                    born_s: t_sec,
                    life_s: 0.55,
                    size0: 0.42,
                });
            }
        } else {
            anim.prev_skid_pair = None;
        }
    }

    /// Evaluates transforming booster module hierarchy (`mod1..mod6`) at `anim_ms in [0, duration]`,
    /// applying both exact native `f01.1s` TRS curves AND `f00.1s`/`f01.1s` `VisTontroller` visibility!
    fn update_transform_modules_into(
        gpu_scene: &mut GpuScene,
        queue: &wgpu::Queue,
        mods: &[TransformModInstance],
        chassis_world: Mat4,
        anim_ms: f32,
        states: &mut Vec<(Mat4, bool)>,
    ) {
        states.clear();
        for m in mods {
            let (local, vis) = m.module.eval_at(anim_ms);
            let (combined, world_vis) = match m.module.parent_mod {
                Some(pi) if pi < states.len() => (states[pi].0 * local, states[pi].1 && vis),
                _ => (local, vis),
            };
            states.push((combined, world_vis));
            gpu_scene.set_group_visible(m.group, world_vis);
            if world_vis {
                gpu_scene.set_group_transform(queue, m.group, chassis_world * combined);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn update_exhaust_flames(
        gpu_scene: &mut GpuScene,
        queue: &wgpu::Queue,
        rig: &KartVisualRig,
        chassis_world: Mat4,
        kart_forward: Vec3,
        kart_up: Vec3,
        kart_speed_ms: f32,
        mod_states: &[(Mat4, bool)],
        boost_kind: BoostKind,
        boosting: bool,
        anim_ms: f32,
        t_sec: f32,
        n2o_ignite_s: f32,
        cam_eye: Vec3,
        cam_up: Vec3,
        heart_particles: &mut Vec<HeartSprayParticle>,
        last_heart_spawn_s: &mut f32,
        seed_offset: f32,
    ) {
        let is_n2o = boosting && !matches!(boost_kind, BoostKind::Mini | BoostKind::Start);
        let is_mini = boosting && matches!(boost_kind, BoostKind::Mini | BoostKind::Start);
        let is_team = matches!(boost_kind, BoostKind::Team);
        let is_heart_spray = rig.booster_style == BoosterStyle::HeartSpray;
        let is_zero_z7 = rig.booster_style == BoosterStyle::ZeroZ7;
        let use_z7_team = is_zero_z7 && is_team && !rig.flame_fire_team_groups.is_empty();
        let has_transform = !rig.transform_mods.is_empty();
        let phase_t = t_sec + seed_offset;

        // Exact 30 Hz 2x2 sprite-sheet frame stepping (`cotton6/booster.1s` `TexProperty.tontrollers`:
        // 33ms step cycling `(0,0) -> (0.5,0) -> (0.5,0.5) -> (0,0.5)`).
        const QUAD_OFFSETS: [[f32; 2]; 4] = [[0.0, 0.0], [0.5, 0.0], [0.5, 0.5], [0.0, 0.5]];
        let frame_30hz = (phase_t * 30.0).floor() as usize;

        // Camera-facing billboard matrix helper (`plane in XY` -> faces `cam_eye` with zero lag!)
        let billboard_mat = |world_pos: Vec3, radius: f32, spin_rad: f32| -> Mat4 {
            let to_cam = (cam_eye - world_pos).normalize_or(Vec3::Y);
            let right0 = cam_up.cross(to_cam).normalize_or(Vec3::X);
            let up0 = to_cam.cross(right0).normalize_or(Vec3::Z);
            let (s, c) = spin_rad.sin_cos();
            let right = (right0 * c + up0 * s) * radius;
            let up = (-right0 * s + up0 * c) * radius;
            Mat4::from_cols(
                right.extend(0.0),
                up.extend(0.0),
                to_cam.extend(0.0),
                world_pos.extend(1.0),
            )
        };

        // Collect live world-space nozzle mouths (`(world_pos, lateral_side_sign)`) for heart-spray emission!
        let mut active_heart_ports: [(Vec3, f32); 6] = [(Vec3::ZERO, 0.0); 6];
        let mut active_heart_port_count = 0usize;

        // 1) Mini / Start boost (`小喷` / `起步喷`):
        //    - Standard karts: tight roaring golden jets from closed `Port0..1`.
        //    - HeartSpray karts: soft rosy-pink mist + heart bursts (NO orange fire!).
        let mini_tint = if is_heart_spray {
            [1.22, 0.68, 1.06, 0.88]
        } else {
            [1.25, 1.08, 0.78, 0.96]
        };
        for (idx, port) in rig.flame_mini_groups.iter().enumerate() {
            let (parent_m, parent_vis) = match port.anchor.parent_mod {
                Some(pi) if pi < mod_states.len() => mod_states[pi],
                _ => (Mat4::IDENTITY, true),
            };
            let show = is_mini && parent_vis && (!has_transform || port.anchor.is_visible_at(anim_ms));
            gpu_scene.set_group_visible(port.group, show);
            if show {
                let phase = idx as f32 * 1.63;
                let flick_len = if is_heart_spray {
                    0.56 + 0.10 * (phase_t * 48.0 + phase).sin()
                } else {
                    0.85 + 0.18 * (phase_t * 64.0 + phase).sin()
                };
                let flick_rad = if is_heart_spray {
                    0.78 + 0.10 * (phase_t * 62.0 + phase).cos()
                } else {
                    0.86 + 0.12 * (phase_t * 91.0 + phase).cos()
                };
                let spin_y = (phase_t * 24.0 + phase).sin() * 0.22;
                let anchor_chassis = parent_m * port.anchor.local_xf;
                let port_world = chassis_world
                    * anchor_chassis
                    * Mat4::from_rotation_y(spin_y)
                    * Mat4::from_scale(Vec3::new(flick_rad, flick_len, flick_rad));
                gpu_scene.set_group_transform(queue, port.group, port_world);
                gpu_scene.set_group_uv_xform(port.group, QUAD_OFFSETS[(frame_30hz + idx) & 3], [1.0, 1.0]);
                gpu_scene.set_group_tint(queue, port.group, mini_tint);

                if is_heart_spray && active_heart_port_count < active_heart_ports.len() {
                    let nozzle_w = (chassis_world * anchor_chassis)
                        .transform_point3(Vec3::new(0.0, -0.05, 0.0));
                    let side = anchor_chassis.transform_point3(Vec3::ZERO).x.signum();
                    active_heart_ports[active_heart_port_count] = (nozzle_w, side);
                    active_heart_port_count += 1;
                }
            }
        }

        // 2) Full N2O boost:
        //    - Standard karts: superheated white-hot nozzle cores + sun-core radiation orbs (`6buster001.png`).
        //    - HeartSpray karts: soft rosy-magenta mist + upright pulsing neon heart flares (`heart_f1@zz.png`)
        //      (or sparkling cyan-blue hearts on Team N2O!) + dense billowing 3D glossy hearts!
        //    - ZeroZ7 karts: sleek supersonic plasma speed-lances (`booster_line*.png`) + blazing
        //      solar/plasma nova rings (`nova_red.png` / `buster_blue.png`)!
        let n2o_tint = if use_z7_team {
            [1.18, 1.24, 1.38, 1.0]
        } else if is_zero_z7 {
            [1.34, 1.16, 1.04, 1.0]
        } else if is_team {
            [0.52, 1.05, 1.55, 1.0]
        } else if is_heart_spray {
            [1.26, 0.64, 1.08, 0.90]
        } else {
            [1.35, 1.22, 0.96, 1.0]
        };
        let center_flare_tint = if use_z7_team {
            [1.14, 1.28, 1.45, 1.0]
        } else if is_zero_z7 {
            [1.42, 1.24, 1.08, 1.0]
        } else if is_team {
            [0.62, 1.12, 1.60, 1.0]
        } else if is_heart_spray {
            [1.26, 0.94, 1.14, 0.98]
        } else {
            [1.52, 1.38, 1.14, 1.0]
        };
        let wing_flare_tint = if use_z7_team {
            [1.06, 1.20, 1.38, 1.0]
        } else if is_zero_z7 {
            [1.30, 1.14, 0.98, 1.0]
        } else if is_team {
            [0.52, 1.00, 1.44, 1.0]
        } else if is_heart_spray {
            [1.20, 0.86, 1.08, 0.96]
        } else {
            [1.32, 1.18, 0.92, 1.0]
        };

        // Hide the inactive Z7 variant groups cleanly so Normal & Team N2O never double-draw!
        if is_zero_z7 {
            let inactive_flames = if use_z7_team {
                &rig.flame_fire_groups
            } else {
                &rig.flame_fire_team_groups
            };
            let inactive_flares = if use_z7_team {
                &rig.flame_flare_groups
            } else {
                &rig.flame_flare_team_groups
            };
            for f in inactive_flames {
                gpu_scene.set_group_visible(f.group, false);
            }
            for f in inactive_flares {
                gpu_scene.set_group_visible(f.group, false);
            }
        }
        let active_fire_groups = if use_z7_team {
            &rig.flame_fire_team_groups
        } else {
            &rig.flame_fire_groups
        };
        let active_flare_groups = if use_z7_team {
            &rig.flame_flare_team_groups
        } else {
            &rig.flame_flare_groups
        };

        let mut center_ports_sum = Vec3::ZERO;
        let mut center_ports_cnt = 0usize;
        let mut any_port_open = false;

        for (idx, port) in active_fire_groups.iter().enumerate() {
            let (parent_m, parent_vis) = match port.anchor.parent_mod {
                Some(pi) if pi < mod_states.len() => mod_states[pi],
                _ => (Mat4::IDENTITY, true),
            };
            let port_open = if has_transform {
                if port.anchor.vis_track.is_some() {
                    port.anchor.is_visible_at(anim_ms)
                } else {
                    true
                }
            } else {
                true
            };
            let show = is_n2o && parent_vis && port_open;
            let show_mini_heart_flare = is_heart_spray && is_mini && !has_transform && parent_vis;
            gpu_scene.set_group_visible(port.group, show);
            if let Some(flare) = active_flare_groups.get(idx) {
                gpu_scene.set_group_visible(flare.group, show || show_mini_heart_flare);
            }
            if show {
                any_port_open = true;
                let anchor_chassis = parent_m * port.anchor.local_xf;
                let anchor_pos_chassis = anchor_chassis.transform_point3(Vec3::ZERO);
                // Center 3 nozzles (`mod1a1`, `mod1a2`, `mod1a3`) sit near x in [-0.30..+0.30]
                if anchor_pos_chassis.x.abs() < 0.35 {
                    center_ports_sum += anchor_pos_chassis;
                    center_ports_cnt += 1;
                }
                let is_wing = anchor_pos_chassis.x.abs() >= 0.35;
                let phase = idx as f32 * 1.47;
                let pulse = (phase_t * if is_zero_z7 { 94.0 } else { 72.0 } + phase).sin();
                let flick_len = if is_heart_spray {
                    0.72 + 0.08 * pulse
                } else if is_zero_z7 {
                    (if is_wing { 0.92 } else { 1.05 }) + 0.14 * pulse
                } else if is_wing {
                    0.94 + 0.08 * pulse
                } else {
                    0.86 + 0.08 * pulse
                };
                let flick_rad = if is_heart_spray {
                    0.84 + 0.06 * (phase_t * 68.0 + phase).cos()
                } else if is_zero_z7 {
                    0.96 + 0.07 * (phase_t * 84.0 + phase).cos()
                } else if is_wing {
                    0.96 + 0.06 * (phase_t * 95.0 + phase).cos()
                } else {
                    0.92 + 0.06 * (phase_t * 88.0 + phase).cos()
                };
                let z7_spin = if is_zero_z7 {
                    Mat4::from_rotation_y((phase_t * 16.0 + phase) * if idx % 2 == 0 { 1.0 } else { -1.0 })
                } else {
                    Mat4::IDENTITY
                };
                let port_world = chassis_world
                    * anchor_chassis
                    * z7_spin
                    * Mat4::from_scale(Vec3::new(flick_rad, flick_len, flick_rad));
                gpu_scene.set_group_transform(queue, port.group, port_world);
                if is_heart_spray {
                    gpu_scene.set_group_uv_xform(port.group, QUAD_OFFSETS[(frame_30hz + idx) & 3], [1.0, 1.0]);
                }
                gpu_scene.set_group_tint(queue, port.group, n2o_tint);

                let nozzle_world = (chassis_world * anchor_chassis)
                    .transform_point3(Vec3::new(0.0, if is_wing { -0.045 } else { -0.068 }, 0.0));
                if is_heart_spray && active_heart_port_count < active_heart_ports.len() {
                    active_heart_ports[active_heart_port_count] =
                        (nozzle_world, anchor_pos_chassis.x.signum());
                    active_heart_port_count += 1;
                }

                // Camera-facing nozzle flare:
                // - Standard: spinning sun-core radiation orb (`6buster001.png`).
                // - HeartSpray: upright gently rocking neon heart flare (`heart_f1@zz.png`)!
                // - ZeroZ7: radiant Z7 solar/plasma nova ring (`nova_red.png` / `buster_blue.png`)!
                if let Some(flare) = active_flare_groups.get(idx) {
                    let (base_r, spin) = if is_heart_spray {
                        let br = if is_wing { 0.28 } else { 0.34 };
                        (br, (phase_t * 6.5 + phase).sin() * 0.14)
                    } else if is_zero_z7 {
                        let br = if is_wing { 0.34 } else { 0.44 };
                        (br, phase_t * 2.2 + phase)
                    } else {
                        let br = if is_wing { 0.31 } else { 0.415 };
                        (br, phase_t * 1.2 + phase)
                    };
                    let r = base_r * (0.94 + 0.09 * (phase_t * 54.0 + phase).sin());
                    let bmat = billboard_mat(nozzle_world, r, spin);
                    gpu_scene.set_group_transform(queue, flare.group, bmat);
                    gpu_scene.set_group_tint(
                        queue,
                        flare.group,
                        if is_wing { wing_flare_tint } else { center_flare_tint },
                    );
                }
            } else if show_mini_heart_flare {
                if let Some(flare) = active_flare_groups.get(idx) {
                    let anchor_chassis = parent_m * port.anchor.local_xf;
                    let nozzle_world = (chassis_world * anchor_chassis)
                        .transform_point3(Vec3::new(0.0, -0.055, 0.0));
                    let phase = idx as f32 * 1.47;
                    let r = 0.24 * (0.94 + 0.09 * (phase_t * 48.0 + phase).sin());
                    let spin = (phase_t * 6.2 + phase).sin() * 0.14;
                    let bmat = billboard_mat(nozzle_world, r, spin);
                    gpu_scene.set_group_transform(queue, flare.group, bmat);
                    gpu_scene.set_group_tint(queue, flare.group, center_flare_tint);
                }
            }
        }

        // 2b) Heart-Spray 3D Particle Emission for 摇篮车 & love-booster karts (`couple1`, `couple2`,
        //     `loveme_z7`, `lovelove1..12`, `whiteAngel`, `bike24`, `sweepi2`)!
        if is_heart_spray && boosting {
            // Fallback to closed ports during the very first frames while transform wings are opening,
            // so hearts erupt instantaneously at t=0 on N2O / Start / Mini boost!
            if active_heart_port_count == 0 {
                for port in &rig.flame_mini_groups {
                    if active_heart_port_count >= active_heart_ports.len() {
                        break;
                    }
                    let (parent_m, _) = match port.anchor.parent_mod {
                        Some(pi) if pi < mod_states.len() => mod_states[pi],
                        _ => (Mat4::IDENTITY, true),
                    };
                    let anchor_chassis = parent_m * port.anchor.local_xf;
                    let nozzle_w = (chassis_world * anchor_chassis)
                        .transform_point3(Vec3::new(0.0, -0.06, 0.0));
                    let side = anchor_chassis.transform_point3(Vec3::ZERO).x.signum();
                    active_heart_ports[active_heart_port_count] = (nozzle_w, side);
                    active_heart_port_count += 1;
                }
            }
            if active_heart_port_count == 0 {
                let rear_l = chassis_world.transform_point3(Vec3::new(-0.30, 1.10, 0.48));
                let rear_r = chassis_world.transform_point3(Vec3::new(0.30, 1.10, 0.48));
                active_heart_ports[0] = (rear_l, -1.0);
                active_heart_ports[1] = (rear_r, 1.0);
                active_heart_port_count = 2;
            }

            let dist_sq_cam = active_heart_ports[0].0.distance_squared(cam_eye);
            if dist_sq_cam < 110.0 * 110.0 {
                let spawn_interval = if is_n2o { 0.036 } else { 0.044 };
                let fresh_ignition = *last_heart_spawn_s < 0.0
                    || t_sec < *last_heart_spawn_s
                    || (t_sec - *last_heart_spawn_s) > 0.25;
                if fresh_ignition || (t_sec - *last_heart_spawn_s) >= spawn_interval {
                    *last_heart_spawn_s = t_sec;
                    let kart_right = kart_forward.cross(kart_up).normalize_or(Vec3::X);
                    let hash01 = |x: f32| -> f32 { ((x.sin() * 43_758.547).fract()).abs() };

                    // On fresh ignition pop an instant celebratory burst of hearts; then stream gracefully!
                    let burst_count = if fresh_ignition {
                        if is_n2o { 4 } else { 3 }
                    } else {
                        1
                    };
                    let base_tick = (phase_t * 60.0).floor();

                    const PINK_PALETTE: [[f32; 3]; 4] = [
                        [1.06, 0.96, 1.02], // Classic glossy hot-pink
                        [1.14, 0.80, 0.92], // Deep cherry-rose pink
                        [1.18, 1.04, 1.12], // Soft strawberry-blush pink
                        [1.10, 0.88, 1.14], // Vibrant magenta-pink
                    ];

                    for k in 0..burst_count {
                        let port_idx = ((base_tick as usize) + k) % active_heart_port_count;
                        let (mouth_pos, side_sign) = active_heart_ports[port_idx];
                        let s1 = hash01(base_tick * 1.37 + k as f32 * 7.13 + seed_offset * 19.3);
                        let s2 = hash01(base_tick * 2.91 + k as f32 * 13.7 + seed_offset * 11.1);
                        let s3 = hash01(base_tick * 4.19 + k as f32 * 5.41 + seed_offset * 23.7);
                        let s4 = hash01(base_tick * 6.07 + k as f32 * 3.17 + seed_offset * 31.9);

                        // Relative rearward velocity stays ~4.2..6.8 m/s at EVERY speed (0..260 km/h),
                        // fanning out into a crisp, readable V-bouquet behind the kart without blocking the lens!
                        let rel_rear = if is_n2o {
                            4.3 + s1 * 2.5
                        } else {
                            3.4 + s1 * 2.0
                        };
                        let side_bias = if side_sign.abs() > 0.1 {
                            side_sign * (0.75 + s2 * 1.45)
                        } else {
                            (s2 - 0.5) * 3.4
                        };
                        let lat_spread = side_bias + (s3 - 0.5) * 1.85;
                        let lift_speed = if is_n2o {
                            1.10 + s4 * 1.35
                        } else {
                            0.95 + s4 * 1.05
                        };
                        let spawn_pos = mouth_pos
                            - kart_forward * (0.18 + s1 * 0.16)
                            + kart_right * ((s2 - 0.5) * 0.20)
                            + kart_up * (0.04 + s3 * 0.10);
                        let vel = kart_forward * (kart_speed_ms - rel_rear)
                            + kart_right * lat_spread
                            + kart_up * lift_speed;
                        let tint = PINK_PALETTE[((base_tick as usize) + k) % PINK_PALETTE.len()];

                        let cap = MAX_HEART_SPRAY + MAX_HEART_GLOW;
                        if heart_particles.len() >= cap {
                            heart_particles.remove(0);
                        }
                        if is_team {
                            // Team N2O (`BoostKind::Team`) sprays KartRider's authentic luminous
                            // electric-blue `heart_f2@zz.png` hearts!
                            heart_particles.push(HeartSprayParticle {
                                pos: spawn_pos,
                                vel,
                                born_s: t_sec,
                                life_s: 0.44 + s3 * 0.18,
                                size0: 0.11 + s4 * 0.03,
                                size1: 0.23 + s2 * 0.10,
                                roll0: (s1 - 0.5) * 0.40,
                                roll_amp: 0.10 + s2 * 0.10,
                                sway_phase: s3 * std::f32::consts::TAU,
                                sway_amp: 0.14 + s4 * 0.14,
                                tint: [1.08, 1.14, 1.24],
                                kind: HeartSpriteKind::GlowBlue,
                            });
                        } else {
                            // Glossy 3D solid pink heart (`발렌타인-부스터4.png` fills ~92% of quad, so
                            // `size1 = 0.125..0.185 m` keeps every individual heart dainty, crisp & readable!).
                            heart_particles.push(HeartSprayParticle {
                                pos: spawn_pos,
                                vel,
                                born_s: t_sec,
                                life_s: if is_n2o { 0.44 + s3 * 0.18 } else { 0.36 + s3 * 0.14 },
                                size0: 0.065 + s4 * 0.025,
                                size1: if is_n2o { 0.125 + s2 * 0.062 } else { 0.105 + s2 * 0.045 },
                                roll0: (s1 - 0.5) * 0.46,
                                roll_amp: 0.10 + s2 * 0.12,
                                sway_phase: s3 * std::f32::consts::TAU,
                                sway_amp: 0.14 + s4 * 0.15,
                                tint,
                                kind: HeartSpriteKind::SolidPink,
                            });

                            // Interleave sparkling additive neon pink hearts (`heart_f1@zz.png` has a soft
                            // outer aura padding so `size1 = 0.21..0.28 m` matches the solid hearts harmoniously!).
                            if ((base_tick as usize + k) & 1) == 0 || (fresh_ignition && k < 2) {
                                if heart_particles.len() >= cap {
                                    heart_particles.remove(0);
                                }
                                let glow_side = -lat_spread * 0.65 + (s4 - 0.5) * 1.6;
                                heart_particles.push(HeartSprayParticle {
                                    pos: spawn_pos + kart_up * 0.06,
                                    vel: kart_forward * (kart_speed_ms - (rel_rear * 0.88))
                                        + kart_right * glow_side
                                        + kart_up * (lift_speed * 1.05),
                                    born_s: t_sec,
                                    life_s: if is_n2o { 0.40 + s4 * 0.16 } else { 0.32 + s4 * 0.12 },
                                    size0: 0.10,
                                    size1: if is_n2o { 0.21 + s1 * 0.08 } else { 0.17 + s1 * 0.06 },
                                    roll0: (s4 - 0.5) * 0.34,
                                    roll_amp: 0.09,
                                    sway_phase: s2 * std::f32::consts::TAU,
                                    sway_amp: 0.12,
                                    tint: [1.22, 0.90, 1.12],
                                    kind: HeartSpriteKind::GlowPink,
                                });
                            }
                        }
                    }
                }
            }
        }

        // 3) Soft Gaussian thermal radiation corona bridging Cotton SR-X9's 3 center apertures
        //    into an organic, pure-heat radiant heart glow (Standard flame karts only).
        let show_heart = is_n2o && any_port_open;
        if let Some(hgrp) = rig.flame_heart_group {
            gpu_scene.set_group_visible(hgrp, show_heart);
            if show_heart {
                let heart_center_chassis = if center_ports_cnt > 0 {
                    center_ports_sum / center_ports_cnt as f32 + Vec3::new(0.0, 0.045, 0.008)
                } else {
                    Vec3::new(0.0, 1.13, 0.545)
                };
                let roar = (phase_t * 64.0).sin();
                let breathe = (phase_t * 37.0).cos();
                let sx = 1.00 + 0.04 * breathe;
                let sy = 1.00 + 0.05 * roar;
                let sz = 1.00 + 0.04 * breathe;
                let hmat = chassis_world
                    * Mat4::from_translation(heart_center_chassis)
                    * Mat4::from_scale(Vec3::new(sx, sy, sz));
                gpu_scene.set_group_transform(queue, hgrp, hmat);
                let heart_tint = if is_team {
                    [0.45, 0.96, 1.48, 1.0]
                } else {
                    [1.12, 1.06, 0.98, 1.0]
                };
                gpu_scene.set_group_tint(queue, hgrp, heart_tint);

                if let Some(hfgrp) = rig.flame_heart_flare_group {
                    gpu_scene.set_group_visible(hfgrp, true);
                    let bloom_world = chassis_world
                        .transform_point3(heart_center_chassis + Vec3::new(0.0, 0.055, 0.01));
                    let r = 0.33 * (0.96 + 0.06 * (phase_t * 50.0).sin());
                    let bmat = billboard_mat(bloom_world, r, -phase_t * 1.1);
                    gpu_scene.set_group_transform(queue, hfgrp, bmat);
                    let bridge_tint = if is_team {
                        [0.46, 0.92, 1.35, 0.80]
                    } else {
                        [1.08, 0.92, 0.64, 0.80]
                    };
                    gpu_scene.set_group_tint(queue, hfgrp, bridge_tint);
                }
            } else if let Some(hfgrp) = rig.flame_heart_flare_group {
                gpu_scene.set_group_visible(hfgrp, false);
            }
        }

        // 4) Expanding Nitro ignition heat shockwave ring (`부스터링01.png` or Z7 `boosterwave_red/3.png`)!
        let (active_ring, inactive_ring) = if is_zero_z7 && is_team && rig.boost_ring_team_group.is_some() {
            (rig.boost_ring_team_group, rig.boost_ring_group)
        } else {
            (rig.boost_ring_group, rig.boost_ring_team_group)
        };
        if let Some(igrp) = inactive_ring {
            gpu_scene.set_group_visible(igrp, false);
        }
        if let Some(rgrp) = active_ring {
            let age = t_sec - n2o_ignite_s;
            let show_ring = is_n2o && age >= 0.0 && age < 0.36;
            gpu_scene.set_group_visible(rgrp, show_ring);
            if show_ring {
                let u = (age / 0.36).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - u) * (1.0 - u);
                let ring_s = 0.55 + ease * if is_zero_z7 { 1.85 } else { 1.65 };
                let ring_y = 1.15 + ease * 1.10;
                let rmat = chassis_world
                    * Mat4::from_translation(Vec3::new(0.0, ring_y, 0.56))
                    * Mat4::from_scale(Vec3::new(ring_s, 1.0, ring_s));
                gpu_scene.set_group_transform(queue, rgrp, rmat);
                let a = (1.0 - u) * (1.0 - u) * 0.88;
                let rtint = if is_zero_z7 {
                    [1.25, 1.25, 1.25, a]
                } else if is_team {
                    [0.45, 0.90, 1.35, a]
                } else if is_heart_spray {
                    [1.45, 0.42, 0.98, a]
                } else {
                    [1.35, 0.92, 0.45, a]
                };
                gpu_scene.set_group_tint(queue, rgrp, rtint);
            }
        }
    }

    /// Returns true while the dedicated post-race 3D Award Pedestal Stage is active.
    #[inline]
    pub fn is_award_podium_open(&self) -> bool {
        self.award_podium.is_some() && !self.menu.open
    }

    pub fn podium_pointer_move(&mut self, px: f32, py: f32) {
        if let Some(ref mut p) = self.award_podium {
            p.update_hover(px, py);
        }
    }

    pub fn podium_pointer_click(&self, px: f32, py: f32) -> Option<PodiumAction> {
        self.award_podium.as_ref().and_then(|p| p.click(px, py))
    }

    pub fn podium_toggle_table(&mut self) {
        if let Some(ref mut p) = self.award_podium {
            p.table_visible = !p.table_visible;
        }
    }

    pub fn podium_auto_return_ready(&self) -> bool {
        self.award_podium
            .as_ref()
            .and_then(|p| p.auto_return_s)
            .is_some_and(|s| s <= 0.0)
    }

    /// Transitions cleanly from a finished race into the dedicated 3D Award Pedestal Stage
    /// (`GameFinalIndiStage` with `award_indi.1s` for Solo, `GameFinalTeamStage` with
    /// `award_team.1s` for Team), mounting the actual winning 3D karts & cheering drivers on the
    /// pedestal, playing the original award BGM, and preparing the complete match results table.
    pub fn enter_award_podium(&mut self, gpu: &KrGpu, is_multiplayer: bool) {
        if self.award_podium.is_some() {
            return;
        }
        self.mixer.stop_engine();
        self.mixer.stop_drift();
        self.mixer.stop_booster();
        self.menu.race_pause_open = false;
        self.render_opts.boost_blur_strength = 0.0;

        if self.world.config.replay_watch_mode {
            self.menu.open = true;
            self.menu.screen = MenuScreen::TimeAttack;
            self.menu.modal = RoomModal::None;
            self.menu.race_loaded = false;
            self.active_bgm = ActiveBgmState::None;
            self.sync_bgm_for_stage();
            self.ensure_menu_preview(gpu);
            return;
        }

        let is_team_mode = self.world.config.mode.is_team_mode();
        let is_speed_team = self.world.config.mode == GameMode::SpeedTeam;
        let team_scores = self.world.team_scores();
        let winning_team = self.world.winning_team();
        let perfect_victory = self.world.is_perfect_team_victory();
        let player_won = self.world.player_won_finish();

        let mut summaries = self.world.racer_summaries();
        summaries.sort_by_key(|r| r.rank);

        let remote_end = self.world.ai_base();
        let ai_rp_table: [u32; 7] = [250, 1_400, 3_600, 8_200, 14_500, 24_000, 42_000];
        let mut entries: Vec<PodiumEntry> = Vec::with_capacity(summaries.len());
        let mut player_rank = 1usize;
        let mut player_reward_rp = 0u32;
        let mut player_reward_lucci = 0u32;

        for s in &summaries {
            let rp = if s.is_player {
                player_rank = s.rank;
                player_reward_rp = s.reward_rp;
                player_reward_lucci = s.reward_lucci;
                self.menu.rp
            } else if s.index < remote_end {
                let r_slot = self.world.remote_karts[s.index - 1].slot;
                self.menu
                    .room_snapshot
                    .as_ref()
                    .and_then(|snap| snap.members.iter().find(|m| m.slot == r_slot))
                    .map(|m| m.rp)
                    .unwrap_or(0)
            } else {
                let ai_i = s.index - remote_end;
                ai_rp_table[ai_i % ai_rp_table.len()]
            };
            entries.push(PodiumEntry {
                racer_idx: s.index,
                rank: s.rank,
                name: s.name.clone(),
                is_player: s.is_player,
                team: s.team,
                finished: s.finished,
                finish_time_ms: s.finish_time_ms,
                team_points: s.team_points,
                reward_rp: s.reward_rp,
                reward_lucci: s.reward_lucci,
                rp,
            });
        }
        // Hydrate every racer's authentic 4× HD KartRider glove rank icon for the Scoreboard Table!
        for e in &entries {
            let glove = kr_store::glove_rank_for_rp(e.rp);
            self.ui_tex.ensure_glove_texture(
                &gpu.device,
                &gpu.queue,
                &mut self.overlay,
                &self.vfs,
                glove.glove_asset,
            );
        }

        // Immediately reflect earned RP & Lucci in local menu HUD (server profile refresh syncs online DB too).
        self.menu.rp = self.menu.rp.saturating_add(player_reward_rp);
        self.menu.lucci = self.menu.lucci.saturating_add(player_reward_lucci);

        // Authentic `GoCourse::getAwardRot()` (`0x4d79d0`) + `GoCourse::getAwardPos()` (`0x779e10`):
        // place the 3D pedestal (`award_indi.1s` / `award_team.1s`) directly inside the live race
        // track on its Start/Finish straightaway, grounded flush onto the actual asphalt!
        let award_fwd = Vec3::new(
            self.world.start_pose.forward.x,
            self.world.start_pose.forward.y,
            0.0,
        )
        .normalize_or(Vec3::Y);
        let award_right = award_fwd.cross(Vec3::Z).normalize_or(Vec3::X);
        let award_up = Vec3::Z;
        let award_rot = Mat3::from_cols(award_right, award_fwd, award_up);

        let base_xy = self.world.start_pose.pos;
        let mut ray_scratch = Vec::with_capacity(64);
        let sample_road_z = |p: Vec3, scratch: &mut Vec<usize>| -> Option<f32> {
            self.world
                .track
                .raycast_road_only_fast(p + Vec3::Z * 10.0, Vec3::NEG_Z * 100.0, false, scratch)
                .or_else(|| {
                    self.world
                        .track
                        .raycast_track_fast(p + Vec3::Z * 10.0, Vec3::NEG_Z * 100.0, false, scratch)
                })
                .map(|h| h.point.z)
        };
        let center_z = sample_road_z(base_xy, &mut ray_scratch).unwrap_or(base_xy.z);
        let left_z = sample_road_z(base_xy - award_right * 2.8, &mut ray_scratch).unwrap_or(center_z);
        let right_z = sample_road_z(base_xy + award_right * 2.8, &mut ray_scratch).unwrap_or(center_z);
        let road_z = center_z.min(left_z).min(right_z).max(center_z - 0.35);
        let origin = Vec3::new(
            base_xy.x,
            base_xy.y,
            road_z - self.award_pedestal_min_z - 0.02,
        );

        let lookup_slot = |name: &str, fallback: Vec3| -> Vec3 {
            self.award_slot_positions
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, p)| *p)
                .unwrap_or(fallback)
        };
        let first_slot_local = lookup_slot("first", Vec3::new(0.000, 0.0, 2.950));

        let mut mounted_racers: Vec<(usize, String, Vec3, f32)> = Vec::with_capacity(4);
        if is_team_mode {
            let team_winners: Vec<&PodiumEntry> = entries
                .iter()
                .filter(|e| e.team == winning_team)
                .take(4)
                .collect();
            let v0 = lookup_slot("victory00", Vec3::new(-1.117, 0.0, 1.564));
            let v1 = lookup_slot("victory01", Vec3::new(1.110, 0.0, 1.564));
            let v2 = lookup_slot("victory02", Vec3::new(-3.380, 0.0, 1.564));
            let v3 = lookup_slot("victory03", Vec3::new(3.265, 0.0, 1.564));
            let top_z = v0.z;
            // Exact `award_team.1s` dummy rotations: inner pair straight (0°), outer pair angled ±15° inward.
            let layout: Vec<(Vec3, f32)> = match team_winners.len() {
                1 => vec![(Vec3::new(0.0, 0.0, top_z), 0.0)],
                2 => vec![(v0, 0.0), (v1, 0.0)],
                3 => vec![
                    (Vec3::new(0.0, 0.0, top_z), 0.0),
                    (Vec3::new(-2.35, 0.0, top_z), 0.16),
                    (Vec3::new(2.35, 0.0, top_z), -0.16),
                ],
                _ => vec![
                    (v0, 0.0),
                    (v1, 0.0),
                    (v2, 15.0f32.to_radians()),
                    (v3, -15.0f32.to_radians()),
                ],
            };
            for (i, e) in team_winners.iter().enumerate() {
                if let Some(&(local_p, yaw)) = layout.get(i) {
                    let lbl = if i == 0 {
                        "MVP".to_string()
                    } else {
                        format!("#{}", e.rank)
                    };
                    mounted_racers.push((e.racer_idx, lbl, origin + award_rot * local_p, yaw));
                }
            }
        } else {
            let slots = [
                ("1ST", first_slot_local, 0.0f32),
                (
                    "2ND",
                    lookup_slot("second", Vec3::new(-2.983, 0.0, 2.104)),
                    0.12,
                ),
                (
                    "3RD",
                    lookup_slot("third", Vec3::new(2.971, 0.0, 1.325)),
                    -0.12,
                ),
            ];
            let finished_podium: Vec<&PodiumEntry> =
                entries.iter().filter(|e| e.finished).take(3).collect();
            let chosen: Vec<&PodiumEntry> = if !finished_podium.is_empty() {
                finished_podium
            } else {
                entries.iter().take(1).collect()
            };
            for (i, e) in chosen.iter().enumerate() {
                let (lbl, local_p, yaw) = slots[i];
                mounted_racers.push((
                    e.racer_idx,
                    lbl.to_string(),
                    origin + award_rot * local_p,
                    yaw,
                ));
            }
        }

        // Keep live 3D track & skybox visible behind the pedestal; attach pedestal & star/triangle
        // confetti right onto the track Start/Finish straightaway and hide race clutter!
        if let Some(grp) = self.sky_group {
            self.gpu_scene.set_group_visible(grp, true);
        }
        if let Some(grp) = self.track_group {
            self.gpu_scene.set_group_visible(grp, true);
        }
        self.sky_animator.set_all_visible(&mut self.gpu_scene, true);
        self.track_animator
            .set_all_visible(&mut self.gpu_scene, true);
        let pedestal_xform = Mat4::from_translation(origin) * Mat4::from_mat3(award_rot);
        if let Some(grp) = self.award_pedestal_group {
            self.gpu_scene.set_group_visible(grp, true);
            self.gpu_scene
                .set_group_transform(&gpu.queue, grp, pedestal_xform);
        }
        if let Some(grp) = self.award_confetti_star_group {
            self.gpu_scene.set_group_visible(grp, true);
            self.gpu_scene
                .set_group_transform(&gpu.queue, grp, Mat4::IDENTITY);
        }
        if let Some(grp) = self.award_confetti_tri_group {
            self.gpu_scene.set_group_visible(grp, true);
            self.gpu_scene
                .set_group_transform(&gpu.queue, grp, Mat4::IDENTITY);
        }
        for &cgrp in &self.cube_groups {
            self.gpu_scene.set_group_visible(cgrp, false);
        }
        for &lgrp in &self.lucci_groups {
            self.gpu_scene.set_group_visible(lgrp, false);
        }
        for slot in &self.missile_slots {
            slot.set_visible(&mut self.gpu_scene, false);
        }
        for slot in &self.explosion_slots {
            slot.set_visible(&mut self.gpu_scene, false);
        }
        self.active_explosions.clear();
        for slot in &self.wb_launch_slots {
            slot.set_visible(&mut self.gpu_scene, false);
        }
        for slot in &self.wb_dome_slots {
            slot.set_visible(&mut self.gpu_scene, false);
        }
        for slot in &self.wb_balloon_slots {
            slot.set_visible(&mut self.gpu_scene, false);
        }
        self.active_water_balloons.clear();
        if let Some(grp) = self.flag_group {
            self.gpu_scene.set_group_visible(grp, false);
        }
        if let Some(grp) = self.flag_zone_group {
            self.gpu_scene.set_group_visible(grp, false);
        }
        for td in self.target_dummy_groups.iter().flatten() {
            self.gpu_scene.set_group_visible(td.0, false);
        }
        self.mixer.stop_aim_loop();
        if let Some(grp) = self.skid_mark_group {
            self.gpu_scene.set_group_visible(grp, false);
        }
        if let Some(grp) = self.drift_smoke_group {
            self.gpu_scene.set_group_visible(grp, false);
        }
        if let Some(grp) = self.heart_spray_group {
            self.gpu_scene.set_group_visible(grp, false);
        }
        if let Some(grp) = self.heart_glow_group {
            self.gpu_scene.set_group_visible(grp, false);
        }
        if let Some(grp) = self.heart_team_group {
            self.gpu_scene.set_group_visible(grp, false);
        }
        if let Some(ref grig) = self.ghost_rig {
            set_rig_visible(&mut self.gpu_scene, grig, false);
        }

        // Show ONLY the mounted winning kart rigs; hide every non-podium rig!
        let is_mounted = |idx: usize| mounted_racers.iter().any(|(r, _, _, _)| *r == idx);
        if let Some(ref prig) = self.player_rig {
            set_rig_visible(&mut self.gpu_scene, prig, is_mounted(0));
        }
        for (i, rig) in self.remote_rigs.iter().enumerate() {
            set_rig_visible(&mut self.gpu_scene, rig, is_mounted(i + 1));
        }
        for (i, rig) in self.ai_rigs.iter().enumerate() {
            set_rig_visible(&mut self.gpu_scene, rig, is_mounted(remote_end + i));
        }

        // Warm front-top key light relative to the pedestal's track compass heading so the golden
        // `1`/`2`/`3`/`冠军` emblems and smiling drivers glow naturally on every track orientation!
        if self.saved_race_sun_dir.is_none() {
            self.saved_race_sun_dir = Some(self.render_opts.sun_dir);
        }
        let key_light = (-award_fwd * 0.52 + award_right * 0.34 + Vec3::Z * 0.78).normalize();
        self.render_opts.sun_dir = key_light.to_array();

        // Play authentic shipped KartRider Award Podium BGM!
        let bgm_key = if perfect_victory {
            "sound/bgm/main/game_result_perfect"
        } else if player_won {
            "sound/bgm/main/game_result_victory"
        } else {
            "sound/bgm/main/game_result"
        };
        if let Some(path) = self
            .bank
            .resolve_path(bgm_key)
            .or_else(|| self.bank.resolve_path("sound/bgm/main/game_result"))
            .map(str::to_string)
        {
            if let Ok(clip) = self.bank.load(&self.vfs, &path) {
                self.mixer.play_bgm(clip, 0.48);
                self.active_bgm = ActiveBgmState::AwardPodium;
                self.active_bgm_path = Some(path);
            }
        }

        let lang_podium = crate::ui_i18n::hud_lang();
        let fallback_name = self
            .catalog
            .get(&self.world.config.track_id)
            .map(|m| m.display_name.as_str())
            .unwrap_or(self.world.config.track_id.as_str());
        let track_label = crate::ui_i18n::track_display_label(
            &self.world.config.track_id,
            fallback_name,
            lang_podium,
        );
        let mode_label = crate::ui_i18n::mode_label(self.world.config.mode, lang_podium).to_string();

        self.award_podium = Some(AwardPodiumState {
            elapsed_s: 0.0,
            track_label,
            mode_label,
            is_team_mode,
            is_speed_team,
            team_scores,
            winning_team,
            perfect_victory,
            player_finished: self.world.player_finished,
            player_won,
            player_rank,
            is_multiplayer,
            table_visible: true,
            auto_return_s: if is_multiplayer { Some(15.0) } else { None },
            entries,
            mounted_racers,
            origin,
            award_rot,
            first_slot_local,
            hover_action: None,
            hit_boxes: RefCell::new(Vec::with_capacity(8)),
        });

        self.sync_award_podium_visuals(&gpu.queue, 0.016);
    }

    /// Leaves the 3D Award Pedestal Stage cleanly and returns to the Waiting Room.
    pub fn exit_award_podium_to_room(&mut self, gpu: &KrGpu) {
        let lang = crate::ui_i18n::hud_lang();
        let notice = self.award_podium.as_ref().map(|p| {
            if p.is_team_mode {
                let team_lbl = match p.winning_team {
                    kr_game::TeamId::Red => crate::ui_i18n::t(lang, "podium.team_red"),
                    kr_game::TeamId::Blue => crate::ui_i18n::t(lang, "podium.team_blue"),
                };
                crate::ui_i18n::t_fmt(lang, "podium.team_won_notice", &[("team", team_lbl)])
            } else {
                let winner = p
                    .entries
                    .first()
                    .map(|e| e.name.to_ascii_uppercase())
                    .unwrap_or_else(|| self.menu.rider_name.to_ascii_uppercase());
                crate::ui_i18n::t_fmt(lang, "podium.solo_won_notice", &[("winner", &winner)])
            }
        });
        self.award_podium = None;
        if let Some(grp) = self.award_pedestal_group {
            self.gpu_scene.set_group_visible(grp, false);
        }
        if let Some(grp) = self.award_confetti_star_group {
            self.gpu_scene.set_group_visible(grp, false);
        }
        if let Some(grp) = self.award_confetti_tri_group {
            self.gpu_scene.set_group_visible(grp, false);
        }
        self.render_opts.sun_dir = self
            .saved_race_sun_dir
            .take()
            .unwrap_or_else(|| RenderOptions::default().sun_dir);
        self.mixer.stop_engine();
        self.mixer.stop_drift();
        self.mixer.stop_booster();
        self.menu.open = true;
        self.menu.race_pause_open = false;
        self.menu.screen = if self.menu.return_to_time_attack {
            MenuScreen::TimeAttack
        } else {
            MenuScreen::Room
        };
        self.menu.modal = RoomModal::None;
        self.menu.race_loaded = false;
        self.release_race_scene(gpu);
        if let Some(n) = notice {
            self.menu.status_notice = Some(n);
        }
        self.active_bgm = ActiveBgmState::None;
        self.sync_bgm_for_stage();
        self.ensure_menu_preview(gpu);
    }

    /// Updates winning karts + cheering skinned 3D drivers on the in-track pedestal, exact
    /// decompiled `FinalCameraman` (`0x7455a0` + `0x745dd0`), and shipped 3D falling star/triangle
    /// confetti (`별알파.png` + `세모알파.png`, matching `ob_award_efect_a.1s`) every frame!
    fn sync_award_podium_visuals(&mut self, queue: &wgpu::Queue, dt_sec: f32) {
        self.track_anim_elapsed_ms += (dt_sec * 1000.0).clamp(0.0, 100.0);
        self.sky_animator
            .apply(queue, &mut self.gpu_scene, self.track_anim_elapsed_ms);
        self.track_animator
            .apply(queue, &mut self.gpu_scene, self.track_anim_elapsed_ms);
        let Some(ref podium) = self.award_podium else {
            return;
        };
        let t = podium.elapsed_s;
        let anim_ms = t * 1000.0;
        let origin = podium.origin;
        let award_rot = podium.award_rot;
        let award_right = award_rot.x_axis;
        let award_fwd = award_rot.y_axis;
        let award_up = award_rot.z_axis;
        let is_team = podium.is_team_mode;

        // 1) Exact decompiled `FinalCameraman` (`0x7455a0` + `0x745dd0`):
        //    - Solo (`GameFinalIndiStage`): `target = first_slot + (0, 0, +1.0)`,
        //      `dist` spline: `0ms -> 21.0m`, `500ms -> 14.0m`, `2000ms -> 11.0m` (clamped).
        //    - Team (`GameFinalTeamStage`): `target = award_pos + (0, 0, +3.0)` (`+2.0` + `+1.0`),
        //      `dist` spline: `0ms -> 31.0m`, `500ms -> 17.0m`, `2000ms -> 11.0m` (clamped).
        //    - `yaw = PI`, `pitch = 0.0` -> `eye = focus - award_fwd * dist`, `75.0 deg` 4:3 hFOV!
        let dist = {
            let ms = anim_ms.clamp(0.0, 2000.0);
            let (d0, d1, d2) = if is_team {
                (31.0f32, 17.0f32, 11.0f32)
            } else {
                (21.0f32, 14.0f32, 11.0f32)
            };
            if ms <= 500.0 {
                let u = ms / 500.0;
                let ease = u * u * (3.0 - 2.0 * u);
                d0 + (d1 - d0) * ease
            } else {
                let u = (ms - 500.0) / 1500.0;
                let ease = 1.0 - (1.0 - u).powi(3);
                d1 + (d2 - d1) * ease
            }
        };
        let focus = if is_team {
            origin + award_up * 3.0
        } else {
            origin + award_rot * podium.first_slot_local + award_up * 1.0
        };
        let mut eye = focus - award_fwd * dist;
        // Sightline guard: if any track start-corridor wall sits behind the start line between
        // `focus` and `eye`, pull `eye` forward cleanly so the pedestal is never occluded.
        let ray_vec = eye - focus;
        let ray_len = ray_vec.length();
        if ray_len > 1.0 {
            if let Some(hit) = self.world.track.raycast_track_fast(
                focus,
                ray_vec,
                true,
                &mut self.skid_ray_scratch,
            ) {
                let hit_dist = hit.t * ray_len;
                if hit_dist > 1.5 && hit_dist < ray_len - 0.5 {
                    let safe_dist = (hit_dist - 0.85).max(7.0);
                    eye = focus - award_fwd * safe_dist;
                }
            }
        }
        self.camera.eye = eye;
        self.camera.target = focus;
        self.camera.up = award_up;
        let half_h = 0.5 * 75.0f32.to_radians();
        self.camera.fovy_rad = 2.0 * (half_h.tan() / (4.0 / 3.0)).atan();

        let remote_end = self.world.ai_base();

        // 2) Pose every mounted winning kart & cheering skinned character directly on its pedestal step!
        for (slot_i, &(racer_idx, _, world_pos, yaw_off)) in
            podium.mounted_racers.iter().enumerate()
        {
            let local_fwd = Vec3::new(yaw_off.sin(), -yaw_off.cos(), 0.0);
            let fwd = (award_rot * local_fwd).normalize_or(-award_fwd);
            let idle_bob = award_up * ((t * 7.2 + slot_i as f32 * 1.3).sin() * 0.012);
            let steer_rad = (t * 1.4 + slot_i as f32).sin() * 0.12;
            let cheer_ms = anim_ms + slot_i as f32 * 240.0;

            let (rig_opt, char_rig_opt) = if racer_idx == 0 {
                (self.player_rig.as_ref(), self.player_char_rig.as_ref())
            } else if racer_idx < remote_end {
                let ri = racer_idx - 1;
                (
                    self.remote_rigs.get(ri),
                    self.remote_anim.get(ri).and_then(|a| a.char_rig.as_ref()),
                )
            } else {
                let ai = racer_idx - remote_end;
                (
                    self.ai_rigs.get(ai),
                    self.ai_anim.get(ai).and_then(|a| a.char_rig.as_ref()),
                )
            };

            let Some(rig) = rig_opt else {
                continue;
            };
            let chassis_world =
                kart_model_matrix(world_pos + award_up * rig.z_lift + idle_bob, fwd, award_up);
            self.gpu_scene
                .set_group_transform(queue, rig.body_group, chassis_world);
            let shadow_mat = kart_model_matrix(world_pos + award_up * 0.03, fwd, award_up);
            self.gpu_scene
                .set_group_transform(queue, rig.shadow_group, shadow_mat);

            for (w_idx, w) in rig.wheel_groups.iter().enumerate() {
                if let Some((pivot, grp)) = *w {
                    let steer = if w_idx < 2 {
                        Mat4::from_rotation_z(steer_rad)
                    } else {
                        Mat4::IDENTITY
                    };
                    let w_mat = chassis_world * Mat4::from_translation(pivot) * steer;
                    self.gpu_scene.set_group_transform(queue, grp, w_mat);
                }
            }
            if let Some((pivot, grp)) = rig.handle_group {
                let h_mat = chassis_world
                    * Mat4::from_translation(pivot)
                    * Mat4::from_rotation_y(-steer_rad * 1.4);
                self.gpu_scene.set_group_transform(queue, grp, h_mat);
            }
            for tm in &rig.transform_mods {
                let (rel, vis) = tm.module.eval_at(0.0);
                self.gpu_scene.set_group_visible(tm.group, vis);
                if vis {
                    self.gpu_scene
                        .set_group_transform(queue, tm.group, chassis_world * rel);
                }
            }
            // Keep exhaust flames & sparks cleanly hidden during the award ceremony.
            for f in &rig.flame_mini_groups {
                self.gpu_scene.set_group_visible(f.group, false);
            }
            for f in &rig.flame_fire_groups {
                self.gpu_scene.set_group_visible(f.group, false);
            }
            for f in &rig.flame_flare_groups {
                self.gpu_scene.set_group_visible(f.group, false);
            }
            if let Some(hg) = rig.flame_heart_group {
                self.gpu_scene.set_group_visible(hg, false);
            }
            if let Some(hfg) = rig.flame_heart_flare_group {
                self.gpu_scene.set_group_visible(hfg, false);
            }
            if let Some(rg) = rig.boost_ring_group {
                self.gpu_scene.set_group_visible(rg, false);
            }
            self.gpu_scene.set_group_visible(rig.spark_group, false);

            // Live skinned winning celebration animation (`f49.1s` cheer + smiling `f01` face)!
            if let Some(cgrp) = rig.char_group {
                let c_mat = chassis_world
                    * Mat4::from_translation(rig.seat_pos)
                    * Mat4::from_scale(Vec3::splat(CHAR_SEATED_SCALE));
                self.gpu_scene.set_group_transform(queue, cgrp, c_mat);
                let head_local = if let Some(char_rig) = char_rig_opt {
                    let hl = char_rig.evaluate_finish_with_scratch(
                        true,
                        cheer_ms,
                        &mut self.char_eval_scratch,
                        &mut self.char_verts_scratch,
                    );
                    self.gpu_scene.update_group_opaque_vertices(
                        queue,
                        cgrp,
                        0,
                        &self.char_verts_scratch,
                    );
                    hl
                } else {
                    Mat4::IDENTITY
                };
                let win_face = rig.char_face_win_group.or(rig.char_face_group);
                for fgrp_opt in [rig.char_face_group, rig.char_face_win_group, rig.char_face_lose_group] {
                    if let Some(fgrp) = fgrp_opt {
                        let active = Some(fgrp) == win_face;
                        self.gpu_scene.set_group_visible(fgrp, active);
                        if active {
                            self.gpu_scene
                                .set_group_transform(queue, fgrp, c_mat * head_local);
                        }
                    }
                }
            }
        }

        // 3) Update authentic shipped 3D celebration star (`별알파.png`) + triangle (`세모알파.png`)
        //    confetti (`ob_award_efect_a.1s`) fluttering around the pedestal in track local space!
        const PALETTE: [[f32; 4]; 6] = [
            [1.0, 0.90, 0.24, 0.96], // Radiant Gold
            [1.0, 0.34, 0.40, 0.96], // Festive Coral Red
            [0.26, 0.84, 1.0, 0.96], // Sky Cyan
            [0.42, 0.96, 0.56, 0.96], // Mint Emerald
            [1.0, 0.56, 0.88, 0.96], // Rose Pink
            [1.0, 1.0, 1.0, 0.96],   // Sparkling White
        ];
        let sun_n = self.render_opts.sun_dir;
        let fill_confetti_pool = |verts: &mut Vec<MeshVertex>, count: usize, seed_off: usize, radius: f32| {
            verts.clear();
            let fall_span = 8.4f32;
            for i in 0..count {
                let fi = (i + seed_off) as f32;
                let h1 = ((fi * 12.9898).sin() * 43758.5453).fract().abs();
                let h2 = ((fi * 78.233 + 1.7).sin() * 24634.6345).fract().abs();
                let h3 = ((fi * 39.425 + 4.3).sin() * 19531.1234).fract().abs();
                let speed = 0.72 + h1 * 0.92;
                let z_rel = fall_span - ((t * speed + h2 * fall_span) % fall_span) + 0.55;
                let local_x = (h1 - 0.5) * 13.5 + (t * (0.85 + h3) + fi).sin() * 0.55;
                let local_y = (h3 - 0.5) * 6.0 - 0.6 + (t * (0.65 + h1) + fi * 0.7).cos() * 0.38;
                let p = origin + award_right * local_x + award_fwd * local_y + award_up * z_rel;
                let spin = t * (3.2 + h2 * 4.2) + fi;
                let tilt = t * (2.0 + h3 * 2.8) + fi * 1.3;
                let (ss, sc) = spin.sin_cos();
                let (ts, tc) = tilt.sin_cos();
                let scale = radius * (0.78 + h3 * 0.44);
                let u_local = Vec3::new(sc, ss * tc, ss * ts) * scale;
                let v_local = Vec3::new(-ss, sc * tc, sc * ts) * scale;
                let u_axis = award_rot * u_local;
                let v_axis = award_rot * v_local;
                let col = PALETTE[(i + seed_off) % PALETTE.len()];
                verts.push(MeshVertex {
                    pos: (p - u_axis - v_axis).to_array(),
                    normal: sun_n,
                    uv: [0.0, 0.0],
                    color: col,
                });
                verts.push(MeshVertex {
                    pos: (p + u_axis - v_axis).to_array(),
                    normal: sun_n,
                    uv: [1.0, 0.0],
                    color: col,
                });
                verts.push(MeshVertex {
                    pos: (p + u_axis + v_axis).to_array(),
                    normal: sun_n,
                    uv: [1.0, 1.0],
                    color: col,
                });
                verts.push(MeshVertex {
                    pos: (p - u_axis + v_axis).to_array(),
                    normal: sun_n,
                    uv: [0.0, 1.0],
                    color: col,
                });
            }
        };
        if let Some(sgrp) = self.award_confetti_star_group {
            fill_confetti_pool(&mut self.confetti_star_verts_scratch, MAX_CONFETTI_STARS, 0, 0.28);
            self.gpu_scene.update_group_transparent_quad_verts(
                queue,
                sgrp,
                &self.confetti_star_verts_scratch,
                MAX_CONFETTI_STARS,
            );
        }
        if let Some(tgrp) = self.award_confetti_tri_group {
            fill_confetti_pool(
                &mut self.confetti_tri_verts_scratch,
                MAX_CONFETTI_TRIS,
                MAX_CONFETTI_STARS,
                0.24,
            );
            self.gpu_scene.update_group_transparent_quad_verts(
                queue,
                tgrp,
                &self.confetti_tri_verts_scratch,
                MAX_CONFETTI_TRIS,
            );
        }
    }

    /// Toggle between 3D Tilted Follow Minimap and Top-Down Whole-Track Fixed Minimap (`C` key, `0x52b66d` / `0x74b940`).
    pub fn toggle_minimap_mode(&mut self) {
        self.minimap_whole_map = !self.minimap_whole_map;
    }

    pub fn set_minimap_whole_map(&mut self, whole: bool) {
        self.minimap_whole_map = whole;
    }

    pub fn minimap_whole_map(&self) -> bool {
        self.minimap_whole_map
    }

    pub fn build_overlay_quads(&self, vw: f32, vh: f32) -> Vec<UiQuad> {
        let mut quads = Vec::with_capacity(256);
        self.build_overlay_quads_into(vw, vh, &mut quads);
        quads
    }

    pub fn build_overlay_quads_into(&self, vw: f32, vh: f32, quads: &mut Vec<UiQuad>) {
        if self.menu.open {
            quads.clear();
            quads.extend(build_menu_quads(
                &self.menu,
                &self.catalog,
                &self.ui_tex,
                vw,
                vh,
            ));
            return;
        }
        if let Some(ref podium) = self.award_podium {
            quads.clear();
            append_award_podium_overlay_quads(
                podium,
                self.camera.view_proj(self.render_opts.left_handed_world),
                &self.ui_tex,
                vw,
                vh,
                quads,
            );
            return;
        }
        let mut summaries = self.summaries_scratch.borrow_mut();
        let player_marker_color = minimap_marker_color_for_char(self.menu.current_char_name());
        let vp = self.camera.view_proj(self.render_opts.left_handed_world);
        let cam_ctx = match self.last_hud_cam_ctx {
            Some(mut c) => {
                c.view_proj = vp;
                c.minimap_whole_map = self.minimap_whole_map;
                c.player_marker_color = player_marker_color;
                c
            }
            None => HudCameraContext {
                view_proj: vp,
                caster_aim_world: Vec3::ZERO,
                target_aim_world: None,
                victim_alert_world: Vec3::ZERO,
                minimap_cam_dir: None,
                minimap_whole_map: self.minimap_whole_map,
                player_marker_color,
            },
        };
        build_race_hud_quads_with_summaries(
            &self.hud,
            &self.world,
            &self.ui_tex,
            self.menu.lucci,
            self.player_tachometer_kind(),
            Some(&cam_ctx),
            vw,
            vh,
            &mut summaries,
            quads,
        );
        if self.live_fps > 0.5 {
            let scale = (vh / 1080.0).clamp(0.85, 2.0);
            let font_h = 19.5 * scale;
            let mut fps_buf = StackStr::<32>::new();
            if self.live_frame_ms < 10.0 {
                let _ = write!(fps_buf, "{:.0} FPS | {:.2} MS", self.live_fps.round(), self.live_frame_ms);
            } else {
                let _ = write!(fps_buf, "{:.0} FPS | {:.1} MS", self.live_fps.round(), self.live_frame_ms);
            }
            let fps_txt = fps_buf.as_str();
            let col = if self.live_fps >= 57.5 {
                [0.32, 1.0, 0.52, 1.0]
            } else if self.live_fps >= 45.0 {
                [1.0, 0.88, 0.25, 1.0]
            } else {
                [1.0, 0.35, 0.28, 1.0]
            };
            let ui_font = self.ui_tex.hd.ui_font;
            let tw = crate::hd_hud::measure_hd_text_for(ui_font, font_h, fps_txt);
            let pad_x = 12.0 * scale;
            let pad_y = 4.5 * scale;
            let pill_w = tw + pad_x * 2.0;
            let pill_h = font_h + pad_y * 2.0;
            let mission_active = self
                .world
                .mission
                .as_ref()
                .is_some_and(|m| m.outcome == kr_game::MissionOutcome::Active);
            let (px, py) = if mission_active {
                (18.0 * scale, vh - pill_h - 44.0 * scale)
            } else {
                ((vw - pill_w) * 0.5, 12.0 * scale)
            };
            quads.push(UiQuad::rect(
                px - 1.5,
                py - 1.5,
                pill_w + 3.0,
                pill_h + 3.0,
                [col[0], col[1], col[2], 0.55],
            ));
            quads.push(UiQuad::rect(
                px,
                py,
                pill_w,
                pill_h,
                [0.03, 0.06, 0.12, 0.78],
            ));
            crate::hd_hud::draw_hd_text(quads, ui_font, px + pad_x, py + pad_y, font_h, fps_txt, col);
        }
        if self.menu.race_pause_open {
            append_race_pause_popup_quads(&self.menu, &self.ui_tex, vw, vh, quads);
        }
    }

    /// Hit-tests pointer clicks against the native WebGPU in-race Mission HUD (`RETRY` / `EXIT`).
    pub fn mission_hud_click(&self, mx: f32, my: f32, vw: f32, vh: f32) -> Option<MissionHudAction> {
        if self.menu.open || self.menu.race_pause_open || self.award_podium.is_some() {
            return None;
        }
        mission_hud_hit_test(&self.world, &self.ui_tex, vw, vh, mx, my)
    }

    /// Seeks watch-mode playback to `target_ms` and clears transient FX/camera smoothing/audio so
    /// scrubbing produces zero stretched tire marks, stale smoke, camera lag, or stuck sounds.
    pub fn seek_replay_and_reset_fx(&mut self, target_ms: u32) -> bool {
        if !self.world.seek_replay_ms(target_ms) {
            return false;
        }
        self.skid_quads.clear();
        self.skid_dirty = true;
        self.last_skid_upload_s = -1.0;
        self.prev_skid_pair = None;
        self.smoke_puffs.clear();
        self.last_smoke_spawn_s = -1.0;
        self.last_exhaust_puff_s = -1.0;
        self.heart_particles.clear();
        self.player_last_heart_spawn_s = -1.0;
        self.prev_n2o_active = false;
        self.n2o_ignite_s = -10.0;
        self.prev_player_pose = None;
        self.prev_ghost_pose = None;
        self.render_interp_alpha = 1.0;
        self.char_pose_initialized = false;
        self.last_char_skin_s = -1.0;
        self.cam_initialized = false;
        self.cam_ever_airborne = false;
        self.render_opts.boost_blur_strength = 0.0;
        self.finish_cam_elapsed_ms = 0.0;
        self.mixer.stop_drift();
        self.mixer.stop_booster();
        true
    }

    /// Toggles pause/resume during Time Attack watch mode. Pressing Play at the end rewinds to 0.
    pub fn toggle_replay_pause(&mut self) -> bool {
        if !self.world.config.replay_watch_mode || self.world.active_ghost.is_none() {
            return false;
        }
        let next_paused = !self.world.replay_paused;
        self.world.replay_paused = next_paused;
        if next_paused {
            self.mixer.stop_engine();
            self.mixer.stop_drift();
            self.mixer.stop_booster();
        } else {
            let dur = self.world.replay_duration_ms();
            if dur > 0 && self.world.replay_progress_ms() >= dur {
                self.seek_replay_and_reset_fx(0);
            }
        }
        true
    }

    pub fn replay_bar_pointer_down(&mut self, mx: f32, my: f32, vw: f32, vh: f32) -> bool {
        if self.menu.open
            || self.menu.race_pause_open
            || self.award_podium.is_some()
            || !self.world.config.replay_watch_mode
            || self.world.active_ghost.is_none()
        {
            return false;
        }
        match replay_bar_hit_test(vw, vh, mx, my) {
            Some(ReplayBarHit::PlayPause) => {
                self.toggle_replay_pause();
                true
            }
            Some(ReplayBarHit::Seek(frac)) => {
                let dur = self.world.replay_duration_ms();
                let target_ms = (frac.clamp(0.0, 1.0) * dur as f32).round() as u32;
                self.replay_scrubbing = true;
                self.seek_replay_and_reset_fx(target_ms);
                true
            }
            None => false,
        }
    }

    pub fn replay_bar_pointer_drag(&mut self, mx: f32, vw: f32, vh: f32) -> bool {
        if !self.replay_scrubbing
            || !self.world.config.replay_watch_mode
            || self.world.active_ghost.is_none()
        {
            return false;
        }
        let frac = replay_bar_drag_fraction(vw, vh, mx);
        let dur = self.world.replay_duration_ms();
        let target_ms = (frac * dur as f32).round() as u32;
        self.seek_replay_and_reset_fx(target_ms);
        true
    }

    pub fn replay_bar_pointer_up(&mut self) {
        self.replay_scrubbing = false;
    }

    // ── Rear-view mirror (original KartRider `백미러`) ────────────────────────────────────────

    /// True while another racer is close behind the player: within 3 kart lengths behind and
    /// inside 1.5 kart widths laterally. `margin` widens the window (hysteresis).
    fn rear_mirror_should_show(&self, margin: f32) -> bool {
        let w = &self.world;
        if self.menu.open || self.menu.race_pause_open || self.award_podium.is_some() {
            return false;
        }
        if !matches!(w.phase, RacePhase::Racing) {
            return false;
        }
        // The original doesn't pop the mirror on the starting grid (all karts are lined up side
        // by side / jostling at zero progress there): only once the player has left the start.
        if !w.player_progress.has_left_start {
            return false;
        }
        let p = w.player.pos;
        let fwd = Vec3::new(w.player.forward.x, w.player.forward.y, 0.0).normalize_or(Vec3::Y);
        let right = fwd.cross(Vec3::Z).normalize_or(Vec3::X);
        let behind_max = REAR_MIRROR_BEHIND_M * margin;
        let half_w = REAR_MIRROR_HALF_WIDTH_M * margin;
        let is_behind = |pos: Vec3| -> bool {
            let d = Vec3::new(pos.x - p.x, pos.y - p.y, 0.0);
            let behind = -d.dot(fwd);
            behind > 0.0 && behind <= behind_max && d.dot(right).abs() <= half_w
        };
        w.ai_karts
            .iter()
            .any(|a| !a.is_stationary_target && !a.finished && is_behind(a.pos))
            || w.remote_karts
                .iter()
                .any(|r| !r.finished && is_behind(r.net.pos))
    }

    /// Updates mirror state once per frame (called at the end of `step_frame_paced`).
    fn update_rear_mirror(&mut self, gpu: &KrGpu) {
        let now = self.world.now_ms;
        let dt = now.saturating_sub(self.rear_mirror_last_ms).min(200) as f32;
        self.rear_mirror_last_ms = now;
        let margin = if self.rear_mirror_visible { 1.15 } else { 1.0 };
        let in_range = self.rear_mirror_should_show(margin);
        if in_range {
            self.rear_mirror_hold_until_ms = now.saturating_add(REAR_MIRROR_HOLD_MS);
        }
        let want = in_range || now < self.rear_mirror_hold_until_ms;
        if want {
            self.rear_mirror_alpha =
                (self.rear_mirror_alpha + dt / REAR_MIRROR_FADE_IN_MS).min(1.0);
        } else {
            self.rear_mirror_alpha =
                (self.rear_mirror_alpha - dt / REAR_MIRROR_FADE_OUT_MS).max(0.0);
        }
        self.rear_mirror_visible = self.rear_mirror_alpha > 0.0;
        if self.rear_mirror_visible && self.rear_mirror.is_none() {
            // Lazily create the offscreen target once (small: 320x120, no MSAA).
            let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("kr-rear-mirror"),
                size: wgpu::Extent3d {
                    width: REAR_MIRROR_TEX_W,
                    height: REAR_MIRROR_TEX_H,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: gpu.target_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            let depth = gpu.create_depth_texture(REAR_MIRROR_TEX_W, REAR_MIRROR_TEX_H);
            let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
            let meta = self.overlay.register_gpu_texture(
                &gpu.device,
                "kr:rear_mirror",
                REAR_MIRROR_TEX_W,
                REAR_MIRROR_TEX_H,
                tex,
            );
            self.rear_mirror = Some(RearMirrorTarget {
                tex_id: meta.id,
                view,
                depth_view,
            });
        }
    }

    /// The rear-view camera (for tests/screenshots).
    pub fn rear_mirror_camera_public(&self) -> Camera {
        self.rear_mirror_camera()
    }

    /// Whether the rear-view mirror is currently shown (for tests/screenshots).
    pub fn rear_mirror_showing(&self) -> bool {
        self.rear_mirror_visible
    }

    /// Camera that looks straight back from the player kart (the mirror view). The original's
    /// mirror is a wide-angle "look back" view (same lens as the chase camera), not a telephoto.
    fn rear_mirror_camera(&self) -> Camera {
        let w = &self.world;
        let p = w.player.pos;
        let fwd = Vec3::new(w.player.forward.x, w.player.forward.y, 0.0).normalize_or(Vec3::Y);
        let eye = p + Vec3::Z * 2.2;
        // Slight downward pitch like the chase camera.
        let target = eye - fwd * 20.0 - Vec3::Z * 2.0;
        let aspect = REAR_MIRROR_TEX_W as f32 / REAR_MIRROR_TEX_H as f32;
        Camera {
            eye,
            target,
            up: Vec3::Z,
            fovy_rad: self.camera.fovy_rad,
            aspect,
            near: 0.5,
            far: 6500.0,
        }
    }

    /// Renders the rear view into its target and appends the bottom-left HUD quad.
    fn append_rear_mirror_quads(&self, gpu: &KrGpu, quads: &mut Vec<UiQuad>, vw: f32, vh: f32) {
        if !self.rear_mirror_visible {
            return;
        }
        let Some(t) = self.rear_mirror.as_ref() else {
            return;
        };
        let cam = self.rear_mirror_camera();
        let mut opts = self.render_opts.clone();
        opts.boost_blur_strength = 0.0;
        gpu.render_to_view_with_overlay(
            &self.gpu_scene,
            &cam,
            &opts,
            &t.view,
            &t.depth_view,
            None,
        );
        let x = vh * REAR_MIRROR_X_FRAC;
        let y = vh * REAR_MIRROR_Y_FRAC;
        let w = vh * REAR_MIRROR_W_FRAC;
        let h = vh * REAR_MIRROR_H_FRAC;
        let b = (vh * REAR_MIRROR_BORDER_FRAC).max(1.0);
        let a = self.rear_mirror_alpha.clamp(0.0, 1.0);
        // White frame measured from the original (2.5 px at 720p).
        quads.push(UiQuad::rect(x - b, y - b, w + 2.0 * b, h + 2.0 * b, [1.0, 1.0, 1.0, a]));
        quads.push(UiQuad::sprite(
            t.tex_id,
            x,
            y,
            w,
            h,
            [0.0, 0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, a],
        ));
        Self::append_rear_mirror_speed_lines(quads, x, y, w, h, a);
    }

    /// The original `BackMirrorCut` effect: black radial "concentration lines" converging on the
    /// mirror centre whenever another rider is close behind (about 30 wedges, tips starting
    /// 35-65 % out, bases at the mirror border).
    fn append_rear_mirror_speed_lines(
        quads: &mut Vec<UiQuad>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        alpha: f32,
    ) {
        use std::f32::consts::TAU;
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hw = w * 0.5;
        let hh = h * 0.5;
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut rnd = move || -> f32 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            ((state >> 40) as f32) / 16_777_216.0
        };
        const N: usize = 30;
        for i in 0..N {
            let a = i as f32 / N as f32 * TAU + (rnd() - 0.5) * 0.18;
            let (s, c) = a.sin_cos();
            let tx = if c.abs() > 0.001 { hw / c.abs() } else { f32::MAX };
            let ty = if s.abs() > 0.001 { hh / s.abs() } else { f32::MAX };
            let t_out = tx.min(ty);
            let inner = 0.38 + rnd() * 0.30;
            let half = 0.0035 + rnd() * 0.006;
            let flare = 1.2 + rnd() * 0.5;
            let r_in = t_out * inner;
            let pt = |ang: f32, r: f32| -> [f32; 2] {
                [cx + ang.cos() * r, cy + ang.sin() * r]
            };
            let corners = [
                pt(a - half, r_in),
                pt(a - half * flare, t_out),
                pt(a + half * flare, t_out),
                pt(a + half, r_in),
            ];
            quads.push(UiQuad::quad_4(
                UiTexId(0),
                corners,
                [[0.0, 0.0]; 4],
                [0.0, 0.0, 0.0, alpha],
            ));
        }
    }

    pub fn render_to_view(
        &self,
        gpu: &KrGpu,
        color_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        vw: u32,
        vh: u32,
    ) {
        let (_, _, vp_w, vp_h) = fit_classic_4_3_viewport(vw, vh);
        let mut quads = self.overlay_quads_scratch.borrow_mut();
        self.build_overlay_quads_into(vp_w as f32, vp_h as f32, &mut quads);
        if self.menu.open {
            gpu.render_overlay_only_to_view(color_view, &self.overlay, &quads, vw, vh);
            return;
        }
        self.append_rear_mirror_quads(gpu, &mut quads, vp_w as f32, vp_h as f32);
        gpu.render_to_view_with_overlay(
            &self.gpu_scene,
            &self.camera,
            &self.render_opts,
            color_view,
            depth_view,
            Some((&self.overlay, &quads, vw, vh)),
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn capture_png(&self, gpu: &KrGpu, width: u32, height: u32, out_path: &Path) {
        let (_, _, vp_w, vp_h) = fit_classic_4_3_viewport(width, height);
        let mut quads = self.overlay_quads_scratch.borrow_mut();
        self.build_overlay_quads_into(vp_w as f32, vp_h as f32, &mut quads);
        self.append_rear_mirror_quads(gpu, &mut quads, vp_w as f32, vp_h as f32);
        gpu.capture_png_with_overlay(
            &self.gpu_scene,
            &self.camera,
            &self.render_opts,
            width,
            height,
            Some((&self.overlay, &quads)),
            out_path,
        );
    }
}

/// Orient `kart/*/model.1s` (authored with nose toward `-Y`, up `+Z`) along world `(forward, up)` at `pos`.
pub fn kart_model_matrix(pos: Vec3, forward: Vec3, up: Vec3) -> Mat4 {
    let f = forward.normalize_or(Vec3::Y);
    let u = up.normalize_or(Vec3::Z);
    let left = u.cross(f).normalize_or(-Vec3::X);
    let u_orth = f.cross(left).normalize_or(Vec3::Z);
    Mat4::from_cols(
        left.extend(0.0),
        (-f).extend(0.0),
        u_orth.extend(0.0),
        pos.extend(1.0),
    )
}

pub fn discover_kart_models(vfs: &Vfs) -> Vec<String> {
    let preferred = [
        "cotton7",
        "Brutus_Z7",
        "cotton",
        "saber",
        "marathon",
        "solid",
        "burst",
        "STORM_Z7",
    ];
    let mut found = Vec::new();
    for pack in vfs.packs() {
        let prefix = pack.meta.vfs_prefix.trim_end_matches('/');
        for e in pack.archive.files() {
            let full = format!("{prefix}/{}", e.rel_path);
            let low = full.to_ascii_lowercase();
            if low.starts_with("kartrider/kart/") && low.ends_with("/model.1s") {
                if let Some(seg) = full.split('/').nth(2) {
                    found.push(seg.to_string());
                }
            }
        }
    }
    found.sort();
    found.dedup();
    let mut ordered = Vec::new();
    for p in preferred {
        if let Some(m) = found.iter().find(|f| f.eq_ignore_ascii_case(p)) {
            ordered.push(m.clone());
        }
    }
    for f in found {
        if !ordered.contains(&f) {
            ordered.push(f);
        }
    }
    if ordered.is_empty() {
        ordered.push("Brutus_Z7".to_string());
    }
    ordered
}

fn build_ai_kart_palette(all: &[String], exclude: &str) -> Vec<String> {
    let mut out: Vec<String> = all
        .iter()
        .filter(|k| !k.eq_ignore_ascii_case(exclude))
        .take(7)
        .cloned()
        .collect();
    if out.is_empty() {
        out.push(exclude.to_string());
    }
    out
}

fn extract_kart_bml_visuals(
    root: &BinXmlNode,
) -> (Vec<String>, Vec<String>, String, Vec<String>, String, String) {
    let mut ports = Vec::new();
    let mut fire_ports = Vec::new();
    let mut booster_type = String::new();
    let mut all_booster_types = Vec::new();
    let mut engine_sound = String::new();
    let mut tachometer_name = String::new();
    fn walk(
        n: &BinXmlNode,
        ports: &mut Vec<String>,
        fire_ports: &mut Vec<String>,
        booster_type: &mut String,
        all_booster_types: &mut Vec<String>,
        engine_sound: &mut String,
        tachometer_name: &mut String,
    ) {
        for (k, v) in &n.attrs {
            let kl = k.to_ascii_lowercase();
            let val = v.trim();
            if val.is_empty() {
                continue;
            }
            if kl == "boostertype" {
                if booster_type.is_empty() {
                    *booster_type = val.to_string();
                }
                all_booster_types.push(val.to_string());
            } else if kl.starts_with("boostertype") {
                all_booster_types.push(val.to_string());
            } else if kl == "enginesound" && engine_sound.is_empty() {
                *engine_sound = val.to_string();
            } else if kl == "tachometername" && tachometer_name.is_empty() {
                *tachometer_name = val.to_string();
            } else if kl.starts_with("fireport") {
                fire_ports.push(val.to_string());
            } else if kl.starts_with("port") {
                ports.push(val.to_string());
            }
        }
        for c in &n.children {
            walk(
                c,
                ports,
                fire_ports,
                booster_type,
                all_booster_types,
                engine_sound,
                tachometer_name,
            );
        }
    }
    walk(
        root,
        &mut ports,
        &mut fire_ports,
        &mut booster_type,
        &mut all_booster_types,
        &mut engine_sound,
        &mut tachometer_name,
    );
    if booster_type.is_empty() {
        booster_type = "cotton6".to_string();
    }
    (
        ports,
        fire_ports,
        booster_type,
        all_booster_types,
        engine_sound,
        tachometer_name,
    )
}

fn load_kart_parts(
    vfs: &Vfs,
    kart_dir: &str,
) -> Result<(CompiledKartParts, String, Vec<String>, String, String), String> {
    let path = format!("KartRider/kart/{kart_dir}/model.1s");
    let bytes = vfs.read(&path).map_err(|e| format!("read {path}: {e}"))?;
    let obj = parse_reobject(&bytes).map_err(|e| format!("parse {path}: {e}"))?;
    let cn_bml = vfs
        .read_bml(&format!("KartRider/kart/{kart_dir}/param@cn.bml"))
        .ok();
    let base_bml = vfs
        .read_bml(&format!("KartRider/kart/{kart_dir}/param.bml"))
        .ok();
    let (
        port_names,
        fire_port_names,
        booster_type,
        all_booster_types,
        engine_sound,
        mut tachometer_name,
    ) = cn_bml
        .as_ref()
        .or(base_bml.as_ref())
        .map(extract_kart_bml_visuals)
        .unwrap_or_else(|| {
            (
                Vec::new(),
                Vec::new(),
                "cotton6".to_string(),
                Vec::new(),
                String::new(),
                String::new(),
            )
        });
    // If `param@cn.bml` omitted `TachometerName`, inherit it cleanly from `param.bml`.
    if tachometer_name.is_empty() {
        if let Some(ref bml) = base_bml {
            let (_, _, _, _, _, base_tacho) = extract_kart_bml_visuals(bml);
            tachometer_name = base_tacho;
        }
    }
    let idle_seq = vfs
        .read(&format!("KartRider/kart/{kart_dir}/f00.1s"))
        .ok()
        .and_then(|b| parse_reobject(&b).ok());
    let open_seq = vfs
        .read(&format!("KartRider/kart/{kart_dir}/f01.1s"))
        .ok()
        .and_then(|b| parse_reobject(&b).ok());
    let parts = compile_kart_parts_with_transform(
        &obj,
        &port_names,
        &fire_port_names,
        idle_seq.as_ref(),
        open_seq.as_ref(),
    );
    Ok((
        parts,
        booster_type,
        all_booster_types,
        engine_sound,
        tachometer_name,
    ))
}

fn load_live_character_parts(
    vfs: &Vfs,
    char_name: &str,
    seated_seq: Option<&ReObject>,
) -> Option<(CompiledScene, Option<CompiledScene>, LiveCharacterRig)> {
    load_live_character_parts_tinted(vfs, char_name, char_name, seated_seq)
}

fn load_live_character_parts_tinted(
    vfs: &Vfs,
    asset_char: &str,
    color_char: &str,
    seated_seq: Option<&ReObject>,
) -> Option<(CompiledScene, Option<CompiledScene>, LiveCharacterRig)> {
    let bytes = vfs
        .read(&format!("KartRider/character/{asset_char}/model.1s"))
        .ok()?;
    let obj = parse_reobject(&bytes).ok()?;
    let face_tex = ["f00.png", "f00_1.png", "f01.png", "f01_1.png", "0.png"]
        .iter()
        .find(|f| vfs.read(&format!("KartRider/character/{asset_char}/{f}")).is_ok())
        .copied();
    compile_character_parts(
        &obj,
        seated_seq,
        face_tex,
        character_signature_color(color_char),
    )
}

fn load_character_clip(vfs: &Vfs, char_name: &str, anim_id: u32) -> Option<CharacterClip> {
    let file = format!("f{anim_id:02}.1s");
    let bytes = vfs
        .read(&format!("KartRider/character/{char_name}/{file}"))
        .or_else(|_| vfs.read(&format!("KartRider/character/common/{file}")))
        .ok()?;
    let obj = parse_reobject(&bytes).ok()?;
    CharacterClip::from_reobject(&obj)
}

fn resolve_character_face_tex(vfs: &Vfs, char_name: &str, face_idx: u32) -> Option<String> {
    [format!("f{face_idx:02}.png"), format!("f{face_idx:02}_1.png")]
        .into_iter()
        .find(|f| vfs.read(&format!("KartRider/character/{char_name}/{f}")).is_ok())
}

/// Evaluates a looping 3-key spline (`0 -> half_ms -> 2*half_ms`) with zero-velocity smooth
/// reversals, matching `SurroundCameraman::reset(0)` (`0x56e320`).
fn eval_surround_loop(elapsed_ms: f32, half_ms: f32, v0: f32, v1: f32) -> f32 {
    let period = half_ms * 2.0;
    let t = elapsed_ms.max(0.0) % period;
    let u = if t <= half_ms {
        t / half_ms
    } else {
        1.0 - (t - half_ms) / half_ms
    };
    let s = 0.5 - 0.5 * (std::f32::consts::PI * u).cos();
    v0 + (v1 - v0) * s
}

fn character_signature_color(char_name: &str) -> [f32; 4] {
    // Classic KartRider character signature paint colors (sRGB [0..1] composited via `1.png` alpha mask),
    // matched to original client vivid anime cel blue (`verify_town_drive.png`).
    match char_name.to_ascii_lowercase().as_str() {
        "dao" => [0.04, 0.52, 0.98, 1.0],   // Vivid KartRider Dao Anime Sky-Azure (#0A85FA)
        "neo" => [0.02, 0.54, 0.99, 1.0],   // Vivid Neo Sky-Blue
        "bazzi" => [0.92, 0.14, 0.18, 1.0], // Iconic Bazzi Red (#EB242E)
        "dizni" => [0.96, 0.34, 0.66, 1.0], // Dizni Pink (#F557A8)
        "marid" => [0.92, 0.20, 0.46, 1.0], // Marid Crimson Rose (#EB3375)
        "mos" => [0.16, 0.72, 0.28, 1.0],   // Mos Racing Green (#29B847)
        "ethi" => [0.12, 0.70, 0.90, 1.0],  // Ethi Sky Teal (#1FB3E6)
        "uni" => [0.96, 0.58, 0.10, 1.0],   // Uni Amber Orange (#F5941A)
        _ => [0.06, 0.52, 0.96, 1.0],
    }
}

/// Exact live-captured KartRider minimap `"me"` marker color per rider (`0x5a96d0` -> `0x74b110`).
/// Dao/default matches `RGB(19, 121, 219)` (`#1379DB`) from live `PopKart Client`.
fn minimap_marker_color_for_char(char_name: &str) -> [f32; 4] {
    match char_name.to_ascii_lowercase().as_str() {
        "dao" | "neo" => [0.075, 0.475, 0.859, 1.0],
        "bazzi" => [0.92, 0.14, 0.18, 1.0],
        "dizni" => [0.96, 0.34, 0.66, 1.0],
        "marid" => [0.92, 0.20, 0.46, 1.0],
        "mos" => [0.16, 0.72, 0.28, 1.0],
        "ethi" => [0.12, 0.70, 0.90, 1.0],
        "uni" => [0.96, 0.58, 0.10, 1.0],
        _ => [0.075, 0.475, 0.859, 1.0],
    }
}

fn load_seated_character(
    vfs: &Vfs,
    char_name: &str,
    seated_seq: Option<&ReObject>,
) -> Option<CompiledScene> {
    let bytes = vfs
        .read(&format!("KartRider/character/{char_name}/model.1s"))
        .ok()?;
    let obj = parse_reobject(&bytes).ok()?;
    let face_tex = ["f00.png", "f00_1.png", "f01.png", "f01_1.png", "0.png"]
        .iter()
        .find(|f| vfs.read(&format!("KartRider/character/{char_name}/{f}")).is_ok())
        .copied();
    Some(compile_character_scene(
        &obj,
        seated_seq,
        0.0,
        face_tex,
        character_signature_color(char_name),
        Mat4::IDENTITY,
    ))
}

pub fn infer_theme(track_folder: &str) -> String {
    track_folder
        .split('_')
        .next()
        .unwrap_or("village")
        .to_ascii_lowercase()
}

/// Shared pack resolver for both native `KartRiderSession` and progressive WebAssembly (`KrWebVfs`):
/// returns every unmounted `.rho` / `.krp` pack required to render & score `track_id`, including:
/// - `track_<folder>.rho` / `.krp`
/// Returns all manifest `.rho`/`.krp` 3D track & theme packs required for `track_id` that are not
/// yet mounted in `vfs` (intentionally excludes `sound_bgm_*` packs so 3D track loading gets full
/// bandwidth and music streams non-blockingly after the 3D scene is ready):
/// - `track_<folder>.rho` / `track_<folder>.krp`
/// - primary `theme_<theme>.rho` / `.krp` + delta `theme_<theme>_p3587.krp`
/// - every cross-referenced `texTheme` pack (`theme_<extra>.rho` / `.krp` / `_p3587.krp`)
/// - `theme_common_p3587.krp` when loading a P3587 expansion track
pub fn missing_packs_for_track_in_vfs(
    vfs: &Vfs,
    catalog: &TrackCatalog,
    track_id: &str,
) -> Vec<String> {
    let meta = catalog.get(track_id);
    let folder = meta.map(|m| m.folder.as_str()).unwrap_or(track_id);
    let primary_theme = infer_theme(folder);
    let track_prefix = format!("KartRider/track/{folder}");

    let mut themes = vec![primary_theme.clone()];
    if let Some(m) = meta {
        for extra in &m.tex_themes {
            let tl = extra.to_ascii_lowercase();
            if !themes.iter().any(|t| t == &tl) {
                themes.push(tl);
            }
        }
    }

    // Check whether this track itself comes from a P3587 `.krp` pack so classic tracks never
    // download unnecessary delta packs unless they explicitly need them.
    let is_p3587_track = vfs.manifest().archives.iter().any(|a| {
        a.file_name
            .eq_ignore_ascii_case(&format!("track_{folder}.krp"))
    });

    let mut needed = Vec::new();
    for arch in &vfs.manifest().archives {
        let f = &arch.file_name;
        let matches_track = arch.vfs_prefix.eq_ignore_ascii_case(&track_prefix)
            || f.eq_ignore_ascii_case(&format!("track_{folder}.rho"))
            || f.eq_ignore_ascii_case(&format!("track_{folder}.krp"));
        let matches_theme = themes.iter().any(|th| {
            f.eq_ignore_ascii_case(&format!("theme_{th}.rho"))
                || f.eq_ignore_ascii_case(&format!("theme_{th}.krp"))
                || (is_p3587_track && f.eq_ignore_ascii_case(&format!("theme_{th}_p3587.krp")))
        }) || (is_p3587_track && f.eq_ignore_ascii_case("theme_common_p3587.krp"));
        if (matches_track || matches_theme)
            && !vfs.has_pack(f)
            && !needed.iter().any(|x: &String| x.eq_ignore_ascii_case(f))
        {
            needed.push(f.clone());
        }
    }
    needed
}

/// Returns unmounted `sound_bgm_<theme>.rho`/`.krp` packs for `track_id` (honoring `bgmTheme`
/// when specified in `track.xml`) so BGM can be fetched lazily without competing with 3D packs.
pub fn missing_bgm_packs_for_track_in_vfs(
    vfs: &Vfs,
    catalog: &TrackCatalog,
    track_id: &str,
) -> Vec<String> {
    let meta = catalog.get(track_id);
    let folder = meta.map(|m| m.folder.as_str()).unwrap_or(track_id);
    let primary_theme = infer_theme(folder);

    let mut bgm_themes = vec![primary_theme];
    if let Some(bt) = meta.and_then(|m| m.bgm_theme.as_deref()) {
        let base = bt
            .trim_end_matches("_2")
            .trim_end_matches('2')
            .to_ascii_lowercase();
        if !base.is_empty() && !bgm_themes.iter().any(|t| t == &base) {
            bgm_themes.push(base);
        }
        let exact = bt.to_ascii_lowercase();
        if !bgm_themes.iter().any(|t| t == &exact) {
            bgm_themes.push(exact);
        }
    }

    let mut needed = Vec::new();
    for arch in &vfs.manifest().archives {
        let f = &arch.file_name;
        let matches_bgm = bgm_themes.iter().any(|bt| {
            f.eq_ignore_ascii_case(&format!("sound_bgm_{bt}.rho"))
                || f.eq_ignore_ascii_case(&format!("sound_bgm_{bt}.krp"))
        });
        if matches_bgm
            && !vfs.has_pack(f)
            && !needed.iter().any(|x: &String| x.eq_ignore_ascii_case(f))
        {
            needed.push(f.clone());
        }
    }
    needed
}

/// Builds ground contact shadow quad beneath a kart using shipped `shadow.png` with authentic
/// D3D multiplicative blending (`D3DBLEND_ZERO, D3DBLEND_SRCCOLOR` -> white background invisible,
/// dark soft oval shadow seamlessly darkens asphalt!).
fn build_kart_shadow_scene() -> CompiledScene {
    let hw = 0.94f32;
    let hl = 1.24f32;
    let col = [1.0, 1.0, 1.0, 1.0];
    let vertices = vec![
        MeshVertex { pos: [-hw, -hl, 0.0], normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0], color: col },
        MeshVertex { pos: [ hw, -hl, 0.0], normal: [0.0, 0.0, 1.0], uv: [1.0, 0.0], color: col },
        MeshVertex { pos: [ hw,  hl, 0.0], normal: [0.0, 0.0, 1.0], uv: [1.0, 1.0], color: col },
        MeshVertex { pos: [-hw,  hl, 0.0], normal: [0.0, 0.0, 1.0], uv: [0.0, 1.0], color: col },
    ];
    let mut mat = MaterialState::default();
    mat.texture_name = Some("shadow.png".to_string());
    mat.alpha_blend = true;
    mat.src_blend = 1; // D3DBLEND_ZERO
    mat.dst_blend = 3; // D3DBLEND_SRCCOLOR (multiply!)
    mat.z_write = false;
    mat.cull_mode = 1;
    CompiledScene {
        name: "fx_kart_shadow".to_string(),
        batches: vec![DrawBatch {
            name: "fx_kart_shadow".to_string(),
            vertices,
            indices: vec![0, 1, 2, 0, 2, 3],
            hull_indices: Vec::new(),
            material: mat,
            billboard_mode: false,
            is_toon: false,
            center: Vec3::ZERO,
        }],
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: Vec3::new(-hw, -hl, 0.0),
        bounds_max: Vec3::new(hw, hl, 0.0),
        fog: None,
    }
}

/// Pre-allocated dynamic transparent quad pool (for persistent tire skid marks & drift smoke puffs).
fn build_dynamic_quad_pool_scene(
    name: &str,
    texture_name: &str,
    max_quads: usize,
    additive: bool,
) -> CompiledScene {
    let vertices = vec![
        MeshVertex {
            pos: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            uv: [0.0, 0.0],
            color: [1.0, 1.0, 1.0, 0.0],
        };
        max_quads * 4
    ];
    let mut indices = Vec::with_capacity(max_quads * 6);
    for q in 0..max_quads as u32 {
        let b = q * 4;
        indices.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    let mut mat = MaterialState::default();
    if !texture_name.is_empty() {
        mat.texture_name = Some(texture_name.to_string());
    }
    mat.alpha_blend = true;
    mat.src_blend = 5;
    mat.dst_blend = if additive { 2 } else { 6 };
    mat.z_write = false;
    mat.cull_mode = 1;
    CompiledScene {
        name: name.to_string(),
        batches: vec![DrawBatch {
            name: name.to_string(),
            vertices,
            indices,
            hull_indices: Vec::new(),
            material: mat,
            billboard_mode: false,
            is_toon: false,
            center: Vec3::ZERO,
        }],
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: Vec3::ZERO,
        bounds_max: Vec3::ZERO,
        fog: None,
    }
}

/// Builds a sculpted 3-layer blazing-hot blowtorch flame along native `-Y` (`y = 0 .. -length`)
/// using shipped `cotton6/6buster000.png` (FIXED right-side-up V so the incandescent white-hot base
/// sits right at the exhaust nozzle and jagged fiery tongues lick rearward!) + incandescent inner
/// white-yellow core (`default/2.png`) + outer molten crimson-orange heat envelope!
fn build_native_booster_flame_scene(
    _vfs: &Vfs,
    booster_type: &str,
    booster_style: BoosterStyle,
    is_n2o: bool,
    is_team_variant: bool,
) -> (CompiledScene, Vec<String>) {
    let chosen_dir = if booster_type.is_empty() { "cotton6" } else { booster_type };
    let mut batches: Vec<DrawBatch> = Vec::new();
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);

    let add_z7_plasma_fins = |batches: &mut Vec<DrawBatch>,
                              bmin: &mut Vec3,
                              bmax: &mut Vec3,
                              name: &str,
                              tex_name: &str,
                              half_w: f32,
                              length: f32,
                              col_nozzle: [f32; 4],
                              col_mid: [f32; 4],
                              col_tip: [f32; 4]| {
        // 3 crossed longitudinal speed-line fins (`0°, 60°, 120°`) textured with `zero5/booster_line*.png`
        // (`v = 0.98` hot nozzle mouth -> `v = 0.04` fading supersonic streak tip!).
        const RINGS: [(f32, f32, f32); 5] = [
            (0.00, 0.85, 0.98),
            (0.16, 1.15, 0.84),
            (0.42, 0.96, 0.56),
            (0.74, 0.58, 0.26),
            (1.00, 0.16, 0.03),
        ];
        let mut verts = Vec::with_capacity(3 * RINGS.len() * 2);
        let mut idx = Vec::with_capacity(3 * (RINGS.len() - 1) * 6);
        for fin in 0..3usize {
            let ang = (fin as f32) * (std::f32::consts::PI / 3.0);
            let (sa, ca) = ang.sin_cos();
            let base_v = verts.len() as u32;
            for &(t, wm, v_coord) in &RINGS {
                let y = -t * length;
                let w = half_w * wm;
                let col = if t < 0.40 {
                    let k = t / 0.40;
                    [
                        col_nozzle[0] + (col_mid[0] - col_nozzle[0]) * k,
                        col_nozzle[1] + (col_mid[1] - col_nozzle[1]) * k,
                        col_nozzle[2] + (col_mid[2] - col_nozzle[2]) * k,
                        col_nozzle[3] + (col_mid[3] - col_nozzle[3]) * k,
                    ]
                } else {
                    let k = (t - 0.40) / 0.60;
                    [
                        col_mid[0] + (col_tip[0] - col_mid[0]) * k,
                        col_mid[1] + (col_tip[1] - col_mid[1]) * k,
                        col_mid[2] + (col_tip[2] - col_mid[2]) * k,
                        col_mid[3] + (col_tip[3] - col_mid[3]) * k,
                    ]
                };
                let p0 = Vec3::new(-ca * w, y, -sa * w);
                let p1 = Vec3::new(ca * w, y, sa * w);
                *bmin = bmin.min(p0).min(p1);
                *bmax = bmax.max(p0).max(p1);
                verts.push(MeshVertex {
                    pos: p0.to_array(),
                    normal: [-sa, 0.0, ca],
                    uv: [0.06, v_coord],
                    color: col,
                });
                verts.push(MeshVertex {
                    pos: p1.to_array(),
                    normal: [-sa, 0.0, ca],
                    uv: [0.94, v_coord],
                    color: col,
                });
            }
            for ri in 0..(RINGS.len() - 1) as u32 {
                let a = base_v + ri * 2;
                let b = a + 1;
                let c = a + 2;
                let d = a + 3;
                idx.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        let mut mat = MaterialState::default();
        mat.texture_name = Some(tex_name.to_string());
        mat.alpha_blend = true;
        mat.src_blend = 5;
        mat.dst_blend = 2; // Additive plasma streak
        mat.z_write = false;
        mat.cull_mode = 1;
        batches.push(DrawBatch {
            name: name.to_string(),
            vertices: verts,
            indices: idx,
            hull_indices: Vec::new(),
            material: mat,
            billboard_mode: false,
            is_toon: false,
            center: Vec3::new(0.0, -length * 0.45, 0.0),
        });
    };

    let add_torch_shell = |batches: &mut Vec<DrawBatch>,
                           bmin: &mut Vec3,
                           bmax: &mut Vec3,
                           name: &str,
                           tex_name: &str,
                           base_r: f32,
                           length: f32,
                           u_shift: f32,
                           u_wraps: f32,
                           col_nozzle: [f32; 4],
                           col_mid: [f32; 4],
                           col_tip: [f32; 4]| {
        const SIDES: usize = 16;
        // Blowtorch longitudinal profile: `(t along jet, radius multiplier, v in 2x2 tile [0.485=white-hot base .. 0.03=tip])`
        const RINGS: [(f32, f32, f32); 6] = [
            (0.00, 0.84, 0.485),
            (0.14, 1.12, 0.435),
            (0.32, 1.00, 0.355),
            (0.56, 0.72, 0.255),
            (0.80, 0.38, 0.145),
            (1.00, 0.04, 0.030),
        ];
        let mut verts = Vec::with_capacity(RINGS.len() * (SIDES + 1));
        let mut idx = Vec::with_capacity((RINGS.len() - 1) * SIDES * 6);
        for &(t, rm, v_coord) in &RINGS {
            let y = -t * length;
            let r = base_r * rm;
            let col = if t < 0.35 {
                let k = t / 0.35;
                [
                    col_nozzle[0] + (col_mid[0] - col_nozzle[0]) * k,
                    col_nozzle[1] + (col_mid[1] - col_nozzle[1]) * k,
                    col_nozzle[2] + (col_mid[2] - col_nozzle[2]) * k,
                    col_nozzle[3] + (col_mid[3] - col_nozzle[3]) * k,
                ]
            } else {
                let k = (t - 0.35) / 0.65;
                [
                    col_mid[0] + (col_tip[0] - col_mid[0]) * k,
                    col_mid[1] + (col_tip[1] - col_mid[1]) * k,
                    col_mid[2] + (col_tip[2] - col_mid[2]) * k,
                    col_mid[3] + (col_tip[3] - col_mid[3]) * k,
                ]
            };
            for s in 0..=SIDES {
                let frac = s as f32 / SIDES as f32;
                let ang = frac * std::f32::consts::TAU;
                let (sa, ca) = ang.sin_cos();
                let p = Vec3::new(ca * r, y, sa * r);
                *bmin = bmin.min(p);
                *bmax = bmax.max(p);
                // Seamless mirrored ping-pong across the 2x2 tile for sharp high-frequency flame tongues!
                let cyc = (frac * u_wraps * 2.0) % 2.0;
                let tri = if cyc <= 1.0 { cyc } else { 2.0 - cyc };
                let u = u_shift + 0.01 + tri * 0.48;
                verts.push(MeshVertex {
                    pos: p.to_array(),
                    normal: [ca, 0.0, sa],
                    uv: [u, v_coord],
                    color: col,
                });
            }
        }
        let stride = (SIDES + 1) as u32;
        for ri in 0..(RINGS.len() - 1) as u32 {
            for s in 0..SIDES as u32 {
                let a = ri * stride + s;
                let b = a + 1;
                let c = (ri + 1) * stride + s;
                let d = c + 1;
                idx.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        let mut mat = MaterialState::default();
        mat.texture_name = Some(tex_name.to_string());
        mat.alpha_blend = true;
        mat.src_blend = 5;
        mat.dst_blend = 2; // Additive blazing fire
        mat.z_write = false;
        mat.cull_mode = 1;
        batches.push(DrawBatch {
            name: name.to_string(),
            vertices: verts,
            indices: idx,
            hull_indices: Vec::new(),
            material: mat,
            billboard_mode: false,
            is_toon: false,
            center: Vec3::new(0.0, -length * 0.45, 0.0),
        });
    };

    if booster_style == BoosterStyle::HeartSpray {
        // Romantic rosy-magenta nozzle mist (`effect/booster/heart/6buster_heart.png`) with ZERO orange fire!
        // The main spectacle is the cascading 3D glossy pink hearts sprayed from every exhaust port.
        let (base_r, base_len) = if is_n2o { (0.095, 0.24) } else { (0.082, 0.30) };
        add_torch_shell(
            &mut batches,
            &mut bmin,
            &mut bmax,
            "fx_heart_core",
            "6buster_heart.png",
            base_r * 0.72,
            base_len * 0.78,
            0.0,
            2.0,
            [1.48, 1.10, 1.38, 0.76],
            [1.36, 0.34, 0.88, 0.44],
            [1.12, 0.14, 0.68, 0.0],
        );
        add_torch_shell(
            &mut batches,
            &mut bmin,
            &mut bmax,
            "fx_heart_halo",
            "6buster_heart.png",
            base_r * 1.15,
            base_len,
            0.5,
            2.0,
            [1.32, 0.44, 0.92, 0.46],
            [1.16, 0.20, 0.74, 0.22],
            [0.95, 0.08, 0.56, 0.0],
        );
    } else if booster_style == BoosterStyle::ZeroZ7 {
        // Z7 supersonic plasma jets (`effect/booster/zero5/booster_line.png` / `booster_line_blue.png`)
        // paired with tight white-hot core cone (`2.png`)!
        let (line_tex, len, half_w, core_r, core_len, c0, c1, c2) = if is_team_variant {
            (
                "booster_line_blue.png",
                1.18,
                0.22,
                0.095,
                0.44,
                [1.55, 1.75, 1.90, 0.98],
                [0.45, 1.18, 1.78, 0.84],
                [0.12, 0.45, 1.30, 0.0],
            )
        } else if is_n2o {
            (
                "booster_line.png",
                1.12,
                0.21,
                0.090,
                0.40,
                [1.75, 1.52, 1.24, 0.98],
                [1.56, 0.64, 0.18, 0.80],
                [1.12, 0.14, 0.04, 0.0],
            )
        } else {
            (
                "booster_line.png",
                0.50,
                0.105,
                0.062,
                0.24,
                [1.68, 1.48, 1.12, 0.92],
                [1.45, 0.72, 0.16, 0.68],
                [1.05, 0.20, 0.02, 0.0],
            )
        };
        add_torch_shell(
            &mut batches,
            &mut bmin,
            &mut bmax,
            "fx_z7_core",
            "2.png",
            core_r,
            core_len,
            0.0,
            1.0,
            c0,
            c1,
            c2,
        );
        add_z7_plasma_fins(
            &mut batches,
            &mut bmin,
            &mut bmax,
            "fx_z7_plasma_fins",
            line_tex,
            half_w,
            len,
            c0,
            c1,
            c2,
        );
    } else if is_n2o {
        // Superheated nozzle interior plasma (tight ~0.18..0.24m glow seated inside the thruster cup;
        // outer heat glow comes from the `6buster001.png` camera-facing thermal radiation orbs).
        add_torch_shell(
            &mut batches,
            &mut bmin,
            &mut bmax,
            "fx_boost_core",
            "2.png",
            0.078,
            0.19,
            0.0,
            1.0,
            [1.65, 1.52, 1.25, 0.92],
            [1.35, 0.92, 0.24, 0.48],
            [1.00, 0.22, 0.0, 0.0],
        );
        add_torch_shell(
            &mut batches,
            &mut bmin,
            &mut bmax,
            "fx_boost_halo",
            "2.png",
            0.118,
            0.25,
            0.0,
            1.0,
            [1.28, 0.72, 0.12, 0.42],
            [1.08, 0.30, 0.02, 0.18],
            [0.85, 0.08, 0.0, 0.0],
        );
    } else {
        // Mini / Start boost (`小喷`): crisp golden-amber nozzle jet (`cotton6/6buster000.png`)
        let base_r = 0.095;
        let base_len = 0.54;
        add_torch_shell(
            &mut batches,
            &mut bmin,
            &mut bmax,
            "fx_boost_core",
            "2.png",
            base_r * 0.58,
            base_len * 0.62,
            0.0,
            2.0,
            [1.90, 1.78, 1.28, 1.0],
            [1.62, 1.18, 0.22, 0.90],
            [1.10, 0.45, 0.0, 0.0],
        );
        add_torch_shell(
            &mut batches,
            &mut bmin,
            &mut bmax,
            "fx_boost_jet",
            "6buster000.png",
            base_r,
            base_len,
            0.0,
            2.0,
            [1.64, 1.32, 0.65, 0.95],
            [1.48, 0.80, 0.05, 0.85],
            [1.08, 0.32, 0.0, 0.0],
        );
    }

    let extra_dirs = if booster_style == BoosterStyle::HeartSpray {
        vec![
            "KartRider/effect/booster/heart".to_string(),
            format!("KartRider/effect/booster/{chosen_dir}"),
            "KartRider/effect/booster/lovelove1".to_string(),
        ]
    } else if booster_style == BoosterStyle::ZeroZ7 {
        vec![
            format!("KartRider/effect/booster/{chosen_dir}"),
            "KartRider/effect/booster/zero5".to_string(),
            "KartRider/effect/booster/default".to_string(),
        ]
    } else {
        vec![
            format!("KartRider/effect/booster/{chosen_dir}"),
            "KartRider/effect/booster/cotton6".to_string(),
            "KartRider/effect/booster/default".to_string(),
        ]
    };
    let scene = CompiledScene {
        name: "fx_boost_flame".to_string(),
        batches,
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: bmin,
        bounds_max: bmax,
        fog: None,
    };
    (scene, extra_dirs)
}

/// True camera-facing unit quad (`[-1..+1]` in XY) textured with KartRider's nozzle flare:
/// - `Standard`: blazing sun-core nozzle flare (`effect/boosterFlare/cotton6/6buster001.png`)
/// - `HeartSpray`: glowing neon-pink white-core heart flare (`effect/boosterFlare/heart/heart_f1@zz.png`)!
/// - `ZeroZ7`: Z7 solar/plasma nova ring (`effect/boosterFlare/zero5/nova_red.png` / `buster_blue.png`)!
fn build_booster_flare_billboard_scene(
    booster_type: &str,
    booster_style: BoosterStyle,
    is_team_variant: bool,
) -> (CompiledScene, Vec<String>) {
    let chosen_dir = if booster_type.is_empty() { "cotton6" } else { booster_type };
    let vertices = vec![
        MeshVertex { pos: [-1.0, -1.0, 0.0], normal: [0.0, 0.0, 1.0], uv: [0.0, 1.0], color: [1.0, 1.0, 1.0, 1.0] },
        MeshVertex { pos: [ 1.0, -1.0, 0.0], normal: [0.0, 0.0, 1.0], uv: [1.0, 1.0], color: [1.0, 1.0, 1.0, 1.0] },
        MeshVertex { pos: [ 1.0,  1.0, 0.0], normal: [0.0, 0.0, 1.0], uv: [1.0, 0.0], color: [1.0, 1.0, 1.0, 1.0] },
        MeshVertex { pos: [-1.0,  1.0, 0.0], normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0], color: [1.0, 1.0, 1.0, 1.0] },
    ];
    let mut mat = MaterialState::default();
    mat.texture_name = Some(
        match booster_style {
            BoosterStyle::HeartSpray => "heart_f1@zz.png",
            BoosterStyle::ZeroZ7 if is_team_variant => "buster_blue.png",
            BoosterStyle::ZeroZ7 => "nova_red.png",
            BoosterStyle::Standard => "6buster001.png",
        }
        .to_string(),
    );
    mat.alpha_blend = true;
    mat.src_blend = 5;
    mat.dst_blend = 2; // Additive blazing glow
    mat.z_write = false;
    mat.cull_mode = 1;
    let scene = CompiledScene {
        name: "fx_boost_flare".to_string(),
        batches: vec![DrawBatch {
            name: "fx_boost_flare".to_string(),
            vertices,
            indices: vec![0, 1, 2, 0, 2, 3],
            hull_indices: Vec::new(),
            material: mat,
            billboard_mode: true,
            is_toon: false,
            center: Vec3::ZERO,
        }],
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: Vec3::new(-1.0, -1.0, -0.1),
        bounds_max: Vec3::new(1.0, 1.0, 0.1),
        fog: None,
    };
    let extra = if booster_style == BoosterStyle::HeartSpray {
        vec![
            "KartRider/effect/boosterFlare/heart".to_string(),
            format!("KartRider/effect/boosterFlare/{chosen_dir}"),
        ]
    } else if booster_style == BoosterStyle::ZeroZ7 {
        vec![
            format!("KartRider/effect/boosterFlare/{chosen_dir}"),
            "KartRider/effect/boosterFlare/zero5".to_string(),
            "KartRider/effect/boosterFlare/cotton6".to_string(),
        ]
    } else {
        vec![
            format!("KartRider/effect/boosterFlare/{chosen_dir}"),
            "KartRider/effect/boosterFlare/cotton6".to_string(),
        ]
    };
    (scene, extra)
}

/// Builds Cotton SR-X9's **Incandescent Heart-Shaped Thermal Radiation Corona** around `mod1a1..3`:
/// ultra-soft Gaussian radial decay (`exp(-k * u^2)`) with smoothed optical-bloom heart lobes so it
/// seamlessly fuses the 3 `6buster001.png` nozzle radiation spheres into pure glowing superheated
/// light — zero hard cutout `<3` sticker edge and zero jagged visible flames.
fn build_heart_torch_scene(booster_type: &str) -> (CompiledScene, Vec<String>) {
    let chosen_dir = if booster_type.is_empty() { "cotton6" } else { booster_type };
    let mut batches: Vec<DrawBatch> = Vec::new();
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);

    // Optical-bloom heart contour: blends classic heart with soft circular bloom at upper cleft & bottom apex.
    let heart_xy = |theta: f32| -> (f32, f32) {
        let s = theta.sin();
        let c = theta.cos();
        let x_raw = s * s * s;
        let z_raw = (13.0 * c - 5.0 * (2.0 * theta).cos() - 2.0 * (3.0 * theta).cos() - (4.0 * theta).cos()) / 15.0 + 0.12;
        let x = x_raw * 0.78 + s * 0.22;
        let z = z_raw * 0.78 + (c * 0.88 + 0.02) * 0.22;
        (x, z)
    };

    let lerp4 = |a: [f32; 4], b: [f32; 4], t: f32| -> [f32; 4] {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ]
    };

    // Multi-ring smooth Gaussian radiation sheet facing rearward into the camera (`u = 0..1`).
    let mut add_gaussian_sheet = |name: &str,
                                  rx: f32,
                                  rz: f32,
                                  y_front: f32,
                                  y_curve: f32,
                                  exp_k: f32,
                                  peak_alpha: f32,
                                  col_core: [f32; 4],
                                  col_mid: [f32; 4],
                                  col_outer: [f32; 4]| {
        const SIDES: usize = 40;
        const U_STEPS: [f32; 8] = [0.00, 0.14, 0.28, 0.42, 0.56, 0.70, 0.84, 1.00];
        let mut verts = Vec::with_capacity(U_STEPS.len() * (SIDES + 1));
        let mut idx = Vec::with_capacity((U_STEPS.len() - 1) * SIDES * 6);

        for &u in &U_STEPS {
            let gauss = (-exp_k * u * u).exp() * (1.0 - u * u);
            let col_rgb = if u < 0.42 {
                lerp4(col_core, col_mid, u / 0.42)
            } else {
                lerp4(col_mid, col_outer, (u - 0.42) / 0.58)
            };
            let col = [col_rgb[0], col_rgb[1], col_rgb[2], peak_alpha * gauss];
            let y = y_front - y_curve * u * u;
            for s in 0..=SIDES {
                let theta = (s as f32 / SIDES as f32) * std::f32::consts::TAU;
                let (hx, hz) = heart_xy(theta);
                let p = Vec3::new(hx * rx * u, y, hz * rz * u);
                bmin = bmin.min(p);
                bmax = bmax.max(p);
                verts.push(MeshVertex {
                    pos: p.to_array(),
                    normal: [0.0, 0.0, 1.0],
                    uv: [0.5, 0.5],
                    color: col,
                });
            }
        }
        let stride = (SIDES + 1) as u32;
        for ri in 0..(U_STEPS.len() - 1) as u32 {
            for s in 0..SIDES as u32 {
                let a = ri * stride + s;
                let b = a + 1;
                let c = (ri + 1) * stride + s;
                let d = c + 1;
                idx.extend_from_slice(&[a, b, c, b, d, c]);
            }
        }
        let mut mat = MaterialState::default();
        mat.alpha_blend = true;
        mat.src_blend = 5;
        mat.dst_blend = 2; // Pure additive optical heat bloom
        mat.z_write = false;
        mat.cull_mode = 1;
        batches.push(DrawBatch {
            name: name.to_string(),
            vertices: verts,
            indices: idx,
            hull_indices: Vec::new(),
            material: mat,
            billboard_mode: false,
            is_toon: false,
            center: Vec3::new(0.0, y_front, 0.0),
        });
    };

    // 1) Gentle inner golden-cream thermal radiation bridge connecting the 3 nozzle orbs
    add_gaussian_sheet(
        "fx_heart_rad_core",
        0.48,
        0.45,
        0.08,
        0.04,
        3.6,
        0.42,
        [1.36, 1.14, 0.64, 1.0],
        [1.26, 0.56, 0.06, 1.0],
        [0.92, 0.14, 0.00, 1.0],
    );
    // 2) Wide soft amber-crimson heat shimmer surrounding the open engine bay (pure soft corona)
    add_gaussian_sheet(
        "fx_heart_rad_halo",
        0.65,
        0.60,
        0.06,
        0.05,
        3.2,
        0.22,
        [1.14, 0.36, 0.03, 1.0],
        [1.02, 0.18, 0.01, 1.0],
        [0.75, 0.02, 0.00, 1.0],
    );
    // 3) Soft axial heat cloud extending ~24cm behind bay so side-3/4 views still radiate cleanly
    add_gaussian_sheet(
        "fx_heart_rad_vol",
        0.42,
        0.40,
        0.24,
        0.24,
        3.4,
        0.18,
        [1.22, 0.72, 0.18, 1.0],
        [1.08, 0.28, 0.02, 1.0],
        [0.80, 0.04, 0.00, 1.0],
    );

    let extra_dirs = vec![
        format!("KartRider/effect/booster/{chosen_dir}"),
        "KartRider/effect/booster/cotton6".to_string(),
        "KartRider/effect/booster/default".to_string(),
    ];
    let scene = CompiledScene {
        name: "fx_heart_torch".to_string(),
        batches,
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: bmin,
        bounds_max: bmax,
        fog: None,
    };
    (scene, extra_dirs)
}

/// Builds an expanding additive shockwave ring (`부스터링01.png` or Z7 `boosterwave_red.png` /
/// `boosterwave3.png`) triggered on Nitro ignition.
fn build_booster_wave_ring_scene(
    booster_style: BoosterStyle,
    is_team_variant: bool,
) -> (CompiledScene, Vec<String>) {
    const SIDES: usize = 24;
    let r_in = 0.58f32;
    let r_out = 1.00f32;
    let mut verts = Vec::with_capacity((SIDES + 1) * 2);
    let mut idx = Vec::with_capacity(SIDES * 6);
    for s in 0..=SIDES {
        let frac = s as f32 / SIDES as f32;
        let ang = frac * std::f32::consts::TAU;
        let (sa, ca) = ang.sin_cos();
        verts.push(MeshVertex {
            pos: [ca * r_in, 0.0, sa * r_in],
            normal: [0.0, 1.0, 0.0],
            uv: [frac, 0.0],
            color: [1.0, 1.0, 1.0, 0.95],
        });
        verts.push(MeshVertex {
            pos: [ca * r_out, 0.0, sa * r_out],
            normal: [0.0, 1.0, 0.0],
            uv: [frac, 1.0],
            color: [1.0, 0.85, 0.55, 0.0],
        });
    }
    for s in 0..SIDES as u32 {
        let a = s * 2;
        idx.extend_from_slice(&[a, a + 1, a + 2, a + 2, a + 1, a + 3]);
    }
    let mut mat = MaterialState::default();
    mat.texture_name = Some(
        match booster_style {
            BoosterStyle::ZeroZ7 if is_team_variant => "boosterwave3.png",
            BoosterStyle::ZeroZ7 => "boosterwave_red.png",
            _ => "부스터링01.png",
        }
        .to_string(),
    );
    mat.alpha_blend = true;
    mat.src_blend = 5;
    mat.dst_blend = 2; // Additive shockwave
    mat.z_write = false;
    mat.cull_mode = 1;
    let scene = CompiledScene {
        name: "fx_boost_ring".to_string(),
        batches: vec![DrawBatch {
            name: "fx_boost_ring".to_string(),
            vertices: verts,
            indices: idx,
            hull_indices: Vec::new(),
            material: mat,
            billboard_mode: false,
            is_toon: false,
            center: Vec3::ZERO,
        }],
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: Vec3::new(-r_out, -0.1, -r_out),
        bounds_max: Vec3::new(r_out, 0.1, r_out),
        fog: None,
    };
    (scene, vec!["KartRider/effect/boosterWave".to_string()])
}

/// Builds glowing 3D drift tire spark streaks & pavement heat ribbons behind rear wheels.
fn build_drift_sparks_scene(rear_wheels: &[Vec3; 2]) -> CompiledScene {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);

    let mut push_v = |p: Vec3, col: [f32; 4]| -> u32 {
        bmin = bmin.min(p);
        bmax = bmax.max(p);
        let id = vertices.len() as u32;
        vertices.push(MeshVertex {
            pos: p.to_array(),
            normal: [0.0, 0.0, 1.0],
            uv: [0.5, 0.5],
            color: col,
        });
        id
    };

    let streaks: [(f32, f32, f32, f32); 6] = [
        (-0.12, 0.55, 0.18, 0.042),
        (0.00, 0.78, 0.26, 0.052),
        (0.14, 0.62, 0.20, 0.040),
        (-0.08, 0.42, 0.32, 0.036),
        (0.10, 0.72, 0.12, 0.045),
        (0.02, 0.38, 0.08, 0.058),
    ];

    for &rw in rear_wheels {
        // Crisp bright white anime drift spark shards shooting directly behind rear tires (`kr_race_2.png`)
        for &(dx, dy, dz, w) in &streaks {
            let p0 = rw + Vec3::new(dx * 0.20, 0.04, 0.05);
            let p1 = rw + Vec3::new(dx, dy, dz);
            let side = Vec3::new(w, 0.0, w * 0.7);
            let a = push_v(p0 - side * 0.5, [1.0, 1.0, 0.98, 0.98]);
            let b = push_v(p0 + side * 0.5, [1.0, 1.0, 0.98, 0.98]);
            let c = push_v(p1 + side * 0.15, [1.0, 0.98, 0.90, 0.15]);
            let d = push_v(p1 - side * 0.15, [1.0, 0.98, 0.90, 0.15]);
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    if !bmin.x.is_finite() {
        bmin = Vec3::ZERO;
        bmax = Vec3::ZERO;
    }
    let mut mat = MaterialState::default();
    mat.alpha_blend = true;
    mat.z_write = false;
    mat.cull_mode = 1;
    let center = 0.5 * (bmin + bmax);
    CompiledScene {
        name: "fx_drift_sparks".to_string(),
        batches: vec![DrawBatch {
            name: "fx_drift_sparks".to_string(),
            vertices,
            indices,
            hull_indices: Vec::new(),
            material: mat,
            billboard_mode: false,
            is_toon: false,
            center,
        }],
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: bmin,
        bounds_max: bmax,
        fog: None,
    }
}

/// Build a colorful crystalline item box mesh for `ToItemCube` world pickups.
fn build_item_cube_scene() -> CompiledScene {
    let h = 0.75f32;
    let corners = [
        [-h, -h, -h],
        [h, -h, -h],
        [h, h, -h],
        [-h, h, -h],
        [-h, -h, h],
        [h, -h, h],
        [h, h, h],
        [-h, h, h],
    ];
    let faces: [([usize; 4], [f32; 3], [f32; 4]); 6] = [
        ([0, 3, 2, 1], [0.0, 0.0, -1.0], [0.22, 0.85, 1.0, 0.88]),
        ([4, 5, 6, 7], [0.0, 0.0, 1.0], [1.0, 0.88, 0.22, 0.90]),
        ([0, 1, 5, 4], [0.0, -1.0, 0.0], [1.0, 0.35, 0.72, 0.88]),
        ([2, 3, 7, 6], [0.0, 1.0, 0.0], [1.0, 0.35, 0.72, 0.88]),
        ([1, 2, 6, 5], [1.0, 0.0, 0.0], [0.35, 0.95, 0.65, 0.88]),
        ([3, 0, 4, 7], [-1.0, 0.0, 0.0], [0.35, 0.95, 0.65, 0.88]),
    ];
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (idx, n, col) in faces {
        let base = vertices.len() as u32;
        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        for (k, &ci) in idx.iter().enumerate() {
            vertices.push(MeshVertex {
                pos: corners[ci],
                normal: n,
                uv: uvs[k],
                color: col,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let mut mat = MaterialState::default();
    mat.alpha_blend = true;
    mat.z_write = true;
    CompiledScene {
        name: "item_cube".to_string(),
        batches: vec![DrawBatch {
            name: "item_cube".to_string(),
            vertices,
            indices,
            hull_indices: Vec::new(),
            material: mat,
            billboard_mode: false,
            is_toon: true,
            center: Vec3::ZERO,
        }],
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: Vec3::splat(-h),
        bounds_max: Vec3::splat(h),
        fog: None,
    }
}

/// Loads the native theme-specific 3D ItemCube (`item/itemCube/<theme>/{zz,cn}/itemCube.1s`)
/// from `item.rho` with matching texture directories, falling back cleanly to `village/zz` or
/// the procedural box if absent from a trimmed VFS.
fn load_themed_item_cube_scene(vfs: &Vfs, track_id: &str) -> (CompiledScene, Vec<String>, bool) {
    let raw_theme = track_id
        .split('_')
        .next()
        .unwrap_or("village")
        .to_ascii_lowercase();
    let theme = match raw_theme.as_str() {
        "village" | "forest" | "ice" | "desert" | "tomb" | "mine" | "northeu" | "factory"
        | "pirate" | "china" | "moonhill" | "gold" | "castle" | "fairy" | "worldcup" | "xmas" => {
            raw_theme.as_str()
        }
        _ => "village",
    };
    let candidates = [
        (
            format!("item/itemCube/{theme}/zz/itemCube.1s"),
            format!("KartRider/item/itemCube/{theme}/zz"),
        ),
        (
            format!("item/itemCube/{theme}/cn/itemCube.1s"),
            format!("KartRider/item/itemCube/{theme}/cn"),
        ),
        (
            "item/itemCube/village/zz/itemCube.1s".to_string(),
            "KartRider/item/itemCube/village/zz".to_string(),
        ),
    ];
    for (path, tex_dir) in candidates {
        if let Some((sc, _)) = load_vfs_1s_prop(vfs, &path) {
            let dirs = vec![
                tex_dir,
                format!("KartRider/item/itemCube/{theme}"),
                "KartRider/item/itemCube".to_string(),
                "item/itemCube".to_string(),
            ];
            return (sc, dirs, true);
        }
    }
    (build_item_cube_scene(), Vec::new(), false)
}

/// Loads any shipped `.1s` prop (Lucci coin, homing Rocket, WaterBomb, Flag, Target Dummy,
/// or pure `"firedkart"` animator like `item/banana/fired02.1s`) from VFS.
fn push_animated_prop_slots(
    vfs: &Vfs,
    vfs_path: &str,
    dirs: &[String],
    count: usize,
    owned_scenes: &mut Vec<(CompiledScene, Option<String>, Option<String>, Vec<String>)>,
) -> Vec<AnimatedPropSlot> {
    let mut out = Vec::with_capacity(count);
    let Ok(bytes) = vfs.read(vfs_path) else {
        return out;
    };
    let Ok(obj) = parse_reobject(&bytes) else {
        return out;
    };
    let mut compiled = compile_animated_scene(&obj, Mat4::IDENTITY);
    compiled.static_scene.merge_static_batches();
    let has_static = !compiled.static_scene.batches.is_empty();
    let has_dynamic = !compiled.dynamic_scenes.is_empty();
    if !has_static && !has_dynamic && compiled.animator.is_empty() {
        return out;
    }
    for _ in 0..count {
        let static_group = if has_static {
            let idx = owned_scenes.len();
            owned_scenes.push((compiled.static_scene.clone(), None, None, dirs.to_vec()));
            Some(idx)
        } else {
            None
        };
        let dyn_base = owned_scenes.len();
        for dsc in &compiled.dynamic_scenes {
            owned_scenes.push((dsc.clone(), None, None, dirs.to_vec()));
        }
        let mut anim = compiled.animator.clone();
        anim.bind_base_group(dyn_base);
        out.push(AnimatedPropSlot {
            static_group,
            animator: anim,
        });
    }
    out
}

fn load_vfs_1s_prop(vfs: &Vfs, path: &str) -> Option<(CompiledScene, f32)> {
    let bytes = vfs.read(path).ok()?;
    let obj = parse_reobject(&bytes).ok()?;
    let mut scene = compile_scene(&obj, Mat4::IDENTITY);
    if scene.batches.is_empty() {
        return None;
    }
    let min_z = scene.bounds_min.z;
    scene.merge_static_batches();
    Some((scene, min_z))
}

/// Fallback shimmering golden coin mesh if `item/lucci/item00.1s` is absent from a trimmed VFS.
fn build_fallback_coin_scene() -> CompiledScene {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let r = 0.85f32;
    let half_t = 0.16f32;
    let segs = 16usize;
    let gold = [1.0, 0.84, 0.15, 1.0];
    let rim = [0.92, 0.66, 0.08, 1.0];
    for side in [-1.0f32, 1.0f32] {
        let center_idx = vertices.len() as u32;
        let n = [0.0, side, 0.0];
        vertices.push(MeshVertex {
            pos: [0.0, side * half_t, 0.0],
            normal: n,
            uv: [0.5, 0.5],
            color: gold,
        });
        for s in 0..segs {
            let a = (s as f32 / segs as f32) * std::f32::consts::TAU;
            vertices.push(MeshVertex {
                pos: [a.cos() * r, side * half_t, a.sin() * r],
                normal: n,
                uv: [0.5 + 0.5 * a.cos(), 0.5 + 0.5 * a.sin()],
                color: gold,
            });
        }
        for s in 0..segs {
            let i0 = center_idx + 1 + s as u32;
            let i1 = center_idx + 1 + ((s + 1) % segs) as u32;
            if side > 0.0 {
                indices.extend_from_slice(&[center_idx, i0, i1]);
            } else {
                indices.extend_from_slice(&[center_idx, i1, i0]);
            }
        }
    }
    for s in 0..segs {
        let a0 = (s as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((s + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let base = vertices.len() as u32;
        let n = [((a0 + a1) * 0.5).cos(), 0.0, ((a0 + a1) * 0.5).sin()];
        for &(x, y, z) in &[
            (a0.cos() * r, -half_t, a0.sin() * r),
            (a1.cos() * r, -half_t, a1.sin() * r),
            (a1.cos() * r, half_t, a1.sin() * r),
            (a0.cos() * r, half_t, a0.sin() * r),
        ] {
            vertices.push(MeshVertex {
                pos: [x, y, z],
                normal: n,
                uv: [0.0, 0.0],
                color: rim,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    CompiledScene {
        name: "lucci_coin_fallback".to_string(),
        batches: vec![DrawBatch {
            name: "lucci_coin_fallback".to_string(),
            vertices,
            indices,
            hull_indices: Vec::new(),
            material: MaterialState::default(),
            billboard_mode: false,
            is_toon: true,
            center: Vec3::ZERO,
        }],
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: Vec3::new(-r, -half_t, -r),
        bounds_max: Vec3::new(r, half_t, r),
        fog: None,
    }
}

/// Toggles GPU visibility of every sub-group belonging to a `KartVisualRig`.
fn set_rig_visible(gpu_scene: &mut GpuScene, rig: &KartVisualRig, visible: bool) {
    gpu_scene.set_group_visible(rig.body_group, visible);
    gpu_scene.set_group_visible(rig.shadow_group, visible);
    for w in rig.wheel_groups.iter().flatten() {
        gpu_scene.set_group_visible(w.1, visible);
    }
    if let Some((_, grp)) = rig.handle_group {
        gpu_scene.set_group_visible(grp, visible);
    }
    for tm in &rig.transform_mods {
        gpu_scene.set_group_visible(tm.group, visible);
    }
    if let Some(grp) = rig.char_group {
        gpu_scene.set_group_visible(grp, visible);
    }
    for fgrp in [
        rig.char_face_group,
        rig.char_face_win_group,
        rig.char_face_lose_group,
    ]
    .into_iter()
    .flatten()
    {
        gpu_scene.set_group_visible(fgrp, visible);
    }
    if !visible {
        for f in &rig.flame_mini_groups {
            gpu_scene.set_group_visible(f.group, false);
        }
        for f in &rig.flame_fire_groups {
            gpu_scene.set_group_visible(f.group, false);
        }
        for f in &rig.flame_flare_groups {
            gpu_scene.set_group_visible(f.group, false);
        }
        for f in &rig.flame_fire_team_groups {
            gpu_scene.set_group_visible(f.group, false);
        }
        for f in &rig.flame_flare_team_groups {
            gpu_scene.set_group_visible(f.group, false);
        }
        if let Some(grp) = rig.flame_heart_group {
            gpu_scene.set_group_visible(grp, false);
        }
        if let Some(grp) = rig.flame_heart_flare_group {
            gpu_scene.set_group_visible(grp, false);
        }
        if let Some(grp) = rig.boost_ring_group {
            gpu_scene.set_group_visible(grp, false);
        }
        if let Some(grp) = rig.boost_ring_team_group {
            gpu_scene.set_group_visible(grp, false);
        }
        gpu_scene.set_group_visible(rig.spark_group, false);
    }
}

/// Loads the authentic shipped KartRider 3D Award Pedestal (`stuff/award/board/award_indi.1s` for
/// Solo 1/2/3 or `stuff/award/board/award_team.1s` for Team `冠军`), extracting exact world slot
/// marker positions and base Z. Falls back cleanly to a matching stepped procedural pedestal if
/// assets are unavailable.
fn load_award_pedestal_scene(vfs: &Vfs, is_team_mode: bool) -> (CompiledScene, Vec<(String, Vec3)>, f32) {
    let path = if is_team_mode {
        "stuff/award/board/award_team.1s"
    } else {
        "stuff/award/board/award_indi.1s"
    };
    if let Ok(bytes) = vfs.read(path) {
        if let Ok(obj) = parse_reobject(&bytes) {
            let mut scene = compile_scene(&obj, Mat4::IDENTITY);
            if !scene.batches.is_empty() {
                let slots: Vec<(String, Vec3)> = scene
                    .dummies
                    .iter()
                    .map(|d| (d.name.clone(), Vec3::from(d.pos)))
                    .collect();
                let min_z = scene.bounds_min.z;
                scene.merge_static_batches();
                return (scene, slots, min_z);
            }
        }
    }
    build_fallback_pedestal_scene(is_team_mode)
}

fn push_colored_box(
    vertices: &mut Vec<MeshVertex>,
    indices: &mut Vec<u32>,
    min: Vec3,
    max: Vec3,
    top_col: [f32; 4],
    front_col: [f32; 4],
    side_col: [f32; 4],
) {
    let faces: [([Vec3; 4], [f32; 3], [f32; 4]); 6] = [
        (
            [
                Vec3::new(min.x, min.y, max.z),
                Vec3::new(max.x, min.y, max.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(min.x, max.y, max.z),
            ],
            [0.0, 0.0, 1.0],
            top_col,
        ),
        (
            [
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, min.y, max.z),
                Vec3::new(min.x, min.y, max.z),
            ],
            [0.0, -1.0, 0.0],
            front_col,
        ),
        (
            [
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(min.x, max.y, max.z),
                Vec3::new(max.x, max.y, max.z),
            ],
            [0.0, 1.0, 0.0],
            side_col,
        ),
        (
            [
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(min.x, min.y, max.z),
                Vec3::new(min.x, max.y, max.z),
            ],
            [-1.0, 0.0, 0.0],
            side_col,
        ),
        (
            [
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(max.x, min.y, max.z),
            ],
            [1.0, 0.0, 0.0],
            side_col,
        ),
        (
            [
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(min.x, min.y, min.z),
            ],
            [0.0, 0.0, -1.0],
            side_col,
        ),
    ];
    for (pts, n, col) in faces {
        let base = vertices.len() as u32;
        for (k, pt) in pts.iter().enumerate() {
            let uv = match k {
                0 => [0.0, 1.0],
                1 => [1.0, 1.0],
                2 => [1.0, 0.0],
                _ => [0.0, 0.0],
            };
            vertices.push(MeshVertex {
                pos: pt.to_array(),
                normal: n,
                uv,
                color: col,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn build_fallback_pedestal_scene(is_team_mode: bool) -> (CompiledScene, Vec<(String, Vec3)>, f32) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let slots = if is_team_mode {
        push_colored_box(
            &mut vertices,
            &mut indices,
            Vec3::new(-4.6, -1.8, 0.0),
            Vec3::new(4.6, 1.8, 1.564),
            [0.98, 0.84, 0.28, 1.0],
            [0.84, 0.16, 0.20, 1.0],
            [0.64, 0.12, 0.16, 1.0],
        );
        vec![
            ("victory00".into(), Vec3::new(-1.117, 0.0, 1.564)),
            ("victory01".into(), Vec3::new(1.110, 0.0, 1.564)),
            ("victory02".into(), Vec3::new(-3.380, 0.0, 1.564)),
            ("victory03".into(), Vec3::new(3.265, 0.0, 1.564)),
        ]
    } else {
        // 1st (center gold-red), 2nd (left blue), 3rd (right green) matching `award_indi.1s`!
        push_colored_box(
            &mut vertices,
            &mut indices,
            Vec3::new(-1.45, -1.7, 0.0),
            Vec3::new(1.45, 1.7, 2.950),
            [1.0, 0.86, 0.24, 1.0],
            [0.88, 0.18, 0.20, 1.0],
            [0.72, 0.14, 0.16, 1.0],
        );
        push_colored_box(
            &mut vertices,
            &mut indices,
            Vec3::new(-4.45, -1.7, 0.0),
            Vec3::new(-1.45, 1.7, 2.104),
            [0.84, 0.90, 0.98, 1.0],
            [0.14, 0.46, 0.92, 1.0],
            [0.10, 0.34, 0.74, 1.0],
        );
        push_colored_box(
            &mut vertices,
            &mut indices,
            Vec3::new(1.45, -1.7, 0.0),
            Vec3::new(4.45, 1.7, 1.325),
            [0.92, 0.72, 0.44, 1.0],
            [0.18, 0.72, 0.34, 1.0],
            [0.12, 0.56, 0.26, 1.0],
        );
        vec![
            ("first".into(), Vec3::new(0.000, 0.0, 2.950)),
            ("second".into(), Vec3::new(-2.983, 0.0, 2.104)),
            ("third".into(), Vec3::new(2.971, 0.0, 1.325)),
        ]
    };
    let mut mat = MaterialState::default();
    mat.z_write = true;
    mat.cull_mode = 1;
    let scene = CompiledScene {
        name: "award_pedestal_fallback".to_string(),
        batches: vec![DrawBatch {
            name: "award_pedestal_fallback".to_string(),
            vertices,
            indices,
            hull_indices: Vec::new(),
            material: mat,
            billboard_mode: false,
            is_toon: false,
            center: Vec3::ZERO,
        }],
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: Vec3::new(-4.6, -1.8, 0.0),
        bounds_max: Vec3::new(4.6, 1.8, 2.95),
        fog: None,
    };
    (scene, slots, 0.0)
}

/// Ensure `Mat3` import stays usable when converting physics rotations.
pub fn mat3_cols(right: Vec3, forward: Vec3, up: Vec3) -> Mat3 {
    Mat3::from_cols(right, forward, up)
}

#[cfg(test)]
mod input_state_tests {
    use super::InputState;

    #[test]
    fn stale_sibling_item_bit_never_suppresses_ctrl_press() {
        let mut inp = InputState::default();
        // Simulate Space (bit 1) getting stuck after a dropped keyup.
        inp.set_item_bit(1, true);
        inp.clear_events();
        assert!(inp.item_or_boost);

        // Fresh ControlLeft (bit 2) press must STILL raise `item_press_pending`.
        inp.set_item_bit(2, true);
        assert!(
            inp.item_press_pending,
            "stale Space bit must not suppress fresh Ctrl N2O press"
        );
        inp.clear_events();

        // Repeated down for the same bit must NOT re-trigger.
        inp.set_item_bit(2, true);
        assert!(!inp.item_press_pending);

        // Releasing Ctrl while Space is still held must not emit final release;
        // once both are released, `item_release_pending` fires cleanly.
        inp.set_item_bit(2, false);
        assert!(!inp.item_release_pending);
        assert!(inp.item_or_boost);
        inp.set_item_bit(1, false);
        assert!(inp.item_release_pending);
        assert!(!inp.item_or_boost);
    }
}
