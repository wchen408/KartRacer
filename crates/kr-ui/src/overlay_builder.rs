//! Builds hardware-accelerated `UiQuad` lists for the `.bml`-driven 1080p KartRider HUD.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;

use glam::{Mat3, Mat4, Vec3, Vec4};
use kr_game::{
    GameMode, HazardKind, ItemKind, MissionKind, MissionOutcome, RacePhase, RaceWorld,
    RacerSummary, TeamId,
};
use kr_physics::{BoostKind, N2oSlotKind};
use kr_render::overlay::{OverlayRenderer, UiQuad, UiTexMeta};
use kr_rho::Vfs;
use wgpu::{Device, Queue};

use crate::bml_hud::{AnchorEdge, ParsedHud, VirtualRect, project_rect};
use crate::hd_hud::{
    HdHudAssets, draw_banner_text_center, draw_hd_text, draw_hd_text_center, draw_hd_text_right,
    draw_nine_slice, measure_hd_text_for,
};

pub(crate) struct StackStr<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> StackStr<N> {
    #[inline]
    pub fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        // Only valid ASCII/UTF-8 written through `fmt::Write`.
        std::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl<const N: usize> std::fmt::Write for StackStr<N> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let bytes = s.as_bytes();
        let avail = N.saturating_sub(self.len);
        let take = bytes.len().min(avail);
        // Never split a multi-byte UTF-8 codepoint if truncated.
        let mut safe_take = take;
        while safe_take > 0 && !s.is_char_boundary(safe_take) {
            safe_take -= 1;
        }
        self.buf[self.len..self.len + safe_take].copy_from_slice(&bytes[..safe_take]);
        self.len += safe_take;
        Ok(())
    }
}

/// Per-kart speedometer/tachometer artwork family resolved directly from
/// `KartRider/kart/<dir>/param.bml` (`TachometerType="Tacho1"`, `TachometerName`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TachometerKind {
    /// Classic KartRider semi-translucent blue-to-red arc gauge (`aw_01@kr` / `aw_01@cn`).
    #[default]
    Classic,
    /// Emerald metallic cowl + circular N2O sub-dial (`cotton6_b` — Cotton SR Aurora).
    Cotton,
    /// Matte black bolted motorcycle cluster + electric cyan LCD (`bike1..27`, `HelloKitty_S`).
    Bike,
    /// Brushed chrome + tribal flames cluster + fiery orange LCD (`lodi4`, `lodi5`, `lodi6_Z7ventus`).
    Pylon,
    /// Rose-gold + pink checkered Angel/Moto cluster + hot-pink LCD (`bike5`, `bike24`, `whiteAngel`).
    Angel,
}

impl TachometerKind {
    pub fn from_bml_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "cotton" => Self::Cotton,
            "bike" => Self::Bike,
            "pylon" => Self::Pylon,
            "angel" => Self::Angel,
            _ => Self::Classic,
        }
    }
}

pub struct UiTextures {
    pub white: UiTexMeta,
    /// 4× edge-sharpened original `stage/common/aw_01@kr.png` (fallback speedometer / misc sprites).
    pub aw_01: Option<UiTexMeta>,
    /// Nano Banana HD remastered classic speedometer (English `LUCCI` + crisp numerals).
    pub tacho_classic_en: Option<UiTexMeta>,
    /// Nano Banana HD remastered classic speedometer (Simplified Chinese `金币` + crisp numerals).
    pub tacho_classic_cn: Option<UiTexMeta>,
    /// Nano Banana HD remastered `cotton` tachometer (`cotton6_b` Cotton SR Aurora).
    pub tacho_cotton: Option<UiTexMeta>,
    /// Nano Banana HD remastered `bike` tachometer (motorcycles & `HelloKitty_S`).
    pub tacho_bike: Option<UiTexMeta>,
    /// Nano Banana HD remastered `pylon` tachometer (`lodi4`, `lodi5`, `lodi6_Z7ventus`).
    pub tacho_pylon: Option<UiTexMeta>,
    /// Nano Banana HD remastered `angel` tachometer (`bike5`, `bike24`, `whiteAngel`).
    pub tacho_angel: Option<UiTexMeta>,
    /// Nano Banana HD remastered English HUD labels (`km/h`, `LAPS`, `TIME`, `BEST`).
    pub hud_labels_en: Option<UiTexMeta>,
    /// Nano Banana HD remastered Simplified Chinese HUD labels (`km/h`, `圈数`, `时间`, `最佳`).
    pub hud_labels_cn: Option<UiTexMeta>,
    /// 4× edge-sharpened original `stage/common/aw_02.png` (7-seg speed digits, Lucci digits, 1st..8th, gold lap/time digits).
    pub aw_02: Option<UiTexMeta>,
    /// 4× edge-sharpened original `stage/common/aw_05@zz.png` (Award Results headers `ID`/`TIME`/`SCORE`/`RP`/`LUCCI`,
    /// `1..8`/`-`/`R`/`B` rank squares, and `WIN`/`LOSE` team badges).
    pub aw_05: Option<UiTexMeta>,
    /// 4× edge-sharpened original `stage/common/action/부스터 게이지_1.png` (white-rimmed Nitro bar + red N2O label).
    pub nitro_frame: Option<UiTexMeta>,
    /// 4× edge-sharpened original `stage/common/action/부스터 게이지_2.png` (yellow -> orange -> red Nitro fill bar).
    pub nitro_fill: Option<UiTexMeta>,
    /// 4× edge-sharpened original `stage/common/action/부스터아이콘.png` (4-state square N2O icon).
    pub nitro_icon: Option<UiTexMeta>,
    /// 4× edge-sharpened original `stage/common/action/팀부스터아이콘.png` (2×4 grid: col 0 red/gray, col 1 blue Team N2O).
    pub team_nitro_icon: Option<UiTexMeta>,
    /// 4× edge-sharpened original `stage/common/action/팀부스터게이지2.png` (top yellow→red, bottom cyan→blue Team gauge fill).
    pub team_nitro_fill: Option<UiTexMeta>,
    pub hd: HdHudAssets,
    pub item_icons: HashMap<ItemKind, UiTexMeta>,
    /// 4× edge-sharpened original `item/slot/item14.png` (authentic Blue Team Booster N2O slot icon `0x0e`).
    pub team_booster_icon: Option<UiTexMeta>,
    /// 4× edge-sharpened original `item/slot/item_s14.png` (mini Blue Team Booster icon for leaderboard).
    pub team_booster_mini: Option<UiTexMeta>,
    /// Authentic KartRider 3-stage rotating Rocket/Magnet targeting crosshairs (`0x65d3c0`):
    /// `crosshaira.png` (green Aim), `crosshairb.png` (yellow InRange), `crosshairc.png` (red OnTarget / Alert).
    pub crosshair_a: Option<UiTexMeta>,
    pub crosshair_b: Option<UiTexMeta>,
    pub crosshair_c: Option<UiTexMeta>,
    pub minimap: Option<UiTexMeta>,
    pub minimap_folder: String,
    pub thumbs: HashMap<String, UiTexMeta>,
    /// Original KartRider Waiting Room & Lobby textures (2x/4x edge-sharpened Retina!).
    pub room_bg: Option<UiTexMeta>,
    pub rider_card: Option<UiTexMeta>,
    pub track_card: Option<UiTexMeta>,
    pub room_ui02: Option<UiTexMeta>,
    pub lobby_speed_slot: Option<UiTexMeta>,
    pub lobby_item_slot: Option<UiTexMeta>,
    pub garage_card: Option<UiTexMeta>,
    pub icon_start: Option<UiTexMeta>,
    pub icon_ready: Option<UiTexMeta>,
    pub icon_track: Option<UiTexMeta>,
    pub icon_kart: Option<UiTexMeta>,
    pub icon_char: Option<UiTexMeta>,
    pub icon_mode: Option<UiTexMeta>,
    pub icon_back: Option<UiTexMeta>,
    pub char_faces: HashMap<String, UiTexMeta>,
    /// Original KartRider glove rank icons (`KartRider/etc/level/{asset}.png`, 4× HD sharpened).
    pub gloves: HashMap<String, UiTexMeta>,
    /// On-demand offscreen-rendered 3D kart & seated-character-in-kart textures.
    pub previews: HashMap<String, UiTexMeta>,
    /// Native desktop Login Gate Boom Hill backdrop (`login_bg.jpg`, omitted from WASM bundle).
    pub login_bg: Option<UiTexMeta>,
}

impl UiTextures {
    pub fn load(dev: &Device, q: &Queue, ov: &mut OverlayRenderer, vfs: &Vfs) -> Self {
        // Prefer `aw_01@kr.png` which carries original English `LAPS`/`TIME`/`BEST`/`LUCCI` + `km/h`!
        let aw_01 = ov
            .load_vfs_texture_hd4x(dev, q, vfs, "KartRider/stage/common/aw_01@kr.png")
            .or_else(|| ov.load_vfs_texture_hd4x(dev, q, vfs, "KartRider/stage/common/aw_01@zz.png"));
        let aw_02 = ov.load_vfs_texture_hd4x(dev, q, vfs, "KartRider/stage/common/aw_02.png");
        let aw_05 = ov
            .load_vfs_texture_hd4x(dev, q, vfs, "KartRider/stage/common/aw_05@zz.png")
            .or_else(|| ov.load_vfs_texture_hd4x(dev, q, vfs, "KartRider/stage/common/aw_05@cn.png"));
        let nitro_frame = ov.load_vfs_texture_hd4x(
            dev,
            q,
            vfs,
            "KartRider/stage/common/action/부스터 게이지_1.png",
        );
        let nitro_fill = ov.load_vfs_texture_hd4x(
            dev,
            q,
            vfs,
            "KartRider/stage/common/action/부스터 게이지_2.png",
        );
        let nitro_icon = ov.load_vfs_texture_hd4x(
            dev,
            q,
            vfs,
            "KartRider/stage/common/action/부스터아이콘.png",
        );
        let team_nitro_icon = ov.load_vfs_texture_hd4x(
            dev,
            q,
            vfs,
            "KartRider/stage/common/action/팀부스터아이콘.png",
        );
        let team_nitro_fill = ov.load_vfs_texture_hd4x(
            dev,
            q,
            vfs,
            "KartRider/stage/common/action/팀부스터게이지2.png",
        );
        let hd = HdHudAssets::build(dev, q, ov);

        let kinds = [
            (ItemKind::Cloud, 0u32),
            (ItemKind::Devil, 2),
            (ItemKind::Ufo, 3),
            (ItemKind::WaterFly, 4),
            (ItemKind::Magnet, 5),
            (ItemKind::Booster, 6),
            (ItemKind::Rocket, 7),
            (ItemKind::Banana, 8),
            (ItemKind::WaterBomb, 9),
            (ItemKind::Shield, 10),
            (ItemKind::Angel, 11),
            (ItemKind::Emp, 12),
            (ItemKind::TimeBomb, 13),
        ];
        let mut item_icons = HashMap::new();
        for (kind, idx) in kinds {
            if let Some(meta) = ov.load_vfs_texture_hd4x(
                dev,
                q,
                vfs,
                &format!("KartRider/item/slot/item{idx}.png"),
            ) {
                item_icons.insert(kind, meta);
            }
        }
        // Authentic original KartRider Blue Team Booster (`0x0e` = `item14.png` & mini `item_s14.png`).
        let team_booster_icon = ov.load_vfs_texture_hd4x(
            dev,
            q,
            vfs,
            "KartRider/item/slot/item14.png",
        );
        let team_booster_mini = ov.load_vfs_texture_hd4x(
            dev,
            q,
            vfs,
            "KartRider/item/slot/item_s14.png",
        );
        let crosshair_a = ov
            .load_vfs_texture_hd4x(dev, q, vfs, "KartRider/item/rocket/crosshaira.png")
            .or_else(|| ov.load_vfs_texture(dev, q, vfs, "item/rocket/crosshaira.png"));
        let crosshair_b = ov
            .load_vfs_texture_hd4x(dev, q, vfs, "KartRider/item/rocket/crosshairb.png")
            .or_else(|| ov.load_vfs_texture(dev, q, vfs, "item/rocket/crosshairb.png"));
        let crosshair_c = ov
            .load_vfs_texture_hd4x(dev, q, vfs, "KartRider/item/rocket/crosshairc.png")
            .or_else(|| ov.load_vfs_texture(dev, q, vfs, "item/rocket/crosshairc.png"));

        // Wire Retina vector SDF chrome & left-rail icons directly from `HdHudAssets`
        // (eliminates blurry 2004 low-res PNG stretches & saves decode/upscale time on WASM!).
        let room_bg = Some(hd.backdrop_sky);
        let rider_card = Some(hd.rider_card);
        let track_card = Some(hd.track_card);
        let room_ui02 = Some(hd.host_badge);
        let lobby_speed_slot = Some(hd.lobby_slot_speed);
        let lobby_item_slot = Some(hd.lobby_slot_item);
        let garage_card = Some(hd.garage_card);
        let icon_start = Some(hd.icon_start);
        let icon_ready = Some(hd.icon_ready);
        let icon_track = Some(hd.icon_track);
        let icon_kart = Some(hd.icon_kart);
        let icon_char = Some(hd.icon_char);
        let icon_mode = Some(hd.icon_mode);
        let icon_back = Some(hd.icon_back);

        let mut char_faces = HashMap::new();
        for ch in [
            "dao", "bazzi", "dizni", "marid", "mos", "ethi", "uni", "kaphae", "neo", "brodi",
            "lodumani", "taki",
        ] {
            if let Some(meta) = ["f00.png", "f00_1.png", "f01.png", "f01_1.png"]
                .iter()
                .find_map(|f| {
                    ov.load_vfs_texture_hd4x(dev, q, vfs, &format!("KartRider/character/{ch}/{f}"))
                })
            {
                char_faces.insert(ch.to_string(), meta);
            }
        }

        let mut gloves = HashMap::new();
        if let Some(meta) = ov.load_vfs_texture_hd4x(dev, q, vfs, "KartRider/etc/level/노랑5.png") {
            gloves.insert("노랑5".to_string(), meta);
        }

        #[cfg(not(target_arch = "wasm32"))]
        let login_bg = ov.register_image_bytes(
            dev,
            q,
            "__native_login_bg__.jpg",
            include_bytes!("../assets/login_bg.jpg"),
        );
        #[cfg(target_arch = "wasm32")]
        let login_bg = None;

        // Embedded Nano Banana HD remastered speedometers (EN/CN classic + 4 special engine clusters)
        // and razor-sharp EN/CN race telemetry labels (`LAPS/TIME/BEST` & `圈数/时间/最佳` + `km/h`).
        let tacho_classic_en = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_tacho_classic_en__.png",
            include_bytes!("../assets/hud_hd/tacho_classic_en.png"),
        );
        let tacho_classic_cn = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_tacho_classic_cn__.png",
            include_bytes!("../assets/hud_hd/tacho_classic_cn.png"),
        );
        let tacho_cotton = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_tacho_cotton__.png",
            include_bytes!("../assets/hud_hd/tacho_cotton.png"),
        );
        let tacho_bike = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_tacho_bike__.png",
            include_bytes!("../assets/hud_hd/tacho_bike.png"),
        );
        let tacho_pylon = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_tacho_pylon__.png",
            include_bytes!("../assets/hud_hd/tacho_pylon.png"),
        );
        let tacho_angel = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_tacho_angel__.png",
            include_bytes!("../assets/hud_hd/tacho_angel.png"),
        );
        let hud_labels_en = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_labels_en__.png",
            include_bytes!("../assets/hud_hd/hud_labels_en.png"),
        );
        let hud_labels_cn = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_labels_cn__.png",
            include_bytes!("../assets/hud_hd/hud_labels_cn.png"),
        );

        Self {
            white: ov.white_tex(),
            aw_01,
            tacho_classic_en,
            tacho_classic_cn,
            tacho_cotton,
            tacho_bike,
            tacho_pylon,
            tacho_angel,
            hud_labels_en,
            hud_labels_cn,
            aw_02,
            aw_05,
            nitro_frame,
            nitro_fill,
            nitro_icon,
            team_nitro_icon,
            team_nitro_fill,
            hd,
            item_icons,
            team_booster_icon,
            team_booster_mini,
            crosshair_a,
            crosshair_b,
            crosshair_c,
            minimap: None,
            minimap_folder: String::new(),
            thumbs: HashMap::new(),
            room_bg,
            rider_card,
            track_card,
            room_ui02,
            lobby_speed_slot,
            lobby_item_slot,
            garage_card,
            icon_start,
            icon_ready,
            icon_track,
            icon_kart,
            icon_char,
            icon_mode,
            icon_back,
            char_faces,
            gloves,
            previews: HashMap::new(),
            login_bg,
        }
    }

    pub fn ensure_glove_texture(
        &mut self,
        dev: &Device,
        q: &Queue,
        ov: &mut OverlayRenderer,
        vfs: &Vfs,
        glove_asset: &str,
    ) {
        if self.gloves.contains_key(glove_asset) {
            return;
        }
        if let Some(meta) = ov.load_vfs_texture_hd4x(
            dev,
            q,
            vfs,
            &format!("KartRider/etc/level/{glove_asset}.png"),
        ) {
            self.gloves.insert(glove_asset.to_string(), meta);
        }
    }

    pub fn ensure_track_preview(
        &mut self,
        dev: &Device,
        q: &Queue,
        ov: &mut OverlayRenderer,
        vfs: &Vfs,
        track_folder: &str,
    ) {
        let key = track_folder.to_ascii_lowercase();
        if !self.thumbs.contains_key(&key) {
            if key == "random" {
                // On Native (`dialog.rho` mounted), load the original 281x164 `ALL RANDOM` card
                // directly from VFS; on Web (`dialog.rho` omitted from boot packs), leave
                // `thumbs["random"]` empty so `missing_preview_track_folders()` fetches
                // `/api/tracks/random/preview.png` (`wholeRandom@zz.png`) from the server instead
                // of prematurely caching the small `stage_common.rho` fallback icon.
                if let Some(t) = ov
                    .load_vfs_texture(dev, q, vfs, "KartRider/dialog/selectTrackEx/wholeRandom@zz.png")
                    .or_else(|| {
                        ov.load_vfs_texture(
                            dev,
                            q,
                            vfs,
                            "KartRider/dialog/selectTrackEx/totalRandom@zz.png",
                        )
                    })
                {
                    self.thumbs.insert(key, t);
                }
                return;
            }
            if let Some(t) = ov
                .load_vfs_texture(
                    dev,
                    q,
                    vfs,
                    &format!("KartRider/track/{track_folder}/xt_trackCard.png"),
                )
                .or_else(|| {
                    ov.load_vfs_texture(
                        dev,
                        q,
                        vfs,
                        &format!("KartRider/track/{track_folder}/xt_trackThumb.png"),
                    )
                })
                .or_else(|| {
                    ov.load_vfs_texture(
                        dev,
                        q,
                        vfs,
                        &format!("KartRider/track/{track_folder}/xt_minimap.png"),
                    )
                })
                .or_else(|| {
                    ov.load_vfs_texture(
                        dev,
                        q,
                        vfs,
                        &format!("KartRider/track/{track_folder}/xt_bigmap.png"),
                    )
                })
            {
                self.thumbs.insert(key, t);
            }
        }
    }

    pub fn register_track_preview_bytes(
        &mut self,
        dev: &Device,
        q: &Queue,
        ov: &mut OverlayRenderer,
        track_folder: &str,
        bytes: &[u8],
    ) -> bool {
        let key = track_folder.to_ascii_lowercase();
        if self.thumbs.contains_key(&key) {
            return true;
        }
        let cache_key = format!("track_preview/{key}/xt_trackcard.png");
        if let Some(t) = ov.register_image_bytes(dev, q, &cache_key, bytes) {
            self.thumbs.insert(key, t);
            true
        } else {
            false
        }
    }

    pub fn ensure_track_assets(
        &mut self,
        dev: &Device,
        q: &Queue,
        ov: &mut OverlayRenderer,
        vfs: &Vfs,
        track_folder: &str,
    ) {
        if !self.minimap_folder.eq_ignore_ascii_case(track_folder) {
            self.minimap = ov.load_vfs_texture(
                dev,
                q,
                vfs,
                &format!("KartRider/track/{track_folder}/xt_minimap.png"),
            );
            self.minimap_folder = track_folder.to_string();
        }
        self.ensure_track_preview(dev, q, ov, vfs, track_folder);
    }
}

#[inline]
fn format_mm_ss_cc_stack(ms: u32) -> (StackStr<4>, StackStr<4>, StackStr<4>) {
    let total_cs = ms / 10;
    let cc = total_cs % 100;
    let total_s = total_cs / 100;
    let ss = total_s % 60;
    let mm = (total_s / 60).min(9);
    let mut sm = StackStr::new();
    let mut sss = StackStr::new();
    let mut scc = StackStr::new();
    let _ = write!(sm, "{mm}");
    let _ = write!(sss, "{ss:02}");
    let _ = write!(scc, "{cc:02}");
    (sm, sss, scc)
}

/// Draw a numeric string using a KartRider `.bml` `CharPanel` strip from `aw_02.png` (4× Retina).
#[allow(clippy::too_many_arguments)]
fn draw_atlas_digits(
    q: &mut Vec<UiQuad>,
    tex: UiTexMeta,
    rect: [f32; 4],
    fsz: [f32; 2],
    fpos: [f32; 2],
    scale: f32,
    text: &str,
    right_align: bool,
    tint: [f32; 4],
) {
    let gw = fsz[0] * scale;
    let gh = fsz[1] * scale;
    let total_w = gw * text.len() as f32;
    let mut x = if right_align {
        rect[0] + rect[2] - total_w
    } else {
        rect[0]
    };
    let y = rect[1];
    for ch in text.bytes() {
        if ch.is_ascii_digit() {
            let idx = (ch - b'0') as f32;
            let px0 = fpos[0] + idx * fsz[0];
            let py0 = fpos[1];
            q.push(UiQuad::sprite(
                tex.id,
                x,
                y,
                gw,
                gh,
                tex.uv_px(px0, py0, px0 + fsz[0], py0 + fsz[1]),
                tint,
            ));
        }
        x += gw;
    }
}

/// Live 3D camera + target projection anchors for authentic 3D-tracked Rocket/Magnet crosshairs
/// (`GoItemRocket::render` `0x65e3b0` & `GoItemMagnet::render` `0x660fc0`).
#[derive(Debug, Clone, Copy)]
pub struct HudCameraContext {
    pub view_proj: Mat4,
    /// `caster.pos - 2.0 * caster.rot.col(1) + 1.5 * caster.rot.col(2)` (`0x65e418`)
    pub caster_aim_world: Vec3,
    /// `target.pos + 2.0 * target.rot.col(1) + 1.5 * target.rot.col(2)` (`0x65e54e`)
    pub target_aim_world: Option<Vec3>,
    /// `victim.pos + 2.0 * victim.rot.col(1) + 1.5 * victim.rot.col(2)` (`0x65eb4f`)
    pub victim_alert_world: Vec3,
}

pub fn build_race_hud_quads(
    hud: &ParsedHud,
    world: &RaceWorld,
    tex: &UiTextures,
    vw: f32,
    vh: f32,
) -> Vec<UiQuad> {
    let mut q = Vec::with_capacity(256);
    build_race_hud_quads_into(hud, world, tex, vw, vh, &mut q);
    q
}

pub fn build_race_hud_quads_into(
    hud: &ParsedHud,
    world: &RaceWorld,
    tex: &UiTextures,
    vw: f32,
    vh: f32,
    q: &mut Vec<UiQuad>,
) {
    let mut summaries = Vec::with_capacity(world.total_racers());
    build_race_hud_quads_with_summaries(
        hud,
        world,
        tex,
        0,
        TachometerKind::Classic,
        None,
        vw,
        vh,
        &mut summaries,
        q,
    );
}

/// Draws right-aligned Retina neon LED speed digits from `HdHudAssets::tacho_fx`
/// (Row 0 slanted 7-seg for `cotton`/`pylon`; Row 1 boxy sci-fi + Angel heart-`0` for `bike`/`angel`).
#[allow(clippy::too_many_arguments)]
fn draw_tacho_fx_digits(
    q: &mut Vec<UiQuad>,
    fx: UiTexMeta,
    rect: [f32; 4],
    digit_w: f32,
    digit_h: f32,
    is_boxy: bool,
    heart_zero: bool,
    text: &str,
    tint: [f32; 4],
    inner_core: Option<[f32; 4]>,
) {
    let count = text.len().max(1) as f32;
    let step = digit_w.min(rect[2] / count);
    let total_w = step * count;
    let mut x = rect[0] + rect[2] - total_w;
    let y = rect[1] + (rect[3] - digit_h) * 0.5;
    let (py0, py1) = if is_boxy { (92.0, 168.0) } else { (0.0, 88.0) };
    for ch in text.bytes() {
        if ch.is_ascii_digit() {
            let slot = if is_boxy && heart_zero && ch == b'0' {
                10.0
            } else {
                (ch - b'0') as f32
            };
            let px0 = slot * 50.0;
            let uv = fx.uv_px(px0, py0, px0 + 50.0, py1);
            // Outer vivid neon LED layer
            q.push(UiQuad::sprite(fx.id, x, y, step, digit_h, uv, tint));
            // Optional bright white-hot inner filament highlight (authentic `bike` & `angel` look!)
            if let Some(core_col) = inner_core {
                let inset_x = step * 0.04;
                let inset_y = digit_h * 0.04;
                q.push(UiQuad::sprite(
                    fx.id,
                    x + inset_x,
                    y + inset_y,
                    step - inset_x * 2.0,
                    digit_h - inset_y * 2.0,
                    uv,
                    core_col,
                ));
            }
        }
        x += step;
    }
}

/// Draws the segmented curved C-arc N2O gauge inside `cotton`/`bike`/`pylon`/`angel` sub-dials.
/// Sweeps counter-clockwise from `start_deg` (bottom-left) through `0°` (3 o'clock) to `end_deg` (top-left).
#[allow(clippy::too_many_arguments)]
fn draw_tacho_n2o_arc(
    q: &mut Vec<UiQuad>,
    white_id: kr_render::overlay::UiTexId,
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    start_deg: f32,
    end_deg: f32,
    fill: f32,
    is_team: bool,
    is_boosting: bool,
    t_sec: f32,
) {
    let fill = fill.clamp(0.0, 1.0);
    if fill <= 0.005 {
        return;
    }
    const SEGMENTS: usize = 9;
    const SUBS: usize = 3;
    let total_sweep = end_deg - start_deg; // negative (counter-clockwise in +Y down screen space)
    let gap_deg = 1.6f32;
    let seg_span = total_sweep / SEGMENTS as f32;
    let pulse = if is_boosting {
        0.92 + 0.08 * (t_sec * 16.0).sin()
    } else {
        1.0
    };
    let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

    for seg in 0..SEGMENTS {
        let seg_t0 = seg as f32 / SEGMENTS as f32;
        let seg_t1 = (seg + 1) as f32 / SEGMENTS as f32;
        if fill <= seg_t0 {
            break;
        }
        let seg_fill = ((fill - seg_t0) / (seg_t1 - seg_t0)).clamp(0.0, 1.0);
        let a_seg0 = start_deg + seg as f32 * seg_span + if seg > 0 { -gap_deg * 0.5 } else { 0.0 };
        let a_seg1 = start_deg + (seg + 1) as f32 * seg_span + if seg + 1 < SEGMENTS { gap_deg * 0.5 } else { 0.0 };
        let a_end = a_seg0 + (a_seg1 - a_seg0) * seg_fill;
        let t_mid = (seg_t0 + seg_t1) * 0.5;
        let col = if is_team {
            // Sky-cyan -> bright azure -> deep electric cobalt
            if t_mid < 0.5 {
                let k = t_mid * 2.0;
                [
                    (0.32 + (0.14 - 0.32) * k) * pulse,
                    (0.95 + (0.64 - 0.95) * k) * pulse,
                    1.0 * pulse,
                    0.96,
                ]
            } else {
                let k = (t_mid - 0.5) * 2.0;
                [
                    (0.14 + (0.20 - 0.14) * k) * pulse,
                    (0.64 + (0.30 - 0.64) * k) * pulse,
                    1.0 * pulse,
                    0.98,
                ]
            }
        } else {
            // Golden yellow -> vibrant tangerine -> blazing crimson-red (matches original KartRider C-arc!)
            if t_mid < 0.48 {
                let k = t_mid / 0.48;
                [
                    1.0 * pulse,
                    (0.92 + (0.48 - 0.92) * k) * pulse,
                    (0.10 + (0.04 - 0.10) * k) * pulse,
                    0.96,
                ]
            } else {
                let k = (t_mid - 0.48) / 0.52;
                [
                    (1.0 + (0.86 - 1.0) * k) * pulse,
                    (0.48 + (0.07 - 0.48) * k) * pulse,
                    (0.04 + (0.06 - 0.04) * k) * pulse,
                    0.98,
                ]
            }
        };

        for s in 0..SUBS {
            let f0 = s as f32 / SUBS as f32;
            let f1 = (s + 1) as f32 / SUBS as f32;
            let rad0 = (a_seg0 + (a_end - a_seg0) * f0).to_radians();
            let rad1 = (a_seg0 + (a_end - a_seg0) * f1).to_radians();
            let (s0, c0) = rad0.sin_cos();
            let (s1, c1) = rad1.sin_cos();
            let corners = [
                [cx + c0 * r_in, cy + s0 * r_in],
                [cx + c0 * r_out, cy + s0 * r_out],
                [cx + c1 * r_out, cy + s1 * r_out],
                [cx + c1 * r_in, cy + s1 * r_in],
            ];
            q.push(UiQuad::quad_4(white_id, corners, uvs, col));
        }
    }
}

/// Draws the 4x Retina tapered speedometer needle + optional glossy 3D center jewel dome.
#[allow(clippy::too_many_arguments)]
fn draw_tacho_needle_and_jewel(
    q: &mut Vec<UiQuad>,
    fx: UiTexMeta,
    pivot_x: f32,
    pivot_y: f32,
    tip_radius_px: f32,
    angle_rad: f32,
    needle_tint: [f32; 4],
    jewel_radius_px: f32,
    jewel_tint: [f32; 4],
) {
    // Needle sprite in `tacho_fx` is at `x=320..548, y=188..244` (`228x56`), pointing LEFT.
    // Tip sits at local `x=12`, pivot at local `x=202, y=28` -> `190` texels from pivot to tip!
    let s = tip_radius_px / 190.0;
    let nw = 228.0 * s;
    let nh = 56.0 * s;
    let px = 202.0 * s;
    let py = 28.0 * s;
    q.push(UiQuad::sprite_rotated(
        fx.id,
        pivot_x - px,
        pivot_y - py,
        nw,
        nh,
        fx.uv_px(320.0, 188.0, 548.0, 244.0),
        needle_tint,
        [px, py],
        angle_rad,
    ));

    if jewel_radius_px > 0.5 {
        // Glossy 3D spherical dome (`8..104, 264..360`, outer radius = 43 of 48 half-size)
        let d = jewel_radius_px * (96.0 / 43.0);
        q.push(UiQuad::sprite(
            fx.id,
            pivot_x - d * 0.5,
            pivot_y - d * 0.5,
            d,
            d,
            fx.uv_px(8.0, 264.0, 104.0, 360.0),
            jewel_tint,
        ));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_race_hud_quads_with_summaries(
    hud: &ParsedHud,
    world: &RaceWorld,
    tex: &UiTextures,
    player_lucci: u32,
    player_tacho: TachometerKind,
    cam_ctx: Option<&HudCameraContext>,
    vw: f32,
    vh: f32,
    summaries: &mut Vec<RacerSummary>,
    q: &mut Vec<UiQuad>,
) {
    q.clear();
    let scale = (vh / 600.0).max(0.1);
    let zh = crate::ui_i18n::hud_lang_zh();
    world.racer_summaries_into(summaries);
    if world.player_warp.hide_hud() {
        append_warp_transition_quads(world, vw, vh, q);
        return;
    }
    let player_sum = &summaries[0];

    // 1) Top-right Lap / Time / Best telemetry — Nano Banana HD remastered EN (`LAPS`/`TIME`/`BEST`)
    //    and Simplified Chinese (`圈数`/`时间`/`最佳`) chrome typography + 4× HD `aw_02` gold digits,
    //    drawn directly over the live scene (zero semi-transparent backdrop box!).
    if let Some(t2) = tex.aw_02 {
        let white = [1.0, 1.0, 1.0, 1.0];
        let draw_panel = |q: &mut Vec<UiQuad>, t: UiTexMeta, r: VirtualRect, uv: [f32; 4]| {
            let [x, y, w, h] = project_rect(r, AnchorEdge::Right, vw, vh);
            q.push(UiQuad::sprite(t.id, x, y, w, h, uv, white));
        };

        // Batch all 3 top-right telemetry labels cleanly in 1 draw call using Nano Banana HD labels!
        if zh {
            if let Some(lbl_cn) = tex.hud_labels_cn {
                // Tight `圈数`/`时间`/`最佳` bounds are `130x54` (`2.41` aspect -> `48x20` undistorted!).
                draw_panel(
                    q,
                    lbl_cn,
                    VirtualRect { x0: 593.0, y0: 30.5, x1: 641.0, y1: 50.5 },
                    lbl_cn.uv_px(175.0, 3.0, 305.0, 57.0),
                );
                draw_panel(
                    q,
                    lbl_cn,
                    VirtualRect { x0: 593.0, y0: 57.5, x1: 641.0, y1: 77.5 },
                    lbl_cn.uv_px(175.0, 65.0, 305.0, 119.0),
                );
                draw_panel(
                    q,
                    lbl_cn,
                    VirtualRect { x0: 593.0, y0: 84.5, x1: 641.0, y1: 104.5 },
                    lbl_cn.uv_px(175.0, 127.0, 305.0, 181.0),
                );
            } else if let Some(t1) = tex.aw_01 {
                draw_panel(q, t1, VirtualRect { x0: 568.0, y0: 31.0, x1: 644.0, y1: 50.0 }, t1.uv_px(158.0, 175.0, 234.0, 194.0));
                draw_panel(q, t1, VirtualRect { x0: 568.0, y0: 58.0, x1: 644.0, y1: 77.0 }, t1.uv_px(158.0, 194.0, 234.0, 213.0));
                draw_panel(q, t1, VirtualRect { x0: 568.0, y0: 85.0, x1: 644.0, y1: 104.0 }, t1.uv_px(158.0, 213.0, 234.0, 232.0));
            }
        } else if let Some(lbl_en) = tex.hud_labels_en {
            // Tight `LAPS`/`TIME`/`BEST` bounds are `208x54` (`3.85` aspect -> `77x20` undistorted!).
            draw_panel(
                q,
                lbl_en,
                VirtualRect { x0: 565.0, y0: 30.5, x1: 642.0, y1: 50.5 },
                lbl_en.uv_px(136.0, 3.0, 344.0, 57.0),
            );
            draw_panel(
                q,
                lbl_en,
                VirtualRect { x0: 565.0, y0: 57.5, x1: 642.0, y1: 77.5 },
                lbl_en.uv_px(136.0, 65.0, 344.0, 119.0),
            );
            draw_panel(
                q,
                lbl_en,
                VirtualRect { x0: 565.0, y0: 84.5, x1: 642.0, y1: 104.5 },
                lbl_en.uv_px(136.0, 127.0, 344.0, 181.0),
            );
        } else if let Some(t1) = tex.aw_01 {
            draw_panel(
                q,
                t1,
                VirtualRect { x0: 568.0, y0: 31.0, x1: 644.0, y1: 50.0 },
                t1.uv_px(158.0, 175.0, 234.0, 194.0),
            );
            draw_panel(
                q,
                t1,
                VirtualRect { x0: 568.0, y0: 58.0, x1: 644.0, y1: 77.0 },
                t1.uv_px(158.0, 194.0, 234.0, 213.0),
            );
            draw_panel(
                q,
                t1,
                VirtualRect { x0: 568.0, y0: 85.0, x1: 644.0, y1: 104.0 },
                t1.uv_px(158.0, 213.0, 234.0, 232.0),
            );
        }

        let cur_lap = player_sum.lap.clamp(1, world.course.total_laps);
        let mut cur_s = StackStr::<4>::new();
        let _ = write!(cur_s, "{cur_lap}");
        let r_cur = project_rect(
            VirtualRect { x0: 648.0, y0: 29.0, x1: 667.0, y1: 52.0 },
            AnchorEdge::Right,
            vw,
            vh,
        );
        draw_atlas_digits(q, t2, r_cur, [19.0, 23.0], [0.0, 88.0], scale, cur_s.as_str(), false, white);
        draw_panel(
            q,
            t2,
            VirtualRect { x0: 667.0, y0: 29.0, x1: 686.0, y1: 52.0 },
            t2.uv_px(190.0, 88.0, 209.0, 111.0),
        );
        let mut tot_s = StackStr::<4>::new();
        let _ = write!(tot_s, "{}", world.course.total_laps);
        let r_tot = project_rect(
            VirtualRect { x0: 686.0, y0: 29.0, x1: 705.0, y1: 52.0 },
            AnchorEdge::Right,
            vw,
            vh,
        );
        draw_atlas_digits(q, t2, r_tot, [19.0, 23.0], [0.0, 88.0], scale, tot_s.as_str(), false, white);

        let (tm, ts, tc) = format_mm_ss_cc_stack(world.player_race_time_ms());
        let colon_uv = t2.uv_px(209.0, 88.0, 223.0, 111.0);
        let r_tm = project_rect(VirtualRect { x0: 648.0, y0: 56.0, x1: 667.0, y1: 79.0 }, AnchorEdge::Right, vw, vh);
        let r_ts = project_rect(VirtualRect { x0: 686.0, y0: 56.0, x1: 724.0, y1: 79.0 }, AnchorEdge::Right, vw, vh);
        let r_tc = project_rect(VirtualRect { x0: 743.0, y0: 56.0, x1: 781.0, y1: 79.0 }, AnchorEdge::Right, vw, vh);
        draw_atlas_digits(q, t2, r_tm, [19.0, 23.0], [0.0, 88.0], scale, tm.as_str(), false, white);
        draw_panel(q, t2, VirtualRect { x0: 667.0, y0: 56.0, x1: 681.0, y1: 79.0 }, colon_uv);
        draw_atlas_digits(q, t2, r_ts, [19.0, 23.0], [0.0, 88.0], scale, ts.as_str(), false, white);
        draw_panel(q, t2, VirtualRect { x0: 724.0, y0: 56.0, x1: 738.0, y1: 79.0 }, colon_uv);
        draw_atlas_digits(q, t2, r_tc, [19.0, 23.0], [0.0, 88.0], scale, tc.as_str(), false, white);

        let best_ms = world.best_display_ms();
        let (bm, bs, bc) = format_mm_ss_cc_stack(best_ms);
        let r_bm = project_rect(VirtualRect { x0: 648.0, y0: 83.0, x1: 667.0, y1: 106.0 }, AnchorEdge::Right, vw, vh);
        let r_bs = project_rect(VirtualRect { x0: 686.0, y0: 83.0, x1: 724.0, y1: 106.0 }, AnchorEdge::Right, vw, vh);
        let r_bc = project_rect(VirtualRect { x0: 743.0, y0: 83.0, x1: 781.0, y1: 106.0 }, AnchorEdge::Right, vw, vh);
        draw_atlas_digits(q, t2, r_bm, [19.0, 23.0], [0.0, 88.0], scale, bm.as_str(), false, white);
        draw_panel(q, t2, VirtualRect { x0: 667.0, y0: 83.0, x1: 681.0, y1: 106.0 }, colon_uv);
        draw_atlas_digits(q, t2, r_bs, [19.0, 23.0], [0.0, 88.0], scale, bs.as_str(), false, white);
        draw_panel(q, t2, VirtualRect { x0: 724.0, y0: 83.0, x1: 738.0, y1: 106.0 }, colon_uv);
        draw_atlas_digits(q, t2, r_bc, [19.0, 23.0], [0.0, 88.0], scale, bc.as_str(), false, white);

        // Optional Time Attack Shadow indicator right below BEST when racing a ghost!
        if let Some(ref gt) = world.active_ghost {
            let (gm, gs, gc) = format_mm_ss_cc_stack(gt.finish_time_ms);
            let mut label = StackStr::<64>::new();
            let prefix = if world.ghost_is_server_record { "WR SHADOW " } else { "PB SHADOW " };
            let _ = label.write_str(prefix);
            for ch in gt.rider_name.chars() {
                let _ = label.write_char(ch.to_ascii_uppercase());
            }
            let _ = write!(label, " {}:{}:{}", gm.as_str(), gs.as_str(), gc.as_str());
            let [sx, sy, _sw, _sh] = project_rect(
                VirtualRect { x0: 781.0, y0: 112.0, x1: 781.0, y1: 126.0 },
                AnchorEdge::Right,
                vw,
                vh,
            );
            let shadow_col = if world.ghost_is_server_record {
                [1.0, 0.90, 0.36, 0.96]
            } else {
                [0.46, 0.94, 1.0, 0.96]
            };
            draw_hd_text_right(
                q,
                tex.hd.ui_font,
                sx,
                sy,
                (11.5 * scale).max(11.0),
                label.as_str(),
                shadow_col,
            );
        }
    }

    // 2) Translucent 3D-Perspective Heading-Rotated Minimap (`stage_window.bml`: `576 209 768 401`)
    //    Matches `0x74a126..0x74b430`: translucent tinted frame, player-heading-rotated track map
    //    tilted into 3D perspective (foreshortened top edge, wider bottom edge), player chevron at
    //    lower-center pointing straight up, and rival dots projected through the exact same view!
    if let Some(mm_w) = hud.widget("minimap") {
        let [mx, my, mw, mh] = project_rect(mm_w.rect, AnchorEdge::Right, vw, vh);

        if let Some(params) = world.track.minimap_params {
            let world_to_uv = |wx: f32, wy: f32| -> (f32, f32) {
                let u = 0.5 + (wx - params[0]) * params[2] / 256.0;
                let v = 0.5 - (wy - params[1]) * params[2] / 256.0;
                (u, v)
            };
            let (pu, pv) = world_to_uv(player_sum.pos.x, player_sum.pos.y);

            // Unit heading vector in minimap UV space (`+u = +world_x`, `+v = -world_y`).
            let fwd_xy = glam::Vec2::new(player_sum.forward.x, -player_sum.forward.y);
            let fwd_uv = if fwd_xy.length_squared() > 1e-4 {
                fwd_xy.normalize()
            } else {
                glam::Vec2::new(0.0, -1.0)
            };
            // Right vector perpendicular to `fwd_uv` in UV screen space (x right, y down).
            let right_uv = glam::Vec2::new(-fwd_uv.y, fwd_uv.x);

            // Local radar coordinates `(lx, ly)` relative to player:
            //   `lx in [-1, +1]` (left..right), `ly in [-0.35, +1.35]` (behind..far ahead).
            // 3D perspective projection maps `(lx, ly)` -> screen `(sx, sy)` inside `[mx..mx+mw, my..my+mh]`:
            //   far ahead (`ly = +1.35`) foreshortens horizontally to `~62%` width at top of radar!
            let radar_span_uv = 0.34f32;
            let local_to_screen = |lx: f32, ly: f32| -> (f32, f32) {
                let t_ahead = ((ly + 0.35) / 1.70).clamp(-0.15, 1.15);
                let persp_w = 1.0 - 0.38 * t_ahead;
                let persp_y = 1.0 - (t_ahead / (1.0 + 0.32 * (1.0 - t_ahead)));
                let sx = mx + mw * (0.5 + 0.46 * lx * persp_w);
                let sy = my + mh * (0.08 + 0.86 * persp_y);
                (sx, sy)
            };

            // Subtle translucent trapezoid backing matching the exact 3D tilted minimap silhouette!
            let (tlx, tly) = local_to_screen(-1.04, 1.38);
            let (trx, try_) = local_to_screen(1.04, 1.38);
            let (brx, bry) = local_to_screen(1.04, -0.38);
            let (blx, bly) = local_to_screen(-1.04, -0.38);
            let uvs_unit = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            q.push(UiQuad::quad_4(
                tex.white.id,
                [[tlx, tly], [trx, try_], [brx, bry], [blx, bly]],
                uvs_unit,
                [0.03, 0.08, 0.16, 0.18],
            ));

            if let Some(mm_tex) = tex.minimap {
                // Subdivided 8x8 perspective-projected heading-rotated minimap mesh!
                const N: usize = 8;
                for iy in 0..N {
                    let ly0 = -0.35 + 1.70 * (iy as f32 / N as f32);
                    let ly1 = -0.35 + 1.70 * ((iy + 1) as f32 / N as f32);
                    for ix in 0..N {
                        let lx0 = -1.0 + 2.0 * (ix as f32 / N as f32);
                        let lx1 = -1.0 + 2.0 * ((ix + 1) as f32 / N as f32);

                        let pts_local = [(lx0, ly1), (lx1, ly1), (lx1, ly0), (lx0, ly0)];
                        let mut corners = [[0.0f32; 2]; 4];
                        let mut uvs = [[0.0f32; 2]; 4];
                        let mut any_in_bounds = false;
                        for k in 0..4 {
                            let (lx, ly) = pts_local[k];
                            let (sx, sy) = local_to_screen(lx, ly);
                            corners[k] = [sx, sy];
                            let u = pu + (right_uv.x * lx + fwd_uv.x * ly) * radar_span_uv;
                            let v = pv + (right_uv.y * lx + fwd_uv.y * ly) * radar_span_uv;
                            uvs[k] = [u, v];
                            if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                                any_in_bounds = true;
                            }
                        }
                        if any_in_bounds {
                            let row_t = iy as f32 / N as f32;
                            let alpha = (0.72 - 0.22 * row_t).clamp(0.36, 0.74);
                            q.push(UiQuad::quad_4(mm_tex.id, corners, uvs, [0.94, 0.98, 1.0, alpha]));
                        }
                    }
                }
            }

            // Project AI racers through the exact same heading-rotated 3D perspective radar!
            for r in summaries.iter().skip(1) {
                let (ru, rv) = world_to_uv(r.pos.x, r.pos.y);
                let du = ru - pu;
                let dv = rv - pv;
                let lx = (du * right_uv.x + dv * right_uv.y) / radar_span_uv;
                let ly = (du * fwd_uv.x + dv * fwd_uv.y) / radar_span_uv;
                if lx.abs() <= 1.08 && (-0.42..=1.42).contains(&ly) {
                    let (px, py) = local_to_screen(lx.clamp(-0.98, 0.98), ly.clamp(-0.32, 1.32));
                    let s = 4.2 * scale;
                    q.push(UiQuad::rect(
                        px - s - 1.2,
                        py - s - 1.2,
                        2.0 * s + 2.4,
                        2.0 * s + 2.4,
                        [0.05, 0.05, 0.08, 0.92],
                    ));
                    q.push(UiQuad::rect(
                        px - s,
                        py - s,
                        2.0 * s,
                        2.0 * s,
                        [1.0, 0.42, 0.16, 1.0],
                    ));
                }
            }

            // Player directional chevron anchored at `(lx = 0, ly = 0)` pointing straight up!
            let (px, py) = local_to_screen(0.0, 0.0);
            let s = 7.2 * scale;
            let white_id = tex.white.id;
            let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            // Dark outline chevron
            q.push(UiQuad::quad_4(
                white_id,
                [
                    [px, py - s * 1.35],
                    [px + s * 1.05, py + s * 0.95],
                    [px, py + s * 0.42],
                    [px - s * 1.05, py + s * 0.95],
                ],
                uvs,
                [0.04, 0.08, 0.06, 0.96],
            ));
            // Luminous green-gold player arrow
            q.push(UiQuad::quad_4(
                white_id,
                [
                    [px, py - s * 1.05],
                    [px + s * 0.78, py + s * 0.72],
                    [px, py + s * 0.24],
                    [px - s * 0.78, py + s * 0.72],
                ],
                uvs,
                [0.24, 1.0, 0.40, 1.0],
            ));
        } else if let Some(mm_tex) = tex.minimap {
            q.push(UiQuad::sprite(
                mm_tex.id,
                mx,
                my,
                mw,
                mh,
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 0.78],
            ));
        }
    }

    // 3) Bottom-right Speedometer — authentic per-kart engine cluster (`Classic` EN/CN, `Cotton`,
    //    `Bike`, `Pylon`, `Angel`), all Nano Banana HD remastered + 4x Retina SDF needles/digits/N2O arcs!
    if let Some(t2) = tex.aw_02 {
        let bar_s = (vh / 1080.0).clamp(0.72, 1.15);
        let bar_h = 34.0 * bar_s;
        let white = [1.0, 1.0, 1.0, 1.0];
        let fx = tex.hd.tacho_fx;
        let kmh_i = (player_sum.speed_kmh.round() as i32).clamp(0, 999);
        let mut kmh_s = StackStr::<8>::new();
        let _ = write!(kmh_s, "{kmh_i}");
        let mut lucci_s = StackStr::<12>::new();
        let _ = write!(lucci_s, "{}", player_lucci.min(999_999_999));

        let special_body = match player_tacho {
            TachometerKind::Cotton => tex.tacho_cotton,
            TachometerKind::Bike => tex.tacho_bike,
            TachometerKind::Pylon => tex.tacho_pylon,
            TachometerKind::Angel => tex.tacho_angel,
            TachometerKind::Classic => None,
        };

        if let Some(body_tex) = special_body {
            struct SpecialSpec {
                rect: VirtualRect,
                pivot: [f32; 2],
                tip_r: f32,
                min_deg: f32,
                max_deg: f32,
                max_val: f32,
                needle_col: [f32; 4],
                jewel_r: f32,
                jewel_col: [f32; 4],
                n2o_center: [f32; 2],
                n2o_r_in: f32,
                n2o_r_out: f32,
                n2o_start_deg: f32,
                n2o_end_deg: f32,
                n2o_badge_center: [f32; 2],
                n2o_badge_size: [f32; 2],
                n2o_col: [f32; 4],
                boxy: bool,
                heart_zero: bool,
                kmh_box: [f32; 4],
                kmh_digit_sz: [f32; 2],
                kmh_col: [f32; 4],
                kmh_boost_col: [f32; 4],
                kmh_core: Option<[f32; 4]>,
                lucci_box: [f32; 4],
            }

            let spec = match player_tacho {
                TachometerKind::Cotton => SpecialSpec {
                    rect: VirtualRect { x0: 544.0, y0: 424.0, x1: 793.0, y1: 584.0 },
                    pivot: [79.5, 79.0],
                    tip_r: 54.0,
                    min_deg: -90.0,
                    max_deg: 180.0,
                    max_val: 375.0,
                    needle_col: [1.0, 0.20, 0.10, 1.0],
                    jewel_r: 10.0,
                    jewel_col: [1.0, 0.16, 0.12, 1.0],
                    n2o_center: [190.0, 35.0],
                    n2o_r_in: 19.3,
                    n2o_r_out: 24.7,
                    n2o_start_deg: 126.5,
                    n2o_end_deg: -115.5,
                    n2o_badge_center: [185.0, 35.0],
                    n2o_badge_size: [36.0, 13.5],
                    n2o_col: [0.34, 1.0, 0.20, 1.0],
                    boxy: false,
                    heart_zero: false,
                    kmh_box: [142.0, 91.0, 204.0, 123.0],
                    kmh_digit_sz: [20.5, 32.0],
                    kmh_col: [0.32, 1.0, 0.18, 1.0],
                    kmh_boost_col: [0.68, 1.0, 0.36, 1.0],
                    kmh_core: Some([0.82, 1.0, 0.72, 0.55]),
                    lucci_box: [150.0, 141.0, 244.0, 156.0],
                },
                TachometerKind::Bike => SpecialSpec {
                    rect: VirtualRect { x0: 553.0, y0: 412.0, x1: 793.0, y1: 584.0 },
                    pivot: [136.0, 66.0],
                    tip_r: 49.0,
                    min_deg: -15.0,
                    max_deg: 195.0,
                    max_val: 375.0,
                    needle_col: [1.0, 0.20, 0.10, 1.0],
                    jewel_r: 8.4,
                    jewel_col: [1.0, 0.16, 0.12, 1.0],
                    n2o_center: [32.2, 98.2],
                    n2o_r_in: 17.8,
                    n2o_r_out: 21.5,
                    n2o_start_deg: 115.5,
                    n2o_end_deg: -132.5,
                    n2o_badge_center: [27.5, 98.2],
                    n2o_badge_size: [30.0, 11.5],
                    n2o_col: [0.22, 0.84, 1.0, 1.0],
                    boxy: true,
                    heart_zero: false,
                    kmh_box: [103.0, 88.0, 169.0, 109.0],
                    kmh_digit_sz: [21.5, 21.0],
                    kmh_col: [0.18, 0.74, 1.0, 1.0],
                    kmh_boost_col: [0.52, 0.94, 1.0, 1.0],
                    kmh_core: Some([0.84, 0.97, 1.0, 0.82]),
                    lucci_box: [111.0, 140.0, 208.0, 155.0],
                },
                TachometerKind::Pylon => SpecialSpec {
                    rect: VirtualRect { x0: 508.0, y0: 413.0, x1: 793.0, y1: 584.0 },
                    pivot: [210.2, 68.2],
                    tip_r: 55.0,
                    min_deg: -70.0,
                    max_deg: 150.0,
                    max_val: 360.0,
                    needle_col: [1.0, 0.20, 0.08, 1.0],
                    jewel_r: 4.8,
                    jewel_col: [0.92, 0.18, 0.12, 1.0],
                    n2o_center: [99.5, 99.5],
                    n2o_r_in: 19.3,
                    n2o_r_out: 24.7,
                    n2o_start_deg: 125.0,
                    n2o_end_deg: -115.0,
                    n2o_badge_center: [93.0, 99.5],
                    n2o_badge_size: [36.0, 13.5],
                    n2o_col: [1.0, 0.50, 0.08, 1.0],
                    boxy: false,
                    heart_zero: false,
                    kmh_box: [204.0, 75.0, 265.0, 102.0],
                    kmh_digit_sz: [19.5, 27.0],
                    kmh_col: [1.0, 0.48, 0.08, 1.0],
                    kmh_boost_col: [1.0, 0.80, 0.24, 1.0],
                    kmh_core: Some([1.0, 0.90, 0.55, 0.68]),
                    lucci_box: [183.0, 145.0, 270.0, 160.0],
                },
                TachometerKind::Angel | TachometerKind::Classic => SpecialSpec {
                    rect: VirtualRect { x0: 550.0, y0: 407.0, x1: 793.0, y1: 584.0 },
                    pivot: [136.0, 66.0],
                    tip_r: 49.0,
                    min_deg: -15.0,
                    max_deg: 195.0,
                    max_val: 375.0,
                    needle_col: [1.0, 0.20, 0.64, 1.0],
                    jewel_r: 8.0,
                    jewel_col: [1.0, 0.22, 0.68, 1.0],
                    n2o_center: [33.8, 97.8],
                    n2o_r_in: 18.2,
                    n2o_r_out: 21.5,
                    n2o_start_deg: 115.5,
                    n2o_end_deg: -132.5,
                    n2o_badge_center: [29.0, 97.8],
                    n2o_badge_size: [30.0, 11.5],
                    n2o_col: [1.0, 0.34, 0.74, 1.0],
                    boxy: true,
                    heart_zero: true,
                    kmh_box: [103.0, 88.0, 169.0, 109.0],
                    kmh_digit_sz: [21.5, 21.0],
                    kmh_col: [1.0, 0.28, 0.72, 1.0],
                    kmh_boost_col: [1.0, 0.62, 0.86, 1.0],
                    kmh_core: Some([1.0, 0.88, 0.96, 0.85]),
                    lucci_box: [111.0, 140.0, 208.0, 155.0],
                },
            };

            let [dx, dy_raw, dw, dh] = project_rect(spec.rect, AnchorEdge::Right, vw, vh);
            let lift = (dy_raw + dh - (vh - bar_h - 4.0 * scale)).max(0.0);
            let dy = dy_raw - lift;

            // 1) Remastered Nano Banana cluster cowl & dial markings
            q.push(UiQuad::sprite(body_tex.id, dx, dy, dw, dh, [0.0, 0.0, 1.0, 1.0], white));

            // 2) Live circular N2O C-arc segmented gauge + glowing N2O badge
            let is_team_boost = matches!(player_sum.boost_kind, BoostKind::Team)
                || (world.config.mode.is_team_mode()
                    && player_sum
                        .n2o_slots
                        .iter()
                        .any(|s| matches!(s, N2oSlotKind::Team)));
            let n2o_fill = if player_sum.is_boosting {
                1.0
            } else if world.config.mode.is_item_mode() {
                (player_sum.speed_kmh / 300.0).clamp(0.0, 1.0)
            } else {
                (player_sum.drift_gauge + player_sum.drift_gauge_pending).clamp(0.0, 1.0)
            };
            draw_tacho_n2o_arc(
                q,
                tex.white.id,
                dx + spec.n2o_center[0] * scale,
                dy + spec.n2o_center[1] * scale,
                spec.n2o_r_in * scale,
                spec.n2o_r_out * scale,
                spec.n2o_start_deg,
                spec.n2o_end_deg,
                n2o_fill,
                is_team_boost && player_sum.is_boosting,
                player_sum.is_boosting,
                world.elapsed_race_ms() as f32 * 0.001,
            );

            // `N2O` off/on neon badge inside circular sub-dial
            let n2o_lit = player_sum.is_boosting || player_sum.n2o_charges > 0;
            let bcx = dx + spec.n2o_badge_center[0] * scale;
            let bcy = dy + spec.n2o_badge_center[1] * scale;
            let bw = spec.n2o_badge_size[0] * scale;
            let bh = spec.n2o_badge_size[1] * scale;
            let badge_col = if player_sum.is_boosting && is_team_boost {
                [0.34, 0.90, 1.0, 1.0]
            } else {
                spec.n2o_col
            };
            if player_sum.is_boosting {
                let glow_sz = bw * 1.45;
                q.push(UiQuad::sprite(
                    fx.id,
                    bcx - glow_sz * 0.5,
                    bcy - glow_sz * 0.5,
                    glow_sz,
                    glow_sz,
                    fx.uv_px(112.0, 264.0, 208.0, 360.0),
                    [badge_col[0], badge_col[1], badge_col[2], 0.42],
                ));
            }
            let (bx0, bx1) = if spec.boxy { (152.0, 296.0) } else { (0.0, 144.0) };
            let (by0, by1) = if n2o_lit { (216.0, 254.0) } else { (176.0, 214.0) };
            q.push(UiQuad::sprite(
                fx.id,
                bcx - bw * 0.5,
                bcy - bh * 0.5,
                bw,
                bh,
                fx.uv_px(bx0, by0, bx1, by1),
                badge_col,
            ));

            // 3) Rotating 4x Retina needle + glossy 3D center jewel cap
            let angle_deg = if player_tacho == TachometerKind::Cotton {
                // `tacho_cotton.png` compresses `0..150` into the lower-left 90° (`-90°..0°`)
                // and spaces `150..350` evenly across `0°..+174°` (`250` at 12 o'clock = `+90°`!).
                let v = player_sum.speed_kmh.clamp(0.0, spec.max_val);
                if v <= 150.0 {
                    -90.0 + (v / 150.0) * 90.0
                } else if v <= 250.0 {
                    ((v - 150.0) / 100.0) * 90.0
                } else if v <= 350.0 {
                    90.0 + ((v - 250.0) / 100.0) * 84.0
                } else {
                    174.0 + ((v - 350.0) / 25.0) * 6.0
                }
            } else {
                let t_spd = (player_sum.speed_kmh / spec.max_val).clamp(0.0, 1.0);
                spec.min_deg + t_spd * (spec.max_deg - spec.min_deg)
            };
            let angle_rad = angle_deg.to_radians();
            draw_tacho_needle_and_jewel(
                q,
                fx,
                dx + spec.pivot[0] * scale,
                dy + spec.pivot[1] * scale,
                spec.tip_r * scale,
                angle_rad,
                spec.needle_col,
                spec.jewel_r * scale,
                spec.jewel_col,
            );

            // 4) Themed neon digital speed readout
            let kmh_rect = [
                dx + spec.kmh_box[0] * scale,
                dy + spec.kmh_box[1] * scale,
                (spec.kmh_box[2] - spec.kmh_box[0]) * scale,
                (spec.kmh_box[3] - spec.kmh_box[1]) * scale,
            ];
            let spd_col = if player_sum.is_boosting {
                spec.kmh_boost_col
            } else {
                spec.kmh_col
            };
            draw_tacho_fx_digits(
                q,
                fx,
                kmh_rect,
                spec.kmh_digit_sz[0] * scale,
                spec.kmh_digit_sz[1] * scale,
                spec.boxy,
                spec.heart_zero,
                kmh_s.as_str(),
                spd_col,
                spec.kmh_core,
            );

            // 5) 10-slot Lucci readout aligned cleanly inside each cluster's trough
            let lucci_rect = [
                dx + spec.lucci_box[0] * scale,
                dy + spec.lucci_box[1] * scale,
                (spec.lucci_box[2] - spec.lucci_box[0]) * scale,
                (spec.lucci_box[3] - spec.lucci_box[1]) * scale,
            ];
            draw_atlas_digits(q, t2, lucci_rect, [10.0, 15.0], [345.0, 0.0], scale, lucci_s.as_str(), true, white);
        } else {
            // Classic speedometer (`aw_01`): Nano Banana HD remastered EN (`LUCCI`) or CN (`金币`)
            let dash_r = hud
                .widget("dashboard")
                .map(|w| w.rect)
                .unwrap_or(VirtualRect { x0: 571.0, y0: 409.0, x1: 796.0, y1: 584.0 });
            let [dx, dy_raw, dw, dh] = project_rect(dash_r, AnchorEdge::Right, vw, vh);
            let lift = (dy_raw + dh - (vh - bar_h - 4.0 * scale)).max(0.0);
            let dy = dy_raw - lift;

            let classic_hd = if zh {
                tex.tacho_classic_cn.or(tex.tacho_classic_en)
            } else {
                tex.tacho_classic_en
            };
            if let Some(hd_body) = classic_hd {
                q.push(UiQuad::sprite(hd_body.id, dx, dy, dw, dh, [0.0, 0.0, 1.0, 1.0], white));
            } else if let Some(t1) = tex.aw_01 {
                q.push(UiQuad::sprite(
                    t1.id,
                    dx,
                    dy,
                    dw,
                    dh,
                    t1.uv_px(0.0, 0.0, 225.0, 175.0),
                    white,
                ));
            }

            // Rotating 4x Retina red speedometer needle + glossy ruby center hub (`stage_window.bml`:
            // `hand` pivot = `(580+70.5, 498+8.0)` = `(650.5, 506.0)`, `minDeg=-90, maxDeg=180, maxVal=360`)
            let hand_w = hud.widget("hand");
            let hand_r = hand_w
                .map(|w| w.rect)
                .unwrap_or(VirtualRect { x0: 580.0, y0: 498.0, x1: 652.0, y1: 514.0 });
            let [hx, hy_raw, _hw, _hh] = project_rect(hand_r, AnchorEdge::Right, vw, vh);
            let axis = hand_w.map(|w| w.axis).unwrap_or([70.5, 8.0]);
            let min_deg = hand_w.map(|w| w.min_degree).unwrap_or(-90.0);
            let max_deg = hand_w.map(|w| w.max_degree).unwrap_or(180.0);
            let min_val = hand_w.map(|w| w.min_value).unwrap_or(0.0);
            let max_val = hand_w.map(|w| w.max_value).unwrap_or(360.0);
            let t_spd = ((player_sum.speed_kmh - min_val) / (max_val - min_val).max(1.0)).clamp(0.0, 1.0);
            let angle_rad = (min_deg + t_spd * (max_deg - min_deg)).to_radians();
            draw_tacho_needle_and_jewel(
                q,
                fx,
                hx + axis[0] * scale,
                hy_raw - lift + axis[1] * scale,
                67.5 * scale,
                angle_rad,
                [1.0, 0.22, 0.10, 1.0],
                12.2 * scale,
                [0.98, 0.16, 0.12, 1.0],
            );

            // Nano Banana HD `km/h` orange-gold badge cleanly to the left of the LCD window
            let [ux, uy_raw, uw, uh] = project_rect(
                VirtualRect { x0: 662.0, y0: 534.0, x1: 701.0, y1: 551.5 },
                AnchorEdge::Right,
                vw,
                vh,
            );
            if let Some(lbl) = if zh { tex.hud_labels_cn.or(tex.hud_labels_en) } else { tex.hud_labels_en } {
                q.push(UiQuad::sprite(
                    lbl.id,
                    ux,
                    uy_raw - lift,
                    uw,
                    uh,
                    lbl.uv_px(5.0, 2.0, 115.0, 52.0),
                    white,
                ));
            } else if let Some(t1) = tex.aw_01 {
                q.push(UiQuad::sprite(
                    t1.id,
                    ux,
                    uy_raw - lift,
                    uw,
                    uh,
                    t1.uv_px(119.0, 175.0, 158.0, 191.0),
                    white,
                ));
            }

            // Slanted 7-segment LCD digital speed (`stage_window.bml`: `kmh`, `aw_02` 29x38)
            let mut kmh_rect = project_rect(
                VirtualRect { x0: 707.0, y0: 514.0, x1: 794.0, y1: 552.0 },
                AnchorEdge::Right,
                vw,
                vh,
            );
            kmh_rect[1] -= lift;
            let spd_tint = if player_sum.is_boosting {
                [1.0, 0.90, 0.45, 1.0]
            } else {
                white
            };
            draw_atlas_digits(q, t2, kmh_rect, [29.0, 38.0], [0.0, 0.0], scale, kmh_s.as_str(), true, spd_tint);

            // Classic 10-slot Lucci readout (`stage_window.bml`: `LucciNum`, `aw_02` 10x15 at 345,0)
            let mut lucci_rect = project_rect(
                VirtualRect { x0: 705.0, y0: 562.0, x1: 794.0, y1: 577.0 },
                AnchorEdge::Right,
                vw,
                vh,
            );
            lucci_rect[1] -= lift;
            draw_atlas_digits(q, t2, lucci_rect, [10.0, 15.0], [345.0, 0.0], scale, lucci_s.as_str(), true, white);
        }
    }

    // 4) Authentic Top-Left N2O / Item Slots (`0x8198c0`: `x = 24 + i*62, y = 12` on 800x600) +
    //    sleek Drift Boost Charge Gauge right underneath, plus Rank Badge cleanly to the right!
    let slot_x0 = 24.0 * scale;
    let slot_y = 14.0 * scale;
    let slot_sz = 54.0 * scale;
    let slot_gap = 8.0 * scale;
    let draw_slot_box = |q: &mut Vec<UiQuad>, sx: f32, sy: f32, sz: f32, active: bool| {
        let rim = if active {
            [0.34, 0.84, 1.0, 0.96]
        } else {
            [0.26, 0.48, 0.74, 0.72]
        };
        q.push(UiQuad::rect(sx - 2.0, sy - 2.0, sz + 4.0, sz + 4.0, rim));
        q.push(UiQuad::rect(sx, sy, sz, sz, [0.05, 0.11, 0.22, 0.76]));
        q.push(UiQuad::rect(sx + 3.0, sy + 3.0, sz - 6.0, 5.0, [0.40, 0.80, 1.0, 0.28]));
    };

    let slot_count = if world.config.mode.is_item_mode() {
        2usize
    } else {
        world.player.max_n2o_stock.max(2) as usize
    };
    if world.config.mode.is_item_mode() {
        let zh_slots = crate::ui_i18n::hud_lang_zh();
        let mut any_item = false;
        for s_idx in 0..2 {
            let sx = slot_x0 + s_idx as f32 * (slot_sz + slot_gap);
            let occupied = player_sum.slots[s_idx].is_some();
            any_item |= occupied;
            if s_idx == 0 && occupied {
                // Active fire slot (`CTRL`) gets a warm golden-cyan border highlight.
                q.push(UiQuad::rect(
                    sx - 2.5,
                    slot_y - 2.5,
                    slot_sz + 5.0,
                    slot_sz + 5.0,
                    [1.0, 0.86, 0.28, 0.98],
                ));
                q.push(UiQuad::rect(sx, slot_y, slot_sz, slot_sz, [0.06, 0.14, 0.28, 0.84]));
                q.push(UiQuad::rect(
                    sx + 3.0,
                    slot_y + 3.0,
                    slot_sz - 6.0,
                    5.0,
                    [1.0, 0.92, 0.45, 0.40],
                ));
            } else {
                draw_slot_box(q, sx, slot_y, slot_sz, occupied);
            }
            if let Some(kind) = player_sum.slots[s_idx] {
                if let Some(&icon) = tex.item_icons.get(&kind) {
                    let pad = 7.0 * scale;
                    q.push(UiQuad::sprite(
                        icon.id,
                        sx + pad,
                        slot_y + pad,
                        slot_sz - pad * 2.0,
                        slot_sz - pad * 2.0,
                        [0.0, 0.0, 1.0, 1.0],
                        [1.0, 1.0, 1.0, 1.0],
                    ));
                }
            }
        }
        // Subtle compact key hint directly beneath the two item slots (always shown while
        // holding items or during the opening 12 s of a race).
        if any_item || world.now_ms < 12_000 {
            let hint_txt = if zh_slots {
                "CTRL 使用 · ALT 换位"
            } else {
                "CTRL USE · ALT SWAP"
            };
            let fh = 11.0 * scale;
            let tw = measure_hd_text_for(tex.hd.ui_font, fh, hint_txt);
            let hy = slot_y + slot_sz + 3.5 * scale;
            q.push(UiQuad::rect(
                slot_x0 - 2.0 * scale,
                hy - 1.5 * scale,
                tw + 8.0 * scale,
                fh + 3.0 * scale,
                [0.03, 0.08, 0.18, 0.68],
            ));
            draw_hd_text(
                q,
                tex.hd.ui_font,
                slot_x0 + 2.0 * scale,
                hy,
                fh,
                hint_txt,
                if any_item {
                    [1.0, 0.94, 0.62, 0.96]
                } else {
                    [0.74, 0.88, 1.0, 0.82]
                },
            );
        }
    } else {
        for s_idx in 0..slot_count {
            let sx = slot_x0 + s_idx as f32 * (slot_sz + slot_gap);
            let filled = (s_idx as u8) < player_sum.n2o_charges;
            let is_team_n2o = filled
                && player_sum.n2o_slots.get(s_idx).copied() == Some(N2oSlotKind::Team);
            // Authentic original KartRider Speed/Team slot box: standard slot frame always;
            // Blue Team Booster (`item14.png`, `0x0e`) renders its own native blue N2O icon inside!
            draw_slot_box(q, sx, slot_y, slot_sz, filled);
            if filled {
                let icon_opt = if is_team_n2o {
                    tex.team_booster_icon
                        .or_else(|| tex.item_icons.get(&ItemKind::Booster).copied())
                } else {
                    tex.item_icons.get(&ItemKind::Booster).copied()
                };
                if let Some(icon) = icon_opt {
                    let pad = 6.0 * scale;
                    q.push(UiQuad::sprite(
                        icon.id,
                        sx + pad,
                        slot_y + pad,
                        slot_sz - pad * 2.0,
                        slot_sz - pad * 2.0,
                        [0.0, 0.0, 1.0, 1.0],
                        [1.0, 1.0, 1.0, 1.0],
                    ));
                }
            }
        }

        // Classic KartRider Bottom-Center Nitro Gauge — uses the 4× edge-sharpened original
        // `부스터 게이지_1.png` (white-rimmed bar + red N2O label), `부스터 게이지_2.png`
        // (yellow -> orange -> red flame fill), and `부스터아이콘.png` (right N2O endcap).
        // ALWAYS displays real committed + pending drift progress (never hidden during boost!).
        let bar_s = (vh / 1080.0).clamp(0.72, 1.15);
        let hint_bar_h = 34.0 * bar_s;
        let max_g = world.player.spec.drift_max_gauge.max(1.0);
        let raw_fill = if player_sum.drift_gauge.is_finite() {
            player_sum.drift_gauge / max_g
        } else {
            0.0
        };
        let fill = raw_fill.clamp(0.0, 1.0);
        let raw_pend = if player_sum.drift_gauge_pending.is_finite() {
            player_sum.drift_gauge_pending / max_g
        } else {
            0.0
        };
        let pend = raw_pend.clamp(0.0, (1.0 - fill).max(0.0));

        // Original `부스터 게이지_1.png` is `256×64` (visible bar `38..226, 16..32`, `N2O` `20..66, 36..55`).
        // Scale to `1.15 * scale` (~294 virtual px wide) centered horizontally just above hint bar.
        let gs = 1.15 * scale;
        let frame_w = 256.0 * gs;
        let frame_h = 64.0 * gs;
        let icon_sz = 38.0 * gs;
        // Total visible span: `x = 20..226` (206 px) + right icon (`38 px`) -> center around screen midpoint.
        let total_vis_w = (226.0 - 20.0) * gs + icon_sz * 0.85;
        let origin_x = (vw - total_vis_w) * 0.5 - 20.0 * gs;
        let origin_y = (vh - hint_bar_h - 62.0 * gs).min(vh - hint_bar_h - frame_h * 0.92);

        // Inner fill cavity inside `부스터 게이지_1.png`: `x = 40..224`, `y = 18..30`
        let cav_x = origin_x + 40.0 * gs;
        let cav_y = origin_y + 18.0 * gs;
        let cav_w = 184.0 * gs;
        let cav_h = 12.0 * gs;

        // 1) High-contrast translucent cavity backing + original white-rimmed frame & red `N2O` emblem
        //    so the bar stays crisp even over bright snow/sand/sky tracks on both WebGPU and WebGL2.
        q.push(UiQuad::rect(
            cav_x - 1.0,
            cav_y - 1.0,
            cav_w + 2.0,
            cav_h + 2.0,
            [0.05, 0.09, 0.16, 0.56],
        ));
        if let Some(nf) = tex.nitro_frame {
            q.push(UiQuad::sprite(
                nf.id,
                origin_x,
                origin_y,
                frame_w,
                frame_h,
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 1.0],
            ));
        } else {
            q.push(UiQuad::rect(cav_x - 2.0, cav_y - 2.0, cav_w + 4.0, cav_h + 4.0, [1.0, 1.0, 1.0, 0.92]));
            q.push(UiQuad::rect(cav_x, cav_y, cav_w, cav_h, [0.18, 0.22, 0.28, 0.78]));
        }

        // 2) Committed N2O fill using original `부스터 게이지_2.png` (yellow -> orange -> red)
        if fill > 0.002 {
            let bw = cav_w * fill;
            if let Some(nfill) = tex.nitro_fill {
                q.push(UiQuad::sprite(
                    nfill.id,
                    cav_x,
                    cav_y,
                    bw,
                    cav_h,
                    [0.0, 0.0, fill, 12.0 / 16.0],
                    [1.0, 1.0, 1.0, 1.0],
                ));
            } else {
                q.push(UiQuad::rect(cav_x, cav_y, bw, cav_h, [1.0, 0.58, 0.06, 1.0]));
            }
        }
        // 3) Live unbanked drift charge extension (bright luminous gold-amber so players see live gain)
        if pend > 0.002 {
            let px = cav_x + cav_w * fill;
            let pw = cav_w * pend;
            if let Some(nfill) = tex.nitro_fill {
                q.push(UiQuad::sprite(
                    nfill.id,
                    px,
                    cav_y,
                    pw,
                    cav_h,
                    [fill, 0.0, (fill + pend).min(1.0), 12.0 / 16.0],
                    [1.0, 0.95, 0.65, 0.92],
                ));
            } else {
                q.push(UiQuad::rect(px, cav_y, pw, cav_h, [1.0, 0.86, 0.28, 0.95]));
            }
        }

        // 4) Original square N2O icon endcap (`팀부스터아이콘.png` in SpeedTeam / `부스터아이콘.png` in SpeedSolo)
        let is_team_speed = world.config.mode == GameMode::SpeedTeam;
        let has_team_n2o = (0..player_sum.n2o_charges as usize)
            .any(|i| player_sum.n2o_slots.get(i).copied() == Some(N2oSlotKind::Team));
        let is_team_boost_active =
            player_sum.is_boosting && world.player.boost_kind == BoostKind::Team;
        let team_flash_active = is_team_speed
            && world.team_booster_flash_ms[world.config.player_team.index()] > 0;
        let show_blue_endcap =
            is_team_speed && (is_team_boost_active || has_team_n2o || team_flash_active);
        let ix = origin_x + 224.0 * gs;
        let iy = cav_y + (cav_h - icon_sz) * 0.5;
        if let Some(tni) = tex.team_nitro_icon.filter(|_| is_team_speed) {
            // `팀부스터아이콘.png` (`128×256`): 2 cols × 4 rows of `64×64` tiles
            // Col 0 (`0..64`): row 0 gray, row 1 dark off, row 2 bright red, row 3 normal red
            // Col 1 (`64..128`): row 2 bright blue Team N2O, row 3 normal blue Team N2O
            let (px0, py0) = if show_blue_endcap {
                let row = if is_team_boost_active || team_flash_active {
                    if (world.now_ms / 120) % 2 == 0 { 2 } else { 3 }
                } else {
                    3
                };
                (64.0, (row * 64) as f32)
            } else {
                let row = if player_sum.is_boosting {
                    if (world.now_ms / 120) % 2 == 0 { 2 } else { 3 }
                } else if player_sum.n2o_charges > 0 {
                    3
                } else if fill + pend > 0.01 {
                    0
                } else {
                    1
                };
                (0.0, (row * 64) as f32)
            };
            q.push(UiQuad::sprite(
                tni.id,
                ix,
                iy,
                icon_sz,
                icon_sz,
                tni.uv_px(px0, py0, px0 + 64.0, py0 + 64.0),
                [1.0, 1.0, 1.0, 1.0],
            ));
        } else if let Some(ni) = tex.nitro_icon {
            let icon_row = if player_sum.is_boosting {
                if (world.now_ms / 120) % 2 == 0 { 2 } else { 3 }
            } else if player_sum.n2o_charges > 0 {
                3
            } else if fill + pend > 0.01 {
                0
            } else {
                1
            };
            let py0 = (icon_row * 64) as f32;
            q.push(UiQuad::sprite(
                ni.id,
                ix,
                iy,
                icon_sz,
                icon_sz,
                ni.uv_px(0.0, py0, 64.0, py0 + 64.0),
                [1.0, 1.0, 1.0, 1.0],
            ));
        }

        // 4b) Shared `SpeedTeam` Blue Team Booster Gauge (`TEAM N2O`, `0x80656f..0x807489`)!
        let mut mini_prompt_y = cav_y - 20.0 * scale;
        if world.config.mode == GameMode::SpeedTeam {
            let ti = world.config.player_team.index();
            let t_fill = world.team_booster_gauge[ti].clamp(0.0, 1.0);
            let flash_ms = world.team_booster_flash_ms[ti];
            let tb_h = 10.0 * gs;
            let tb_y = cav_y - tb_h - 10.0 * gs;
            mini_prompt_y = tb_y - 22.0 * scale;

            let flash_pulse = flash_ms > 0 && ((world.now_ms / 90) % 2 == 0);
            let border_col = if flash_pulse {
                [0.85, 0.98, 1.0, 1.0]
            } else {
                [0.24, 0.78, 1.0, 0.95]
            };
            q.push(UiQuad::rect(
                cav_x - 2.0,
                tb_y - 2.0,
                cav_w + 4.0,
                tb_h + 4.0,
                border_col,
            ));
            q.push(UiQuad::rect(
                cav_x,
                tb_y,
                cav_w,
                tb_h,
                [0.04, 0.10, 0.22, 0.82],
            ));
            let vis_fill = if flash_ms > 0 { 1.0 } else { t_fill };
            if vis_fill > 0.002 {
                let fw = cav_w * vis_fill;
                if let Some(tfill) = tex.team_nitro_fill {
                    let tint = if flash_pulse {
                        [1.22, 1.22, 1.22, 1.0]
                    } else {
                        [1.0, 1.0, 1.0, 1.0]
                    };
                    q.push(UiQuad::sprite(
                        tfill.id,
                        cav_x,
                        tb_y,
                        fw,
                        tb_h,
                        [0.0, 0.54, vis_fill, 0.96],
                        tint,
                    ));
                } else {
                    let fill_col = if flash_pulse {
                        [0.52, 0.94, 1.0, 1.0]
                    } else {
                        [0.10, 0.62, 1.0, 0.98]
                    };
                    q.push(UiQuad::rect(cav_x, tb_y, fw, tb_h, fill_col));
                }
            }
            let lbl = "TEAM";
            let lh = 10.5 * gs;
            draw_hd_text_right(
                q,
                tex.hd.ui_font,
                cav_x - 6.0 * gs,
                tb_y - 0.5 * gs,
                lh,
                lbl,
                [0.44, 0.90, 1.0, 1.0],
            );
            if flash_ms > 0 {
                let msg = "BLUE TEAM BOOSTER UPGRADED!";
                let mh = 15.0 * scale;
                let mw = measure_hd_text_for(tex.hd.ui_font, mh, msg);
                q.push(UiQuad::rect(
                    (vw - mw) * 0.5 - 12.0 * scale,
                    tb_y - 28.0 * scale,
                    mw + 24.0 * scale,
                    22.0 * scale,
                    [0.04, 0.24, 0.56, 0.86],
                ));
                draw_hd_text(
                    q,
                    tex.hd.ui_font,
                    (vw - mw) * 0.5,
                    tb_y - 25.0 * scale,
                    mh,
                    msg,
                    [0.62, 0.96, 1.0, 1.0],
                );
            }
        }

        // Optional subtle mini-boost tap-Up prompt cleanly above the Nitro bar
        if player_sum.mini_boost_window_s > 0.0 {
            let tag = "TAP UP FOR MINI BOOST!";
            let th = 14.0 * scale;
            let tw = measure_hd_text_for(tex.hd.ui_font, th, tag);
            draw_hd_text(
                q,
                tex.hd.ui_font,
                (vw - tw) * 0.5,
                mini_prompt_y,
                th,
                tag,
                [1.0, 0.92, 0.34, 1.0],
            );
        }
    }

    // Top-left Rank Badge — 100% original KartRider `aw_02` `1st..8th` cartoon sprite upscaled 4×!
    if let Some(t2) = tex.aw_02 {
        let slots_right_x = slot_x0 + slot_count as f32 * (slot_sz + slot_gap) + 6.0 * scale;
        let rank_idx = (player_sum.rank.clamp(1, 8) - 1) as f32;
        let rw = 63.0 * scale;
        let rh = 49.0 * scale;
        let px0 = rank_idx * 63.0;
        let py0 = 38.0;
        q.push(UiQuad::sprite(
            t2.id,
            slots_right_x,
            slot_y + 2.0 * scale,
            rw,
            rh,
            t2.uv_px(px0, py0, px0 + 63.0, py0 + 49.0),
            [1.0, 1.0, 1.0, 1.0],
        ));
    }

    // 5) Left Leaderboard Panel: Rank + Name + Mini N2O Slots + KartRider Latency Bars / Disconnect X
    //    (zero heap allocs per frame, 3 batched draw calls total!)
    let n_rank = summaries.len();
    let mut order: [usize; 16] = [0; 16];
    let n_ord = n_rank.min(order.len());
    for (idx, dst) in order.iter_mut().take(n_ord).enumerate() {
        *dst = idx;
    }
    order[..n_ord].sort_by_key(|&i| summaries[i].rank);

    let lb_s = (vh / 1080.0).clamp(0.70, 2.0);
    let lb_x = 24.0 * scale;
    let is_item_mode = world.config.mode.is_item_mode();
    let lb_y0 = if is_item_mode { 92.0 * scale } else { 84.0 * scale };
    let lb_w = 326.0 * lb_s;
    let row_h = 28.0 * lb_s;
    let row_inner_h = 25.0 * lb_s;
    let n2o_slots = if is_item_mode {
        2usize
    } else {
        world.player.max_n2o_stock.clamp(2, 3) as usize
    };
    let nsz = 19.0 * lb_s;
    let ngap = 4.0 * lb_s;
    let sig_bar_w = 3.5 * lb_s;
    let sig_bar_gap = 2.0 * lb_s;
    let sig_w = 5.0 * sig_bar_w + 4.0 * sig_bar_gap;
    let ms_col_w = 46.0 * lb_s;
    let ms_right_x = lb_x + lb_w - 7.0 * lb_s;
    let sig_x0 = ms_right_x - ms_col_w - sig_w - 5.0 * lb_s;
    let n2o_total_w = n2o_slots as f32 * nsz + (n2o_slots.saturating_sub(1)) as f32 * ngap;
    let n2o_x0 = sig_x0 - n2o_total_w - 10.0 * lb_s;
    let has_booster_tex = tex.item_icons.contains_key(&ItemKind::Booster);

    let is_team_mode = world.config.mode.is_team_mode();
    if is_team_mode {
        // Top-Center Live Team Scoreboard Pill (`RED XX PT  VS  BLUE YY PT` in SpeedTeam;
        // `RED TEAM  |  1ST PLACE WINS  |  BLUE TEAM` in ItemTeam)!
        let scores = world.team_scores();
        let pill_w = 276.0 * scale;
        let pill_h = 34.0 * scale;
        let px = (vw - pill_w) * 0.5;
        let py = 48.0 * scale;
        let half_w = pill_w * 0.5;
        let red_hi = world.config.player_team == TeamId::Red;
        q.push(UiQuad::rect(
            px - 2.0,
            py - 2.0,
            pill_w + 4.0,
            pill_h + 4.0,
            [0.08, 0.12, 0.22, 0.88],
        ));
        q.push(UiQuad::rect(
            px,
            py,
            half_w - 1.0,
            pill_h,
            if red_hi {
                [0.78, 0.14, 0.18, 0.92]
            } else {
                [0.54, 0.12, 0.16, 0.82]
            },
        ));
        q.push(UiQuad::rect(
            px + half_w + 1.0,
            py,
            half_w - 1.0,
            pill_h,
            if !red_hi {
                [0.10, 0.44, 0.92, 0.92]
            } else {
                [0.10, 0.28, 0.64, 0.82]
            },
        ));
        // Gold top accent over the player's own team half
        let my_x = if red_hi { px } else { px + half_w + 1.0 };
        q.push(UiQuad::rect(
            my_x,
            py,
            half_w - 1.0,
            3.0 * scale,
            [1.0, 0.90, 0.30, 1.0],
        ));
        let mut red_txt = StackStr::<24>::new();
        let mut blue_txt = StackStr::<24>::new();
        if world.config.mode == GameMode::SpeedTeam {
            let _ = write!(red_txt, "RED  {} PT", scores[0]);
            let _ = write!(blue_txt, "BLUE  {} PT", scores[1]);
        } else {
            let lead = world.winning_team();
            let _ = write!(
                red_txt,
                "{}RED",
                if lead == TeamId::Red { "* " } else { "" }
            );
            let _ = write!(
                blue_txt,
                "{}BLUE",
                if lead == TeamId::Blue { "* " } else { "" }
            );
        }
        let fsz = 14.5 * scale;
        let rw = measure_hd_text_for(tex.hd.ui_font, fsz, red_txt.as_str());
        let bw = measure_hd_text_for(tex.hd.ui_font, fsz, blue_txt.as_str());
        draw_hd_text(
            q,
            tex.hd.ui_font,
            px + (half_w - rw) * 0.5,
            py + 9.0 * scale,
            fsz,
            red_txt.as_str(),
            [1.0, 1.0, 1.0, 1.0],
        );
        draw_hd_text(
            q,
            tex.hd.ui_font,
            px + half_w + (half_w - bw) * 0.5,
            py + 9.0 * scale,
            fsz,
            blue_txt.as_str(),
            [1.0, 1.0, 1.0, 1.0],
        );
    }

    if n_ord > 0 {
        let pad = 8.0 * lb_s;
        q.push(UiQuad::rect(
            lb_x - pad,
            lb_y0 - pad,
            lb_w + pad * 2.0,
            n_ord as f32 * row_h + pad * 2.0,
            [0.03, 0.06, 0.12, 0.56],
        ));

        // Pass 1 (all solid quads = 1 draw call): row backgrounds, N2O slot frames, latency bars / disconnect cross.
        let mut row_y = lb_y0;
        for &idx in &order[..n_ord] {
            let r = &summaries[idx];
            let row_bg = if r.disconnected {
                [0.14, 0.07, 0.09, 0.52]
            } else if is_team_mode {
                match (r.team, r.is_player) {
                    (TeamId::Red, true) => [0.68, 0.14, 0.18, 0.84],
                    (TeamId::Red, false) => [0.34, 0.09, 0.12, 0.58],
                    (TeamId::Blue, true) => [0.10, 0.42, 0.86, 0.84],
                    (TeamId::Blue, false) => [0.08, 0.18, 0.36, 0.58],
                }
            } else if r.is_player {
                [0.12, 0.42, 0.82, 0.76]
            } else {
                [0.08, 0.12, 0.20, 0.50]
            };
            q.push(UiQuad::rect(lb_x, row_y, lb_w, row_inner_h, row_bg));
            if is_team_mode {
                let stripe_col = if r.team == TeamId::Red {
                    [1.0, 0.24, 0.28, 1.0]
                } else {
                    [0.24, 0.68, 1.0, 1.0]
                };
                q.push(UiQuad::rect(lb_x, row_y, 4.0 * lb_s, row_inner_h, stripe_col));
            }

            // Mini N2O / Teammate Item slot frames
            let ny = row_y + (row_inner_h - nsz) * 0.5;
            let show_row_items =
                is_item_mode && (r.is_player || (is_team_mode && r.team == world.config.player_team));
            for s_idx in 0..n2o_slots {
                let sx = n2o_x0 + s_idx as f32 * (nsz + ngap);
                let filled = if is_item_mode {
                    !r.disconnected && show_row_items && r.slots.get(s_idx).copied().flatten().is_some()
                } else {
                    !r.disconnected && (s_idx as u8) < r.n2o_charges
                };
                let rim = if filled {
                    [0.34, 0.86, 1.0, 0.96]
                } else {
                    [0.24, 0.38, 0.56, 0.48]
                };
                let fill = if filled {
                    [0.04, 0.14, 0.30, 0.90]
                } else {
                    [0.04, 0.08, 0.16, 0.56]
                };
                let b = 1.2 * lb_s;
                q.push(UiQuad::rect(sx - b, ny - b, nsz + b * 2.0, nsz + b * 2.0, rim));
                q.push(UiQuad::rect(sx, ny, nsz, nsz, fill));
                if filled {
                    q.push(UiQuad::rect(
                        sx + 1.5 * lb_s,
                        ny + 1.5 * lb_s,
                        nsz - 3.0 * lb_s,
                        2.5 * lb_s,
                        [0.45, 0.86, 1.0, 0.34],
                    ));
                    if !is_item_mode && !has_booster_tex {
                        let ip = 3.5 * lb_s;
                        q.push(UiQuad::rect(
                            sx + ip,
                            ny + ip,
                            nsz - ip * 2.0,
                            nsz - ip * 2.0,
                            [0.22, 0.78, 1.0, 0.96],
                        ));
                    }
                }
            }

            // KartRider latency vertical bars OR disconnected red cross (`X`)
            draw_latency_badge(
                q,
                sig_x0,
                row_y,
                sig_w,
                row_inner_h,
                lb_s,
                classify_latency_badge(r.ping_ms, r.disconnected),
            );

            row_y += row_h;
        }

        // Pass 2 (mini item sprites in Item Mode, or N2O booster sprites in Speed Mode)
        if is_item_mode {
            let mut row_y = lb_y0;
            let ipad = 2.0 * lb_s;
            let isz = nsz - ipad * 2.0;
            for &idx in &order[..n_ord] {
                let r = &summaries[idx];
                let show_row_items =
                    r.is_player || (is_team_mode && r.team == world.config.player_team);
                if !r.disconnected && show_row_items {
                    let ny = row_y + (row_inner_h - nsz) * 0.5;
                    for s_idx in 0..n2o_slots.min(2) {
                        if let Some(kind) = r.slots[s_idx] {
                            if let Some(&icon) = tex.item_icons.get(&kind) {
                                let sx = n2o_x0 + s_idx as f32 * (nsz + ngap);
                                q.push(UiQuad::sprite(
                                    icon.id,
                                    sx + ipad,
                                    ny + ipad,
                                    isz,
                                    isz,
                                    [0.0, 0.0, 1.0, 1.0],
                                    [1.0, 1.0, 1.0, 1.0],
                                ));
                            }
                        }
                    }
                }
                row_y += row_h;
            }
        } else if let Some(&red_icon) = tex.item_icons.get(&ItemKind::Booster) {
            let team_icon = tex.team_booster_mini.or(tex.team_booster_icon).unwrap_or(red_icon);
            let mut row_y = lb_y0;
            let ipad = 2.0 * lb_s;
            let isz = nsz - ipad * 2.0;
            for &idx in &order[..n_ord] {
                let r = &summaries[idx];
                if !r.disconnected && r.n2o_charges > 0 {
                    let ny = row_y + (row_inner_h - nsz) * 0.5;
                    let count = (r.n2o_charges as usize).min(n2o_slots);
                    for s_idx in 0..count {
                        let sx = n2o_x0 + s_idx as f32 * (nsz + ngap);
                        let icon = if r.n2o_slots.get(s_idx).copied() == Some(N2oSlotKind::Team) {
                            team_icon
                        } else {
                            red_icon
                        };
                        q.push(UiQuad::sprite(
                            icon.id,
                            sx + ipad,
                            ny + ipad,
                            isz,
                            isz,
                            [0.0, 0.0, 1.0, 1.0],
                            [1.0, 1.0, 1.0, 1.0],
                        ));
                    }
                }
                row_y += row_h;
            }
        }

        // Pass 3 (all rank + name + ping ms in crisp Retina mipmapped Nexon Kart Gothic = 1 draw call)
        let mut lb_y = lb_y0;
        let max_name_chars = if n2o_slots >= 3 { 8 } else { 10 };
        let name_font = 19.0 * lb_s;
        let name_y_off = (row_inner_h - name_font) * 0.5;
        let ms_font = 15.5 * lb_s;
        let ms_y_off = (row_inner_h - ms_font) * 0.5;
        for &idx in &order[..n_ord] {
            let r = &summaries[idx];
            let mut line = StackStr::<32>::new();
            let short_name = truncate_utf8_chars(&r.name, max_name_chars);
            let _ = write!(line, "{}. ", r.rank);
            for ch in short_name.chars() {
                let _ = line.write_char(ch.to_ascii_uppercase());
            }
            let txt_col = if r.disconnected {
                [0.62, 0.66, 0.74, 0.72]
            } else if r.is_player {
                [1.0, 0.94, 0.35, 1.0]
            } else {
                [0.95, 0.98, 1.0, 0.98]
            };
            draw_hd_text(
                q,
                tex.hd.ui_font,
                lb_x + 8.0 * lb_s,
                lb_y + name_y_off,
                name_font,
                line.as_str(),
                txt_col,
            );

            let mut ms_str = StackStr::<12>::new();
            let ms_col = match classify_latency_badge(r.ping_ms, r.disconnected) {
                LatencyBadge::Bars { color, .. } => {
                    let _ = write!(ms_str, "{}MS", r.ping_ms.min(999));
                    color
                }
                LatencyBadge::Disconnected => {
                    let _ = write!(ms_str, "--");
                    [0.95, 0.42, 0.40, 0.85]
                }
            };
            draw_hd_text_right(
                q,
                tex.hd.ui_font,
                ms_right_x,
                lb_y + ms_y_off,
                ms_font,
                ms_str.as_str(),
                ms_col,
            );
            lb_y += row_h;
        }
    }

    // 6) Active item status / Countdown / Wrong Way / Finish center banners
    let zh = crate::ui_i18n::hud_lang_zh();
    let mut mode_tag = StackStr::<96>::new();
    let mode_label = crate::ui_i18n::mode_label(world.config.mode, zh);
    if zh {
        let track_disp = crate::ui_i18n::track_display_label(&world.config.track_id, "", true);
        let _ = write!(mode_tag, "{} | {} | 赛车 #{}", track_disp, mode_label, world.config.kart_id);
    } else {
        for ch in world.config.track_id.chars() {
            let _ = mode_tag.write_char(ch.to_ascii_uppercase());
        }
        let _ = write!(mode_tag, " | {} | KART #{}", mode_label, world.config.kart_id);
    }
    let mode_str = mode_tag.as_str();
    let hint = if is_item_mode {
        if zh {
            "方向键驾驶 | SHIFT 漂移 | CTRL/SPACE 道具 | ALT/TAB 换位 | R 复位 | ESC 菜单"
        } else {
            "WASD/ARROWS DRIVE | SHIFT DRIFT | CTRL/SPACE ITEM | ALT/TAB SWAP | R RESET | ESC MENU"
        }
    } else if zh {
        "方向键驾驶 | SHIFT 漂移 | CTRL/SPACE 道具加速 | R 复位 | ESC 菜单"
    } else {
        "WASD/ARROWS DRIVE | SHIFT DRIFT | SPACE BOOST/ITEM | R RESET | ESC MENU"
    };
    let bar_s = (vh / 1080.0).clamp(0.72, 1.35);
    let bar_h = 34.0 * bar_s;
    let bar_font = 18.5 * bar_s;
    let bar_pad = 22.0 * bar_s;
    let bar_y = vh - bar_h + (bar_h - bar_font) * 0.5;
    q.push(UiQuad::rect(0.0, vh - bar_h, vw, bar_h, [0.02, 0.05, 0.11, 0.72]));
    q.push(UiQuad::rect(0.0, vh - bar_h, vw, 1.5 * bar_s, [0.36, 0.68, 1.0, 0.32]));
    draw_hd_text(q, tex.hd.ui_font, bar_pad, bar_y, bar_font, mode_str, [0.64, 0.90, 1.0, 1.0]);
    let tag_w = measure_hd_text_for(tex.hd.ui_font, bar_font, mode_str);
    let hw = measure_hd_text_for(tex.hd.ui_font, bar_font, hint);
    draw_hd_text(
        q,
        tex.hd.ui_font,
        (vw - hw - bar_pad).max(bar_pad + tag_w + 18.0 * bar_s),
        bar_y,
        bar_font,
        hint,
        [0.90, 0.94, 0.99, 0.92],
    );

    match world.phase {
        RacePhase::Init | RacePhase::Countdown(_) => {
            let mut label_buf = StackStr::<16>::new();
            let (col, base_th) = match world.phase {
                RacePhase::Countdown(1) => {
                    let _ = label_buf.write_str("1");
                    ([1.0, 0.46, 0.20, 1.0], 116.0 * scale)
                }
                RacePhase::Countdown(n) => {
                    let _ = write!(label_buf, "{n}");
                    ([1.0, 0.86, 0.18, 1.0], 112.0 * scale)
                }
                _ => {
                    let _ = label_buf.write_str("READY");
                    ([0.84, 0.95, 1.0, 1.0], 64.0 * scale)
                }
            };
            // Crisp KartRider arcade pop-in bounce on each countdown tick (`1.16 -> 1.0` in 180 ms)
            let pop = match world.phase {
                RacePhase::Countdown(_) => {
                    let phase_in_sec = (world.countdown_remaining_ms() % 1000) as f32;
                    let since_tick = (1000.0f32 - phase_in_sec).clamp(0.0, 1000.0);
                    1.0f32 + 0.16 * (1.0 - (since_tick / 180.0).min(1.0)).powi(2)
                }
                _ => 1.0,
            };
            let th = base_th * pop;
            let cy = vh * 0.24 - (th - base_th) * 0.5;
            draw_banner_text_center(q, tex.hd.font, vw * 0.5, cy, th, label_buf.as_str(), col);
        }
        RacePhase::Racing if world.elapsed_race_ms() < 1400 && !world.config.skip_countdown => {
            let el = world.elapsed_race_ms() as f32;
            let pop = 1.0 + 0.20 * (1.0 - (el / 180.0).min(1.0)).powi(2);
            let fade = if el > 1050.0 {
                (1.0 - (el - 1050.0) / 350.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let base_th = 104.0 * scale;
            let th = base_th * pop;
            let cy = vh * 0.24 - (th - base_th) * 0.5;
            draw_banner_text_center(
                q,
                tex.hd.font,
                vw * 0.5,
                cy,
                th,
                "GO!",
                [0.34, 1.0, 0.46, fade],
            );
        }
        RacePhase::FinishHold | RacePhase::Finished => {
            // Keep the 3D rocket impact explosion (`item/rocket/item02.1s`) 100% unobstructed during
            // `0x04` Missile Practice `FinishHold` before the License Pass screen opens.
            let watching_target_boom = world.phase == RacePhase::FinishHold
                && world
                    .mission
                    .as_ref()
                    .is_some_and(|m| m.config.special_drill == "rocket_target");
            if !watching_target_boom {
                let mut banner = StackStr::<64>::new();
                let (title_text, title_col, pill_rim, pill_bg, sub_col) = if player_sum.finished {
                    let t_ms = world.player_race_time_ms();
                    let (fm, fs, fc) = format_mm_ss_cc_stack(t_ms);
                    let _ = write!(
                        banner,
                        "RANK #{}   TIME {}:{}:{}",
                        player_sum.rank,
                        fm.as_str(),
                        fs.as_str(),
                        fc.as_str()
                    );
                    let col = if player_sum.rank == 1 {
                        [1.0, 0.88, 0.24, 1.0]
                    } else {
                        [0.64, 0.92, 1.0, 1.0]
                    };
                    (
                        "FINISH!",
                        col,
                        [0.36, 0.78, 1.0, 0.82],
                        [0.04, 0.10, 0.22, 0.84],
                        [0.98, 0.99, 1.0, 1.0],
                    )
                } else {
                    let _ = write!(banner, "RANK #{}   DID NOT FINISH", player_sum.rank);
                    (
                        "RETIRE!",
                        [1.0, 0.34, 0.28, 1.0],
                        [1.0, 0.38, 0.32, 0.88],
                        [0.20, 0.05, 0.08, 0.86],
                        [1.0, 0.88, 0.86, 1.0],
                    )
                };
                let th_big = 82.0 * scale;
                let top_y = vh * 0.17;
                draw_banner_text_center(
                    q,
                    tex.hd.font,
                    vw * 0.5,
                    top_y,
                    th_big,
                    title_text,
                    title_col,
                );

                let th_sub = 21.0 * scale;
                let tw_sub = measure_hd_text_for(tex.hd.ui_font, th_sub, banner.as_str());
                let pill_w = tw_sub + 36.0 * scale;
                let pill_h = 34.0 * scale;
                let pill_x = (vw - pill_w) * 0.5;
                let pill_y = top_y + th_big + 6.0 * scale;
                q.push(UiQuad::rect(
                    pill_x - 2.0,
                    pill_y - 2.0,
                    pill_w + 4.0,
                    pill_h + 4.0,
                    pill_rim,
                ));
                q.push(UiQuad::rect(pill_x, pill_y, pill_w, pill_h, pill_bg));
                draw_hd_text(
                    q,
                    tex.hd.ui_font,
                    (vw - tw_sub) * 0.5,
                    pill_y + (pill_h - th_sub) * 0.5,
                    th_sub,
                    banner.as_str(),
                    sub_col,
                );
            }
        }
        RacePhase::Racing => {
            if let Some(rem_ms) = world.finish_remaining_ms() {
                let secs = (rem_ms.saturating_add(999)) / 1000;
                let mut sec_lbl = StackStr::<16>::new();
                let _ = write!(sec_lbl, "{secs}");
                let urgent = secs <= 3;
                let col = if urgent {
                    [1.0, 0.34, 0.22, 1.0]
                } else {
                    [1.0, 0.86, 0.18, 1.0]
                };
                let head = if zh { "冲线计时" } else { "FINISH COUNTDOWN" };
                let th_head = 16.5 * scale;
                let tw_head = measure_hd_text_for(tex.hd.ui_font, th_head, head);
                let pill_w = tw_head + 28.0 * scale;
                let pill_h = 26.0 * scale;
                let pill_x = (vw - pill_w) * 0.5;
                // Keep cleanly below the `RED | BLUE` team scoreboard pill (`bottom = 82 * scale`).
                let pill_y = if is_team_mode {
                    (vh * 0.125).max(88.0 * scale)
                } else {
                    vh * 0.125
                };
                let rim_col = if urgent {
                    [1.0, 0.42, 0.30, 0.90]
                } else {
                    [0.34, 0.80, 1.0, 0.85]
                };
                q.push(UiQuad::rect(
                    pill_x - 1.5,
                    pill_y - 1.5,
                    pill_w + 3.0,
                    pill_h + 3.0,
                    rim_col,
                ));
                q.push(UiQuad::rect(
                    pill_x,
                    pill_y,
                    pill_w,
                    pill_h,
                    [0.04, 0.10, 0.22, 0.84],
                ));
                draw_hd_text(
                    q,
                    tex.hd.ui_font,
                    (vw - tw_head) * 0.5,
                    pill_y + (pill_h - th_head) * 0.5,
                    th_head,
                    head,
                    [0.96, 0.99, 1.0, 1.0],
                );

                // Same cohesive chunky KartRider banner digits + beat-pop on each second!
                let frac_in_sec = (rem_ms % 1000) as f32;
                let since_tick = if frac_in_sec == 0.0 {
                    0.0
                } else {
                    1000.0 - frac_in_sec
                };
                let pop = 1.0 + 0.14 * (1.0 - (since_tick / 160.0).min(1.0)).powi(2);
                let base_num = 86.0 * scale;
                let th_num = base_num * pop;
                let num_y = pill_y + pill_h + 4.0 * scale - (th_num - base_num) * 0.5;
                draw_banner_text_center(q, tex.hd.font, vw * 0.5, num_y, th_num, sec_lbl.as_str(), col);
            }
        }
    }

    if player_sum.is_wrong_way && !player_sum.finished {
        // Authentic pulsing warning cadence matching `Stage::update` (`0x4cdc68`: `playEffect("wrongway")`)
        let pulse = 0.5 + 0.5 * ((world.now_ms as f32) * 0.011).sin();
        let scale_pop = 1.0 + 0.08 * pulse;
        let alpha = 0.72 + 0.28 * pulse;
        let base_th = 56.0 * scale;
        let th = base_th * scale_pop;
        let cy = vh * 0.18 - (th - base_th) * 0.5;
        draw_banner_text_center(
            q,
            tex.hd.font,
            vw * 0.5,
            cy,
            th,
            "WRONG WAY!",
            [1.0, 0.24 + 0.16 * pulse, 0.18, alpha],
        );
    }

    // Authentic Hold-Ctrl Rocket & Magnet 3-stage 3D-tracked rotating targeting crosshair
    // (`GoItemRocket::update` `0x65d3c0`, `GoItemRocket::render` `0x65e3b0`, `GoItemMagnet::render` `0x660fc0`):
    // - Spin: `((now_ms / 20) % 360)` degrees clockwise around local sprite center `[half, half]` (`0x57521a`).
    // - Stage 0 (`Aim`, green `crosshaira`, `256 px`): projected at `caster + 2*fwd + 1.5*up`.
    // - Stage 1 (`InRange`, yellow `crosshairb`, `sqrt(t)*128 + 128`): glides linearly from `screen_caster`
    //   to `screen_target` by `t = (score_d - 0.1) / 0.9` (`0x65e7ee..0x65e8b7`).
    // - Stage 2 (`OnTarget`, red `crosshairc`, `64..128 px` 200 ms pulse): sticks directly onto `screen_target`!
    // - Stage 3 (`Alert`, incoming rocket/waterfly, red `crosshairc`, `192..256 px`): sticks onto player kart!
    let fallback_center = (vw * 0.5, vh * (200.0 / 600.0));
    let ch_scale = vh / 600.0;
    let angle_rad = (((world.now_ms / 20) % 360) as f32).to_radians();
    if let Some(aim) = world.player_aim {
        let screen_caster = cam_ctx
            .and_then(|c| project_crosshair_point(c.view_proj, c.caster_aim_world, vw, vh))
            .unwrap_or(fallback_center);
        let screen_target = cam_ctx
            .and_then(|c| {
                c.target_aim_world
                    .and_then(|pt| project_crosshair_point(c.view_proj, pt, vw, vh))
            })
            .unwrap_or(screen_caster);
        let (ch_tex, size_v, (cx, cy)) = match aim.lock_state {
            0 => (tex.crosshair_a, 256.0f32, screen_caster),
            1 => {
                let t = ((aim.score_d - 0.1) / 0.9).clamp(0.0, 1.0);
                let sz_v = t.sqrt() * 128.0 + 128.0;
                let lx = screen_target.0 + (screen_caster.0 - screen_target.0) * t;
                let ly = screen_target.1 + (screen_caster.1 - screen_target.1) * t;
                (tex.crosshair_b, sz_v, (lx, ly))
            }
            _ => {
                let pulse = ((world.now_ms % 200) as f32 * 64.0) / 200.0 + 64.0;
                (tex.crosshair_c, pulse, screen_target)
            }
        };
        if let Some(ct) = ch_tex {
            let sz = size_v * ch_scale;
            let half = sz * 0.5;
            q.push(UiQuad::sprite_rotated(
                ct.id,
                cx - half,
                cy - half,
                sz,
                sz,
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 0.96],
                [half, half],
                angle_rad,
            ));
        }
    } else if world.player_incoming_alert_active() && !player_sum.finished {
        // Exact `0x65d3c0` `case 3` + `0x65eb4f` (`Alert`): pulsing red warning crosshair `192..256 px`
        // projected directly onto the player kart (`player - 2*fwd + 1.5*up`).
        if let Some(ct) = tex.crosshair_c {
            let (cx, cy) = cam_ctx
                .and_then(|c| project_crosshair_point(c.view_proj, c.victim_alert_world, vw, vh))
                .unwrap_or(fallback_center);
            let size_v = ((world.now_ms % 200) as f32 * 64.0) / 200.0 + 192.0;
            let sz = size_v * ch_scale;
            let half = sz * 0.5;
            q.push(UiQuad::sprite_rotated(
                ct.id,
                cx - half,
                cy - half,
                sz,
                sz,
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 0.92],
                [half, half],
                angle_rad,
            ));
        }
    }

    // Item Mode Active Status HUD:
    //  (a) Trapped in WaterBomb / WaterFly / TimeBomb bubble -> pulsing `← / →` rapid breakout prompt
    //  (b) Active player status pills (TimeBomb fuse countdown, Devil Preaffect/Inverted, UFO Incoming/Slow,
    //      Angel, Shield, Magnet) cleanly stacked at top-center without overlapping any HUD widgets.
    if !player_sum.finished {
        let now_ms = world.now_ms;
        let ps = &world.player_status;

        // (a) Trapped `← / →` Rapid Breakout Prompt
        if now_ms < ps.trapped_until_ms {
            let rem_ms = ps.trapped_until_ms.saturating_sub(now_ms);
            let total_ms = ps
                .trapped_until_ms
                .saturating_sub(ps.trapped_started_ms)
                .max(1)
                .max(3000);
            let rem_frac = (rem_ms as f32 / total_ms as f32).clamp(0.0, 1.0);
            let left_hi = ((now_ms / 110) % 2) == 0;
            let prompt = if zh {
                "快速按 ← → 挣脱！"
            } else {
                "TAP ← → TO ESCAPE!"
            };
            let th = 16.0 * scale;
            let tw = measure_hd_text_for(tex.hd.ui_font, th, prompt);
            let key_sz = 28.0 * scale;
            let key_gap = 10.0 * scale;
            let pad_x = 18.0 * scale;
            let box_w = (tw + pad_x * 2.0).max(key_sz * 2.0 + key_gap + 140.0 * scale);
            let box_h = 64.0 * scale;
            let bar_s = (vh / 1080.0).clamp(0.72, 1.35);
            let hint_bar_h = 34.0 * bar_s;
            let bx = (vw - box_w) * 0.5;
            // Sits in the open bottom-center lane (where the Nitro gauge sits in Speed Mode),
            // leaving the player kart & floating water bubble 100% unobstructed!
            let by = (vh - hint_bar_h - box_h - 14.0 * scale).max(vh * 0.76);

            // Frosted aquatic-cyan glowing frame
            let rim_pulse = 0.65 + 0.35 * ((now_ms as f32) * 0.018).sin().abs();
            q.push(UiQuad::rect(
                bx - 2.0 * scale,
                by - 2.0 * scale,
                box_w + 4.0 * scale,
                box_h + 4.0 * scale,
                [0.24, 0.86, 1.0, 0.78 + 0.20 * rim_pulse],
            ));
            q.push(UiQuad::rect(bx, by, box_w, box_h, [0.03, 0.12, 0.26, 0.86]));

            // Alternating highlighted `[←]` and `[→]` keycaps
            let keys_total_w = key_sz * 2.0 + key_gap;
            let kx0 = (vw - keys_total_w) * 0.5;
            let ky = by + 7.0 * scale;
            for (i, arrow) in ["←", "→"].iter().enumerate() {
                let hi = (i == 0 && left_hi) || (i == 1 && !left_hi);
                let kx = kx0 + i as f32 * (key_sz + key_gap);
                let pop = if hi { 1.5 * scale } else { 0.0 };
                q.push(UiQuad::rect(
                    kx - pop,
                    ky - pop,
                    key_sz + pop * 2.0,
                    key_sz + pop * 2.0,
                    if hi {
                        [1.0, 0.86, 0.24, 1.0]
                    } else {
                        [0.18, 0.36, 0.58, 0.88]
                    },
                ));
                q.push(UiQuad::rect(
                    kx + 2.0 * scale - pop,
                    ky + 2.0 * scale - pop,
                    key_sz - 4.0 * scale + pop * 2.0,
                    key_sz - 4.0 * scale + pop * 2.0,
                    if hi {
                        [0.16, 0.58, 0.96, 0.98]
                    } else {
                        [0.06, 0.16, 0.32, 0.92]
                    },
                ));
                draw_hd_text_center(
                    q,
                    tex.hd.ui_font,
                    kx + key_sz * 0.5,
                    ky + 5.0 * scale,
                    16.5 * scale,
                    arrow,
                    if hi {
                        [1.0, 1.0, 0.92, 1.0]
                    } else {
                        [0.70, 0.84, 0.98, 0.85]
                    },
                );
            }

            // Prompt text + shrinking breakout progress bar
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vw * 0.5,
                by + 39.0 * scale,
                th,
                prompt,
                [0.92, 0.98, 1.0, 1.0],
            );
            let bar_w = box_w - 24.0 * scale;
            let bar_h = 5.0 * scale;
            let bar_x = bx + 12.0 * scale;
            let bar_y = by + box_h - 8.5 * scale;
            q.push(UiQuad::rect(bar_x, bar_y, bar_w, bar_h, [0.06, 0.20, 0.38, 0.92]));
            q.push(UiQuad::rect(
                bar_x,
                bar_y,
                bar_w * rem_frac,
                bar_h,
                [0.26, 0.92, 1.0, 0.98],
            ));
        }

        // (b) Active Status Pills (TimeBomb fuse, Devil, UFO, Angel, Shield, Magnet)
        let mut pills: [(StackStr<48>, [f32; 4], [f32; 4]); 4] = [
            (StackStr::new(), [0.0; 4], [0.0; 4]),
            (StackStr::new(), [0.0; 4], [0.0; 4]),
            (StackStr::new(), [0.0; 4], [0.0; 4]),
            (StackStr::new(), [0.0; 4], [0.0; 4]),
        ];
        let mut pill_n = 0usize;

        // 1. Live TimeBomb ticking on player (only during the 3.0 s fuse before detonation!)
        if let Some(tb) = world.hazards.iter().find(|h| {
            h.kind == HazardKind::TimeBomb
                && h.attached_to_racer == Some(0)
                && !h.detonated
                && now_ms < h.activate_at_ms
        }) {
            let rem_s = (tb.activate_at_ms.saturating_sub(now_ms)) as f32 * 0.001;
            let flash = ((now_ms / 140) % 2) == 0;
            let mut s = StackStr::<48>::new();
            if zh {
                let _ = write!(s, "自爆水炸弹 {rem_s:.1}s");
            } else {
                let _ = write!(s, "TIMEBOMB {rem_s:.1}s");
            }
            pills[pill_n] = (
                s,
                if flash { [1.0, 0.30, 0.20, 0.98] } else { [1.0, 0.72, 0.18, 0.98] },
                [0.34, 0.06, 0.06, 0.88],
            );
            pill_n += 1;
        }

        // 2. Devil (Preaffect warning OR active inverted steering)
        if pill_n < pills.len() && ps.is_devil_preaffect(now_ms) {
            let mut s = StackStr::<48>::new();
            let _ = write!(s, "{}", if zh { "大魔王来袭！" } else { "DEVIL INCOMING!" });
            pills[pill_n] = (s, [0.92, 0.36, 1.0, 0.98], [0.22, 0.05, 0.32, 0.88]);
            pill_n += 1;
        } else if pill_n < pills.len() && ps.invert_steering(now_ms) {
            let rem_s = (ps.devil_until_ms.saturating_sub(now_ms)) as f32 * 0.001;
            let mut s = StackStr::<48>::new();
            if zh {
                let _ = write!(s, "大魔王 · 方向反转 {rem_s:.1}s");
            } else {
                let _ = write!(s, "DEVIL · INVERTED {rem_s:.1}s");
            }
            pills[pill_n] = (s, [1.0, 0.32, 0.82, 0.98], [0.26, 0.04, 0.28, 0.88]);
            pill_n += 1;
        }

        // 3. UFO (Arrival swoop OR active speed cap)
        if pill_n < pills.len() && ps.is_ufo_slowed(now_ms) {
            let rem_s = (ps.ufo_until_ms.saturating_sub(now_ms)) as f32 * 0.001;
            let mut s = StackStr::<48>::new();
            if zh {
                let _ = write!(s, "飞碟减速 {rem_s:.1}s");
            } else {
                let _ = write!(s, "UFO SLOW {rem_s:.1}s");
            }
            pills[pill_n] = (s, [1.0, 0.56, 0.20, 0.98], [0.26, 0.10, 0.04, 0.88]);
            pill_n += 1;
        } else if pill_n < pills.len() && ps.has_active_ufo(now_ms) {
            let mut s = StackStr::<48>::new();
            let _ = write!(s, "{}", if zh { "飞碟来袭！" } else { "UFO INCOMING!" });
            pills[pill_n] = (s, [1.0, 0.78, 0.24, 0.98], [0.22, 0.14, 0.04, 0.88]);
            pill_n += 1;
        }

        // 4. Angel / Shield / Magnet buffs
        if pill_n < pills.len() && now_ms < ps.angel_until_ms {
            let rem_s = (ps.angel_until_ms.saturating_sub(now_ms)) as f32 * 0.001;
            let mut s = StackStr::<48>::new();
            if zh {
                let _ = write!(s, "天使护体 {rem_s:.1}s");
            } else {
                let _ = write!(s, "ANGEL {rem_s:.1}s");
            }
            pills[pill_n] = (s, [1.0, 0.90, 0.36, 0.98], [0.24, 0.20, 0.04, 0.86]);
            pill_n += 1;
        }
        if pill_n < pills.len() && now_ms < ps.shield_until_ms {
            let rem_s = (ps.shield_until_ms.saturating_sub(now_ms)) as f32 * 0.001;
            let mut s = StackStr::<48>::new();
            if zh {
                let _ = write!(s, "护盾防御 {rem_s:.1}s");
            } else {
                let _ = write!(s, "SHIELD {rem_s:.1}s");
            }
            pills[pill_n] = (s, [0.32, 0.88, 1.0, 0.98], [0.04, 0.18, 0.32, 0.86]);
            pill_n += 1;
        }
        if pill_n < pills.len() && now_ms < ps.magnet_until_ms {
            let rem_s = (ps.magnet_until_ms.saturating_sub(now_ms)) as f32 * 0.001;
            let mut s = StackStr::<48>::new();
            if zh {
                let _ = write!(s, "磁铁加速 {rem_s:.1}s");
            } else {
                let _ = write!(s, "MAGNET {rem_s:.1}s");
            }
            pills[pill_n] = (s, [0.46, 0.96, 0.82, 0.98], [0.04, 0.22, 0.24, 0.86]);
            pill_n += 1;
        }

        if pill_n > 0 {
            let th = 12.2 * scale;
            let ph = 21.5 * scale;
            let pad_x = 9.0 * scale;
            let gap = 6.0 * scale;
            let mut widths = [0.0f32; 4];
            let mut total_w = 0.0f32;
            for i in 0..pill_n {
                widths[i] = measure_hd_text_for(tex.hd.ui_font, th, pills[i].0.as_str()) + pad_x * 2.0;
                total_w += widths[i];
                if i > 0 {
                    total_w += gap;
                }
            }
            let mut cur_x = (vw - total_w) * 0.5;
            let py = if world.mission.is_some() {
                // Keep well below top Mission HUD pill if a mission also has buffs
                118.0 * scale
            } else if is_team_mode {
                87.0 * scale
            } else {
                22.0 * scale
            };
            for i in 0..pill_n {
                let pw = widths[i];
                let rim = pills[i].1;
                let bg = pills[i].2;
                q.push(UiQuad::rect(
                    cur_x - 1.5 * scale,
                    py - 1.5 * scale,
                    pw + 3.0 * scale,
                    ph + 3.0 * scale,
                    rim,
                ));
                q.push(UiQuad::rect(cur_x, py, pw, ph, bg));
                draw_hd_text_center(
                    q,
                    tex.hd.ui_font,
                    cur_x + pw * 0.5,
                    py + (ph - th) * 0.5,
                    th,
                    pills[i].0.as_str(),
                    [1.0, 1.0, 1.0, 1.0],
                );
                cur_x += pw + gap;
            }
        }
    }

    // Native WebGPU Story / Driver License Mission HUD pill (zero 20 Hz DOM mutations over
    // `<canvas>`, unlocking hardware Direct Scanout in Story & License modes too!).
    if world
        .mission
        .as_ref()
        .is_some_and(|m| m.outcome == MissionOutcome::Active)
    {
        append_mission_hud_quads(world, tex, vw, vh, q);
    } else if !world.luccis.is_empty() && !player_sum.finished {
        // Fallback Lucci Coin progress pill when track contains collectible `ToLucci` coins
        // outside an active mission.
        let collected = world.luccis.iter().filter(|c| c.collected).count();
        let total = world.luccis.len();
        let mut cbuf = StackStr::<48>::new();
        let _ = write!(cbuf, "COINS {collected}/{total}");
        let th = 20.0 * scale;
        let tw = measure_hd_text_for(tex.hd.ui_font, th, cbuf.as_str());
        let px = 24.0 * scale;
        let py = 118.0 * scale;
        let pw = tw + 28.0 * scale;
        let ph = th + 12.0 * scale;
        q.push(UiQuad::rect(px, py, pw, ph, [0.10, 0.12, 0.22, 0.84]));
        draw_hd_text(
            q,
            tex.hd.ui_font,
            px + 14.0 * scale,
            py + 6.0 * scale,
            th,
            cbuf.as_str(),
            [1.0, 0.86, 0.24, 1.0],
        );
    }
    append_warp_transition_quads(world, vw, vh, q);
}

/// Renders authentic KartRider `warpnext` transition overlays (`0x82e4f0` + `0x83a4e0`):
/// 1. Ski-Lift top/bottom black cinema letterbox bars (`9.375%` screen height, `375 ms` slide).
/// 2. Full-screen black scene-transition fades (`500 ms` ramps at `0/500/2500/3000 ms`).
/// 3. Fairy portal luminous cyan-white flash pulse (`0..420 ms`).
fn append_warp_transition_quads(world: &RaceWorld, vw: f32, vh: f32, q: &mut Vec<UiQuad>) {
    let w = &world.player_warp;
    if !w.is_active() {
        return;
    }
    let lb = w.letterbox_progress();
    if lb > 0.001 {
        let bar_h = (vh * 0.09375 * lb).round().max(1.0);
        q.push(UiQuad::rect(0.0, 0.0, vw, bar_h, [0.0, 0.0, 0.0, 1.0]));
        q.push(UiQuad::rect(0.0, vh - bar_h, vw, bar_h, [0.0, 0.0, 0.0, 1.0]));
    }
    let fade = w.fade_black_alpha();
    if fade > 0.001 {
        q.push(UiQuad::rect(0.0, 0.0, vw, vh, [0.0, 0.0, 0.0, fade]));
    }
    let flash = w.fairy_flash_alpha();
    if flash > 0.001 {
        q.push(UiQuad::rect(0.0, 0.0, vw, vh, [0.84, 0.96, 1.0, flash]));
    }
}

/// Interactive button actions on the native WebGPU in-race Story/License Mission HUD pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissionHudAction {
    Retry,
    Exit,
}

#[inline]
fn mission_hud_rect_contains(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3]
}

struct MissionHudGeometry {
    pill: [f32; 4],
    title_x: f32,
    title_y: f32,
    title_h: f32,
    obj_y: f32,
    obj_h: f32,
    timer_rect: Option<[f32; 4]>,
    metric_rect: Option<[f32; 4]>,
    retry_rect: [f32; 4],
    exit_rect: [f32; 4],
    btn_h_text: f32,
    scale: f32,
}

fn format_mission_hud_strings(
    world: &RaceWorld,
    zh: bool,
    title_out: &mut StackStr<96>,
    obj_out: &mut StackStr<128>,
    timer_out: &mut StackStr<24>,
    metric_out: &mut StackStr<96>,
    hint_out: &mut StackStr<160>,
) -> (bool, bool, bool) {
    let Some(m) = world.mission.as_ref() else {
        return (false, false, false);
    };
    let raw_title = if m.config.title.is_empty() {
        m.config.kind.label_cn()
    } else {
        m.config.title.as_str()
    };
    let _ = write!(title_out, "{raw_title}");
    if !m.config.objective_text.is_empty() {
        let _ = write!(obj_out, "{}", m.config.objective_text);
    }

    let mut low_time = false;
    let has_timer = if let Some(rem) = m.time_remaining_ms {
        let mins = rem / 60_000;
        let secs = (rem / 1000) % 60;
        let cs = (rem % 1000) / 10;
        let _ = write!(timer_out, "{mins:02}:{secs:02}.{cs:02}");
        low_time = rem <= 10_000;
        true
    } else {
        false
    };

    let mut metric_warn = false;
    if m.coins_total > 0 {
        let met = m.coins_required > 0 && m.coins_collected >= m.coins_required;
        if zh {
            if m.coins_required > 0 {
                let _ = write!(
                    metric_out,
                    "金币 {}/{} (达标 {}){}",
                    m.coins_collected,
                    m.coins_total,
                    m.coins_required,
                    if met { " ✓" } else { "" }
                );
            } else {
                let _ = write!(metric_out, "金币 {}/{}", m.coins_collected, m.coins_total);
            }
        } else if m.coins_required > 0 {
            let _ = write!(
                metric_out,
                "COINS {}/{} (GOAL {}){}",
                m.coins_collected,
                m.coins_total,
                m.coins_required,
                if met { " ✓" } else { "" }
            );
        } else {
            let _ = write!(metric_out, "COINS {}/{}", m.coins_collected, m.coins_total);
        }
        metric_warn = m.coins_required > 0 && m.coins_collected < m.coins_required;
    } else if m.aim_active {
        if m.aim_lock_state == 2 {
            let _ = write!(
                metric_out,
                "{}",
                if zh { "已锁定！松开 Ctrl 发射" } else { "LOCKED! RELEASE CTRL" }
            );
            metric_warn = true;
        } else if m.aim_lock_state == 1 {
            let _ = write!(
                metric_out,
                "{}",
                if zh { "接近锁定... 继续瞄准" } else { "IN RANGE... HOLD CTRL" }
            );
        } else {
            let _ = write!(
                metric_out,
                "{}",
                if zh { "瞄准中... 按住 Ctrl" } else { "AIMING... HOLD CTRL" }
            );
        }
    } else if m.incoming_alert {
        let _ = write!(
            metric_out,
            "{}",
            if zh { "攻击来袭！快按 Ctrl 防御" } else { "INCOMING! PRESS CTRL SHIELD" }
        );
        metric_warn = true;
    } else if m.config.target_hits_needed > 0 {
        let lbl = if m.config.kind == MissionKind::DrivePractice {
            if zh { "操控" } else { "KEYS" }
        } else if zh {
            "目标"
        } else {
            "HITS"
        };
        let _ = write!(metric_out, "{lbl} {}/{}", m.target_hits, m.config.target_hits_needed);
    } else if m.config.special_drill == "item_pickup" {
        let _ = write!(
            metric_out,
            "{}",
            if m.items_picked_up > 0 {
                if zh { "道具箱 ✓" } else { "CUBE ✓" }
            } else if zh {
                "道具箱 0/1"
            } else {
                "CUBE 0/1"
            }
        );
    } else if m.config.special_drill == "booster_use" {
        let _ = write!(
            metric_out,
            "{}",
            if m.items_used > 0 {
                if zh { "加速 ✓" } else { "BOOST ✓" }
            } else if zh {
                "加速 0/1"
            } else {
                "BOOST 0/1"
            }
        );
    } else if m.config.special_drill == "shield_block" {
        let _ = write!(
            metric_out,
            "{}",
            if m.shield_blocked {
                if zh { "护盾防御 ✓" } else { "SHIELD ✓" }
            } else if zh {
                "等待攻击防御"
            } else {
                "BLOCK ATTACK"
            }
        );
    } else if m.config.special_drill == "drift_boost_req" {
        let _ = write!(
            metric_out,
            "{}",
            if m.drift_boost_used {
                if zh { "漂移加速 ✓" } else { "DRIFT N2O ✓" }
            } else if zh {
                "漂移集气加速 0/1"
            } else {
                "DRIFT N2O 0/1"
            }
        );
    } else if m.config.kind == MissionKind::Delivery {
        let lbl = if zh { "碰撞" } else { "HITS" };
        let _ = write!(metric_out, "{lbl} {}/{}", m.collisions, m.config.max_collisions);
        metric_warn = m.collisions >= m.config.max_collisions;
    } else if m.config.kind == MissionKind::CheckPoint && !m.checkpoint_thresholds_m.is_empty() {
        let lbl = if zh { "检查点" } else { "CP" };
        let _ = write!(
            metric_out,
            "{lbl} {}/{}",
            m.checkpoint_idx,
            m.checkpoint_thresholds_m.len()
        );
    } else if m.config.kind == MissionKind::Escape {
        if let Some(gap) = m.rival_gap_m {
            let lbl = if zh { "领先" } else { "LEAD" };
            let sign = if gap >= 0.0 { "+" } else { "" };
            let _ = write!(metric_out, "{lbl} {sign}{gap:.1}m");
            metric_warn = gap < m.config.distance_m;
        }
    } else if m.config.kind == MissionKind::Tracing {
        if let Some(gap) = m.rival_gap_m {
            let lbl = if zh { "距离" } else { "GAP" };
            let _ = write!(metric_out, "{lbl} {gap:.1}m/{:.0}m", m.config.distance_m);
            metric_warn = gap > m.config.distance_m;
        }
    }

    if let Some(h) = m.active_hint() {
        let _ = write!(hint_out, "{h}");
    }
    (has_timer, low_time, metric_warn)
}

fn compute_mission_hud_geometry(
    tex: &UiTextures,
    vw: f32,
    vh: f32,
    zh: bool,
    title: &str,
    obj: &str,
    timer: &str,
    metric: &str,
) -> MissionHudGeometry {
    let scale = (vh / 1080.0).max(0.5);
    let pad_x = 16.0 * scale;
    let gap = 12.0 * scale;
    let title_h = 19.0 * scale;
    let obj_h = 14.5 * scale;
    let timer_h = 20.0 * scale;
    let metric_h = 16.5 * scale;
    let btn_h_text = 15.5 * scale;

    let title_w = measure_hd_text_for(tex.hd.ui_font, title_h, title);
    let obj_w = if obj.is_empty() {
        0.0
    } else {
        measure_hd_text_for(tex.hd.ui_font_clean, obj_h, obj)
    };
    let text_col_w = title_w.max(obj_w).clamp(110.0 * scale, 340.0 * scale);

    let timer_w = if timer.is_empty() {
        0.0
    } else {
        measure_hd_text_for(tex.hd.ui_font, timer_h, timer) + 18.0 * scale
    };
    let metric_w = if metric.is_empty() {
        0.0
    } else {
        measure_hd_text_for(tex.hd.ui_font, metric_h, metric) + 20.0 * scale
    };
    let retry_lbl = if zh { "重来" } else { "RETRY" };
    let exit_lbl = if zh { "退出" } else { "EXIT" };
    let retry_w = measure_hd_text_for(tex.hd.ui_font, btn_h_text, retry_lbl) + 22.0 * scale;
    let exit_w = measure_hd_text_for(tex.hd.ui_font, btn_h_text, exit_lbl) + 22.0 * scale;

    let mut content_w = pad_x + text_col_w;
    if timer_w > 0.0 {
        content_w += gap + timer_w;
    }
    if metric_w > 0.0 {
        content_w += gap + metric_w;
    }
    content_w += gap + retry_w + 8.0 * scale + exit_w + pad_x;

    let max_pill_w = vw * 0.72;
    let pill_w = content_w.min(max_pill_w);
    let pill_h = if obj.is_empty() {
        44.0 * scale
    } else {
        52.0 * scale
    };
    let pill_x = (vw - pill_w) * 0.5;
    let pill_y = 12.0 * scale;

    let mut cur_x = pill_x + pad_x;
    let title_x = cur_x;
    let title_y = if obj.is_empty() {
        pill_y + (pill_h - title_h) * 0.5
    } else {
        pill_y + 7.0 * scale
    };
    let obj_y = pill_y + 29.0 * scale;
    cur_x += text_col_w;

    let badge_h = 30.0 * scale;
    let badge_y = pill_y + (pill_h - badge_h) * 0.5;

    let timer_rect = if timer_w > 0.0 {
        cur_x += gap;
        let r = [cur_x, badge_y, timer_w, badge_h];
        cur_x += timer_w;
        Some(r)
    } else {
        None
    };

    let metric_rect = if metric_w > 0.0 {
        cur_x += gap;
        let r = [cur_x, badge_y, metric_w, badge_h];
        cur_x += metric_w;
        Some(r)
    } else {
        None
    };

    let btn_h = 30.0 * scale;
    let btn_y = pill_y + (pill_h - btn_h) * 0.5;
    let exit_x = (pill_x + pill_w - pad_x - exit_w).max(cur_x + gap + retry_w + 8.0 * scale);
    let retry_x = exit_x - 8.0 * scale - retry_w;

    MissionHudGeometry {
        pill: [pill_x, pill_y, pill_w, pill_h],
        title_x,
        title_y,
        title_h,
        obj_y,
        obj_h,
        timer_rect,
        metric_rect,
        retry_rect: [retry_x, btn_y, retry_w, btn_h],
        exit_rect: [exit_x, btn_y, exit_w, btn_h],
        btn_h_text,
        scale,
    }
}

/// Hit-tests pointer clicks against the native WebGPU in-race Mission HUD (`RETRY` / `EXIT`).
pub fn mission_hud_hit_test(
    world: &RaceWorld,
    tex: &UiTextures,
    vw: f32,
    vh: f32,
    px: f32,
    py: f32,
) -> Option<MissionHudAction> {
    if !world
        .mission
        .as_ref()
        .is_some_and(|m| m.outcome == MissionOutcome::Active)
    {
        return None;
    }
    let zh = crate::ui_i18n::hud_lang_zh();
    let mut title = StackStr::<96>::new();
    let mut obj = StackStr::<128>::new();
    let mut timer = StackStr::<24>::new();
    let mut metric = StackStr::<96>::new();
    let mut hint = StackStr::<160>::new();
    format_mission_hud_strings(
        world,
        zh,
        &mut title,
        &mut obj,
        &mut timer,
        &mut metric,
        &mut hint,
    );
    let g = compute_mission_hud_geometry(
        tex,
        vw,
        vh,
        zh,
        title.as_str(),
        obj.as_str(),
        timer.as_str(),
        metric.as_str(),
    );
    if mission_hud_rect_contains(g.retry_rect, px, py) {
        return Some(MissionHudAction::Retry);
    }
    if mission_hud_rect_contains(g.exit_rect, px, py) {
        return Some(MissionHudAction::Exit);
    }
    None
}

fn append_mission_hud_quads(
    world: &RaceWorld,
    tex: &UiTextures,
    vw: f32,
    vh: f32,
    q: &mut Vec<UiQuad>,
) {
    let zh = crate::ui_i18n::hud_lang_zh();
    let mut title = StackStr::<96>::new();
    let mut obj = StackStr::<128>::new();
    let mut timer = StackStr::<24>::new();
    let mut metric = StackStr::<96>::new();
    let mut hint = StackStr::<160>::new();
    let (_has_timer, low_time, metric_warn) = format_mission_hud_strings(
        world,
        zh,
        &mut title,
        &mut obj,
        &mut timer,
        &mut metric,
        &mut hint,
    );
    let g = compute_mission_hud_geometry(
        tex,
        vw,
        vh,
        zh,
        title.as_str(),
        obj.as_str(),
        timer.as_str(),
        metric.as_str(),
    );
    let s = g.scale;
    let [px, py, pw, ph] = g.pill;

    // Steel-chrome translucent frame (matching `.mhud-pill` without DOM backdrop-filter cost!)
    let b = (2.0 * s).max(1.0);
    q.push(UiQuad::rect(
        px - b,
        py - b,
        pw + 2.0 * b,
        ph + 2.0 * b,
        [0.42, 0.72, 0.98, 0.78],
    ));
    q.push(UiQuad::rect(px, py, pw, ph, [0.05, 0.11, 0.25, 0.88]));
    // Top specular highlight bar
    q.push(UiQuad::rect(
        px,
        py,
        pw,
        (2.0 * s).max(1.0),
        [0.74, 0.90, 1.0, 0.55],
    ));

    // Title & Objective
    draw_hd_text(
        q,
        tex.hd.ui_font,
        g.title_x,
        g.title_y,
        g.title_h,
        title.as_str(),
        [1.0, 0.92, 0.42, 1.0],
    );
    if !obj.as_str().is_empty() {
        draw_hd_text(
            q,
            tex.hd.ui_font_clean,
            g.title_x,
            g.obj_y,
            g.obj_h,
            obj.as_str(),
            [0.84, 0.93, 1.0, 0.95],
        );
    }

    // Countdown timer pill
    if let Some([tx, ty, tw, th]) = g.timer_rect {
        let tbg = if low_time {
            [0.52, 0.08, 0.12, 0.94]
        } else {
            [0.08, 0.19, 0.40, 0.92]
        };
        let tborder = if low_time {
            [1.0, 0.36, 0.36, 0.95]
        } else {
            [0.48, 0.78, 1.0, 0.70]
        };
        let tfg = if low_time {
            [1.0, 0.42, 0.42, 1.0]
        } else {
            [1.0, 0.94, 0.48, 1.0]
        };
        q.push(UiQuad::rect(tx - 1.0, ty - 1.0, tw + 2.0, th + 2.0, tborder));
        q.push(UiQuad::rect(tx, ty, tw, th, tbg));
        let fh = 20.0 * s;
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            tx + tw * 0.5,
            ty + (th - fh) * 0.5,
            fh,
            timer.as_str(),
            tfg,
        );
    }

    // Dynamic metric badge (coins / missile lock / hits / checkpoints / gap)
    if let Some([mx, my, mw, mh]) = g.metric_rect {
        let mbg = if metric_warn {
            [0.52, 0.16, 0.08, 0.94]
        } else {
            [0.09, 0.25, 0.48, 0.92]
        };
        let mborder = if metric_warn {
            [1.0, 0.62, 0.26, 0.95]
        } else {
            [0.45, 0.82, 1.0, 0.75]
        };
        let mfg = if metric_warn {
            [1.0, 0.84, 0.36, 1.0]
        } else {
            [0.62, 0.96, 1.0, 1.0]
        };
        q.push(UiQuad::rect(mx - 1.0, my - 1.0, mw + 2.0, mh + 2.0, mborder));
        q.push(UiQuad::rect(mx, my, mw, mh, mbg));
        let fh = 16.5 * s;
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            mx + mw * 0.5,
            my + (mh - fh) * 0.5,
            fh,
            metric.as_str(),
            mfg,
        );
    }

    // Interactive RETRY & EXIT mini buttons
    let [rx, ry, rw, rh] = g.retry_rect;
    q.push(UiQuad::rect(rx - 1.0, ry - 1.0, rw + 2.0, rh + 2.0, [0.48, 0.78, 1.0, 0.85]));
    q.push(UiQuad::rect(rx, ry, rw, rh, [0.12, 0.34, 0.68, 0.94]));
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        rx + rw * 0.5,
        ry + (rh - g.btn_h_text) * 0.5,
        g.btn_h_text,
        if zh { "重来" } else { "RETRY" },
        [1.0, 1.0, 1.0, 1.0],
    );

    let [ex, ey, ew, eh] = g.exit_rect;
    q.push(UiQuad::rect(ex - 1.0, ey - 1.0, ew + 2.0, eh + 2.0, [1.0, 0.52, 0.52, 0.85]));
    q.push(UiQuad::rect(ex, ey, ew, eh, [0.64, 0.14, 0.18, 0.94]));
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        ex + ew * 0.5,
        ey + (eh - g.btn_h_text) * 0.5,
        g.btn_h_text,
        if zh { "退出" } else { "EXIT" },
        [1.0, 1.0, 1.0, 1.0],
    );

    // Optional live hint toast directly under the top-center pill
    if !hint.as_str().is_empty() {
        let hh = 18.0 * s;
        let htw = measure_hd_text_for(tex.hd.ui_font, hh, hint.as_str());
        let hbw = (htw + 28.0 * s).min(vw * 0.76);
        let hbh = hh + 12.0 * s;
        let hbx = (vw - hbw) * 0.5;
        let hby = py + ph + 8.0 * s;
        q.push(UiQuad::rect(
            hbx - 1.5,
            hby - 1.5,
            hbw + 3.0,
            hbh + 3.0,
            [1.0, 0.82, 0.28, 0.88],
        ));
        q.push(UiQuad::rect(hbx, hby, hbw, hbh, [0.06, 0.10, 0.20, 0.90]));
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            hbx + hbw * 0.5,
            hby + (hbh - hh) * 0.5,
            hh,
            hint.as_str(),
            [1.0, 0.95, 0.62, 1.0],
        );
    }
}

/// Visual tier for a racer's network latency badge in the in-race top-left player list.
/// Mirrors original KartRider: 1 green bar = very low server RTT, increasing bars turning yellow
/// then amber-orange as latency grows, 5 red bars = severe lag near disconnect, and a red cross
/// (`Disconnected`) when a WebSocket drops or packets time out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LatencyBadge {
    Bars { count: u8, color: [f32; 4] },
    Disconnected,
}

#[inline]
pub fn classify_latency_badge(ping_ms: u16, disconnected: bool) -> LatencyBadge {
    if disconnected {
        return LatencyBadge::Disconnected;
    }
    match ping_ms {
        0..=49 => LatencyBadge::Bars {
            count: 1,
            color: [0.18, 0.94, 0.42, 1.0],
        },
        50..=99 => LatencyBadge::Bars {
            count: 2,
            color: [0.46, 0.92, 0.28, 1.0],
        },
        100..=159 => LatencyBadge::Bars {
            count: 3,
            color: [1.0, 0.88, 0.16, 1.0],
        },
        160..=239 => LatencyBadge::Bars {
            count: 4,
            color: [1.0, 0.58, 0.12, 1.0],
        },
        _ => LatencyBadge::Bars {
            count: 5,
            color: [1.0, 0.22, 0.20, 1.0],
        },
    }
}

fn draw_latency_badge(
    q: &mut Vec<UiQuad>,
    x0: f32,
    row_y: f32,
    sig_w: f32,
    row_inner_h: f32,
    s: f32,
    badge: LatencyBadge,
) {
    match badge {
        LatencyBadge::Bars { count, color } => {
            const BAR_H: [f32; 5] = [6.0, 9.0, 12.0, 15.0, 18.0];
            let bar_w = 3.5 * s;
            let bar_gap = 2.0 * s;
            let base_y = row_y + row_inner_h - 3.5 * s;
            let outline = 1.0 * s;
            for (i, &h_base) in BAR_H.iter().enumerate() {
                let bx = x0 + i as f32 * (bar_w + bar_gap);
                let bh = h_base * s;
                let by = base_y - bh;
                if (i as u8) < count {
                    q.push(UiQuad::rect(
                        bx - outline,
                        by - outline,
                        bar_w + outline * 2.0,
                        bh + outline * 2.0,
                        [0.02, 0.04, 0.08, 0.88],
                    ));
                    q.push(UiQuad::rect(bx, by, bar_w, bh, color));
                } else {
                    q.push(UiQuad::rect(bx, by, bar_w, bh, [0.06, 0.09, 0.16, 0.56]));
                }
            }
        }
        LatencyBadge::Disconnected => {
            let cx = x0 + sig_w * 0.5;
            let cy = row_y + row_inner_h * 0.5;
            let box_sz = 17.5 * s;
            let rim = 1.2 * s;
            q.push(UiQuad::rect(
                cx - box_sz * 0.5 - rim,
                cy - box_sz * 0.5 - rim,
                box_sz + rim * 2.0,
                box_sz + rim * 2.0,
                [0.95, 0.24, 0.22, 0.94],
            ));
            q.push(UiQuad::rect(
                cx - box_sz * 0.5,
                cy - box_sz * 0.5,
                box_sz,
                box_sz,
                [0.20, 0.03, 0.05, 0.90],
            ));
            let step = 1.25 * s;
            let seg = 2.8 * s;
            let core = 1.35 * s;
            for t in -4..=4 {
                let d = t as f32 * step;
                // Diagonal `\`
                q.push(UiQuad::rect(
                    cx + d - seg * 0.5,
                    cy + d - seg * 0.5,
                    seg,
                    seg,
                    [1.0, 0.22, 0.20, 1.0],
                ));
                // Diagonal `/`
                q.push(UiQuad::rect(
                    cx + d - seg * 0.5,
                    cy - d - seg * 0.5,
                    seg,
                    seg,
                    [1.0, 0.22, 0.20, 1.0],
                ));
            }
            for t in -3..=3 {
                let d = t as f32 * step;
                q.push(UiQuad::rect(
                    cx + d - core * 0.5,
                    cy + d - core * 0.5,
                    core,
                    core,
                    [1.0, 0.64, 0.60, 0.92],
                ));
                q.push(UiQuad::rect(
                    cx + d - core * 0.5,
                    cy - d - core * 0.5,
                    core,
                    core,
                    [1.0, 0.64, 0.60, 0.92],
                ));
            }
        }
    }
}

#[inline]
fn truncate_utf8_chars(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => &s[..byte_idx],
        None => s,
    }
}

/// Interactive button actions on the post-race 3D Award Pedestal Stage (`GameFinalIndiStage` / `GameFinalTeamStage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PodiumAction {
    BackToRoom,
    RaceAgain,
    ToggleTable,
}

/// Snapshot of one racer's final match record displayed in the Award Podium Scoreboard Table.
#[derive(Debug, Clone)]
pub struct PodiumEntry {
    pub racer_idx: usize,
    pub rank: usize,
    pub name: String,
    pub is_player: bool,
    pub team: TeamId,
    pub finished: bool,
    pub finish_time_ms: Option<u32>,
    pub team_points: u32,
    pub reward_rp: u32,
    pub reward_lucci: u32,
    pub rp: u32,
}

/// Live state of the dedicated post-race 3D Award Pedestal Stage (`award_indi.1s` / `award_team.1s`).
#[derive(Debug, Clone)]
pub struct AwardPodiumState {
    pub elapsed_s: f32,
    pub track_label: String,
    pub mode_label: String,
    pub is_team_mode: bool,
    pub is_speed_team: bool,
    pub team_scores: [u32; 2],
    pub winning_team: TeamId,
    pub perfect_victory: bool,
    pub player_finished: bool,
    pub player_won: bool,
    pub player_rank: usize,
    pub is_multiplayer: bool,
    pub table_visible: bool,
    pub auto_return_s: Option<f32>,
    pub entries: Vec<PodiumEntry>,
    /// Winning racers mounted on the 3D pedestal (`(racer_idx, rank_label, world_pos, yaw_offset_rad)`).
    pub mounted_racers: Vec<(usize, String, Vec3, f32)>,
    pub origin: Vec3,
    /// Orthonormal track-aligned pedestal frame (`col0 = right, col1 = forward, col2 = up`).
    pub award_rot: Mat3,
    /// Local position of the `"first"` podium slot inside `award_indi.1s` (used by `FinalCameraman`).
    pub first_slot_local: Vec3,
    pub hover_action: Option<PodiumAction>,
    pub hit_boxes: RefCell<Vec<([f32; 4], PodiumAction)>>,
}

impl AwardPodiumState {
    pub fn update_hover(&mut self, px: f32, py: f32) {
        let mut found = None;
        for &(r, act) in self.hit_boxes.borrow().iter().rev() {
            if px >= r[0] && px <= r[0] + r[2] && py >= r[1] && py <= r[1] + r[3] {
                found = Some(act);
                break;
            }
        }
        self.hover_action = found;
    }

    pub fn click(&self, px: f32, py: f32) -> Option<PodiumAction> {
        for &(r, act) in self.hit_boxes.borrow().iter().rev() {
            if px >= r[0] && px <= r[0] + r[2] && py >= r[1] && py <= r[1] + r[3] {
                return Some(act);
            }
        }
        None
    }
}

fn project_world_to_screen(view_proj: Mat4, world_pt: Vec3, vw: f32, vh: f32) -> Option<(f32, f32)> {
    let clip = view_proj * Vec4::new(world_pt.x, world_pt.y, world_pt.z, 1.0);
    if clip.w <= 0.1 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.x.abs() > 1.25 || ndc.y.abs() > 1.25 {
        return None;
    }
    let sx = (ndc.x * 0.5 + 0.5) * vw;
    let sy = (0.5 - ndc.y * 0.5) * vh;
    Some((sx, sy))
}

/// Projects a 3D crosshair anchor point (`0x65e4da` / `0x65e610`) allowing slight off-screen
/// target coordinates during `InRange` (`lock_state == 1`) linear interpolation.
fn project_crosshair_point(view_proj: Mat4, world_pt: Vec3, vw: f32, vh: f32) -> Option<(f32, f32)> {
    let clip = view_proj * Vec4::new(world_pt.x, world_pt.y, world_pt.z, 1.0);
    if !clip.w.is_finite() || clip.w <= 1e-3 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if !ndc.x.is_finite() || !ndc.y.is_finite() || ndc.x.abs() > 4.0 || ndc.y.abs() > 4.0 {
        return None;
    }
    let sx = (ndc.x * 0.5 + 0.5) * vw;
    let sy = (0.5 - ndc.y * 0.5) * vh;
    Some((sx, sy))
}

#[inline]
fn draw_podium_text(
    q: &mut Vec<UiQuad>,
    font: UiTexMeta,
    x: f32,
    y: f32,
    h: f32,
    text: &str,
    col: [f32; 4],
    s: f32,
) {
    let sh = [0.02, 0.04, 0.08, (col[3] * 0.94).clamp(0.0, 1.0)];
    let d = (1.50 * s).max(1.1);
    draw_hd_text(q, font, x - d, y, h, text, sh);
    draw_hd_text(q, font, x + d, y, h, text, sh);
    draw_hd_text(q, font, x, y - d, h, text, sh);
    draw_hd_text(q, font, x, y + d, h, text, sh);
    draw_hd_text(q, font, x, y, h, text, col);
}

#[inline]
fn draw_podium_text_center(
    q: &mut Vec<UiQuad>,
    font: UiTexMeta,
    cx: f32,
    y: f32,
    h: f32,
    text: &str,
    col: [f32; 4],
    s: f32,
) {
    let w = measure_hd_text_for(font, h, text);
    draw_podium_text(q, font, cx - w * 0.5, y, h, text, col, s);
}

/// UV rect inside `stage/common/aw_05@zz.png` (`256×287`) for a 33×33 rank square (Solo orange,
/// Team Red, or Team Blue, plus `-` retired square on DNF).
#[inline]
fn aw05_rank_square_px(is_team: bool, team: TeamId, rank: usize, finished: bool) -> [f32; 4] {
    if !finished {
        return if !is_team {
            [66.0, 198.0, 99.0, 231.0]
        } else {
            match team {
                TeamId::Red => [99.0, 231.0, 132.0, 264.0],
                TeamId::Blue => [99.0, 198.0, 132.0, 231.0],
            }
        };
    }
    let r = rank.clamp(1, 8) - 1;
    let col = (r % 4) as f32 * 33.0;
    let row_base = if !is_team {
        0.0
    } else {
        match team {
            TeamId::Red => 66.0,
            TeamId::Blue => 132.0,
        }
    };
    let y0 = row_base + (r / 4) as f32 * 33.0;
    [col, y0, col + 33.0, y0 + 33.0]
}

/// Renders the authentic post-race 3D Award Pedestal UI overlay (`GameFinalIndiStage` &
/// `GameFinalTeamStage`): clean outlined victory header floating over the live in-track scene,
/// 3D-projected winner nameplates above cheering drivers, translucent `aw_05@zz.png` KartRider
/// results rows sliding in from the left (`0x69abb5`/`0x69bbc0`), and sleek bottom action pills.
pub fn append_award_podium_overlay_quads(
    podium: &AwardPodiumState,
    view_proj: Mat4,
    tex: &UiTextures,
    vw: f32,
    vh: f32,
    q: &mut Vec<UiQuad>,
) {
    let s = (vh / 1080.0).clamp(0.55, 2.0);
    let mut hits = podium.hit_boxes.borrow_mut();
    hits.clear();

    // 1) Top Victory Title + Compact Subtitle / Team Score Pill floating cleanly over the track sky
    //    (zero heavy opaque top/bottom bars blocking the real track gantry & scenery!).
    let (title_text, title_col, accent_col) = if podium.is_team_mode {
        match podium.winning_team {
            TeamId::Red => (
                if podium.perfect_victory {
                    "RED TEAM PERFECT VICTORY!"
                } else {
                    "RED TEAM VICTORY!"
                },
                [1.0, 0.94, 0.36, 1.0],
                [0.94, 0.20, 0.24, 0.96],
            ),
            TeamId::Blue => (
                if podium.perfect_victory {
                    "BLUE TEAM PERFECT VICTORY!"
                } else {
                    "BLUE TEAM VICTORY!"
                },
                [0.54, 0.95, 1.0, 1.0],
                [0.14, 0.58, 1.0, 0.96],
            ),
        }
    } else if !podium.player_finished {
        (
            "RETIRE",
            [1.0, 0.42, 0.36, 1.0],
            [0.88, 0.24, 0.22, 0.92],
        )
    } else if podium.player_rank == 1 {
        (
            "1ST PLACE VICTORY!",
            [1.0, 0.94, 0.36, 1.0],
            [1.0, 0.78, 0.14, 0.94],
        )
    } else if podium.player_won {
        (
            "PODIUM FINISH!",
            [0.54, 0.95, 1.0, 1.0],
            [0.18, 0.68, 1.0, 0.94],
        )
    } else {
        (
            "RACE COMPLETE",
            [0.92, 0.96, 1.0, 1.0],
            [0.36, 0.58, 0.86, 0.90],
        )
    };

    // Thick-outlined glossy KartRider racing banner title directly over the live track sky!
    let title_h = 44.0 * s;
    draw_banner_text_center(
        q,
        tex.hd.font,
        vw * 0.5,
        14.0 * s,
        title_h,
        title_text,
        title_col,
    );

    if podium.is_team_mode {
        let badge_w = 432.0 * s;
        let badge_h = 30.0 * s;
        let bx = (vw - badge_w) * 0.5;
        let by = 64.0 * s;
        let half = badge_w * 0.5;
        q.push(UiQuad::rect(
            bx - 2.0 * s,
            by - 2.0 * s,
            badge_w + 4.0 * s,
            badge_h + 4.0 * s,
            [0.98, 0.86, 0.34, 0.92],
        ));
        q.push(UiQuad::rect(
            bx,
            by,
            half - 1.0,
            badge_h,
            if podium.winning_team == TeamId::Red {
                [0.88, 0.14, 0.18, 0.94]
            } else {
                [0.52, 0.12, 0.16, 0.86]
            },
        ));
        q.push(UiQuad::rect(
            bx + half + 1.0,
            by,
            half - 1.0,
            badge_h,
            if podium.winning_team == TeamId::Blue {
                [0.10, 0.48, 0.96, 0.94]
            } else {
                [0.09, 0.30, 0.72, 0.86]
            },
        ));
        let mut r_buf = StackStr::<32>::new();
        let mut b_buf = StackStr::<32>::new();
        if podium.is_speed_team {
            let _ = write!(r_buf, "RED TEAM  {} PT", podium.team_scores[0]);
            let _ = write!(b_buf, "BLUE TEAM  {} PT", podium.team_scores[1]);
        } else {
            let _ = r_buf.write_str(if podium.winning_team == TeamId::Red {
                "RED TEAM - WIN!"
            } else {
                "RED TEAM - LOSE"
            });
            let _ = b_buf.write_str(if podium.winning_team == TeamId::Blue {
                "BLUE TEAM - WIN!"
            } else {
                "BLUE TEAM - LOSE"
            });
        }
        draw_podium_text_center(
            q,
            tex.hd.ui_font,
            bx + half * 0.5,
            by + 7.0 * s,
            15.0 * s,
            r_buf.as_str(),
            [1.0, 1.0, 1.0, 1.0],
            s,
        );
        draw_podium_text_center(
            q,
            tex.hd.ui_font,
            bx + half + half * 0.5,
            by + 7.0 * s,
            15.0 * s,
            b_buf.as_str(),
            [1.0, 1.0, 1.0, 1.0],
            s,
        );
    } else {
        let mut sub_buf = StackStr::<96>::new();
        let _ = write!(sub_buf, "{}   |   {}", podium.track_label, podium.mode_label);
        let sub = sub_buf.as_str();
        let sub_h = 15.0 * s;
        let sub_w = measure_hd_text_for(tex.hd.ui_font, sub_h, sub) + 30.0 * s;
        let sub_x = (vw - sub_w) * 0.5;
        let sub_y = 63.0 * s;
        q.push(UiQuad::rect(
            sub_x,
            sub_y,
            sub_w,
            24.0 * s,
            [0.04, 0.09, 0.20, 0.46],
        ));
        draw_podium_text_center(
            q,
            tex.hd.ui_font,
            vw * 0.5,
            sub_y + 4.5 * s,
            sub_h,
            sub,
            [0.92, 0.97, 1.0, 0.98],
            s,
        );
    }

    // 2) Authentic `GameFinalIndiStage` / `GameFinalTeamStage` resultPanel slide-in timing
    //    (`0x69abb5` + `0x69bbc0`): first ~0.62s showcases the unobstructed in-track pedestal
    //    zoom-in (`FinalCameraman`), then the translucent results rows swoosh cleanly in from left.
    let slide_p = ((podium.elapsed_s - 0.62) / 0.34).clamp(0.0, 1.0);
    let slide_ease = 1.0 - (1.0 - slide_p).powi(3);
    let table_alpha = slide_ease;
    let show_table = podium.table_visible && table_alpha > 0.02;

    let rows = podium.entries.len().clamp(1, 8);
    let row_h = 37.5 * s;
    let hdr_h = 30.0 * s;
    let table_h = hdr_h + 5.0 * s + rows as f32 * row_h;
    let bottom_limit = vh - 74.0 * s;
    let ty = (bottom_limit - table_h).max(vh * 0.54);

    // 3) 3D-Projected Floating Podium Nameplates cleanly above each cheering winner!
    let tag_alpha = (podium.elapsed_s / 0.35).clamp(0.0, 1.0);
    if tag_alpha > 0.02 {
        for (slot_i, &(racer_idx, ref badge_lbl, world_pos, _)) in
            podium.mounted_racers.iter().enumerate()
        {
            let Some(entry) = podium.entries.iter().find(|e| e.racer_idx == racer_idx) else {
                continue;
            };
            let head_pt = world_pos + Vec3::Z * 2.15;
            let Some((sx, sy)) = project_world_to_screen(view_proj, head_pt, vw, vh) else {
                continue;
            };
            let max_y = if show_table {
                (ty - 10.0 * s).max(122.0 * s)
            } else {
                vh * 0.84
            };
            let ny = sy.clamp(118.0 * s, max_y);
            let mut tag_buf = StackStr::<48>::new();
            let _ = write!(tag_buf, "{badge_lbl}  ");
            for ch in truncate_utf8_chars(&entry.name, 10).chars() {
                let _ = tag_buf.write_char(ch.to_ascii_uppercase());
            }
            let tag_txt = tag_buf.as_str();
            let fsz = 13.5 * s;
            let tw = measure_hd_text_for(tex.hd.ui_font, fsz, tag_txt);
            let pw = tw + 22.0 * s;
            let ph = 24.0 * s;
            let px = (sx - pw * 0.5).clamp(16.0 * s, vw - pw - 16.0 * s);
            let py = ny - ph;
            let (rim, bg) = if podium.is_team_mode {
                match entry.team {
                    TeamId::Red => (
                        [1.0, 0.36, 0.38, 0.94 * tag_alpha],
                        [0.42, 0.06, 0.10, 0.74 * tag_alpha],
                    ),
                    TeamId::Blue => (
                        [0.36, 0.84, 1.0, 0.94 * tag_alpha],
                        [0.05, 0.20, 0.48, 0.74 * tag_alpha],
                    ),
                }
            } else {
                match slot_i {
                    0 => (
                        [1.0, 0.88, 0.26, 0.96 * tag_alpha],
                        [0.32, 0.20, 0.02, 0.78 * tag_alpha],
                    ),
                    1 => (
                        [0.80, 0.90, 1.0, 0.94 * tag_alpha],
                        [0.08, 0.16, 0.30, 0.74 * tag_alpha],
                    ),
                    _ => (
                        [0.94, 0.64, 0.34, 0.94 * tag_alpha],
                        [0.24, 0.12, 0.04, 0.74 * tag_alpha],
                    ),
                }
            };
            q.push(UiQuad::rect(px - 1.8 * s, py - 1.8 * s, pw + 3.6 * s, ph + 3.6 * s, rim));
            q.push(UiQuad::rect(px, py, pw, ph, bg));
            draw_podium_text_center(
                q,
                tex.hd.ui_font,
                px + pw * 0.5,
                py + 5.0 * s,
                fsz,
                tag_txt,
                if entry.is_player {
                    [1.0, 0.96, 0.42, tag_alpha]
                } else {
                    [1.0, 1.0, 1.0, tag_alpha]
                },
                s,
            );
        }
    }

    // 4) Authentic Translucent KartRider Match Results Overlay (`aw_05@zz.png` headers & rank squares
    //    + outlined KartRider yellow/white records floating cleanly over the in-track pedestal —
    //    NO opaque dark container box blocking the pedestal or track scenery!).
    if show_table {
        let x_off = -(1.0 - slide_ease) * vw * 0.42;
        let table_w = (vw * 0.68).min(1120.0 * s);
        let tx = (vw - table_w) * 0.5 + x_off;

        // Crisp frosted header strip with a clean golden accent rule (high readability over bright 3D pedestals)
        q.push(UiQuad::rect(
            tx,
            ty,
            table_w,
            hdr_h,
            [0.03, 0.08, 0.18, 0.74 * table_alpha],
        ));
        q.push(UiQuad::rect(
            tx,
            ty + hdr_h - 1.8 * s,
            table_w,
            1.8 * s,
            [accent_col[0], accent_col[1], accent_col[2], 0.80 * table_alpha],
        ));

        // Proportional column centers & anchors matching `stage_window.bml`
        let col_rank_x = tx + 14.0 * s;
        let col_team_rank_x = tx + 100.0 * s;
        let col_rider_x = if podium.is_team_mode {
            tx + 144.0 * s
        } else {
            tx + 64.0 * s
        };
        let col_rider_cx = col_rider_x + 86.0 * s;
        let col_time_cx = if podium.is_speed_team {
            tx + table_w * 0.51
        } else {
            tx + table_w * 0.54
        };
        let col_score_cx = tx + table_w * 0.65;
        let col_rp_cx = if podium.is_speed_team {
            tx + table_w * 0.78
        } else {
            tx + table_w * 0.75
        };
        let col_lucci_cx = tx + table_w * 0.91;

        // Authentic 4× HD `aw_05@zz.png` yellow-outlined column headers (`ID`, `TIME`, `SCORE`, `RP`, `LUCCI`)
        let hdr_tint = [1.0, 1.0, 1.0, table_alpha];
        let hdr_spr_h = 21.0 * s;
        let hdr_spr_y = ty + (hdr_h - hdr_spr_h) * 0.5;
        let draw_aw05_hdr = |q: &mut Vec<UiQuad>, cx: f32, px: [f32; 4], fallback: &str| {
            if let Some(aw) = tex.aw_05 {
                let aspect = (px[2] - px[0]) / (px[3] - px[1]).max(1.0);
                let w = hdr_spr_h * aspect;
                q.push(UiQuad::sprite(
                    aw.id,
                    cx - w * 0.5,
                    hdr_spr_y,
                    w,
                    hdr_spr_h,
                    aw.uv_px(px[0], px[1], px[2], px[3]),
                    hdr_tint,
                ));
            } else {
                draw_podium_text_center(
                    q,
                    tex.hd.ui_font,
                    cx,
                    ty + 8.0 * s,
                    14.5 * s,
                    fallback,
                    [1.0, 0.92, 0.26, table_alpha],
                    s,
                );
            }
        };
        draw_aw05_hdr(q, col_rider_cx, [132.0, 0.0, 221.0, 24.0], "ID");
        draw_aw05_hdr(q, col_time_cx, [132.0, 24.0, 222.0, 47.0], "TIME");
        if podium.is_speed_team {
            draw_aw05_hdr(q, col_score_cx, [132.0, 226.0, 220.0, 251.0], "SCORE");
        }
        draw_aw05_hdr(q, col_rp_cx, [132.0, 50.0, 221.0, 74.0], "RP");
        draw_aw05_hdr(q, col_lucci_cx, [132.0, 74.0, 221.0, 98.0], "LUCCI");

        let mut ry = ty + hdr_h + 5.0 * s;
        let r_fsz = 17.5 * s;
        for entry in podium.entries.iter().take(8) {
            let rh_in = row_h - 3.5 * s;
            // Authentic light translucent `bgBar`: highlighted on local player's row, whisper-light
            // on other rows so the 3D pedestal & track remain clearly visible behind the records!
            let row_bg = if entry.is_player {
                if podium.is_team_mode {
                    match entry.team {
                        TeamId::Red => [0.68, 0.14, 0.18, 0.78 * table_alpha],
                        TeamId::Blue => [0.10, 0.38, 0.84, 0.78 * table_alpha],
                    }
                } else {
                    [0.12, 0.34, 0.74, 0.78 * table_alpha]
                }
            } else if podium.is_team_mode {
                match entry.team {
                    TeamId::Red => [0.28, 0.06, 0.10, 0.64 * table_alpha],
                    TeamId::Blue => [0.05, 0.14, 0.32, 0.64 * table_alpha],
                }
            } else {
                [0.03, 0.07, 0.16, 0.64 * table_alpha]
            };
            q.push(UiQuad::rect(tx, ry, table_w, rh_in, row_bg));
            if entry.is_player {
                q.push(UiQuad::rect(
                    tx,
                    ry,
                    4.0 * s,
                    rh_in,
                    [1.0, 0.92, 0.28, table_alpha],
                ));
                q.push(UiQuad::rect(
                    tx,
                    ry,
                    table_w,
                    1.2 * s,
                    [1.0, 0.92, 0.38, 0.62 * table_alpha],
                ));
                q.push(UiQuad::rect(
                    tx,
                    ry + rh_in - 1.2 * s,
                    table_w,
                    1.2 * s,
                    [1.0, 0.92, 0.38, 0.62 * table_alpha],
                ));
            } else if podium.is_team_mode {
                let sc = if entry.team == TeamId::Red {
                    [1.0, 0.28, 0.30, 0.88 * table_alpha]
                } else {
                    [0.24, 0.68, 1.0, 0.88 * table_alpha]
                };
                q.push(UiQuad::rect(tx, ry, 3.5 * s, rh_in, sc));
            }

            let text_y = ry + (rh_in - r_fsz) * 0.5;
            let sq_sz = 28.0 * s;
            let sq_y = ry + (rh_in - sq_sz) * 0.5;

            // Authentic 4× HD `aw_05@zz.png` Rank Square / Team WIN-LOSE + Rank Badges!
            if podium.is_team_mode {
                let team_won = entry.team == podium.winning_team;
                if let Some(aw) = tex.aw_05 {
                    let wl_px = match (team_won, entry.team) {
                        (true, TeamId::Red) => [132.0, 149.0, 185.0, 173.0],
                        (true, TeamId::Blue) => [132.0, 124.0, 185.0, 148.0],
                        (false, TeamId::Red) => [132.0, 199.0, 201.0, 226.0],
                        (false, TeamId::Blue) => [132.0, 173.0, 201.0, 199.0],
                    };
                    let wl_h = 24.0 * s;
                    let wl_w = wl_h * ((wl_px[2] - wl_px[0]) / (wl_px[3] - wl_px[1]));
                    let wl_y = ry + (rh_in - wl_h) * 0.5;
                    q.push(UiQuad::sprite(
                        aw.id,
                        col_rank_x,
                        wl_y,
                        wl_w,
                        wl_h,
                        aw.uv_px(wl_px[0], wl_px[1], wl_px[2], wl_px[3]),
                        hdr_tint,
                    ));

                    let sq_px = aw05_rank_square_px(true, entry.team, entry.rank, entry.finished);
                    q.push(UiQuad::sprite(
                        aw.id,
                        col_team_rank_x,
                        sq_y,
                        sq_sz,
                        sq_sz,
                        aw.uv_px(sq_px[0], sq_px[1], sq_px[2], sq_px[3]),
                        hdr_tint,
                    ));
                } else {
                    let lbl = if team_won { "WIN" } else { "LOSE" };
                    let col = if entry.team == TeamId::Red {
                        [1.0, 0.36, 0.36, table_alpha]
                    } else {
                        [0.36, 0.78, 1.0, table_alpha]
                    };
                    draw_podium_text(q, tex.hd.ui_font, col_rank_x, text_y, r_fsz, lbl, col, s);
                }
            } else if let Some(aw) = tex.aw_05 {
                let sq_px = aw05_rank_square_px(false, entry.team, entry.rank, entry.finished);
                q.push(UiQuad::sprite(
                    aw.id,
                    col_rank_x,
                    sq_y,
                    sq_sz,
                    sq_sz,
                    aw.uv_px(sq_px[0], sq_px[1], sq_px[2], sq_px[3]),
                    hdr_tint,
                ));
            } else {
                let mut r_buf = StackStr::<8>::new();
                if entry.finished {
                    let _ = write!(r_buf, "{}", entry.rank);
                } else {
                    let _ = r_buf.write_str("-");
                }
                draw_podium_text(
                    q,
                    tex.hd.ui_font,
                    col_rank_x + 6.0 * s,
                    text_y,
                    r_fsz,
                    r_buf.as_str(),
                    [1.0, 0.90, 0.26, table_alpha],
                    s,
                );
            }

            // Glove icon + Outlined KartRider Yellow/White Rider Name
            let glove = kr_store::glove_rank_for_rp(entry.rp);
            let gsz = 23.0 * s;
            let gy = ry + (rh_in - gsz) * 0.5;
            if let Some(&gmeta) = tex.gloves.get(glove.glove_asset) {
                q.push(UiQuad::sprite(
                    gmeta.id,
                    col_rider_x,
                    gy,
                    gsz,
                    gsz,
                    [0.0, 0.0, 1.0, 1.0],
                    hdr_tint,
                ));
            }
            let name_col = if entry.is_player {
                [1.0, 0.96, 0.34, table_alpha]
            } else {
                [1.0, 0.94, 0.62, table_alpha]
            };
            draw_podium_text(
                q,
                tex.hd.ui_font,
                col_rider_x + gsz + 8.0 * s,
                text_y,
                r_fsz,
                truncate_utf8_chars(&entry.name, 14),
                name_col,
                s,
            );

            // Finish Time or RETIRE (outlined yellow / red)
            let mut time_buf = StackStr::<16>::new();
            let time_col = match (entry.finished, entry.finish_time_ms) {
                (true, Some(ms)) => {
                    let (tm, ts, tc) = format_mm_ss_cc_stack(ms);
                    let _ = write!(time_buf, "{}:{}.{}", tm.as_str(), ts.as_str(), tc.as_str());
                    [1.0, 0.96, 0.52, table_alpha]
                }
                _ => {
                    let _ = time_buf.write_str("RETIRE");
                    [1.0, 0.38, 0.34, table_alpha]
                }
            };
            draw_podium_text_center(
                q,
                tex.hd.ui_font,
                col_time_cx,
                text_y,
                r_fsz,
                time_buf.as_str(),
                time_col,
                s,
            );

            // Team Points (SpeedTeam)
            if podium.is_speed_team {
                let mut pt_buf = StackStr::<8>::new();
                if entry.team_points > 0 {
                    let _ = write!(pt_buf, "+{}", entry.team_points);
                } else {
                    let _ = pt_buf.write_str("0");
                }
                let pt_col = if entry.team_points > 0 {
                    [1.0, 0.94, 0.34, table_alpha]
                } else {
                    [0.80, 0.86, 0.94, table_alpha]
                };
                draw_podium_text_center(
                    q,
                    tex.hd.ui_font,
                    col_score_cx,
                    text_y,
                    r_fsz,
                    pt_buf.as_str(),
                    pt_col,
                    s,
                );
            }

            // +RP & +LUCCI
            let mut rp_buf = StackStr::<16>::new();
            let mut lucci_buf = StackStr::<16>::new();
            let _ = write!(rp_buf, "+{}", entry.reward_rp);
            let _ = write!(lucci_buf, "+{}", entry.reward_lucci);
            draw_podium_text_center(
                q,
                tex.hd.ui_font,
                col_rp_cx,
                text_y,
                r_fsz,
                rp_buf.as_str(),
                [0.54, 0.96, 1.0, table_alpha],
                s,
            );
            draw_podium_text_center(
                q,
                tex.hd.ui_font,
                col_lucci_cx,
                text_y,
                r_fsz,
                lucci_buf.as_str(),
                [1.0, 0.90, 0.30, table_alpha],
                s,
            );

            ry += row_h;
        }
    }

    // 5) Sleek Floating Bottom Action Pills (`返回房间` / `BACK TO ROOM`, `再来一次` / `RACE AGAIN`, `TAB`)
    let zh_podium = crate::ui_i18n::hud_lang_zh();
    let btn_h = 44.0 * s;
    let btn_y = vh - 60.0 * s;
    let btn_gap = 18.0 * s;
    let mut back_buf = StackStr::<48>::new();
    if let Some(rem) = podium.auto_return_s {
        if zh_podium {
            let _ = write!(back_buf, "返回房间 ({})", rem.ceil().max(0.0) as u32);
        } else {
            let _ = write!(back_buf, "BACK TO ROOM ({})", rem.ceil().max(0.0) as u32);
        }
    } else {
        let _ = back_buf.write_str(if zh_podium { "返回房间" } else { "BACK TO ROOM" });
    }
    let again_label = if zh_podium { "再来一次" } else { "RACE AGAIN" };
    let toggle_label = if podium.table_visible {
        if zh_podium { "隐藏列表 (TAB)" } else { "HIDE TABLE (TAB)" }
    } else if zh_podium {
        "切换列表 (TAB)"
    } else {
        "SHOW TABLE (TAB)"
    };
    let mut specs: [(&str, f32, PodiumAction, bool); 3] =
        [("", 0.0, PodiumAction::BackToRoom, false); 3];
    let mut spec_len = 0usize;
    specs[spec_len] = (back_buf.as_str(), 250.0 * s, PodiumAction::BackToRoom, true);
    spec_len += 1;
    if !podium.is_multiplayer {
        specs[spec_len] = (again_label, 196.0 * s, PodiumAction::RaceAgain, false);
        spec_len += 1;
    }
    specs[spec_len] = (toggle_label, 214.0 * s, PodiumAction::ToggleTable, false);
    spec_len += 1;

    let total_w: f32 = specs[..spec_len].iter().map(|x| x.1).sum::<f32>()
        + btn_gap * (spec_len.saturating_sub(1)) as f32;
    let mut bx = (vw - total_w) * 0.5;
    for &(label, bw, action, is_primary) in &specs[..spec_len] {
        let hovered = podium.hover_action == Some(action);
        let pill = if is_primary {
            tex.hd.pill_gold
        } else {
            tex.hd.pill_blue
        };
        let tint = if hovered {
            [1.16, 1.16, 1.16, 1.0]
        } else {
            [1.0, 1.0, 1.0, 0.94]
        };
        draw_nine_slice(q, pill, bx, btn_y, bw, btn_h, 14.0 * s, 14.0 * s, tint);
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            bx + bw * 0.5,
            btn_y + 13.0 * s,
            16.5 * s,
            label,
            [1.0, 1.0, 1.0, 1.0],
        );
        hits.push(([bx, btn_y, bw, btn_h], action));
        bx += bw + btn_gap;
    }
}

#[cfg(test)]
mod latency_badge_tests {
    use super::*;

    #[test]
    fn latency_tiers_escalate_from_one_green_bar_to_yellow_to_five_red_and_disconnect_cross() {
        assert_eq!(
            classify_latency_badge(12, false),
            LatencyBadge::Bars {
                count: 1,
                color: [0.18, 0.94, 0.42, 1.0],
            }
        );
        assert_eq!(
            classify_latency_badge(75, false),
            LatencyBadge::Bars {
                count: 2,
                color: [0.46, 0.92, 0.28, 1.0],
            }
        );
        assert_eq!(
            classify_latency_badge(125, false),
            LatencyBadge::Bars {
                count: 3,
                color: [1.0, 0.88, 0.16, 1.0],
            }
        );
        assert_eq!(
            classify_latency_badge(200, false),
            LatencyBadge::Bars {
                count: 4,
                color: [1.0, 0.58, 0.12, 1.0],
            }
        );
        assert_eq!(
            classify_latency_badge(350, false),
            LatencyBadge::Bars {
                count: 5,
                color: [1.0, 0.22, 0.20, 1.0],
            }
        );
        assert_eq!(
            classify_latency_badge(12, true),
            LatencyBadge::Disconnected
        );
    }

    #[test]
    fn truncate_utf8_chars_handles_multibyte_safely() {
        assert_eq!(truncate_utf8_chars("DaoPro", 10), "DaoPro");
        assert_eq!(truncate_utf8_chars("SuperLongRiderName", 10), "SuperLongR");
        assert_eq!(truncate_utf8_chars("跑跑卡丁车第一名", 5), "跑跑卡丁车");
    }
}
