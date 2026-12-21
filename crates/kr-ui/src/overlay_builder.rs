//! Builds hardware-accelerated `UiQuad` lists for the `.bml`-driven 1080p KartRider HUD.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;

use glam::{Mat3, Mat4, Vec2, Vec3, Vec4};
use kr_game::{
    GameMode, HazardKind, ItemKind, MissionKind, MissionOutcome, RacePhase, RaceWorld,
    RacerSummary, TeamId,
};
use kr_physics::{BoostKind, N2oSlotKind};
use kr_render::overlay::{OverlayRenderer, UiQuad, UiTexId, UiTexMeta};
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

    pub fn as_id(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Cotton => "cotton",
            Self::Bike => "bike",
            Self::Pylon => "pylon",
            Self::Angel => "angel",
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
    /// 4× Retina vector remastered `1st..8th` rank badges (`1008×392`, 4 cols × 2 rows of `252×196`).
    pub hud_ranks_hd: Option<UiTexMeta>,
    /// 4× Retina vector remastered gold race telemetry numerals (`912×92`, 12 cells of `76×92`: `0..9 / :`).
    pub hud_gold_digits_hd: Option<UiTexMeta>,
    /// 4× Retina vector remastered Lucci mechanical odometer drums (`400×60`, 10 cells of `40×60`: `0..9`).
    pub hud_lucci_digits_hd: Option<UiTexMeta>,
    /// 4× edge-sharpened original `stage/common/aw_02.png` (fallback sprites).
    pub aw_02: Option<UiTexMeta>,
    /// 4× edge-sharpened original `stage/common/aw_05@zz.png` (Award Results headers `ID`/`TIME`/`SCORE`/`RP`/`LUCCI`,
    /// `1..8`/`-`/`R`/`B` rank squares, and `WIN`/`LOSE` team badges).
    pub aw_05: Option<UiTexMeta>,
    /// 4× Retina remastered Nitro accumulator frame + glossy red `N₂O` label (`1024×256`).
    pub nitro_frame: Option<UiTexMeta>,
    /// 4× Retina remastered yellow→amber→red glossy Nitro fill bar (`736×48`).
    pub nitro_fill: Option<UiTexMeta>,
    /// 4× Retina remastered 2×4 N2O endcap sheet (`512×1024`: col 0 gray/off/red, col 1 blue Team N2O).
    pub nitro_icon: Option<UiTexMeta>,
    /// 4× Retina remastered 2×4 N2O endcap sheet (`512×1024`: shared with `nitro_icon`).
    pub team_nitro_icon: Option<UiTexMeta>,
    /// 4× Retina remastered electric-cyan→sapphire glossy Team Nitro fill bar (`736×48`).
    pub team_nitro_fill: Option<UiTexMeta>,
    pub hd: HdHudAssets,
    pub item_icons: HashMap<ItemKind, UiTexMeta>,
    /// 4× Retina remastered Blue Team Booster N2O slot icon (`256×256`).
    pub team_booster_icon: Option<UiTexMeta>,
    /// 4× Retina remastered Blue Team Booster mini icon for leaderboard (`256×256`, mipmapped).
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
        let nitro_frame = ov
            .register_image_bytes(
                dev,
                q,
                "__hud_hd_nitro_frame__.png",
                include_bytes!("../assets/hud_hd/hud_nitro_frame.png"),
            )
            .or_else(|| {
                ov.load_vfs_texture_hd4x(
                    dev,
                    q,
                    vfs,
                    "KartRider/stage/common/action/부스터 게이지_1.png",
                )
            });
        let nitro_fill = ov
            .register_image_bytes(
                dev,
                q,
                "__hud_hd_nitro_fill__.png",
                include_bytes!("../assets/hud_hd/hud_nitro_fill.png"),
            )
            .or_else(|| {
                ov.load_vfs_texture_hd4x(
                    dev,
                    q,
                    vfs,
                    "KartRider/stage/common/action/부스터 게이지_2.png",
                )
            });
        let n2o_endcap_hd = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_n2o_endcap__.png",
            include_bytes!("../assets/hud_hd/hud_n2o_endcap.png"),
        );
        let nitro_icon = n2o_endcap_hd.or_else(|| {
            ov.load_vfs_texture_hd4x(dev, q, vfs, "KartRider/stage/common/action/부스터아이콘.png")
        });
        let team_nitro_icon = n2o_endcap_hd.or_else(|| {
            ov.load_vfs_texture_hd4x(dev, q, vfs, "KartRider/stage/common/action/팀부스터아이콘.png")
        });
        let team_nitro_fill = ov
            .register_image_bytes(
                dev,
                q,
                "__hud_hd_team_nitro_fill__.png",
                include_bytes!("../assets/hud_hd/hud_team_nitro_fill.png"),
            )
            .or_else(|| {
                ov.load_vfs_texture_hd4x(
                    dev,
                    q,
                    vfs,
                    "KartRider/stage/common/action/팀부스터게이지2.png",
                )
            });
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
            if kind == ItemKind::Booster {
                if let Some(meta) = ov.register_image_bytes(
                    dev,
                    q,
                    "__hud_hd_icon_n2o_red__.png",
                    include_bytes!("../assets/hud_hd/hud_icon_n2o_red.png"),
                ) {
                    item_icons.insert(kind, meta);
                    continue;
                }
            }
            if let Some(meta) = ov.load_vfs_texture_hd4x(
                dev,
                q,
                vfs,
                &format!("KartRider/item/slot/item{idx}.png"),
            ) {
                item_icons.insert(kind, meta);
            }
        }
        // 4× Retina remastered Blue Team Booster N2O icon (used for both top-left slots & mipmapped leaderboard mini icons).
        let team_booster_hd = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_icon_n2o_blue__.png",
            include_bytes!("../assets/hud_hd/hud_icon_n2o_blue.png"),
        );
        let team_booster_icon = team_booster_hd.or_else(|| {
            ov.load_vfs_texture_hd4x(dev, q, vfs, "KartRider/item/slot/item14.png")
        });
        let team_booster_mini = team_booster_hd.or_else(|| {
            ov.load_vfs_texture_hd4x(dev, q, vfs, "KartRider/item/slot/item_s14.png")
        });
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
        for ch in kr_store::character_catalog().preload_face_ids() {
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
        let hud_ranks_hd = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_ranks__.png",
            include_bytes!("../assets/hud_hd/hud_ranks_hd.png"),
        );
        let hud_gold_digits_hd = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_gold_digits__.png",
            include_bytes!("../assets/hud_hd/hud_gold_digits_hd.png"),
        );
        let hud_lucci_digits_hd = ov.register_image_bytes(
            dev,
            q,
            "__hud_hd_lucci_digits__.png",
            include_bytes!("../assets/hud_hd/hud_lucci_digits_hd.png"),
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
            hud_ranks_hd,
            hud_gold_digits_hd,
            hud_lucci_digits_hd,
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
            self.minimap = ov.load_vfs_texture_hd4x(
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

/// Draw 4× Retina remastered gold race telemetry digits (`hud_gold_digits_hd.png`: 12 cells of `76×92`).
#[allow(clippy::too_many_arguments)]
fn draw_gold_digits_hd(
    q: &mut Vec<UiQuad>,
    gold_tex: UiTexMeta,
    rect: [f32; 4],
    scale: f32,
    text: &str,
    tint: [f32; 4],
) {
    let gw = 19.0 * scale;
    let gh = 23.0 * scale;
    let mut x = rect[0];
    let y = rect[1];
    for ch in text.bytes() {
        if ch.is_ascii_digit() {
            let idx = (ch - b'0') as f32;
            let px0 = idx * 76.0;
            q.push(UiQuad::sprite(
                gold_tex.id,
                x,
                y,
                gw,
                gh,
                gold_tex.uv_px(px0, 0.0, px0 + 76.0, 92.0),
                tint,
            ));
        }
        x += gw;
    }
}

/// Draw 4× Retina remastered mechanical odometer Lucci bar (`hud_lucci_digits_hd.png`: 11 cells of
/// `40×60` — digits `0..9` plus cell `10` for the matching blank piano-black glossy slot).
/// Renders every blank and filled slot across `rect` with identical cell width, height, and shading
/// so blank slots and active digits form one seamless coherent odometer across all tachometers.
#[allow(clippy::too_many_arguments)]
fn draw_lucci_digits(
    q: &mut Vec<UiQuad>,
    tex: &UiTextures,
    rect: [f32; 4],
    scale: f32,
    text: &str,
    tint: [f32; 4],
) {
    if let Some(lucci_hd) = tex.hud_lucci_digits_hd {
        let mut digits = [0u8; 12];
        let mut digit_count = 0usize;
        for ch in text.bytes() {
            if ch.is_ascii_digit() && digit_count < digits.len() {
                digits[digit_count] = ch - b'0';
                digit_count += 1;
            }
        }
        let approx_slots = if rect[3] > 1.0 {
            (rect[2] / (rect[3] * 0.65)).round() as usize
        } else {
            9
        };
        let slot_count = approx_slots.clamp(digit_count.max(9), 10);
        let slot_w = rect[2] / slot_count as f32;
        let slot_h = rect[3];
        let lead_blanks = slot_count.saturating_sub(digit_count);
        let has_blank_cell = lucci_hd.width >= 440;
        let y = rect[1];
        for s in 0..slot_count {
            let x = rect[0] + s as f32 * slot_w;
            let cell_idx = if s < lead_blanks {
                if !has_blank_cell {
                    continue;
                }
                10usize
            } else {
                digits[s - lead_blanks] as usize
            };
            let px0 = cell_idx as f32 * 40.0;
            q.push(UiQuad::sprite(
                lucci_hd.id,
                x,
                y,
                slot_w,
                slot_h,
                lucci_hd.uv_px(px0 + 0.5, 0.0, px0 + 39.5, 60.0),
                tint,
            ));
        }
    } else if let Some(t2) = tex.aw_02 {
        draw_atlas_digits(q, t2, rect, [10.0, 15.0], [345.0, 0.0], scale, text, true, tint);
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
    /// Smoothed 2D forward unit vector for the 3D minimap camera (`0x74b644..0x74b7a1`: 1500ms slerp).
    pub minimap_cam_dir: Option<Vec2>,
    /// True when the player toggled Whole-Track Top-Down minimap mode via `C` (`0x74b940`).
    pub minimap_whole_map: bool,
    /// Player minimap marker color (`0x5a96d0` / `0x74b110`: character/paint signature sRGB).
    pub player_marker_color: [f32; 4],
}

/// Decode `ToMinimap` texture dimension fields (`+0x1c` width, `+0x20` height at `0x8c3990`):
/// stored as `u32` (typically `256`) in `.1s` and carried through `minimap_params: [f32; 6]`.
#[inline]
fn decode_to_minimap_dim(raw: f32) -> f32 {
    let bits = raw.to_bits();
    if (32..=4096).contains(&bits) {
        bits as f32
    } else if (32.0..=4096.0).contains(&raw) {
        raw
    } else {
        256.0
    }
}

#[derive(Clone, Copy, Default)]
struct MmClipVert {
    vx: f32,
    vy: f32,
    vz: f32,
    u: f32,
    v: f32,
}

#[inline]
fn mm_lerp_vert(a: MmClipVert, b: MmClipVert, t: f32) -> MmClipVert {
    MmClipVert {
        vx: a.vx + (b.vx - a.vx) * t,
        vy: a.vy + (b.vy - a.vy) * t,
        vz: a.vz + (b.vz - a.vz) * t,
        u: a.u + (b.u - a.u) * t,
        v: a.v + (b.v - a.v) * t,
    }
}

/// 6-plane homogeneous frustum clipper (`near`, `far`, `±x`, `±y`) for the original 3D minimap camera.
/// Operates completely on fixed-size stack buffers (zero per-frame heap allocation).
fn clip_minimap_poly(
    input: &[MmClipVert],
    tan_x: f32,
    tan_y: f32,
    near: f32,
    far: f32,
    out: &mut [MmClipVert; 24],
) -> usize {
    let mut a = [MmClipVert::default(); 24];
    let mut b = [MmClipVert::default(); 24];
    let mut n = input.len().min(24);
    a[..n].copy_from_slice(&input[..n]);

    let inv_tx = 1.0 / tan_x.max(1e-5);
    let inv_ty = 1.0 / tan_y.max(1e-5);

    for plane in 0..6 {
        if n < 3 {
            return 0;
        }
        let mut out_n = 0usize;
        let eval = |p: MmClipVert| -> f32 {
            match plane {
                0 => p.vz - near,            // near
                1 => far - p.vz,             // far
                2 => p.vx * inv_tx + p.vz,   // left
                3 => p.vz - p.vx * inv_tx,   // right
                4 => p.vy * inv_ty + p.vz,   // bottom
                _ => p.vz - p.vy * inv_ty,   // top
            }
        };
        let mut prev = a[n - 1];
        let mut prev_d = eval(prev);
        for &curr in &a[..n] {
            let curr_d = eval(curr);
            if curr_d >= 0.0 {
                if prev_d < 0.0 && out_n < 24 {
                    let t = (prev_d / (prev_d - curr_d)).clamp(0.0, 1.0);
                    b[out_n] = mm_lerp_vert(prev, curr, t);
                    out_n += 1;
                }
                if out_n < 24 {
                    b[out_n] = curr;
                    out_n += 1;
                }
            } else if prev_d >= 0.0 && out_n < 24 {
                let t = (prev_d / (prev_d - curr_d)).clamp(0.0, 1.0);
                b[out_n] = mm_lerp_vert(prev, curr, t);
                out_n += 1;
            }
            prev = curr;
            prev_d = curr_d;
        }
        a[..out_n].copy_from_slice(&b[..out_n]);
        n = out_n;
    }

    out[..n].copy_from_slice(&a[..n]);
    n
}

#[allow(clippy::too_many_arguments)]
fn emit_minimap_poly(
    q: &mut Vec<UiQuad>,
    tex_id: kr_render::overlay::UiTexId,
    poly: &[MmClipVert],
    tan_x: f32,
    tan_y: f32,
    mm_rect: [f32; 4],
    color: [f32; 4],
) {
    if poly.len() < 3 {
        return;
    }
    let [mx, my, mw, mh] = mm_rect;
    let inv_tx = 1.0 / tan_x.max(1e-5);
    let inv_ty = 1.0 / tan_y.max(1e-5);
    let proj = |v: MmClipVert| -> ([f32; 2], [f32; 2], f32) {
        let w = v.vz.max(1e-4);
        let ndc_x = (v.vx * inv_tx) / w;
        let ndc_y = (v.vy * inv_ty) / w;
        let sx = mx + (0.5 + 0.5 * ndc_x) * mw;
        let sy = my + (0.5 - 0.5 * ndc_y) * mh;
        ([sx, sy], [v.u, v.v], w)
    };
    let (p0, uv0, w0) = proj(poly[0]);
    let mut i = 1usize;
    while i + 1 < poly.len() {
        let (p1, uv1, w1) = proj(poly[i]);
        let (p2, uv2, w2) = proj(poly[i + 1]);
        if i + 2 < poly.len() {
            let (p3, uv3, w3) = proj(poly[i + 2]);
            q.push(UiQuad::quad_4_persp(
                tex_id,
                [p0, p1, p2, p3],
                [uv0, uv1, uv2, uv3],
                [w0, w1, w2, w3],
                color,
            ));
            i += 2;
        } else {
            q.push(UiQuad::quad_4_persp(
                tex_id,
                [p0, p1, p2, p2],
                [uv0, uv1, uv2, uv2],
                [w0, w1, w2, w2],
                color,
            ));
            break;
        }
    }
}

/// Renders the exact 1:1 original KartRider 3D `MiniMap` (`kartrider_unpacked.exe` `0x749cf0..0x74bbc0`,
/// `KartRider/stage/common/minimap.1s`, and `stage_window.bml` `576 209 768 401`).
fn append_original_minimap(
    world: &RaceWorld,
    summaries: &[RacerSummary],
    tex: &UiTextures,
    cam_ctx: Option<&HudCameraContext>,
    mm_rect: [f32; 4],
    q: &mut Vec<UiQuad>,
) {
    let [mx, my, mw, mh] = mm_rect;
    if mw <= 1.0 || mh <= 1.0 {
        return;
    }
    let Some(params) = world.track.minimap_params else {
        if let Some(mm_tex) = tex.minimap {
            q.push(UiQuad::sprite(
                mm_tex.id,
                mx,
                my,
                mw,
                mh,
                [0.0, 0.0, 1.0, 1.0],
                [0.82, 0.82, 0.82, 0.50],
            ));
        }
        return;
    };

    let origin_x = params[0];
    let origin_y = params[1];
    let to_mm_scale = params[2].max(1e-5);
    let mm_w = decode_to_minimap_dim(params[3]);
    let mm_h = decode_to_minimap_dim(params[4]);
    let half_w = mm_w * 0.5;
    let half_h = mm_h * 0.5;

    let map_xy = |wx: f32, wy: f32| -> (f32, f32) {
        (half_w + (wx - origin_x), half_h + (wy - origin_y))
    };

    let player_sum = &summaries[0];
    let (px_map, py_map) = map_xy(player_sum.pos.x, player_sum.pos.y);

    let is_whole_map = cam_ctx.is_some_and(|c| c.minimap_whole_map);

    // Exact `0x8d205d..0x8d20ad` + `0x8951c0`: FOV = 90° (`tan(45°) = 1.0`), `aspect_h_over_w = mh / mw`.
    let tan_x = 1.0f32;
    let tan_y = tan_x * (mh / mw);
    let near = 1.0f32;

    let (eye, screen_right, screen_up, view_fwd, far, marker_scale) = if is_whole_map {
        // Exact `MiniMap::setWholeMap(true)` (`0x74b940..0x74bae0`):
        // North-up top-down camera fitting `xt_minimap.png` edge-to-edge in the `192×192` square.
        let cam_z = (0.5 / to_mm_scale) * mm_h * (mw / mh);
        let eye = Vec3::new(half_w, half_h, cam_z);
        let far = (cam_z * 2.0).max(800.0);
        // Scale markers gently in whole-track overview so they remain clearly readable over the whole track.
        let m_scale = ((cam_z / 96.0) * 0.42).max(1.0);
        (eye, Vec3::X, Vec3::Y, Vec3::NEG_Z, far, m_scale)
    } else {
        // Exact `MiniMap::updateCam` (`0x74b4d0..0x74b920`):
        // `camDist = 96.0`, `tilt = 1.0` (45° elevation), `near = 1.0`, `far = 800.0`, `markerScale = 1.0`.
        let fallback_dir = Vec2::new(player_sum.forward.x, player_sum.forward.y)
            .try_normalize()
            .unwrap_or(Vec2::Y);
        let dir = cam_ctx
            .and_then(|c| c.minimap_cam_dir)
            .and_then(|d| d.try_normalize())
            .unwrap_or(fallback_dir);

        let cam_dist = 96.0f32;
        let tilt = 1.0f32;
        let cam_back = Vec3::new(-dir.x * tilt, -dir.y * tilt, 1.0).normalize();
        let view_fwd = -cam_back;
        let screen_right = Vec3::new(dir.y, -dir.x, 0.0);
        let screen_up = screen_right.cross(view_fwd).normalize();
        let eye = Vec3::new(px_map, py_map, 0.0) + cam_back * cam_dist;
        (eye, screen_right, screen_up, view_fwd, 800.0f32, 1.0f32)
    };

    let to_cam = |p: Vec3, u: f32, v: f32| -> MmClipVert {
        let d = p - eye;
        MmClipVert {
            vx: d.dot(screen_right),
            vy: d.dot(screen_up),
            vz: d.dot(view_fwd),
            u,
            v,
        }
    };

    let mut clipped = [MmClipVert::default(); 24];

    // 1) Track plane (`minimap.1s` `"minimap"`: `trans=(128,128,0)`, `scale=1/to_mm_scale`,
    //    local `[-1024..+1024]` with UV `[-3.5..+4.5]` clamped at border via `ClampToEdge`).
    //    Linear-sRGB tint `[0.82, 0.82, 0.82, 0.50]` reproduces D3D9's exact sRGB `alpha = 0.30`
    //    (`TexProperty f=(..., 0.3)` verified to ±1/255 against live original `PopKart Client`).
    if let Some(mm_tex) = tex.minimap {
        let hq = 1024.0 / to_mm_scale;
        let plane_quad = [
            to_cam(Vec3::new(half_w - hq, half_h + hq, 0.0), -3.5, -3.5),
            to_cam(Vec3::new(half_w + hq, half_h + hq, 0.0), 4.5, -3.5),
            to_cam(Vec3::new(half_w + hq, half_h - hq, 0.0), 4.5, 4.5),
            to_cam(Vec3::new(half_w - hq, half_h - hq, 0.0), -3.5, 4.5),
        ];
        let n = clip_minimap_poly(&plane_quad, tan_x, tan_y, near, far, &mut clipped);
        emit_minimap_poly(
            q,
            mm_tex.id,
            &clipped[..n],
            tan_x,
            tan_y,
            mm_rect,
            [0.82, 0.82, 0.82, 0.50],
        );
    }

    let is_team_mode = matches!(
        world.config.mode,
        GameMode::SpeedTeam | GameMode::ItemTeam
    );
    const TEAM_RED: [f32; 4] = [0.92, 0.14, 0.16, 1.0];
    // Exact live-captured KartRider Dao/Blue minimap triangle color (`RGB(19, 121, 219)`).
    const CLASSIC_BLUE: [f32; 4] = [0.075, 0.475, 0.859, 1.0];
    const RIVAL_PALETTE: [[f32; 4]; 7] = [
        [0.92, 0.16, 0.18, 1.0], // Bazzi red
        [0.96, 0.55, 0.08, 1.0], // Uni orange
        [0.14, 0.76, 0.28, 1.0], // Mos green
        [0.95, 0.34, 0.66, 1.0], // Dizni pink
        [0.64, 0.30, 0.94, 1.0], // Lodumani purple
        [0.10, 0.78, 0.88, 1.0], // Ethi cyan
        [0.96, 0.84, 0.14, 1.0], // Golden yellow
    ];

    // Helper: draw `"other"` 12-gon circular dot (`minimap.1s` `"other"` exact radius = `8.381404`).
    let white_id = tex.white.id;
    let draw_other_dot = |q: &mut Vec<UiQuad>, wx: f32, wy: f32, color: [f32; 4]| {
        const SEGS: usize = 12;
        let (rx_m, ry_m) = map_xy(wx, wy);
        let r = 8.381_404 * marker_scale;
        let mut ring = [MmClipVert::default(); SEGS];
        for (k, slot) in ring.iter_mut().enumerate() {
            let ang = (k as f32) * (std::f32::consts::TAU / SEGS as f32);
            let (s, c) = ang.sin_cos();
            *slot = to_cam(Vec3::new(rx_m + r * c, ry_m + r * s, 0.2), 0.5, 0.5);
        }
        let mut dot_clip = [MmClipVert::default(); 24];
        let n = clip_minimap_poly(&ring, tan_x, tan_y, near, far, &mut dot_clip);
        emit_minimap_poly(q, white_id, &dot_clip[..n], tan_x, tan_y, mm_rect, color);
    };

    // 2) Rival `"other"` circular markers (`slots 1..N`), drawn before `"me"` so player always sits on top.
    for (idx, r) in summaries.iter().enumerate().skip(1) {
        let col = if is_team_mode {
            match r.team {
                TeamId::Red => TEAM_RED,
                TeamId::Blue => CLASSIC_BLUE,
            }
        } else {
            RIVAL_PALETTE[(idx - 1) % RIVAL_PALETTE.len()]
        };
        draw_other_dot(q, r.pos.x, r.pos.y, col);
    }

    // 2b) Time Attack Ghost marker (`0x62ecb5`: slot 1 `"other"` dot in luminous translucent cyan-white).
    if summaries.len() == 1 {
        if let Some(gp) = world.ghost_pose {
            draw_other_dot(q, gp.pos[0], gp.pos[1], [0.80, 0.93, 1.0, 0.92]);
        }
    }

    // 3) Player `"me"` solid 3D-projected triangle (`minimap.1s` `"me"` exact vertices + `0x74b234` heading).
    const ME_TRI: [[f32; 2]; 3] = [
        [16.587_029, -16.396_374],
        [0.274_272, 21.517_256],
        [-16.587_029, -16.396_374],
    ];
    let p_fwd = Vec2::new(player_sum.forward.x, player_sum.forward.y)
        .try_normalize()
        .unwrap_or(Vec2::Y);
    let p_right = Vec2::new(p_fwd.y, -p_fwd.x);
    let me_col = if is_team_mode {
        match player_sum.team {
            TeamId::Red => TEAM_RED,
            TeamId::Blue => CLASSIC_BLUE,
        }
    } else {
        cam_ctx.map(|c| c.player_marker_color).unwrap_or(CLASSIC_BLUE)
    };
    let me_verts = [
        {
            let lx = ME_TRI[0][0] * marker_scale;
            let ly = ME_TRI[0][1] * marker_scale;
            to_cam(
                Vec3::new(
                    px_map + p_right.x * lx + p_fwd.x * ly,
                    py_map + p_right.y * lx + p_fwd.y * ly,
                    0.2,
                ),
                0.5,
                0.5,
            )
        },
        {
            let lx = ME_TRI[1][0] * marker_scale;
            let ly = ME_TRI[1][1] * marker_scale;
            to_cam(
                Vec3::new(
                    px_map + p_right.x * lx + p_fwd.x * ly,
                    py_map + p_right.y * lx + p_fwd.y * ly,
                    0.2,
                ),
                0.5,
                0.5,
            )
        },
        {
            let lx = ME_TRI[2][0] * marker_scale;
            let ly = ME_TRI[2][1] * marker_scale;
            to_cam(
                Vec3::new(
                    px_map + p_right.x * lx + p_fwd.x * ly,
                    py_map + p_right.y * lx + p_fwd.y * ly,
                    0.2,
                ),
                0.5,
                0.5,
            )
        },
    ];
    let n = clip_minimap_poly(&me_verts, tan_x, tan_y, near, far, &mut clipped);
    emit_minimap_poly(q, white_id, &clipped[..n], tan_x, tan_y, mm_rect, me_col);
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
    let lang = crate::ui_i18n::hud_lang();
    let is_cjk = crate::ui_i18n::is_cjk_lang(lang);
    world.racer_summaries_into(summaries);
    if world.player_warp.hide_hud() {
        append_warp_transition_quads(world, vw, vh, q);
        return;
    }
    let player_sum = &summaries[0];

    // 1) Top-right Lap / Time / Best telemetry — Nano Banana HD remastered EN (`LAPS`/`TIME`/`BEST`)
    //    and Simplified Chinese (`圈数`/`时间`/`最佳`) chrome typography + 4× Retina HD gold digits,
    //    drawn directly over the live scene (zero semi-transparent backdrop box!).
    if tex.hud_gold_digits_hd.is_some() || tex.aw_02.is_some() {
        let white = [1.0, 1.0, 1.0, 1.0];
        let draw_panel = |q: &mut Vec<UiQuad>, t: UiTexMeta, r: VirtualRect, uv: [f32; 4]| {
            let [x, y, w, h] = project_rect(r, AnchorEdge::Right, vw, vh);
            q.push(UiQuad::sprite(t.id, x, y, w, h, uv, white));
        };
        let draw_tele_digits = |q: &mut Vec<UiQuad>, r: [f32; 4], s: &str| {
            if let Some(ghd) = tex.hud_gold_digits_hd {
                draw_gold_digits_hd(q, ghd, r, scale, s, white);
            } else if let Some(t2) = tex.aw_02 {
                draw_atlas_digits(q, t2, r, [19.0, 23.0], [0.0, 88.0], scale, s, false, white);
            }
        };
        let (sep_tex, slash_uv, colon_uv) = if let Some(ghd) = tex.hud_gold_digits_hd {
            (
                ghd,
                ghd.uv_px(10.0 * 76.0, 0.0, 11.0 * 76.0, 92.0),
                // Sample central `56×92` of cell 11 (`:` -> drawn into `14×23` = exact 1:1 aspect!)
                ghd.uv_px(11.0 * 76.0 + 10.0, 0.0, 11.0 * 76.0 + 66.0, 92.0),
            )
        } else {
            let t2 = tex.aw_02.expect("aw_02 checked above");
            (
                t2,
                t2.uv_px(190.0, 88.0, 209.0, 111.0),
                t2.uv_px(209.0, 88.0, 223.0, 111.0),
            )
        };

        // Batch all 3 top-right telemetry labels cleanly in 1 draw call using Nano Banana HD labels!
        if is_cjk {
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
        draw_tele_digits(q, r_cur, cur_s.as_str());
        draw_panel(
            q,
            sep_tex,
            VirtualRect { x0: 667.0, y0: 29.0, x1: 686.0, y1: 52.0 },
            slash_uv,
        );
        let mut tot_s = StackStr::<4>::new();
        let _ = write!(tot_s, "{}", world.course.total_laps);
        let r_tot = project_rect(
            VirtualRect { x0: 686.0, y0: 29.0, x1: 705.0, y1: 52.0 },
            AnchorEdge::Right,
            vw,
            vh,
        );
        draw_tele_digits(q, r_tot, tot_s.as_str());

        let (tm, ts, tc) = format_mm_ss_cc_stack(world.player_race_time_ms());
        let r_tm = project_rect(VirtualRect { x0: 648.0, y0: 56.0, x1: 667.0, y1: 79.0 }, AnchorEdge::Right, vw, vh);
        let r_ts = project_rect(VirtualRect { x0: 686.0, y0: 56.0, x1: 724.0, y1: 79.0 }, AnchorEdge::Right, vw, vh);
        let r_tc = project_rect(VirtualRect { x0: 743.0, y0: 56.0, x1: 781.0, y1: 79.0 }, AnchorEdge::Right, vw, vh);
        draw_tele_digits(q, r_tm, tm.as_str());
        draw_panel(q, sep_tex, VirtualRect { x0: 667.0, y0: 56.0, x1: 681.0, y1: 79.0 }, colon_uv);
        draw_tele_digits(q, r_ts, ts.as_str());
        draw_panel(q, sep_tex, VirtualRect { x0: 724.0, y0: 56.0, x1: 738.0, y1: 79.0 }, colon_uv);
        draw_tele_digits(q, r_tc, tc.as_str());

        let best_ms = world.best_display_ms();
        let (bm, bs, bc) = format_mm_ss_cc_stack(best_ms);
        let r_bm = project_rect(VirtualRect { x0: 648.0, y0: 83.0, x1: 667.0, y1: 106.0 }, AnchorEdge::Right, vw, vh);
        let r_bs = project_rect(VirtualRect { x0: 686.0, y0: 83.0, x1: 724.0, y1: 106.0 }, AnchorEdge::Right, vw, vh);
        let r_bc = project_rect(VirtualRect { x0: 743.0, y0: 83.0, x1: 781.0, y1: 106.0 }, AnchorEdge::Right, vw, vh);
        draw_tele_digits(q, r_bm, bm.as_str());
        draw_panel(q, sep_tex, VirtualRect { x0: 667.0, y0: 83.0, x1: 681.0, y1: 106.0 }, colon_uv);
        draw_tele_digits(q, r_bs, bs.as_str());
        draw_panel(q, sep_tex, VirtualRect { x0: 724.0, y0: 83.0, x1: 738.0, y1: 106.0 }, colon_uv);
        draw_tele_digits(q, r_bc, bc.as_str());

        // Optional Time Attack Shadow indicator (or First-Person Replay Watch banner)!
        if let Some(ref gt) = world.active_ghost {
            let (gm, gs, gc) = format_mm_ss_cc_stack(gt.finish_time_ms);
            let mut label = StackStr::<80>::new();
            let lvl_tag = match kr_store::canonical_speed_type(gt.speed_type) {
                kr_store::SPEED_CHANNEL_ROOKIE => {
                    if lang.starts_with("zh") { "[初级] " } else { "[S1] " }
                }
                kr_store::SPEED_CHANNEL_L2 => "[L2] ",
                _ => "[L1] ",
            };
            if world.config.replay_watch_mode {
                let _ = label.write_str(crate::ui_i18n::t(lang, "menu.ta.watching_banner"));
                let _ = label.write_str(" · ");
                let _ = label.write_str(lvl_tag);
                if world.config.replay_watch_rank > 0 {
                    let _ = write!(label, "#{} ", world.config.replay_watch_rank);
                }
                for ch in gt.rider_name.chars() {
                    let _ = label.write_char(ch.to_ascii_uppercase());
                }
                let _ = write!(label, " {}:{}:{}", gm.as_str(), gs.as_str(), gc.as_str());
                let _ = label.write_str(" · ");
                let _ = label.write_str(crate::ui_i18n::t(lang, "menu.ta.esc_exit"));
                let [bx, by, bw, bh] = project_rect(
                    VirtualRect { x0: 210.0, y0: 14.0, x1: 590.0, y1: 38.0 },
                    AnchorEdge::Center,
                    vw,
                    vh,
                );
                q.push(UiQuad::rect(bx, by, bw, bh, [0.05, 0.12, 0.28, 0.84]));
                q.push(UiQuad::rect(bx, by, bw, (1.5 * scale).max(1.0), [1.0, 0.82, 0.24, 0.96]));
                q.push(UiQuad::rect(
                    bx,
                    by + bh - (1.5 * scale).max(1.0),
                    bw,
                    (1.5 * scale).max(1.0),
                    [1.0, 0.82, 0.24, 0.96],
                ));
                draw_hd_text_center(
                    q,
                    tex.hd.ui_font,
                    bx + bw * 0.5,
                    by + (bh - (11.2 * scale).max(10.5)) * 0.5,
                    (11.2 * scale).max(10.5),
                    label.as_str(),
                    [1.0, 0.94, 0.62, 1.0],
                );
                append_replay_scrubber_bar(q, tex, world, gt.finish_time_ms, vw, vh, scale);
            } else {
                let prefix = if world.ghost_is_server_record {
                    crate::ui_i18n::t(lang, "hud.wr_shadow")
                } else {
                    crate::ui_i18n::t(lang, "hud.pb_shadow")
                };
                let _ = label.write_str(lvl_tag);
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
    }

    // 2) Authentic Original KartRider 3D Minimap (`stage_window.bml`: `576 209 768 401`, `192×192` square).
    //    Exact 1:1 implementation of `MiniMap` (`kartrider_unpacked.exe` `0x749cf0..0x74bbc0`),
    //    `KartRider/stage/common/minimap.1s` (`minimap`, `me`, `other` meshes), and `3DWidget` (`0x8d1f80`):
    //    - `FOV = 90°`, `near = 1.0`, `far = 800.0`, `camDist = 96.0`, `tilt = 1.0` (45° elevation),
    //      looking directly at player center `(map_x, map_y, 0.0)` with 1500ms slerp heading follow!
    //    - `C` key toggles Top-Down Whole-Track mode (`0x74b940`), fitting `xt_minimap.png` edge-to-edge.
    //    - True hardware perspective-correct UVs + 6-plane homogeneous frustum clipping to exact square!
    let hide_minimap = world.mission.as_ref().is_some_and(|m| m.config.hide_minimap);
    if !hide_minimap {
        if let Some(mm_w) = hud.widget("minimap") {
            let mm_rect = project_rect(mm_w.rect, AnchorEdge::Right, vw, vh);
            append_original_minimap(
                world,
                summaries,
                tex,
                cam_ctx,
                mm_rect,
                q,
            );
        }
    }

    // 3) Bottom-right Speedometer — authentic per-kart engine cluster (`Classic` EN/CN, `Cotton`,
    //    `Bike`, `Pylon`, `Angel`), all Nano Banana HD remastered + 4x Retina SDF needles/digits/N2O arcs!
    if tex.hud_lucci_digits_hd.is_some() || tex.aw_02.is_some() || tex.tacho_classic_en.is_some() {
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

        if let (Some(body_tex), Some(spec)) = (
            special_body,
            kr_store::speedometer_catalog().get_special(player_tacho.as_id()),
        ) {
            let rect = VirtualRect {
                x0: spec.rect[0],
                y0: spec.rect[1],
                x1: spec.rect[2],
                y1: spec.rect[3],
            };
            let [dx, dy_raw, dw, dh] = project_rect(rect, AnchorEdge::Right, vw, vh);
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

            // 3) Rotating 4x Retina needle + glossy 3D center jewel cap (curve driven by `content/catalog/speedometers.json`)
            let angle_rad = spec.needle_angle_deg(player_sum.speed_kmh).to_radians();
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

            // 5) 4× Retina 10-slot Lucci odometer aligned cleanly inside each cluster's trough
            let lucci_rect = [
                dx + spec.lucci_box[0] * scale,
                dy + spec.lucci_box[1] * scale,
                (spec.lucci_box[2] - spec.lucci_box[0]) * scale,
                (spec.lucci_box[3] - spec.lucci_box[1]) * scale,
            ];
            draw_lucci_digits(q, tex, lucci_rect, scale, lucci_s.as_str(), white);
        } else {
            // Classic speedometer (`aw_01`): Nano Banana HD remastered EN (`LUCCI`) or CN (`金币`)
            let dash_r = hud
                .widget("dashboard")
                .map(|w| w.rect)
                .unwrap_or(VirtualRect { x0: 571.0, y0: 409.0, x1: 796.0, y1: 584.0 });
            let [dx, dy_raw, dw, dh] = project_rect(dash_r, AnchorEdge::Right, vw, vh);
            let lift = (dy_raw + dh - (vh - bar_h - 4.0 * scale)).max(0.0);
            let dy = dy_raw - lift;

            let classic_hd = if is_cjk {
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
            if let Some(lbl) = if is_cjk { tex.hud_labels_cn.or(tex.hud_labels_en) } else { tex.hud_labels_en } {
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

            // 4x Retina Classic outlined LCD digital speed (`stage_window.bml`: `kmh`, `tacho_fx` Row 4 `56x74`)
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
            {
                let text = kmh_s.as_str();
                let count = text.len().max(1) as f32;
                let digit_w = 29.0 * scale;
                let digit_h = 38.0 * scale;
                let step = digit_w.min(kmh_rect[2] / count);
                let total_w = step * count;
                let mut x = kmh_rect[0] + kmh_rect[2] - total_w;
                let y = kmh_rect[1] + (kmh_rect[3] - digit_h) * 0.5;
                for ch in text.bytes() {
                    if ch.is_ascii_digit() {
                        let slot = (ch - b'0') as f32;
                        let px0 = slot * 56.0;
                        let uv = fx.uv_px(px0, 384.0, px0 + 56.0, 458.0);
                        q.push(UiQuad::sprite(fx.id, x, y, step, digit_h, uv, spd_tint));
                    }
                    x += step;
                }
            }

            // Classic 4× Retina 9-slot Lucci odometer aligned flush inside `tacho_classic` 4-sided black bezel
            let mut lucci_rect = project_rect(
                VirtualRect { x0: 705.25, y0: 563.75, x1: 794.75, y1: 578.50 },
                AnchorEdge::Right,
                vw,
                vh,
            );
            lucci_rect[1] -= lift;
            draw_lucci_digits(q, tex, lucci_rect, scale, lucci_s.as_str(), white);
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
        let slot_lang = crate::ui_i18n::hud_lang();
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
            let hint_txt = crate::ui_i18n::t(slot_lang, "hud.slots.hint");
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
                    let pad = 4.5 * scale;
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

        // Classic KartRider Bottom-Center Nitro Gauge — 4× Retina remastered beveled chrome-white
        // accumulator + glossy red `N₂O` emblem, fiery flame fill, electric-blue Team gauge, and 2×4 `N‾₂O` endcap.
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

        // 4× Retina `hud_nitro_frame.png` (`1024×256` -> 1× virtual `256×64`, inner cavity `40..224, 18..30`, `N₂O` `20..66, 36..55`).
        // Scale to `1.15 * scale` (~294 virtual px wide) centered horizontally just above hint bar.
        let gs = 1.15 * scale;
        let frame_w = 256.0 * gs;
        let frame_h = 64.0 * gs;
        let icon_sz = 40.0 * gs;
        // Total visible span: `x = 20..227` (207 px) + right icon (`40 px`) -> center around screen midpoint.
        let total_vis_w = (228.0 - 20.0) * gs + icon_sz * 0.90;
        let origin_x = (vw - total_vis_w) * 0.5 - 20.0 * gs;
        let origin_y = (vh - hint_bar_h - 62.0 * gs).min(vh - hint_bar_h - frame_h * 0.92);

        // Inner fill cavity inside `hud_nitro_frame.png`: `x = 40..224`, `y = 18..30`
        let cav_x = origin_x + 40.0 * gs;
        let cav_y = origin_y + 18.0 * gs;
        let cav_w = 184.0 * gs;
        let cav_h = 12.0 * gs;

        // 1) 4× Retina beveled chrome-white Nitro accumulator housing (built-in dark glass trough & tick notches) + red `N₂O` emblem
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

        // 2) Committed N2O fill using 4× Retina glossy flame gradient (`hud_nitro_fill.png`: `736×48`)
        if fill > 0.002 {
            let bw = cav_w * fill;
            if let Some(nfill) = tex.nitro_fill {
                q.push(UiQuad::sprite(
                    nfill.id,
                    cav_x,
                    cav_y,
                    bw,
                    cav_h,
                    [0.0, 0.0, fill, 1.0],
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
                    [fill, 0.0, (fill + pend).min(1.0), 1.0],
                    [1.0, 0.96, 0.72, 0.94],
                ));
            } else {
                q.push(UiQuad::rect(px, cav_y, pw, cav_h, [1.0, 0.86, 0.28, 0.95]));
            }
        }

        // 4) 4× Retina `N‾₂O` square icon endcap (`hud_n2o_endcap.png`, 2 cols × 4 rows of `256×256` tiles)
        let is_team_speed = world.config.mode == GameMode::SpeedTeam;
        let has_team_n2o = (0..player_sum.n2o_charges as usize)
            .any(|i| player_sum.n2o_slots.get(i).copied() == Some(N2oSlotKind::Team));
        let is_team_boost_active =
            player_sum.is_boosting && world.player.boost_kind == BoostKind::Team;
        let team_flash_active = is_team_speed
            && world.team_booster_flash_ms[world.config.player_team.index()] > 0;
        let show_blue_endcap =
            is_team_speed && (is_team_boost_active || has_team_n2o || team_flash_active);
        let ix = origin_x + 229.0 * gs;
        let iy = cav_y + (cav_h - icon_sz) * 0.5;
        if let Some(endcap) = tex.team_nitro_icon.or(tex.nitro_icon) {
            let is_2col = endcap.width >= endcap.height / 2;
            let (col, row): (f32, f32) = if show_blue_endcap && is_2col {
                let r = if is_team_boost_active || team_flash_active {
                    if (world.now_ms / 120) % 2 == 0 { 2 } else { 3 }
                } else {
                    3
                };
                (1.0, r as f32)
            } else {
                let r = if player_sum.is_boosting {
                    if (world.now_ms / 120) % 2 == 0 { 2 } else { 3 }
                } else if player_sum.n2o_charges > 0 {
                    3
                } else if fill + pend > 0.01 {
                    0
                } else {
                    1
                };
                (0.0, r as f32)
            };
            let u0 = if is_2col { col * 0.5 } else { 0.0 };
            let u1 = if is_2col { (col + 1.0) * 0.5 } else { 1.0 };
            let v0 = row * 0.25;
            let v1 = (row + 1.0) * 0.25;
            q.push(UiQuad::sprite(
                endcap.id,
                ix,
                iy,
                icon_sz,
                icon_sz,
                [u0, v0, u1, v1],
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
                        [0.0, 0.0, vis_fill, 1.0],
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
            let lbl = crate::ui_i18n::t(lang, "hud.team_gauge");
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
                let msg = crate::ui_i18n::t(lang, "hud.blue_team_booster");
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
            let tag = crate::ui_i18n::t(lang, "hud.mini_boost_hint");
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

    // Top-left Rank Badge — 4× Retina vector remastered KartRider `1st..8th` badge (4×2 grid of `252×196`)!
    {
        let slots_right_x = slot_x0 + slot_count as f32 * (slot_sz + slot_gap) + 6.0 * scale;
        let rank_idx = (player_sum.rank.clamp(1, 8) - 1) as usize;
        let rw = 63.0 * scale;
        let rh = 49.0 * scale;
        if let Some(rhd) = tex.hud_ranks_hd {
            let col = (rank_idx % 4) as f32;
            let row = (rank_idx / 4) as f32;
            q.push(UiQuad::sprite(
                rhd.id,
                slots_right_x,
                slot_y + 2.0 * scale,
                rw,
                rh,
                [col * 0.25, row * 0.5, (col + 1.0) * 0.25, (row + 1.0) * 0.5],
                [1.0, 1.0, 1.0, 1.0],
            ));
        } else if let Some(t2) = tex.aw_02 {
            let px0 = rank_idx as f32 * 63.0;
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
        let mut red_txt = StackStr::<32>::new();
        let mut blue_txt = StackStr::<32>::new();
        if world.config.mode == GameMode::SpeedTeam {
            let r_pts = scores[0].to_string();
            let b_pts = scores[1].to_string();
            let r_s = crate::ui_i18n::t_fmt(lang, "hud.team_red_pts", &[("pts", &r_pts)]);
            let b_s = crate::ui_i18n::t_fmt(lang, "hud.team_blue_pts", &[("pts", &b_pts)]);
            let _ = red_txt.write_str(&r_s);
            let _ = blue_txt.write_str(&b_s);
        } else {
            let lead = world.winning_team();
            let r_lbl = crate::ui_i18n::t(lang, "hud.team_red");
            let b_lbl = crate::ui_i18n::t(lang, "hud.team_blue");
            let _ = write!(
                red_txt,
                "{}{}",
                if lead == TeamId::Red { "* " } else { "" },
                r_lbl
            );
            let _ = write!(
                blue_txt,
                "{}{}",
                if lead == TeamId::Blue { "* " } else { "" },
                b_lbl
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
    let lang = crate::ui_i18n::hud_lang();
    thread_local! {
        static MODE_TAG_CACHE: RefCell<Option<(String, GameMode, i16, &'static str, String)>> =
            const { RefCell::new(None) };
    }
    let hint = if is_item_mode {
        crate::ui_i18n::t(lang, "hud.hint.item")
    } else {
        crate::ui_i18n::t(lang, "hud.hint.speed")
    };
    let bar_s = (vh / 1080.0).clamp(0.72, 1.35);
    let bar_h = 34.0 * bar_s;
    let bar_font = 18.5 * bar_s;
    let bar_pad = 22.0 * bar_s;
    let bar_y = vh - bar_h + (bar_h - bar_font) * 0.5;
    q.push(UiQuad::rect(0.0, vh - bar_h, vw, bar_h, [0.02, 0.05, 0.11, 0.72]));
    q.push(UiQuad::rect(0.0, vh - bar_h, vw, 1.5 * bar_s, [0.36, 0.68, 1.0, 0.32]));
    let tag_w = MODE_TAG_CACHE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let hit = borrow.as_ref().is_some_and(|(tid, m, kid, l, _)| {
            tid == &world.config.track_id
                && *m == world.config.mode
                && *kid == world.config.kart_id
                && *l == lang
        });
        if !hit {
            let mode_label = crate::ui_i18n::mode_label(world.config.mode, lang);
            let track_disp = crate::ui_i18n::track_display_label(&world.config.track_id, "", lang);
            let mut kart_id_s = StackStr::<8>::new();
            let _ = write!(kart_id_s, "{}", world.config.kart_id);
            let formatted = crate::ui_i18n::t_fmt(
                lang,
                "hud.mode_tag",
                &[
                    ("track", &track_disp),
                    ("mode", mode_label),
                    ("kart_id", kart_id_s.as_str()),
                ],
            );
            *borrow = Some((
                world.config.track_id.clone(),
                world.config.mode,
                world.config.kart_id,
                lang,
                formatted,
            ));
        }
        let mode_str = borrow.as_ref().expect("cached").4.as_str();
        draw_hd_text(q, tex.hd.ui_font, bar_pad, bar_y, bar_font, mode_str, [0.64, 0.90, 1.0, 1.0]);
        measure_hd_text_for(tex.hd.ui_font, bar_font, mode_str)
    });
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
                    let rank_s = player_sum.rank.to_string();
                    let time_s = format!("{}:{}:{}", fm.as_str(), fs.as_str(), fc.as_str());
                    let fin_txt = crate::ui_i18n::t_fmt(
                        lang,
                        "hud.finish_rank_time",
                        &[("rank", &rank_s), ("time", &time_s)],
                    );
                    let _ = banner.write_str(&fin_txt);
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
                    let rank_str = player_sum.rank.to_string();
                    let dnf_txt = crate::ui_i18n::t_fmt(lang, "hud.dnf_banner", &[("rank", &rank_str)]);
                    let _ = banner.write_str(&dnf_txt);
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
                let head = crate::ui_i18n::t(lang, "hud.finish_countdown");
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
        let ww_txt = crate::ui_i18n::t(lang, "hud.wrong_way");
        let ww_col = [1.0, 0.24 + 0.16 * pulse, 0.18, alpha];
        if ww_txt.is_ascii() {
            draw_banner_text_center(q, tex.hd.font, vw * 0.5, cy, th, ww_txt, ww_col);
        } else {
            draw_podium_text_center(q, tex.hd.ui_font, vw * 0.5, cy, th * 0.86, ww_txt, ww_col, scale);
        }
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
            let prompt = crate::ui_i18n::t(lang, "hud.trap_escape");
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
            let sec_s = format!("{rem_s:.1}");
            let _ = s.write_str(&crate::ui_i18n::t_fmt(lang, "hud.pill.timebomb", &[("sec", &sec_s)]));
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
            let _ = s.write_str(crate::ui_i18n::t(lang, "hud.pill.devil_in"));
            pills[pill_n] = (s, [0.92, 0.36, 1.0, 0.98], [0.22, 0.05, 0.32, 0.88]);
            pill_n += 1;
        } else if pill_n < pills.len() && ps.invert_steering(now_ms) {
            let rem_s = (ps.devil_until_ms.saturating_sub(now_ms)) as f32 * 0.001;
            let mut s = StackStr::<48>::new();
            let sec_s = format!("{rem_s:.1}");
            let _ = s.write_str(&crate::ui_i18n::t_fmt(lang, "hud.pill.devil_on", &[("sec", &sec_s)]));
            pills[pill_n] = (s, [1.0, 0.32, 0.82, 0.98], [0.26, 0.04, 0.28, 0.88]);
            pill_n += 1;
        }

        // 3. UFO (Arrival swoop OR active speed cap)
        if pill_n < pills.len() && ps.is_ufo_slowed(now_ms) {
            let rem_s = (ps.ufo_until_ms.saturating_sub(now_ms)) as f32 * 0.001;
            let mut s = StackStr::<48>::new();
            let sec_s = format!("{rem_s:.1}");
            let _ = s.write_str(&crate::ui_i18n::t_fmt(lang, "hud.pill.ufo_slow", &[("sec", &sec_s)]));
            pills[pill_n] = (s, [1.0, 0.56, 0.20, 0.98], [0.26, 0.10, 0.04, 0.88]);
            pill_n += 1;
        } else if pill_n < pills.len() && ps.has_active_ufo(now_ms) {
            let mut s = StackStr::<48>::new();
            let _ = s.write_str(crate::ui_i18n::t(lang, "hud.pill.ufo_in"));
            pills[pill_n] = (s, [1.0, 0.78, 0.24, 0.98], [0.22, 0.14, 0.04, 0.88]);
            pill_n += 1;
        }

        // 4. Angel / Shield / Magnet buffs
        if pill_n < pills.len() && now_ms < ps.angel_until_ms {
            let rem_s = (ps.angel_until_ms.saturating_sub(now_ms)) as f32 * 0.001;
            let mut s = StackStr::<48>::new();
            let sec_s = format!("{rem_s:.1}");
            let _ = s.write_str(&crate::ui_i18n::t_fmt(lang, "hud.pill.angel", &[("sec", &sec_s)]));
            pills[pill_n] = (s, [1.0, 0.90, 0.36, 0.98], [0.24, 0.20, 0.04, 0.86]);
            pill_n += 1;
        }
        if pill_n < pills.len() && now_ms < ps.shield_until_ms {
            let rem_s = (ps.shield_until_ms.saturating_sub(now_ms)) as f32 * 0.001;
            let mut s = StackStr::<48>::new();
            let sec_s = format!("{rem_s:.1}");
            let _ = s.write_str(&crate::ui_i18n::t_fmt(lang, "hud.pill.shield", &[("sec", &sec_s)]));
            pills[pill_n] = (s, [0.32, 0.88, 1.0, 0.98], [0.04, 0.18, 0.32, 0.86]);
            pill_n += 1;
        }
        if pill_n < pills.len() && now_ms < ps.magnet_until_ms {
            let rem_s = (ps.magnet_until_ms.saturating_sub(now_ms)) as f32 * 0.001;
            let mut s = StackStr::<48>::new();
            let sec_s = format!("{rem_s:.1}");
            let _ = s.write_str(&crate::ui_i18n::t_fmt(lang, "hud.pill.magnet", &[("sec", &sec_s)]));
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
    lang: &str,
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
        let got_s = m.coins_collected.to_string();
        let tot_s = m.coins_total.to_string();
        if m.coins_required > 0 {
            let req_s = m.coins_required.to_string();
            let chk = if met { " ✓" } else { "" };
            let _ = metric_out.write_str(&crate::ui_i18n::t_fmt(
                lang,
                "hud.mission.coins_goal",
                &[("got", &got_s), ("total", &tot_s), ("req", &req_s), ("check", chk)],
            ));
        } else {
            let _ = metric_out.write_str(&crate::ui_i18n::t_fmt(
                lang,
                "hud.mission.coins",
                &[("got", &got_s), ("total", &tot_s)],
            ));
        }
        metric_warn = m.coins_required > 0 && m.coins_collected < m.coins_required;
    } else if m.aim_active {
        let key = if m.aim_lock_state == 2 {
            metric_warn = true;
            "hud.mission.aim_locked"
        } else if m.aim_lock_state == 1 {
            "hud.mission.aim_range"
        } else {
            "hud.mission.aim_hold"
        };
        let _ = metric_out.write_str(crate::ui_i18n::t(lang, key));
    } else if m.incoming_alert {
        let _ = metric_out.write_str(crate::ui_i18n::t(lang, "hud.mission.incoming"));
        metric_warn = true;
    } else if m.config.target_hits_needed > 0 {
        let lbl = crate::ui_i18n::t(
            lang,
            if m.config.kind == MissionKind::DrivePractice {
                "hud.mission.lbl_keys"
            } else {
                "hud.mission.lbl_target"
            },
        );
        let _ = write!(metric_out, "{lbl} {}/{}", m.target_hits, m.config.target_hits_needed);
    } else if m.config.special_drill == "item_pickup" {
        let _ = metric_out.write_str(crate::ui_i18n::t(
            lang,
            if m.items_picked_up > 0 { "hud.mission.cube_ok" } else { "hud.mission.cube_zero" },
        ));
    } else if m.config.special_drill == "booster_use" {
        let _ = metric_out.write_str(crate::ui_i18n::t(
            lang,
            if m.items_used > 0 { "hud.mission.boost_ok" } else { "hud.mission.boost_zero" },
        ));
    } else if m.config.special_drill == "shield_block" {
        let _ = metric_out.write_str(crate::ui_i18n::t(
            lang,
            if m.shield_blocked { "hud.mission.shield_ok" } else { "hud.mission.shield_wait" },
        ));
    } else if m.config.special_drill == "drift_boost_req" {
        let _ = metric_out.write_str(crate::ui_i18n::t(
            lang,
            if m.drift_boost_used { "hud.mission.drift_ok" } else { "hud.mission.drift_zero" },
        ));
    } else if m.config.kind == MissionKind::Delivery {
        let lbl = crate::ui_i18n::t(lang, "hud.mission.lbl_hits");
        let _ = write!(metric_out, "{lbl} {}/{}", m.collisions, m.config.max_collisions);
        metric_warn = m.collisions >= m.config.max_collisions;
    } else if m.config.kind == MissionKind::CheckPoint && !m.checkpoint_thresholds_m.is_empty() {
        let lbl = crate::ui_i18n::t(lang, "hud.mission.lbl_cp");
        let _ = write!(
            metric_out,
            "{lbl} {}/{}",
            m.checkpoint_idx,
            m.checkpoint_thresholds_m.len()
        );
    } else if m.has_gates() {
        // Ordered arch counter (`passed / total`).
        let lbl = crate::ui_i18n::t(lang, "hud.mission.lbl_gate");
        let _ = write!(
            metric_out,
            "{lbl} {}/{}",
            m.gates_passed(),
            m.gate_thresholds_m.len()
        );
        metric_warn = m.gate_missed;
    } else if m.config.kind == MissionKind::Escape {
        if let Some(gap) = m.rival_gap_m {
            let lbl = crate::ui_i18n::t(lang, "hud.mission.lbl_lead");
            let sign = if gap >= 0.0 { "+" } else { "" };
            let _ = write!(metric_out, "{lbl} {sign}{gap:.1}m");
            metric_warn = gap < m.config.distance_m;
        }
    } else if m.config.kind == MissionKind::Tracing {
        if let Some(gap) = m.rival_gap_m {
            let lbl = crate::ui_i18n::t(lang, "hud.mission.lbl_gap");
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
    lang: &str,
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
    let retry_lbl = crate::ui_i18n::t(lang, "hud.mission.retry");
    let exit_lbl = crate::ui_i18n::t(lang, "hud.mission.exit");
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

/// Virtual `800×600` rectangle for the Time Attack watch-mode playback scrubber bar.
/// Centered cleanly below the top watch banner (`y0: 14..38`) and sized to clear the top-right
/// `LAPS`/`TIME`/`BEST` readout (`x0 >= 565`).
pub const REPLAY_BAR_RECT: VirtualRect = VirtualRect {
    x0: 244.0,
    y0: 42.0,
    x1: 556.0,
    y1: 66.0,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReplayBarHit {
    PlayPause,
    Seek(f32),
}

#[derive(Debug, Clone, Copy)]
pub struct ReplayBarLayout {
    pub bar: [f32; 4],
    pub play_btn: [f32; 4],
    pub play_hit: [f32; 4],
    pub track_rail: [f32; 4],
    pub track_hit: [f32; 4],
    pub cur_time_x: f32,
    pub tot_time_x: f32,
    pub font_h: f32,
}

pub fn replay_bar_layout(vw: f32, vh: f32) -> ReplayBarLayout {
    let scale = (vh / 600.0).max(0.1);
    let bar = project_rect(REPLAY_BAR_RECT, AnchorEdge::Center, vw, vh);
    let [bx, by, bw, bh] = bar;
    let play_btn = [bx + 6.0 * scale, by + 3.0 * scale, 20.0 * scale, 18.0 * scale];
    let play_hit = [bx, by, 30.0 * scale, bh];
    let cur_time_x = bx + 32.0 * scale;
    let tot_time_x = bx + bw - 6.0 * scale;
    let rail_x = bx + 84.0 * scale;
    let rail_x1 = bx + bw - 58.0 * scale;
    let rail_w = (rail_x1 - rail_x).max(20.0 * scale);
    let rail_h = (5.0 * scale).max(4.0);
    let rail_y = by + (bh - rail_h) * 0.5;
    let track_rail = [rail_x, rail_y, rail_w, rail_h];
    let track_hit = [rail_x - 4.0 * scale, by, rail_w + 8.0 * scale, bh];
    let font_h = (9.6 * scale).max(9.0);
    ReplayBarLayout {
        bar,
        play_btn,
        play_hit,
        track_rail,
        track_hit,
        cur_time_x,
        tot_time_x,
        font_h,
    }
}

#[inline]
pub fn replay_bar_drag_fraction(vw: f32, vh: f32, px: f32) -> f32 {
    let g = replay_bar_layout(vw, vh);
    let [rx, _, rw, _] = g.track_rail;
    if rw <= 1e-4 {
        return 0.0;
    }
    ((px - rx) / rw).clamp(0.0, 1.0)
}

pub fn replay_bar_hit_test(vw: f32, vh: f32, px: f32, py: f32) -> Option<ReplayBarHit> {
    let g = replay_bar_layout(vw, vh);
    let [phx, phy, phw, phh] = g.play_hit;
    if px >= phx && px <= phx + phw && py >= phy && py <= phy + phh {
        return Some(ReplayBarHit::PlayPause);
    }
    let [thx, thy, thw, thh] = g.track_hit;
    if px >= thx && px <= thx + thw && py >= thy && py <= thy + thh {
        return Some(ReplayBarHit::Seek(replay_bar_drag_fraction(vw, vh, px)));
    }
    None
}

fn append_replay_scrubber_bar(
    q: &mut Vec<UiQuad>,
    tex: &UiTextures,
    world: &RaceWorld,
    duration_ms: u32,
    vw: f32,
    vh: f32,
    scale: f32,
) {
    let g = replay_bar_layout(vw, vh);
    let [bx, by, bw, bh] = g.bar;
    let [px, py, pw, ph] = g.play_btn;
    let [rx, ry, rw, rh] = g.track_rail;
    let cur_ms = world.replay_progress_ms().min(duration_ms);
    let frac = if duration_ms > 0 {
        (cur_ms as f32 / duration_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let border = (1.5 * scale).max(1.0);
    let thin = (1.0 * scale).max(1.0);

    // Dark navy container with gold rim matching the top watch banner.
    q.push(UiQuad::rect(bx, by, bw, bh, [0.04, 0.10, 0.24, 0.86]));
    q.push(UiQuad::rect(bx, by, bw, thin, [1.0, 0.82, 0.24, 0.42]));
    q.push(UiQuad::rect(bx, by + bh - border, bw, border, [1.0, 0.82, 0.24, 0.94]));
    q.push(UiQuad::rect(bx, by, thin, bh, [1.0, 0.82, 0.24, 0.42]));
    q.push(UiQuad::rect(bx + bw - thin, by, thin, bh, [1.0, 0.82, 0.24, 0.42]));

    // Play / Pause pill button (pure quads so no font glyph is required).
    q.push(UiQuad::rect(px, py, pw, ph, [0.12, 0.24, 0.48, 0.92]));
    q.push(UiQuad::rect(px, py, pw, thin, [1.0, 0.84, 0.30, 0.65]));
    q.push(UiQuad::rect(px, py + ph - thin, pw, thin, [1.0, 0.84, 0.30, 0.65]));
    let icon_col = [1.0, 0.94, 0.62, 1.0];
    if world.replay_paused {
        // Right-pointing triangle (`▶`).
        let x0 = px + pw * 0.34;
        let x1 = px + pw * 0.74;
        let y0 = py + ph * 0.22;
        let y1 = py + ph * 0.78;
        let ym = (y0 + y1) * 0.5;
        q.push(UiQuad {
            tex: UiTexId(0),
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            uv: [0.0, 0.0, 1.0, 1.0],
            color: icon_col,
            pivot: [0.0, 0.0],
            angle_rad: 0.0,
            custom_quad: Some(([[x0, y0], [x1, ym], [x1, ym], [x0, y1]], [[0.0, 0.0], [1.0, 0.5], [1.0, 0.5], [0.0, 1.0]])),
            custom_w: None,
        });
    } else {
        // Dual vertical bars (`||`).
        let bar_w = (pw * 0.16).max(2.0);
        let bar_h = ph * 0.52;
        let bar_y = py + (ph - bar_h) * 0.5;
        let gap = (pw * 0.16).max(2.0);
        let left_x = px + (pw - bar_w * 2.0 - gap) * 0.5;
        q.push(UiQuad::rect(left_x, bar_y, bar_w, bar_h, icon_col));
        q.push(UiQuad::rect(left_x + bar_w + gap, bar_y, bar_w, bar_h, icon_col));
    }

    // Current and total timestamps (`MM:SS.CC`).
    let text_y = by + (bh - g.font_h) * 0.5;
    let (cm, cs, cc) = format_mm_ss_cc_stack(cur_ms);
    let mut cur_txt = StackStr::<16>::new();
    let _ = write!(cur_txt, "{}:{}.{}", cm.as_str(), cs.as_str(), cc.as_str());
    draw_hd_text(q, tex.hd.ui_font, g.cur_time_x, text_y, g.font_h, cur_txt.as_str(), [1.0, 0.96, 0.78, 1.0]);

    let (tm, ts, tc) = format_mm_ss_cc_stack(duration_ms);
    let mut tot_txt = StackStr::<16>::new();
    let _ = write!(tot_txt, "{}:{}.{}", tm.as_str(), ts.as_str(), tc.as_str());
    draw_hd_text_right(q, tex.hd.ui_font, g.tot_time_x, text_y, g.font_h, tot_txt.as_str(), [0.76, 0.86, 1.0, 0.94]);

    // Progress rail + gold fill + crisp scrubber knob.
    q.push(UiQuad::rect(rx, ry, rw, rh, [0.22, 0.32, 0.50, 0.92]));
    let fill_w = rw * frac;
    if fill_w > 0.5 {
        q.push(UiQuad::rect(rx, ry, fill_w, rh, [1.0, 0.82, 0.24, 0.98]));
    }
    let knob_w = (7.0 * scale).max(6.0);
    let knob_h = (13.0 * scale).max(11.0);
    let knob_cx = rx + fill_w;
    let knob_x = knob_cx - knob_w * 0.5;
    let knob_y = by + (bh - knob_h) * 0.5;
    let outline = (1.5 * scale).max(1.0);
    q.push(UiQuad::rect(
        knob_x - outline,
        knob_y - outline,
        knob_w + outline * 2.0,
        knob_h + outline * 2.0,
        [0.03, 0.08, 0.18, 0.96],
    ));
    q.push(UiQuad::rect(knob_x, knob_y, knob_w, knob_h, [1.0, 0.96, 0.70, 1.0]));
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
    let lang = crate::ui_i18n::hud_lang();
    let mut title = StackStr::<96>::new();
    let mut obj = StackStr::<128>::new();
    let mut timer = StackStr::<24>::new();
    let mut metric = StackStr::<96>::new();
    let mut hint = StackStr::<160>::new();
    format_mission_hud_strings(
        world,
        lang,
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
        lang,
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
    let lang = crate::ui_i18n::hud_lang();
    let mut title = StackStr::<96>::new();
    let mut obj = StackStr::<128>::new();
    let mut timer = StackStr::<24>::new();
    let mut metric = StackStr::<96>::new();
    let mut hint = StackStr::<160>::new();
    let (_has_timer, low_time, metric_warn) = format_mission_hud_strings(
        world,
        lang,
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
        lang,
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
        crate::ui_i18n::t(lang, "hud.mission.retry"),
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
        crate::ui_i18n::t(lang, "hud.mission.exit"),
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
    let lang = crate::ui_i18n::hud_lang();
    let (title_text, title_col, accent_col) = if podium.is_team_mode {
        match podium.winning_team {
            TeamId::Red => (
                if podium.perfect_victory {
                    crate::ui_i18n::t(lang, "podium.red_perfect")
                } else {
                    crate::ui_i18n::t(lang, "podium.red_win")
                },
                [1.0, 0.94, 0.36, 1.0],
                [0.94, 0.20, 0.24, 0.96],
            ),
            TeamId::Blue => (
                if podium.perfect_victory {
                    crate::ui_i18n::t(lang, "podium.blue_perfect")
                } else {
                    crate::ui_i18n::t(lang, "podium.blue_win")
                },
                [0.54, 0.95, 1.0, 1.0],
                [0.14, 0.58, 1.0, 0.96],
            ),
        }
    } else if !podium.player_finished {
        (
            crate::ui_i18n::t(lang, "podium.retire"),
            [1.0, 0.42, 0.36, 1.0],
            [0.88, 0.24, 0.22, 0.92],
        )
    } else if podium.player_rank == 1 {
        (
            crate::ui_i18n::t(lang, "podium.first_victory"),
            [1.0, 0.94, 0.36, 1.0],
            [1.0, 0.78, 0.14, 0.94],
        )
    } else if podium.player_won {
        (
            crate::ui_i18n::t(lang, "podium.podium_finish"),
            [0.54, 0.95, 1.0, 1.0],
            [0.18, 0.68, 1.0, 0.94],
        )
    } else {
        (
            crate::ui_i18n::t(lang, "podium.race_complete"),
            [0.92, 0.96, 1.0, 1.0],
            [0.36, 0.58, 0.86, 0.90],
        )
    };

    // Thick-outlined glossy KartRider racing banner title directly over the live track sky!
    let title_h = 44.0 * s;
    if title_text.is_ascii() {
        draw_banner_text_center(
            q,
            tex.hd.font,
            vw * 0.5,
            14.0 * s,
            title_h,
            title_text,
            title_col,
        );
    } else {
        draw_podium_text_center(
            q,
            tex.hd.ui_font,
            vw * 0.5,
            14.0 * s,
            title_h * 0.88,
            title_text,
            title_col,
            s,
        );
    }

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
            let r_score = podium.team_scores[0].to_string();
            let b_score = podium.team_scores[1].to_string();
            let _ = r_buf.write_str(&crate::ui_i18n::t_fmt(lang, "podium.red_pts", &[("score", &r_score)]));
            let _ = b_buf.write_str(&crate::ui_i18n::t_fmt(lang, "podium.blue_pts", &[("score", &b_score)]));
        } else {
            let _ = r_buf.write_str(if podium.winning_team == TeamId::Red {
                crate::ui_i18n::t(lang, "podium.red_win_short")
            } else {
                crate::ui_i18n::t(lang, "podium.red_lose_short")
            });
            let _ = b_buf.write_str(if podium.winning_team == TeamId::Blue {
                crate::ui_i18n::t(lang, "podium.blue_win_short")
            } else {
                crate::ui_i18n::t(lang, "podium.blue_lose_short")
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

    // 5) Sleek Floating Bottom Action Pills (`hud.podium.*`)
    let lang_podium = crate::ui_i18n::hud_lang();
    let btn_h = 44.0 * s;
    let btn_y = vh - 60.0 * s;
    let btn_gap = 18.0 * s;
    let mut back_buf = StackStr::<48>::new();
    if let Some(rem) = podium.auto_return_s {
        let sec_s = (rem.ceil().max(0.0) as u32).to_string();
        let _ = back_buf.write_str(&crate::ui_i18n::t_fmt(
            lang_podium,
            "hud.podium.back_countdown",
            &[("sec", &sec_s)],
        ));
    } else {
        let _ = back_buf.write_str(crate::ui_i18n::t(lang_podium, "hud.podium.back"));
    }
    let again_label = crate::ui_i18n::t(lang_podium, "hud.podium.again");
    let toggle_label = crate::ui_i18n::t(
        lang_podium,
        if podium.table_visible {
            "hud.podium.hide_table"
        } else {
            "hud.podium.show_table"
        },
    );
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

    #[test]
    fn replay_bar_hit_test_maps_endpoints_and_play_pause() {
        let vw = 1280.0;
        let vh = 960.0;
        let g = replay_bar_layout(vw, vh);
        let play_cx = g.play_btn[0] + g.play_btn[2] * 0.5;
        let play_cy = g.play_btn[1] + g.play_btn[3] * 0.5;
        assert_eq!(replay_bar_hit_test(vw, vh, play_cx, play_cy), Some(ReplayBarHit::PlayPause));

        let rail_y = g.track_rail[1] + g.track_rail[3] * 0.5;
        assert_eq!(
            replay_bar_hit_test(vw, vh, g.track_rail[0], rail_y),
            Some(ReplayBarHit::Seek(0.0))
        );
        match replay_bar_hit_test(vw, vh, g.track_rail[0] + g.track_rail[2] * 0.5, rail_y) {
            Some(ReplayBarHit::Seek(f)) => assert!((f - 0.5).abs() < 1e-4, "expected 0.5, got {f}"),
            other => panic!("expected mid seek, got {other:?}"),
        }
        assert_eq!(
            replay_bar_hit_test(vw, vh, g.track_rail[0] + g.track_rail[2], rail_y),
            Some(ReplayBarHit::Seek(1.0))
        );
        assert_eq!(replay_bar_drag_fraction(vw, vh, -50.0), 0.0);
        assert_eq!(replay_bar_drag_fraction(vw, vh, vw + 50.0), 1.0);
        assert_eq!(replay_bar_hit_test(vw, vh, play_cx, g.bar[1] + g.bar[3] + 20.0), None);
        // Verify top-right EN HUD clearance at classic 4:3 (label starts at virtual x0 = 565).
        assert!(REPLAY_BAR_RECT.x1 < 565.0);
    }
}
