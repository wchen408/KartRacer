//! Procedural Retina-crisp (SDF anti-aliased) font atlas for dynamic race banners
//! (`READY`, `3/2/1/GO!`, `FINISH!`, `WRONG WAY!`).
//!
//! Zero external font or image dependencies — runs identically on native macOS Metal and WebAssembly.

use std::sync::{Mutex, OnceLock};

use kr_render::overlay::{OverlayRenderer, UiQuad, UiTexId, UiTexMeta};
use kr_render::tex::decode_image_bytes;
use wgpu::{Device, Queue};

use crate::cjk_font::{
    cjk_slot, CJK_ATLAS_H, CJK_ATLAS_W, CJK_CELL_SZ, CJK_COLS, CJK_ROWS, KART_UI_CJK_CLEAN_PNG,
};
use crate::name_font::{
    namefont_slot, KART_UI_NAMEFONT_PNG, NAMEFONT_ATLAS_H, NAMEFONT_ATLAS_W, NAMEFONT_CELL_SZ,
    NAMEFONT_COLS, NAMEFONT_ROWS,
};

/// Maps the ASCII UI font ids to their CJK glyph atlas and the arbitrary-Unicode nickname
/// fallback atlas (full CJK + Hangul + kana), so `draw_hd_text` renders nicknames with any
/// Chinese / Korean / Japanese characters without changing any call signature.
struct HdFontPair {
    ui_out: UiTexId,
    ui_clean: UiTexId,
    cjk_out: UiTexId,
    cjk_clean: UiTexId,
    name_out: UiTexId,
    name_clean: UiTexId,
}
static CJK_FONT_PAIRS: OnceLock<Mutex<Vec<HdFontPair>>> = OnceLock::new();

fn register_cjk_font_pair(
    ui_font: UiTexId,
    ui_clean: UiTexId,
    cjk_outline: UiTexId,
    cjk_clean: UiTexId,
    name_outline: UiTexId,
    name_clean: UiTexId,
) {
    let lock = CJK_FONT_PAIRS.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut list) = lock.lock() {
        list.retain(|e| e.ui_out != ui_font && e.ui_clean != ui_clean);
        list.push(HdFontPair {
            ui_out: ui_font,
            ui_clean,
            cjk_out: cjk_outline,
            cjk_clean,
            name_out: name_outline,
            name_clean,
        });
        if list.len() > 32 {
            let excess = list.len() - 32;
            list.drain(0..excess);
        }
    }
}

#[inline]
fn resolve_cjk_font_id(font_id: UiTexId) -> Option<UiTexId> {
    let lock = CJK_FONT_PAIRS.get()?;
    let list = lock.lock().ok()?;
    for e in list.iter().rev() {
        if font_id == e.ui_out {
            return Some(e.cjk_out);
        }
        if font_id == e.ui_clean {
            return Some(e.cjk_clean);
        }
    }
    None
}

/// Fallback nickname glyph atlas id for the given ASCII UI font id.
#[inline]
fn resolve_namefont_id(font_id: UiTexId) -> Option<UiTexId> {
    let lock = CJK_FONT_PAIRS.get()?;
    let list = lock.lock().ok()?;
    for e in list.iter().rev() {
        if font_id == e.ui_out {
            return Some(e.name_out);
        }
        if font_id == e.ui_clean {
            return Some(e.name_clean);
        }
    }
    None
}

const FONT_COLS: u32 = 16;
const FONT_ROWS: u32 = 4;
const CELL_SZ: u32 = 64;
const FONT_W: u32 = FONT_COLS * CELL_SZ; // 1024
const FONT_H: u32 = FONT_ROWS * CELL_SZ; // 256

const UI_FONT_COLS: u32 = 16;
const UI_FONT_ROWS: u32 = 6;
const UI_CELL_SZ: u32 = 128;
const UI_FONT_W: u32 = UI_FONT_COLS * UI_CELL_SZ; // 2048
const UI_FONT_H: u32 = UI_FONT_ROWS * UI_CELL_SZ; // 768

static KART_UI_CLEAN_PNG: &[u8] = include_bytes!("../assets/kart_ui_clean.png");
static KART_LOCK_BADGE_PNG: &[u8] = include_bytes!("../assets/kart_lock_badge.png");
static KART_BUY_COIN_PNG: &[u8] = include_bytes!("../assets/kart_buy_coin.png");
static KART_RACE_BANNER_PNG: &[u8] = include_bytes!("../assets/kart_race_banner.png");

/// CoreText-measured proportional advance widths (`advance / 128px cell`) for ASCII `0x20..=0x7E`
/// of the italic bold KartRider racing banner atlas (`kart_race_banner.png`).
const KART_BANNER_ADVANCES: [f32; 95] = [
    0.2045, 0.2956, 0.3797, 0.5617, 0.4793, 0.7315, 0.5235, 0.2956,
    0.3285, 0.3285, 0.4655, 0.4655, 0.2532, 0.4655, 0.2549, 0.3797,
    0.4724, 0.4724, 0.4724, 0.4724, 0.4724, 0.4724, 0.4724, 0.4724,
    0.4724, 0.4724, 0.2852, 0.2852, 0.3667, 0.4655, 0.3667, 0.4724,
    0.6968, 0.5036, 0.4568, 0.4646, 0.4845, 0.4334, 0.4273, 0.5019,
    0.5166, 0.2774, 0.4273, 0.4845, 0.4187, 0.5954, 0.5192, 0.4897,
    0.4707, 0.5053, 0.4620, 0.4620, 0.4897, 0.4897, 0.5123, 0.6301,
    0.4629, 0.4958, 0.4464, 0.3026, 0.3797, 0.3026, 0.4377, 0.4655,
    0.2956, 0.4603, 0.4533, 0.3961, 0.4516, 0.4577, 0.3788, 0.4525,
    0.4871, 0.2566, 0.2904, 0.4516, 0.2575, 0.6665, 0.4871, 0.4750,
    0.4533, 0.4525, 0.3667, 0.4143, 0.3641, 0.4871, 0.4377, 0.6032,
    0.4143, 0.4377, 0.4152, 0.3285, 0.2809, 0.3285, 0.5868,
];

/// CoreText-measured proportional advance widths (`advance / 128px cell`) for ASCII `0x20..=0x7E`
/// of Nexon's official `NEXON Kart Gothic` (`KartriderKor-Bold`).
const KART_UI_ADVANCES: [f32; 95] = [
    0.1918, 0.2112, 0.2901, 0.4607, 0.3835, 0.6199, 0.4249, 0.2112, // 0x20..0x27: ' ' .. '\''
    0.2421, 0.2421, 0.3705, 0.3705, 0.1714, 0.3705, 0.1731, 0.2901, // 0x28..0x2F: '(' .. '/'
    0.3770, 0.3770, 0.3770, 0.3770, 0.3770, 0.3770, 0.3770, 0.3770, // 0x30..0x37: '0' .. '7'
    0.3770, 0.3770, 0.2015, 0.2015, 0.2779, 0.3705, 0.2779, 0.3770, // 0x38..0x3F: '8' .. '?'
    0.5874, 0.4062, 0.3624, 0.3697, 0.3884, 0.3404, 0.3347, 0.4046, // 0x40..0x47: '@' .. 'G'
    0.4184, 0.1942, 0.3347, 0.3884, 0.3266, 0.4924, 0.4209, 0.3932, // 0x48..0x4F: 'H' .. 'O'
    0.3754, 0.4079, 0.3672, 0.3672, 0.3932, 0.3932, 0.4144, 0.5249, // 0x50..0x57: 'P' .. 'W'
    0.3681, 0.3989, 0.3526, 0.2177, 0.2901, 0.2177, 0.3445, 0.3705, // 0x58..0x5F: 'X' .. '_'
    0.2112, 0.3656, 0.3591, 0.3055, 0.3575, 0.3632, 0.2893, 0.3583, // 0x60..0x67: '`' .. 'g'
    0.3908, 0.1747, 0.2064, 0.3575, 0.1755, 0.5590, 0.3908, 0.3794, // 0x68..0x6F: 'h' .. 'o'
    0.3591, 0.3583, 0.2779, 0.3226, 0.2754, 0.3908, 0.3445, 0.4997, // 0x70..0x77: 'p' .. 'w'
    0.3226, 0.3445, 0.3234, 0.2421, 0.1974, 0.2421, 0.4842,         // 0x78..0x7E: 'x' .. '~'
];

/// Handles for Retina-resolution procedural font & KartRider chrome textures registered with `OverlayRenderer`.
#[derive(Debug, Clone, Copy)]
pub struct HdHudAssets {
    /// Italic bold outlined racing font (`3/2/1/GO!`, `FINISH!`, `WRONG WAY!`).
    pub font: UiTexMeta,
    /// Upright crisp outlined KartRider UI bold font (white/gold text on glossy/dark bars).
    pub ui_font: UiTexMeta,
    /// Upright crisp clean KartRider UI bold font without outline (dark text on silver/white cards).
    pub ui_font_clean: UiTexMeta,
    /// Retina Noto Sans CJK SC Bold outlined CJK UI font atlas (paired automatically with `ui_font`).
    pub ui_font_cjk: UiTexMeta,
    /// Retina Noto Sans CJK SC Bold clean CJK UI font atlas (paired automatically with `ui_font_clean`).
    pub ui_font_cjk_clean: UiTexMeta,
    /// Glossy luminous sapphire-azure KartRider pill button.
    pub pill_blue: UiTexMeta,
    /// Glossy sky-cyan KartRider pill button (`SOLO RACE` & `SPEED SOLO` header pill).
    pub pill_cyan: UiTexMeta,
    /// Glossy vibrant golden-tangerine KartRider START / READY / CREATE button.
    pub pill_gold: UiTexMeta,
    /// Glossy crisp pearl-white KartRider secondary button (`REFRESH`, tabs).
    pub pill_silver: UiTexMeta,
    /// Glossy ruby-crimson KartRider danger / sign-out / kick button.
    pub pill_red: UiTexMeta,
    /// Glossy emerald-green status pill (`WAIT` room badge).
    pub pill_emerald: UiTexMeta,
    /// Warm golden-amber compact badge pill (`S2 FAST` / `S3 PRO` / `RACE` — distinct from `pill_gold`).
    pub pill_amber_tag: UiTexMeta,
    /// Frosted translucent royal-sapphire glass pill (`LUCCI` / `RP` header chips).
    pub pill_glass: UiTexMeta,
    /// Luminous pearl-alabaster rounded KartRider dialog & main window shell.
    pub panel_chrome: UiTexMeta,
    /// Cool alabaster rounded interior well (Lobby Room Directory container).
    pub panel_well_light: UiTexMeta,
    /// Pale periwinkle-mist rounded recessed slot (Empty Lobby room slot).
    pub slot_empty: UiTexMeta,
    /// Deep royal-sapphire rounded feature panel (Lobby `MY RIDER & GARAGE` bay).
    pub panel_sapphire: UiTexMeta,
    /// Glossy deep royal-sapphire KartRider title bar with subtle cyan bottom rim.
    pub title_bar: UiTexMeta,
    /// Sky-blue radial sunburst showcase bay with glowing cyan turntable floor ring.
    pub hero_showcase: UiTexMeta,
    /// Sunlit Boom Hill procedural summer sky, clouds & emerald hills backdrop behind the main chrome shell.
    pub backdrop_sky: UiTexMeta,
    /// Brushed cool pearl-silver metallic strip for the slim bottom taskbar.
    pub taskbar_chrome: UiTexMeta,
    /// Retina vector Waiting Room rider slot card (`123:225` aspect at 2x).
    pub rider_card: UiTexMeta,
    /// Retina vector Waiting Room track showcase card (`299:225` aspect at 2x).
    pub track_card: UiTexMeta,
    /// Retina vector Lobby Speed Room directory card (`254:78` aspect at 2x).
    pub lobby_slot_speed: UiTexMeta,
    /// Retina vector Lobby Item Room directory card (`254:78` aspect at 2x).
    pub lobby_slot_item: UiTexMeta,
    /// Retina vector Garage / Kart Picker card (`204:120` aspect at 2x), gold active, & grayed-out locked variant.
    pub garage_card: UiTexMeta,
    pub garage_card_active: UiTexMeta,
    pub garage_card_locked: UiTexMeta,
    /// Frosted cool-slate disabled pill button for locked / unowned garage actions.
    pub pill_disabled: UiTexMeta,
    /// Nano Banana glossy steel-sapphire padlock badge for unowned garage karts.
    pub kart_lock_badge: UiTexMeta,
    /// Nano Banana glossy Motorsport-Gold Lucci coin badge for Purchase buttons.
    pub kart_buy_coin: UiTexMeta,
    /// Metallic brushed silver-blue circular pit-ring emblem for empty `OPEN` Waiting Room slots.
    pub open_silhouette: UiTexMeta,
    /// Glossy emerald-green Host checkmark badge (`bossTag` Retina redraw).
    pub host_badge: UiTexMeta,
    /// Glossy golden-tangerine `READY` capsule ribbon backing.
    pub ready_badge: UiTexMeta,
    /// Retina vector left-rail & taskbar icons (128x128 SDF anti-aliased).
    pub icon_start: UiTexMeta,
    pub icon_ready: UiTexMeta,
    pub icon_track: UiTexMeta,
    pub icon_kart: UiTexMeta,
    pub icon_char: UiTexMeta,
    pub icon_mode: UiTexMeta,
    pub icon_back: UiTexMeta,
    /// Retina vector-crisp speaker (喇叭) audio icon & muted variant.
    pub icon_speaker: UiTexMeta,
    pub icon_speaker_muted: UiTexMeta,
    /// Retina vector-crisp gear (设置) graphics settings icon.
    pub icon_settings: UiTexMeta,
    /// Retina PopKart in-race Esc menu icons (circular blue retry arrow & monitor+room return).
    pub icon_retry: UiTexMeta,
    pub icon_return_room: UiTexMeta,
    /// Crisp 64x64 SDF micro-icons for header & lobby action pills.
    pub icon_coin: UiTexMeta,
    pub icon_key: UiTexMeta,
    pub icon_flag: UiTexMeta,
    pub icon_timer: UiTexMeta,
    pub icon_refresh: UiTexMeta,
    pub icon_crown: UiTexMeta,
    /// Procedural 4x Retina tachometer sub-element atlas (`560x384`):
    /// slanted 7-seg digits, boxy sci-fi LCD digits + Angel heart-0, `N2O` off/on badges,
    /// tapered glossy 3D speedometer needle, glossy 3D center jewel dome, and radial neon glow.
    pub tacho_fx: UiTexMeta,
}

impl HdHudAssets {
    /// Creates a placeholder `HdHudAssets` filled with `meta` for headless unit tests.
    pub fn dummy(meta: UiTexMeta) -> Self {
        Self {
            font: meta,
            ui_font: meta,
            ui_font_clean: meta,
            ui_font_cjk: meta,
            ui_font_cjk_clean: meta,
            pill_blue: meta,
            pill_cyan: meta,
            pill_gold: meta,
            pill_silver: meta,
            pill_red: meta,
            pill_emerald: meta,
            pill_amber_tag: meta,
            pill_glass: meta,
            panel_chrome: meta,
            panel_well_light: meta,
            slot_empty: meta,
            panel_sapphire: meta,
            title_bar: meta,
            hero_showcase: meta,
            backdrop_sky: meta,
            taskbar_chrome: meta,
            rider_card: meta,
            track_card: meta,
            lobby_slot_speed: meta,
            lobby_slot_item: meta,
            garage_card: meta,
            garage_card_active: meta,
            garage_card_locked: meta,
            pill_disabled: meta,
            kart_lock_badge: meta,
            kart_buy_coin: meta,
            open_silhouette: meta,
            host_badge: meta,
            ready_badge: meta,
            icon_start: meta,
            icon_ready: meta,
            icon_track: meta,
            icon_kart: meta,
            icon_char: meta,
            icon_mode: meta,
            icon_back: meta,
            icon_speaker: meta,
            icon_speaker_muted: meta,
            icon_settings: meta,
            icon_retry: meta,
            icon_return_room: meta,
            icon_coin: meta,
            icon_key: meta,
            icon_flag: meta,
            icon_timer: meta,
            icon_refresh: meta,
            icon_crown: meta,
            tacho_fx: meta,
        }
    }

    pub fn build(dev: &Device, q: &Queue, ov: &mut OverlayRenderer) -> Self {
        let mut banner_dec = decode_image_bytes(KART_RACE_BANNER_PNG, "__hd_font__.png")
            .expect("embedded kart_race_banner.png valid");
        clean_banner_font_fringes(&mut banner_dec.rgba8);
        let font = ov.register_rgba_texture(
            dev,
            q,
            "__hd_font__",
            banner_dec.width,
            banner_dec.height,
            &banner_dec.rgba8,
        );

        let ui_clean_dec = decode_image_bytes(KART_UI_CLEAN_PNG, "__hd_ui_font_clean__.png")
            .expect("embedded kart_ui_clean.png valid");
        // Synthesize zero-fringe, high-contrast outlined+shadowed UI font directly from the
        // pristine Nexon Kart Gothic alpha mask (eliminates broken cyan LCD fringes completely!).
        let ui_outlined_rgba = synthesize_outlined_ui_font(
            &ui_clean_dec.rgba8,
            ui_clean_dec.width,
            ui_clean_dec.height,
        );
        let ui_font = ov.register_rgba_texture(
            dev,
            q,
            "__hd_ui_font__",
            ui_clean_dec.width,
            ui_clean_dec.height,
            &ui_outlined_rgba,
        );

        let mut ui_clean_rgba = ui_clean_dec.rgba8;
        prepare_clean_ui_font(&mut ui_clean_rgba);
        let ui_font_clean = ov.register_rgba_texture(
            dev,
            q,
            "__hd_ui_font_clean__",
            ui_clean_dec.width,
            ui_clean_dec.height,
            &ui_clean_rgba,
        );

        let cjk_dec = decode_image_bytes(KART_UI_CJK_CLEAN_PNG, "__hd_ui_cjk_clean__.png")
            .expect("embedded kart_ui_cjk_clean.png valid");
        let cjk_outlined_rgba = synthesize_outlined_cjk_font(
            &cjk_dec.rgba8,
            cjk_dec.width,
            cjk_dec.height,
            CJK_CELL_SZ,
        );
        let ui_font_cjk = ov.register_rgba_texture(
            dev,
            q,
            "__hd_ui_font_cjk__",
            cjk_dec.width,
            cjk_dec.height,
            &cjk_outlined_rgba,
        );
        let mut cjk_clean_rgba = cjk_dec.rgba8;
        prepare_clean_ui_font(&mut cjk_clean_rgba);
        let ui_font_cjk_clean = ov.register_rgba_texture(
            dev,
            q,
            "__hd_ui_font_cjk_clean__",
            cjk_dec.width,
            cjk_dec.height,
            &cjk_clean_rgba,
        );
        // Arbitrary-Unicode nickname fallback atlas (full CJK + Hangul + kana).
        let nf_dec = decode_image_bytes(KART_UI_NAMEFONT_PNG, "__hd_ui_namefont_clean__.png")
            .expect("embedded kart_ui_namefont_clean.png valid");
        let nf_outlined_rgba = synthesize_outlined_cjk_font(
            &nf_dec.rgba8,
            nf_dec.width,
            nf_dec.height,
            NAMEFONT_CELL_SZ,
        );
        let ui_font_name = ov.register_rgba_texture(
            dev,
            q,
            "__hd_ui_namefont__",
            nf_dec.width,
            nf_dec.height,
            &nf_outlined_rgba,
        );
        let mut nf_clean_rgba = nf_dec.rgba8;
        prepare_clean_ui_font(&mut nf_clean_rgba);
        let ui_font_name_clean = ov.register_rgba_texture(
            dev,
            q,
            "__hd_ui_namefont_clean__",
            nf_dec.width,
            nf_dec.height,
            &nf_clean_rgba,
        );

        register_cjk_font_pair(
            ui_font.id,
            ui_font_clean.id,
            ui_font_cjk.id,
            ui_font_cjk_clean.id,
            ui_font_name.id,
            ui_font_name_clean.id,
        );

        // Unified Login-Style Modern Architectural Button Palette:
        // Steel-Navy Azure (`#3a5f8f -> #274469 -> #1e3554`), Motorsport Gold (`#e5be46 -> #cfa22b`),
        // Brushed Login Chrome (`#eef3f8 -> #cbd5e1`), Muted Racing Crimson (`#cb4242 -> #821b1b`)!
        let pill_blue_rgba = rasterize_gloss_pill(
            256,
            96,
            [0.26, 0.42, 0.62],
            [0.18, 0.31, 0.48],
            [0.13, 0.23, 0.37],
            [0.09, 0.15, 0.25],
        );
        let pill_blue =
            ov.register_rgba_texture_no_mip(dev, q, "__hd_pill_blue__", 256, 96, &pill_blue_rgba);

        let pill_cyan_rgba = rasterize_gloss_pill(
            256,
            96,
            [0.24, 0.48, 0.68],
            [0.16, 0.36, 0.54],
            [0.11, 0.27, 0.42],
            [0.08, 0.18, 0.30],
        );
        let pill_cyan =
            ov.register_rgba_texture_no_mip(dev, q, "__hd_pill_cyan__", 256, 96, &pill_cyan_rgba);

        let pill_gold_rgba = rasterize_gloss_pill(
            256,
            96,
            [0.83, 0.63, 0.14],
            [0.72, 0.50, 0.08],
            [0.58, 0.39, 0.04],
            [0.36, 0.24, 0.03],
        );
        let pill_gold =
            ov.register_rgba_texture_no_mip(dev, q, "__hd_pill_gold__", 256, 96, &pill_gold_rgba);

        let pill_silver_rgba = rasterize_gloss_pill(
            256,
            96,
            [0.95, 0.97, 0.99],
            [0.87, 0.90, 0.94],
            [0.79, 0.84, 0.89],
            [0.28, 0.35, 0.44],
        );
        let pill_silver =
            ov.register_rgba_texture_no_mip(dev, q, "__hd_pill_silver__", 256, 96, &pill_silver_rgba);

        let pill_red_rgba = rasterize_gloss_pill(
            256,
            96,
            [0.82, 0.27, 0.27],
            [0.69, 0.18, 0.18],
            [0.54, 0.12, 0.12],
            [0.32, 0.08, 0.08],
        );
        let pill_red =
            ov.register_rgba_texture_no_mip(dev, q, "__hd_pill_red__", 256, 96, &pill_red_rgba);

        let pill_emerald_rgba = rasterize_gloss_pill(
            160,
            56,
            [0.20, 0.56, 0.40],
            [0.14, 0.44, 0.31],
            [0.10, 0.34, 0.24],
            [0.06, 0.22, 0.15],
        );
        let pill_emerald =
            ov.register_rgba_texture_no_mip(dev, q, "__hd_pill_emerald__", 160, 56, &pill_emerald_rgba);

        let pill_amber_tag_rgba = rasterize_gloss_pill(
            160,
            56,
            [0.83, 0.62, 0.14],
            [0.71, 0.49, 0.08],
            [0.56, 0.37, 0.04],
            [0.36, 0.24, 0.03],
        );
        let pill_amber_tag = ov.register_rgba_texture_no_mip(
            dev,
            q,
            "__hd_pill_amber_tag__",
            160,
            56,
            &pill_amber_tag_rgba,
        );

        let pill_glass_rgba = rasterize_glass_pill(224, 56);
        let pill_glass =
            ov.register_rgba_texture_no_mip(dev, q, "__hd_pill_glass__", 224, 56, &pill_glass_rgba);

        let panel_chrome_rgba = rasterize_chrome_panel(256, 256);
        let panel_chrome =
            ov.register_rgba_texture_no_mip(dev, q, "__hd_panel_chrome__", 256, 256, &panel_chrome_rgba);

        let panel_well_light_rgba = rasterize_flat_rounded_card(
            256,
            256,
            5.0,
            2.2,
            [0.92, 0.945, 0.97],
            [0.86, 0.895, 0.935],
            [0.34, 0.42, 0.52],
        );
        let panel_well_light = ov.register_rgba_texture_no_mip(
            dev,
            q,
            "__hd_panel_well_light__",
            256,
            256,
            &panel_well_light_rgba,
        );

        let slot_empty_rgba = rasterize_flat_rounded_card(
            256,
            128,
            4.0,
            1.8,
            [0.82, 0.86, 0.905],
            [0.78, 0.825, 0.878],
            [0.54, 0.62, 0.71],
        );
        let slot_empty =
            ov.register_rgba_texture_no_mip(dev, q, "__hd_slot_empty__", 256, 128, &slot_empty_rgba);

        let panel_sapphire_rgba = rasterize_flat_rounded_card(
            256,
            256,
            5.0,
            2.6,
            [0.165, 0.235, 0.330],
            [0.125, 0.180, 0.255],
            [0.20, 0.255, 0.333],
        );
        let panel_sapphire = ov.register_rgba_texture_no_mip(
            dev,
            q,
            "__hd_panel_sapphire__",
            256,
            256,
            &panel_sapphire_rgba,
        );

        let title_bar_rgba = rasterize_title_bar(512, 72);
        let title_bar =
            ov.register_rgba_texture_no_mip(dev, q, "__hd_title_bar__", 512, 72, &title_bar_rgba);

        let hero_showcase_rgba = rasterize_hero_showcase(344, 450);
        let hero_showcase = ov.register_rgba_texture(
            dev,
            q,
            "__hd_hero_showcase__",
            344,
            450,
            &hero_showcase_rgba,
        );

        let backdrop_sky_rgba = rasterize_backdrop_sky(640, 480);
        let backdrop_sky = ov.register_rgba_texture(
            dev,
            q,
            "__hd_backdrop_sky__",
            640,
            480,
            &backdrop_sky_rgba,
        );

        let taskbar_rgba = rasterize_taskbar_chrome(64, 64);
        let taskbar_chrome = ov.register_rgba_texture(
            dev,
            q,
            "__hd_taskbar_chrome__",
            64,
            64,
            &taskbar_rgba,
        );

        let rider_card_rgba = rasterize_rider_card(246, 450);
        let rider_card =
            ov.register_rgba_texture(dev, q, "__hd_rider_card__", 246, 450, &rider_card_rgba);

        let track_card_rgba = rasterize_track_card(598, 450);
        let track_card =
            ov.register_rgba_texture(dev, q, "__hd_track_card__", 598, 450, &track_card_rgba);

        let lobby_speed_rgba = rasterize_lobby_room_card(508, 156, false);
        let lobby_slot_speed = ov.register_rgba_texture(
            dev,
            q,
            "__hd_lobby_slot_speed__",
            508,
            156,
            &lobby_speed_rgba,
        );

        let lobby_item_rgba = rasterize_lobby_room_card(508, 156, true);
        let lobby_slot_item = ov.register_rgba_texture(
            dev,
            q,
            "__hd_lobby_slot_item__",
            508,
            156,
            &lobby_item_rgba,
        );

        let garage_card_rgba = rasterize_garage_card(408, 240, GarageCardVariant::Owned);
        let garage_card =
            ov.register_rgba_texture(dev, q, "__hd_garage_card__", 408, 240, &garage_card_rgba);

        let garage_active_rgba = rasterize_garage_card(408, 240, GarageCardVariant::Active);
        let garage_card_active = ov.register_rgba_texture(
            dev,
            q,
            "__hd_garage_card_active__",
            408,
            240,
            &garage_active_rgba,
        );

        let garage_locked_rgba = rasterize_garage_card(408, 240, GarageCardVariant::Locked);
        let garage_card_locked = ov.register_rgba_texture(
            dev,
            q,
            "__hd_garage_card_locked__",
            408,
            240,
            &garage_locked_rgba,
        );

        let pill_disabled_rgba = rasterize_gloss_pill(
            256,
            64,
            [0.64, 0.68, 0.74],
            [0.54, 0.58, 0.64],
            [0.46, 0.50, 0.56],
            [0.37, 0.41, 0.48],
        );
        let pill_disabled = ov.register_rgba_texture_no_mip(
            dev,
            q,
            "__hd_pill_disabled__",
            256,
            64,
            &pill_disabled_rgba,
        );

        let lock_dec = decode_image_bytes(KART_LOCK_BADGE_PNG, "__hd_kart_lock_badge__.png")
            .expect("embedded kart_lock_badge.png valid");
        let kart_lock_badge = ov.register_rgba_texture(
            dev,
            q,
            "__hd_kart_lock_badge__",
            lock_dec.width,
            lock_dec.height,
            &lock_dec.rgba8,
        );

        let buy_coin_dec = decode_image_bytes(KART_BUY_COIN_PNG, "__hd_kart_buy_coin__.png")
            .expect("embedded kart_buy_coin.png valid");
        let kart_buy_coin = ov.register_rgba_texture(
            dev,
            q,
            "__hd_kart_buy_coin__",
            buy_coin_dec.width,
            buy_coin_dec.height,
            &buy_coin_dec.rgba8,
        );

        let open_sil_rgba = rasterize_open_silhouette(160, 160);
        let open_silhouette = ov.register_rgba_texture(
            dev,
            q,
            "__hd_open_silhouette__",
            160,
            160,
            &open_sil_rgba,
        );

        let host_badge_rgba = rasterize_host_badge(128, 112);
        let host_badge =
            ov.register_rgba_texture(dev, q, "__hd_host_badge__", 128, 112, &host_badge_rgba);

        let ready_badge_rgba = rasterize_gloss_pill(
            256,
            64,
            [0.91, 0.76, 0.29],
            [0.83, 0.65, 0.19],
            [0.72, 0.54, 0.12],
            [0.48, 0.35, 0.07],
        );
        let ready_badge = ov.register_rgba_texture_no_mip(
            dev,
            q,
            "__hd_ready_badge__",
            256,
            64,
            &ready_badge_rgba,
        );

        let icon_start_rgba = rasterize_rail_start_icon(128);
        let icon_start =
            ov.register_rgba_texture(dev, q, "__hd_icon_start__", 128, 128, &icon_start_rgba);

        let icon_ready_rgba = rasterize_rail_ready_icon(128);
        let icon_ready =
            ov.register_rgba_texture(dev, q, "__hd_icon_ready__", 128, 128, &icon_ready_rgba);

        let icon_track_rgba = rasterize_rail_track_icon(128);
        let icon_track =
            ov.register_rgba_texture(dev, q, "__hd_icon_track__", 128, 128, &icon_track_rgba);

        let icon_kart_rgba = rasterize_rail_kart_icon(128);
        let icon_kart =
            ov.register_rgba_texture(dev, q, "__hd_icon_kart__", 128, 128, &icon_kart_rgba);

        let icon_char_rgba = rasterize_rail_char_icon(128);
        let icon_char =
            ov.register_rgba_texture(dev, q, "__hd_icon_char__", 128, 128, &icon_char_rgba);

        let icon_mode_rgba = rasterize_rail_mode_icon(128);
        let icon_mode =
            ov.register_rgba_texture(dev, q, "__hd_icon_mode__", 128, 128, &icon_mode_rgba);

        let icon_back_rgba = rasterize_rail_back_icon(128);
        let icon_back =
            ov.register_rgba_texture(dev, q, "__hd_icon_back__", 128, 128, &icon_back_rgba);

        let spk_rgba = rasterize_speaker_icon(128, false);
        let icon_speaker =
            ov.register_rgba_texture(dev, q, "__hd_icon_speaker__", 128, 128, &spk_rgba);

        let spk_muted_rgba = rasterize_speaker_icon(128, true);
        let icon_speaker_muted = ov.register_rgba_texture(
            dev,
            q,
            "__hd_icon_speaker_muted__",
            128,
            128,
            &spk_muted_rgba,
        );

        let settings_rgba = rasterize_settings_gear_icon(128);
        let icon_settings =
            ov.register_rgba_texture(dev, q, "__hd_icon_settings__", 128, 128, &settings_rgba);

        let retry_rgba = rasterize_retry_icon(128);
        let icon_retry =
            ov.register_rgba_texture(dev, q, "__hd_icon_retry__", 128, 128, &retry_rgba);

        let return_room_rgba = rasterize_return_room_icon(128);
        let icon_return_room = ov.register_rgba_texture(
            dev,
            q,
            "__hd_icon_return_room__",
            128,
            128,
            &return_room_rgba,
        );

        let coin_rgba = rasterize_coin_icon(64);
        let icon_coin =
            ov.register_rgba_texture(dev, q, "__hd_icon_coin__", 64, 64, &coin_rgba);

        let key_rgba = rasterize_key_icon(64);
        let icon_key =
            ov.register_rgba_texture(dev, q, "__hd_icon_key__", 64, 64, &key_rgba);

        let flag_rgba = rasterize_flag_icon(64);
        let icon_flag =
            ov.register_rgba_texture(dev, q, "__hd_icon_flag__", 64, 64, &flag_rgba);

        let timer_rgba = rasterize_timer_icon(64);
        let icon_timer =
            ov.register_rgba_texture(dev, q, "__hd_icon_timer__", 64, 64, &timer_rgba);

        let refresh_rgba = rasterize_refresh_icon(64);
        let icon_refresh =
            ov.register_rgba_texture(dev, q, "__hd_icon_refresh__", 64, 64, &refresh_rgba);

        let crown_rgba = rasterize_crown_icon(64);
        let icon_crown =
            ov.register_rgba_texture(dev, q, "__hd_icon_crown__", 64, 64, &crown_rgba);

        let tacho_fx_rgba = rasterize_tacho_fx_atlas();
        let tacho_fx = ov.register_rgba_texture(
            dev,
            q,
            "__hd_tacho_fx__",
            TACHO_FX_W,
            TACHO_FX_H,
            &tacho_fx_rgba,
        );

        Self {
            font,
            ui_font,
            ui_font_clean,
            ui_font_cjk,
            ui_font_cjk_clean,
            pill_blue,
            pill_cyan,
            pill_gold,
            pill_silver,
            pill_red,
            pill_emerald,
            pill_amber_tag,
            pill_glass,
            panel_chrome,
            panel_well_light,
            slot_empty,
            panel_sapphire,
            title_bar,
            hero_showcase,
            backdrop_sky,
            taskbar_chrome,
            rider_card,
            track_card,
            lobby_slot_speed,
            lobby_slot_item,
            garage_card,
            garage_card_active,
            garage_card_locked,
            pill_disabled,
            kart_lock_badge,
            kart_buy_coin,
            open_silhouette,
            host_badge,
            ready_badge,
            icon_start,
            icon_ready,
            icon_track,
            icon_kart,
            icon_char,
            icon_mode,
            icon_back,
            icon_speaker,
            icon_speaker_muted,
            icon_settings,
            icon_retry,
            icon_return_room,
            icon_coin,
            icon_key,
            icon_flag,
            icon_timer,
            icon_refresh,
            icon_crown,
            tacho_fx,
        }
    }
}

// ---------------------------------------------------------------------------
// SDF math helpers
// ---------------------------------------------------------------------------

#[inline]
fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp01((x - edge0) / (edge1 - edge0));
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn dist_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-6)).clamp(0.0, 1.0);
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

/// Distance to an elliptical arc in normalized glyph coordinates `[0..1]`.
/// `a0` and `a1` are angles in degrees (`0 = right`, `90 = down`, `180 = left`, `270 = up`),
/// swept clockwise from `a0` to `a1` (`a1 > a0`).
#[inline]
fn dist_arc(px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32, a0_deg: f32, a1_deg: f32) -> f32 {
    // Approximate cleanly with 10 chord segments (at 64x64 this is sub-0.05px accurate and fast!).
    const STEPS: usize = 10;
    let a0 = a0_deg.to_radians();
    let a1 = a1_deg.to_radians();
    let mut best = f32::MAX;
    let mut prev_x = cx + rx * a0.cos();
    let mut prev_y = cy + ry * a0.sin();
    for i in 1..=STEPS {
        let t = i as f32 / STEPS as f32;
        let a = a0 + (a1 - a0) * t;
        let nx = cx + rx * a.cos();
        let ny = cy + ry * a.sin();
        let d = dist_segment(px, py, prev_x, prev_y, nx, ny);
        if d < best {
            best = d;
        }
        prev_x = nx;
        prev_y = ny;
    }
    best
}

#[inline]
fn blend_over(dst: &mut [f32; 4], src: [f32; 4]) {
    let sa = clamp01(src[3]);
    let da = clamp01(dst[3]);
    let out_a = sa + da * (1.0 - sa);
    if out_a > 1e-6 {
        dst[0] = (src[0] * sa + dst[0] * da * (1.0 - sa)) / out_a;
        dst[1] = (src[1] * sa + dst[1] * da * (1.0 - sa)) / out_a;
        dst[2] = (src[2] * sa + dst[2] * da * (1.0 - sa)) / out_a;
        dst[3] = out_a;
    }
}

#[inline]
fn write_px(buf: &mut [u8], w: u32, x: u32, y: u32, rgba: [f32; 4]) {
    let idx = ((y * w + x) * 4) as usize;
    buf[idx] = (clamp01(rgba[0]) * 255.0).round() as u8;
    buf[idx + 1] = (clamp01(rgba[1]) * 255.0).round() as u8;
    buf[idx + 2] = (clamp01(rgba[2]) * 255.0).round() as u8;
    buf[idx + 3] = (clamp01(rgba[3]) * 255.0).round() as u8;
}

// ---------------------------------------------------------------------------
// Crisp Bold Italic Racing Vector Font (`0-9`, `A-Z`, `:./-!+#()%,`, `stndrh`)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
const ATLAS_CHARS: [char; 64] = [
    // Row 0: digits & punctuation
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ':', '.', '/', '-', '!', '+',
    // Row 1: A..P
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P',
    // Row 2: Q..Z + symbols
    'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', ' ', '%', '#', '(', ')', ',',
    // Row 3: lowercase ordinal suffixes + extra UI symbols
    's', 't', 'n', 'd', 'r', 'h', '_', '?', '[', ']', '=', '<', '>', '*', '|', '@',
];

#[inline]
fn glyph_slot(ch: char) -> Option<usize> {
    match ch {
        '0'..='9' => Some((ch as u8 - b'0') as usize),
        ':' => Some(10),
        '.' => Some(11),
        '/' => Some(12),
        '-' => Some(13),
        '!' => Some(14),
        '+' => Some(15),
        'A'..='P' => Some(16 + (ch as u8 - b'A') as usize),
        'Q'..='Z' => Some(32 + (ch as u8 - b'Q') as usize),
        ' ' => Some(42),
        '%' => Some(43),
        '#' => Some(44),
        '(' => Some(45),
        ')' => Some(46),
        ',' => Some(47),
        's' => Some(48),
        't' => Some(49),
        'n' => Some(50),
        'd' => Some(51),
        'r' => Some(52),
        'h' => Some(53),
        '_' => Some(54),
        '?' => Some(55),
        '[' => Some(56),
        ']' => Some(57),
        '=' => Some(58),
        '<' => Some(59),
        '>' => Some(60),
        '*' => Some(61),
        '|' => Some(62),
        '@' => Some(63),
        'a'..='z' => glyph_slot(ch.to_ascii_uppercase()),
        _ => None,
    }
}

/// Proportional advance ratio relative to glyph height (tight arcade racing kerning).
#[inline]
fn glyph_advance_ratio(ch: char) -> f32 {
    match ch {
        ' ' => 0.34,
        ':' | '.' | '!' | ',' | '|' => 0.32,
        '1' | 'I' => 0.54,
        '/' | '-' | '(' | ')' | '[' | ']' => 0.46,
        'M' | 'W' | '@' => 0.78,
        's' | 't' | 'n' | 'd' | 'r' | 'h' => 0.48,
        _ => 0.64,
    }
}

/// Evaluates Euclidean distance from normalized glyph point `(x, y)` (inside `[0..1] x [0..1]`,
/// glyph body roughly `x in [0.22..0.78]`, `y in [0.16..0.84]`) to the skeleton of `ch`.
#[allow(dead_code)]
fn glyph_skeleton_dist(ch: char, x: f32, y: f32) -> f32 {
    let d = std::cell::Cell::new(f32::MAX);
    let seg = |ax: f32, ay: f32, bx: f32, by: f32| {
        d.set(d.get().min(dist_segment(x, y, ax, ay, bx, by)));
    };
    let arc = |cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32| {
        d.set(d.get().min(dist_arc(x, y, cx, cy, rx, ry, a0, a1)));
    };
    let dot = |cx: f32, cy: f32, r: f32| {
        let dx = x - cx;
        let dy = y - cy;
        d.set(d.get().min(((dx * dx + dy * dy).sqrt() - r).max(0.0)));
    };

    let l = 0.25f32;
    let r = 0.75f32;
    let m = 0.50f32;
    let t = 0.19f32;
    let b = 0.81f32;
    let mid = 0.50f32;

    match ch {
        '0' => {
            arc(m, 0.36, 0.24, 0.17, 180.0, 360.0);
            arc(m, 0.64, 0.24, 0.17, 0.0, 180.0);
            seg(0.26, 0.36, 0.26, 0.64);
            seg(0.74, 0.36, 0.74, 0.64);
        }
        '1' => {
            seg(0.36, 0.31, 0.54, t);
            seg(0.54, t, 0.54, b);
            seg(0.36, b, 0.70, b);
        }
        '2' => {
            arc(m, 0.34, 0.24, 0.15, 200.0, 385.0);
            seg(0.72, 0.40, 0.25, b);
            seg(0.25, b, 0.75, b);
        }
        '3' => {
            arc(m, 0.34, 0.23, 0.15, 205.0, 450.0);
            arc(m, 0.65, 0.24, 0.16, -90.0, 160.0);
        }
        '4' => {
            seg(0.64, b, 0.64, t);
            seg(0.64, t, 0.24, 0.62);
            seg(0.24, 0.62, 0.76, 0.62);
        }
        '5' => {
            seg(0.73, t, 0.29, t);
            seg(0.29, t, 0.27, 0.47);
            seg(0.27, 0.47, 0.52, 0.47);
            arc(0.51, 0.64, 0.24, 0.17, -90.0, 155.0);
        }
        '6' => {
            arc(0.52, 0.36, 0.24, 0.17, 180.0, 340.0);
            seg(0.28, 0.36, 0.28, 0.64);
            arc(0.51, 0.64, 0.23, 0.17, 0.0, 360.0);
        }
        '7' => {
            seg(0.25, t, 0.76, t);
            seg(0.76, t, 0.42, b);
        }
        '8' => {
            arc(m, 0.34, 0.21, 0.15, 0.0, 360.0);
            arc(m, 0.65, 0.24, 0.16, 0.0, 360.0);
        }
        '9' => {
            arc(0.49, 0.36, 0.23, 0.17, 0.0, 360.0);
            seg(0.72, 0.36, 0.72, 0.64);
            arc(0.48, 0.64, 0.24, 0.17, 0.0, 155.0);
        }
        ':' => {
            dot(m, 0.36, 0.025);
            dot(m, 0.68, 0.025);
        }
        '.' => {
            dot(m, 0.76, 0.03);
        }
        ',' => {
            dot(m, 0.74, 0.025);
            seg(m + 0.01, 0.75, m - 0.06, 0.86);
        }
        '/' => {
            seg(0.68, t, 0.32, b);
        }
        '-' => {
            seg(0.30, mid, 0.70, mid);
        }
        '!' => {
            seg(m, t, m, 0.58);
            dot(m, 0.77, 0.028);
        }
        '+' => {
            seg(0.28, mid, 0.72, mid);
            seg(m, 0.30, m, 0.70);
        }
        '#' => {
            seg(0.38, t, 0.34, b);
            seg(0.66, t, 0.62, b);
            seg(0.24, 0.39, 0.76, 0.39);
            seg(0.22, 0.61, 0.74, 0.61);
        }
        '%' => {
            seg(0.70, t, 0.30, b);
            arc(0.34, 0.31, 0.09, 0.09, 0.0, 360.0);
            arc(0.66, 0.69, 0.09, 0.09, 0.0, 360.0);
        }
        '(' => {
            arc(0.66, mid, 0.24, 0.34, 125.0, 235.0);
        }
        ')' => {
            arc(0.34, mid, 0.24, 0.34, -55.0, 55.0);
        }
        'A' => {
            seg(0.23, b, m, t);
            seg(m, t, 0.77, b);
            seg(0.33, 0.60, 0.67, 0.60);
        }
        'B' => {
            seg(l, t, l, b);
            seg(l, t, 0.56, t);
            seg(l, mid, 0.58, mid);
            seg(l, b, 0.58, b);
            arc(0.56, 0.345, 0.16, 0.155, -90.0, 90.0);
            arc(0.58, 0.655, 0.17, 0.155, -90.0, 90.0);
        }
        'C' => {
            arc(0.54, mid, 0.28, 0.31, 50.0, 310.0);
        }
        'D' => {
            seg(l, t, l, b);
            seg(l, t, 0.48, t);
            seg(l, b, 0.48, b);
            arc(0.48, mid, 0.27, 0.31, -90.0, 90.0);
        }
        'E' => {
            seg(l, t, l, b);
            seg(l, t, r, t);
            seg(l, mid, 0.68, mid);
            seg(l, b, r, b);
        }
        'F' => {
            seg(l, t, l, b);
            seg(l, t, r, t);
            seg(l, mid, 0.66, mid);
        }
        'G' => {
            arc(0.52, mid, 0.26, 0.31, 35.0, 325.0);
            seg(0.74, 0.54, 0.74, 0.72);
            seg(0.54, 0.54, 0.74, 0.54);
        }
        'H' => {
            seg(l, t, l, b);
            seg(r, t, r, b);
            seg(l, mid, r, mid);
        }
        'I' => {
            seg(m, t, m, b);
            seg(0.36, t, 0.64, t);
            seg(0.36, b, 0.64, b);
        }
        'J' => {
            seg(0.68, t, 0.68, 0.63);
            arc(0.47, 0.63, 0.21, 0.18, 0.0, 175.0);
        }
        'K' => {
            seg(l, t, l, b);
            seg(r, t, l + 0.02, 0.53);
            seg(0.40, 0.45, r, b);
        }
        'L' => {
            seg(0.28, t, 0.28, b);
            seg(0.28, b, 0.75, b);
        }
        'M' => {
            seg(0.20, b, 0.20, t);
            seg(0.20, t, m, 0.58);
            seg(m, 0.58, 0.80, t);
            seg(0.80, t, 0.80, b);
        }
        'N' => {
            seg(l, b, l, t);
            seg(l, t, r, b);
            seg(r, b, r, t);
        }
        'O' => {
            arc(m, mid, 0.26, 0.31, 0.0, 360.0);
        }
        'P' => {
            seg(l, t, l, b);
            seg(l, t, 0.55, t);
            seg(l, 0.53, 0.55, 0.53);
            arc(0.55, 0.36, 0.19, 0.17, -90.0, 90.0);
        }
        'Q' => {
            arc(m, mid, 0.26, 0.31, 0.0, 360.0);
            seg(0.56, 0.64, 0.78, 0.84);
        }
        'R' => {
            seg(l, t, l, b);
            seg(l, t, 0.55, t);
            seg(l, 0.52, 0.55, 0.52);
            arc(0.55, 0.355, 0.19, 0.165, -90.0, 90.0);
            seg(0.54, 0.52, 0.75, b);
        }
        'S' => {
            arc(m, 0.345, 0.23, 0.155, 110.0, 345.0);
            arc(m, 0.655, 0.24, 0.155, -75.0, 165.0);
        }
        'T' => {
            seg(0.22, t, 0.78, t);
            seg(m, t, m, b);
        }
        'U' => {
            seg(l, t, l, 0.62);
            seg(r, t, r, 0.62);
            arc(m, 0.62, 0.25, 0.19, 0.0, 180.0);
        }
        'V' => {
            seg(0.23, t, m, b);
            seg(m, b, 0.77, t);
        }
        'W' => {
            seg(0.18, t, 0.34, b);
            seg(0.34, b, m, 0.42);
            seg(m, 0.42, 0.66, b);
            seg(0.66, b, 0.82, t);
        }
        'X' => {
            seg(l, t, r, b);
            seg(r, t, l, b);
        }
        'Y' => {
            seg(0.23, t, m, 0.50);
            seg(0.77, t, m, 0.50);
            seg(m, 0.50, m, b);
        }
        'Z' => {
            seg(l, t, r, t);
            seg(r, t, l, b);
            seg(l, b, r, b);
        }
        // Compact racing lowercase ordinal glyphs (`st`, `nd`, `rd`, `th`)
        's' => {
            arc(m, 0.44, 0.19, 0.11, 105.0, 345.0);
            arc(m, 0.68, 0.20, 0.12, -80.0, 165.0);
        }
        't' => {
            seg(m, 0.24, m, 0.74);
            arc(0.60, 0.74, 0.10, 0.07, 90.0, 180.0);
            seg(0.32, 0.40, 0.68, 0.40);
        }
        'n' => {
            seg(0.30, 0.38, 0.30, b);
            arc(0.50, 0.52, 0.20, 0.14, 180.0, 360.0);
            seg(0.70, 0.52, 0.70, b);
        }
        'd' => {
            seg(0.70, t, 0.70, b);
            arc(0.49, 0.61, 0.21, 0.19, 0.0, 360.0);
        }
        'r' => {
            seg(0.34, 0.38, 0.34, b);
            arc(0.54, 0.50, 0.20, 0.13, 180.0, 330.0);
        }
        'h' => {
            seg(0.30, t, 0.30, b);
            arc(0.50, 0.53, 0.20, 0.14, 180.0, 360.0);
            seg(0.70, 0.53, 0.70, b);
        }
        '_' => {
            seg(l, b, r, b);
        }
        '?' => {
            arc(m, 0.34, 0.22, 0.15, 195.0, 400.0);
            seg(0.64, 0.46, m, 0.58);
            seg(m, 0.58, m, 0.64);
            dot(m, 0.78, 0.035);
        }
        '[' => {
            seg(0.38, t, 0.38, b);
            seg(0.38, t, 0.62, t);
            seg(0.38, b, 0.62, b);
        }
        ']' => {
            seg(0.62, t, 0.62, b);
            seg(0.38, t, 0.62, t);
            seg(0.38, b, 0.62, b);
        }
        '=' => {
            seg(l, 0.40, r, 0.40);
            seg(l, 0.60, r, 0.60);
        }
        '<' => {
            seg(0.68, 0.26, 0.30, mid);
            seg(0.30, mid, 0.68, 0.74);
        }
        '>' => {
            seg(0.32, 0.26, 0.70, mid);
            seg(0.70, mid, 0.32, 0.74);
        }
        '*' => {
            seg(m, 0.26, m, 0.74);
            seg(0.28, 0.38, 0.72, 0.62);
            seg(0.72, 0.38, 0.28, 0.62);
        }
        '|' => {
            seg(m, t, m, b);
        }
        '@' => {
            arc(m, mid, 0.26, 0.28, 45.0, 360.0);
            arc(m, mid, 0.12, 0.12, 0.0, 360.0);
            seg(0.62, 0.42, 0.64, 0.62);
        }
        _ => {}
    }
    d.get()
}

#[allow(dead_code)]
fn rasterize_font_atlas(slant: f32, stroke_r: f32, outline_r: f32, with_outline: bool) -> Vec<u8> {
    let mut buf = vec![0u8; (FONT_W * FONT_H * 4) as usize];
    let aa = 1.15 / CELL_SZ as f32;

    for (slot, &ch) in ATLAS_CHARS.iter().enumerate() {
        if ch == ' ' {
            continue;
        }
        let col = (slot as u32) % FONT_COLS;
        let row = (slot as u32) / FONT_COLS;
        let ox = col * CELL_SZ;
        let oy = row * CELL_SZ;

        for py in 0..CELL_SZ {
            let v = (py as f32 + 0.5) / CELL_SZ as f32;
            for px in 0..CELL_SZ {
                let u = (px as f32 + 0.5) / CELL_SZ as f32;
                let gx = u + (v - 0.5) * slant;
                let gy = v;

                let d = glyph_skeleton_dist(ch, gx, gy);
                let fill_a = 1.0 - smoothstep(stroke_r - aa, stroke_r + aa, d);

                let mut out = [0.0f32; 4];
                if with_outline {
                    let sx = gx - 0.045;
                    let sy = gy - 0.055;
                    let ds = glyph_skeleton_dist(ch, sx, sy);
                    let shadow_a = (1.0 - smoothstep(outline_r - 0.02, outline_r + 0.055, ds)) * 0.52;
                    let outline_a = 1.0 - smoothstep(outline_r - aa, outline_r + aa, d);
                    if shadow_a < 0.002 && outline_a < 0.002 && fill_a < 0.002 {
                        continue;
                    }
                    if shadow_a > 0.002 {
                        blend_over(&mut out, [0.01, 0.02, 0.06, shadow_a]);
                    }
                    if outline_a > 0.002 {
                        blend_over(&mut out, [0.03, 0.05, 0.11, outline_a * 0.96]);
                    }
                    if fill_a > 0.002 {
                        let gloss = lerp(1.0, 0.86, smoothstep(0.22, 0.78, v));
                        let inner_rim = 1.0 - smoothstep(stroke_r * 0.55, stroke_r, d);
                        let lum = (gloss + inner_rim * 0.07).min(1.0);
                        blend_over(&mut out, [lum, lum, lum, fill_a]);
                    }
                } else {
                    if fill_a < 0.002 {
                        continue;
                    }
                    out = [1.0, 1.0, 1.0, fill_a];
                }
                write_px(&mut buf, FONT_W, ox + px, oy + py, out);
            }
        }
    }
    buf
}

// ---------------------------------------------------------------------------
// Zero-fringe Retina Font Atlas Conditioning (Nexon Kart Gothic 2048x768)
// ---------------------------------------------------------------------------

/// Sets every texel of `kart_ui_clean.png` to pure white `(255, 255, 255)` so bilinear &
/// trilinear mipmap taps never bleed dark halos around edges, with a subtle optical weight
/// reinforcement (`powf(0.84)`) so thin stems stay sturdy at both 1x and 2x/3x Retina DPR.
fn prepare_clean_ui_font(rgba: &mut [u8]) {
    let mut lut = [0u8; 256];
    for (i, out) in lut.iter_mut().enumerate() {
        let a = i as f32 / 255.0;
        *out = (a.powf(0.84) * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    for px in rgba.chunks_exact_mut(4) {
        px[0] = 255;
        px[1] = 255;
        px[2] = 255;
        px[3] = lut[px[3] as usize];
    }
}

/// Removes any high-chroma cyan/blue un-premultiplication edge fringes from `kart_race_banner.png`
/// while preserving its crisp bold italic fill and deep navy outline.
fn clean_banner_font_fringes(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3];
        if a == 0 {
            px[0] = 12;
            px[1] = 22;
            px[2] = 44;
            continue;
        }
        let r = px[0] as i32;
        let g = px[1] as i32;
        let b = px[2] as i32;
        let chroma = r.max(g).max(b) - r.min(g).min(b);
        if a < 195 && chroma > 38 {
            // Pull saturated edge fringes to clean cool-navy matching the banner outline
            let lum = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
            let t = smoothstep(0.15, 0.72, lum);
            px[0] = (lerp(12.0, 235.0, t)).round().clamp(0.0, 255.0) as u8;
            px[1] = (lerp(22.0, 240.0, t)).round().clamp(0.0, 255.0) as u8;
            px[2] = (lerp(46.0, 248.0, t)).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Synthesizes a pristine, zero-fringe outlined + drop-shadowed UI font atlas (`2048x768`)
/// directly from `kart_ui_clean.png`'s monochrome Nexon Kart Gothic alpha mask.
/// Every 128x128 cell stays strictly inside `2..126` so 5-level trilinear mipmaps never bleed.
fn synthesize_outlined_ui_font(clean_rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    // Pre-fill transparent RGB with outline navy so edge bilinear taps never bleed black/cyan
    for px in out.chunks_exact_mut(4) {
        px[0] = 10;
        px[1] = 18;
        px[2] = 36;
        px[3] = 0;
    }

    // Circular 4px outline kernel `(dx, dy, weight)` for crisp smooth dark-navy halo
    let mut ring_offsets: Vec<(i32, i32, f32)> = Vec::new();
    let outline_r = 4.2f32;
    for dy in -5..=5 {
        for dx in -5..=5 {
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            if d <= outline_r + 1.0 {
                let wt = 1.0 - smoothstep(outline_r - 0.85, outline_r + 0.85, d);
                if wt > 0.01 {
                    ring_offsets.push((dx, dy, wt));
                }
            }
        }
    }

    // Soft drop shadow shifted (+2.5, +4.0) with 3x3 weighted kernel
    const SHADOW_KERNEL: [(i32, i32, f32); 9] = [
        (-2, -3, 0.09),
        (-3, -3, 0.13),
        (-4, -3, 0.09),
        (-2, -4, 0.13),
        (-3, -4, 0.22),
        (-4, -4, 0.13),
        (-2, -5, 0.07),
        (-3, -5, 0.09),
        (-4, -5, 0.05),
    ];

    let cols = w / UI_CELL_SZ;
    let rows = h / UI_CELL_SZ;
    let mut alpha_cell = [0.0f32; (UI_CELL_SZ * UI_CELL_SZ) as usize];

    for cy in 0..rows {
        for cx in 0..cols {
            let ox = cx * UI_CELL_SZ;
            let oy = cy * UI_CELL_SZ;
            let mut min_x = UI_CELL_SZ as i32;
            let mut max_x = -1i32;
            let mut min_y = UI_CELL_SZ as i32;
            let mut max_y = -1i32;

            for ly in 0..UI_CELL_SZ {
                let row_off = ((oy + ly) * w + ox) as usize;
                let cell_off = (ly * UI_CELL_SZ) as usize;
                for lx in 0..UI_CELL_SZ {
                    let a = clean_rgba[(row_off + lx as usize) * 4 + 3] as f32 / 255.0;
                    alpha_cell[cell_off + lx as usize] = a;
                    if a > 0.01 {
                        min_x = min_x.min(lx as i32);
                        max_x = max_x.max(lx as i32);
                        min_y = min_y.min(ly as i32);
                        max_y = max_y.max(ly as i32);
                    }
                }
            }
            if max_x < min_x {
                continue;
            }
            let x0 = (min_x - 6).max(2) as u32;
            let x1 = (max_x + 8).min(UI_CELL_SZ as i32 - 3) as u32;
            let y0 = (min_y - 6).max(2) as u32;
            let y1 = (max_y + 9).min(UI_CELL_SZ as i32 - 3) as u32;

            for ly in y0..=y1 {
                for lx in x0..=x1 {
                    let raw_fill = alpha_cell[(ly * UI_CELL_SZ + lx) as usize];
                    let fill_a = raw_fill.powf(0.84);

                    // Crisp dark-navy outline dilation
                    let mut out_a = 0.0f32;
                    for &(dx, dy, wt) in &ring_offsets {
                        let sx = lx as i32 + dx;
                        let sy = ly as i32 + dy;
                        if (0..UI_CELL_SZ as i32).contains(&sx)
                            && (0..UI_CELL_SZ as i32).contains(&sy)
                        {
                            let s = alpha_cell[(sy as u32 * UI_CELL_SZ + sx as u32) as usize] * wt;
                            if s > out_a {
                                out_a = s;
                            }
                        }
                    }

                    // Soft offset drop shadow
                    let mut shad_a = 0.0f32;
                    for &(dx, dy, wt) in &SHADOW_KERNEL {
                        let sx = lx as i32 + dx;
                        let sy = ly as i32 + dy;
                        if (0..UI_CELL_SZ as i32).contains(&sx)
                            && (0..UI_CELL_SZ as i32).contains(&sy)
                        {
                            shad_a +=
                                alpha_cell[(sy as u32 * UI_CELL_SZ + sx as u32) as usize] * wt;
                        }
                    }

                    let mut px = [0.0f32; 4];
                    if shad_a > 0.004 {
                        blend_over(&mut px, [0.02, 0.04, 0.10, (shad_a * 0.62).min(0.62)]);
                    }
                    if out_a > 0.004 {
                        blend_over(&mut px, [0.04, 0.08, 0.18, (out_a * 0.90).min(0.90)]);
                    }
                    if fill_a > 0.004 {
                        blend_over(&mut px, [1.0, 1.0, 1.0, fill_a]);
                    }
                    if px[3] > 0.003 {
                        write_px(&mut out, w, ox + lx, oy + ly, px);
                    }
                }
            }
        }
    }
    out
}

/// Synthesizes a crisp dark-slate outlined + soft-shadowed Retina CJK UI atlas (`48x48` cells)
/// directly from `kart_ui_cjk_clean.png` so white/gold Simplified Chinese text stays 100% legible
/// on steel-navy headers and motorsport-gold buttons.
fn synthesize_outlined_cjk_font(clean_rgba: &[u8], w: u32, h: u32, cell_sz: u32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    for px in out.chunks_exact_mut(4) {
        px[0] = 15;
        px[1] = 23;
        px[2] = 42;
        px[3] = 0;
    }
    let mut ring_offsets: Vec<(i32, i32, f32)> = Vec::new();
    let outline_r = 2.0f32;
    for dy in -3..=3 {
        for dx in -3..=3 {
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            if d <= outline_r + 0.85 {
                let wt = 1.0 - smoothstep(outline_r - 0.7, outline_r + 0.7, d);
                if wt > 0.01 {
                    ring_offsets.push((dx, dy, wt));
                }
            }
        }
    }
    let cols = w / cell_sz;
    let rows = h / cell_sz;
    let cell_n = (cell_sz * cell_sz) as usize;
    let mut alpha_cell = vec![0.0f32; cell_n];

    for cy in 0..rows {
        for cx in 0..cols {
            let ox = cx * cell_sz;
            let oy = cy * cell_sz;
            let mut min_x = cell_sz as i32;
            let mut max_x = -1i32;
            let mut min_y = cell_sz as i32;
            let mut max_y = -1i32;
            for ly in 0..cell_sz {
                let row_off = ((oy + ly) * w + ox) as usize;
                let cell_off = (ly * cell_sz) as usize;
                for lx in 0..cell_sz {
                    let a = clean_rgba[(row_off + lx as usize) * 4 + 3] as f32 / 255.0;
                    alpha_cell[cell_off + lx as usize] = a;
                    if a > 0.01 {
                        min_x = min_x.min(lx as i32);
                        max_x = max_x.max(lx as i32);
                        min_y = min_y.min(ly as i32);
                        max_y = max_y.max(ly as i32);
                    }
                }
            }
            if max_x < min_x {
                continue;
            }
            let x0 = (min_x - 3).max(1) as u32;
            let x1 = (max_x + 4).min(cell_sz as i32 - 2) as u32;
            let y0 = (min_y - 3).max(1) as u32;
            let y1 = (max_y + 4).min(cell_sz as i32 - 2) as u32;
            for ly in y0..=y1 {
                for lx in x0..=x1 {
                    let fill_a = alpha_cell[(ly * cell_sz + lx) as usize].powf(0.86);
                    let mut out_a = 0.0f32;
                    for &(dx, dy, wt) in &ring_offsets {
                        let sx = lx as i32 + dx;
                        let sy = ly as i32 + dy;
                        if (0..cell_sz as i32).contains(&sx) && (0..cell_sz as i32).contains(&sy) {
                            let s = alpha_cell[(sy as u32 * cell_sz + sx as u32) as usize] * wt;
                            if s > out_a {
                                out_a = s;
                            }
                        }
                    }
                    let sx = (lx as i32 - 1).clamp(0, cell_sz as i32 - 1) as u32;
                    let sy = (ly as i32 - 2).clamp(0, cell_sz as i32 - 1) as u32;
                    let shad_a = alpha_cell[(sy * cell_sz + sx) as usize] * 0.45;
                    let mut px = [0.0f32; 4];
                    if shad_a > 0.004 {
                        blend_over(&mut px, [0.02, 0.05, 0.12, shad_a]);
                    }
                    if out_a > 0.004 {
                        blend_over(&mut px, [0.06, 0.10, 0.18, (out_a * 0.88).min(0.88)]);
                    }
                    if fill_a > 0.004 {
                        blend_over(&mut px, [1.0, 1.0, 1.0, fill_a]);
                    }
                    if px[3] > 0.003 {
                        write_px(&mut out, w, ox + lx, oy + ly, px);
                    }
                }
            }
        }
    }
    out
}

#[inline]
fn sd_rounded_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = px.abs() - (hx - r);
    let qy = py.abs() - (hy - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// Vector-crisp SDF glossy KartRider pill button with refined Sapphire-Mist candy-glass sheen
/// (keeps upper glass highlight crisp at the top edge so centered button labels stay 100% legible).
fn rasterize_gloss_pill(
    w: u32,
    h: u32,
    top_rgb: [f32; 3],
    mid_rgb: [f32; 3],
    bot_rgb: [f32; 3],
    border_rgb: [f32; 3],
) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.5;
    let hy = fh * 0.5 - 3.0;
    let r = 7.0f32;
    let border_w = 2.4f32;

    for y in 0..h {
        let py = y as f32 + 0.5 - fh * 0.5;
        let v = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let px = x as f32 + 0.5 - fw * 0.5;
            let d = sd_rounded_box(px, py + 0.6, hx, hy, r);
            // Soft bottom drop shadow beneath the pill
            let d_sh = sd_rounded_box(px, py - 2.2, hx - 0.5, hy - 0.5, r);
            let sh_a = (1.0 - smoothstep(-1.0, 4.0, d_sh)) * 0.24;
            let outer_a = 1.0 - smoothstep(-0.75, 0.85, d);
            if outer_a < 0.002 && sh_a < 0.002 {
                continue;
            }
            let mut out = [0.0f32; 4];
            if sh_a > 0.002 {
                blend_over(&mut out, [0.04, 0.10, 0.24, sh_a]);
            }
            if outer_a > 0.002 {
                let inner_a = 1.0 - smoothstep(-border_w - 0.75, -border_w + 0.75, d);
                // Smooth 3-stop luminous candy-glass gradient
                let base = if v < 0.48 {
                    let t = smoothstep(0.04, 0.48, v);
                    [
                        lerp(top_rgb[0], mid_rgb[0], t),
                        lerp(top_rgb[1], mid_rgb[1], t),
                        lerp(top_rgb[2], mid_rgb[2], t),
                    ]
                } else {
                    let t = smoothstep(0.48, 0.96, v);
                    [
                        lerp(mid_rgb[0], bot_rgb[0], t),
                        lerp(mid_rgb[1], bot_rgb[1], t),
                        lerp(mid_rgb[2], bot_rgb[2], t),
                    ]
                };
                // Crisp top-edge specular hairline (strictly above center text so white labels stay 100% razor-sharp!)
                let gloss_band = (1.0 - smoothstep(0.11, 0.23, v)) * smoothstep(0.04, 0.09, v);
                let top_rim = (1.0 - smoothstep(-border_w - 3.0, -border_w, d))
                    * (1.0 - smoothstep(-border_w, -border_w + 1.0, d))
                    * (1.0 - smoothstep(0.16, 0.42, v));
                let bot_bounce =
                    smoothstep(0.80, 0.92, v) * (1.0 - smoothstep(0.92, 0.97, v)) * 0.10;
                let spec = (gloss_band * 0.15 + top_rim * 0.26 + bot_bounce).min(0.32);
                let fill = [
                    lerp(base[0], 1.0, spec),
                    lerp(base[1], 1.0, spec),
                    lerp(base[2], 1.0, spec),
                ];
                let rgb = [
                    lerp(border_rgb[0], fill[0], inner_a),
                    lerp(border_rgb[1], fill[1], inner_a),
                    lerp(border_rgb[2], fill[2], inner_a),
                ];
                blend_over(&mut out, [rgb[0], rgb[1], rgb[2], outer_a]);
            }
            write_px(&mut buf, w, x, y, out);
        }
    }
    buf
}

/// Crisp translucent steel-slate glass chip for `LUCCI` and `RP` header badges.
fn rasterize_glass_pill(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;
    let r = 5.0f32;
    let border_w = 1.8f32;

    for y in 0..h {
        let py = y as f32 + 0.5 - fh * 0.5;
        let v = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let px = x as f32 + 0.5 - fw * 0.5;
            let d = sd_rounded_box(px, py, hx, hy, r);
            let outer_a = 1.0 - smoothstep(-0.75, 0.85, d);
            if outer_a < 0.002 {
                continue;
            }
            let inner_a = 1.0 - smoothstep(-border_w - 0.7, -border_w + 0.7, d);
            let fill_rgb = [
                lerp(0.14, 0.09, v),
                lerp(0.21, 0.14, v),
                lerp(0.31, 0.22, v),
            ];
            let gloss = (1.0 - smoothstep(0.08, 0.35, v)) * 0.08;
            let rim_rgb = [
                lerp(0.56, 0.36, v),
                lerp(0.67, 0.46, v),
                lerp(0.80, 0.58, v),
            ];
            let rgb = [
                lerp(rim_rgb[0], clamp01(fill_rgb[0] + gloss), inner_a),
                lerp(rim_rgb[1], clamp01(fill_rgb[1] + gloss), inner_a),
                lerp(rim_rgb[2], clamp01(fill_rgb[2] + gloss), inner_a),
            ];
            let alpha = outer_a * lerp(0.92, 0.84, inner_a);
            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], alpha]);
        }
    }
    buf
}

/// Login-style Architectural Steel-Navy header bar (`#223042 -> #2b3d54 -> #3a5578`)
/// with subtle fading right-side checkered flag strip matching `.login-box-header`!
fn rasterize_title_bar(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;
    let r = 4.0f32;
    let border_w = 2.0f32;

    for y in 0..h {
        let py = y as f32 + 0.5 - fh * 0.5;
        let v = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let px = x as f32 + 0.5 - fw * 0.5;
            let u = (x as f32 + 0.5) / fw;
            let d = sd_rounded_box(px, py, hx, hy, r);
            let outer_a = 1.0 - smoothstep(-0.75, 0.85, d);
            if outer_a < 0.002 {
                continue;
            }
            let inner_a = 1.0 - smoothstep(-border_w - 0.7, -border_w + 0.7, d);
            // Horizontal steel-navy gradient matching `.login-box-header` (`#223042 -> #2b3d54 -> #3a5578`)
            let mut base = if u < 0.65 {
                let t = u / 0.65;
                [
                    lerp(0.133, 0.169, t),
                    lerp(0.188, 0.239, t),
                    lerp(0.259, 0.329, t),
                ]
            } else {
                let t = (u - 0.65) / 0.35;
                [
                    lerp(0.169, 0.227, t),
                    lerp(0.239, 0.333, t),
                    lerp(0.329, 0.471, t),
                ]
            };
            // Subtle fading checkered flag pattern on right 46% (identical motif to Login Box & Loading Dock!)
            if u > 0.54 {
                let fade = smoothstep(0.54, 0.98, u) * 0.32;
                let cell = 14.0f32;
                let gx = (x as f32 / cell).floor() as i32;
                let gy = (y as f32 / cell).floor() as i32;
                let light = ((gx + gy) & 1) == 0;
                let chk = if light {
                    [0.886, 0.910, 0.941]
                } else {
                    [0.322, 0.510, 0.722]
                };
                base[0] = lerp(base[0], chk[0], fade);
                base[1] = lerp(base[1], chk[1], fade);
                base[2] = lerp(base[2], chk[2], fade);
            }
            let top_sheen = (1.0 - smoothstep(0.04, 0.22, v)) * 0.08;
            let fill = [
                clamp01(lerp(base[0], 0.92, top_sheen)),
                clamp01(lerp(base[1], 0.95, top_sheen)),
                clamp01(lerp(base[2], 1.00, top_sheen)),
            ];
            let rgb = [
                lerp(0.278, fill[0], inner_a),
                lerp(0.333, fill[1], inner_a),
                lerp(0.412, fill[2], inner_a),
            ];
            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], outer_a]);
        }
    }
    buf
}

/// Clean SDF rounded flat surface card (used for cool-alabaster directory well, empty periwinkle
/// slots, and deep royal-sapphire feature bays).
fn rasterize_flat_rounded_card(
    w: u32,
    h: u32,
    r: f32,
    border_w: f32,
    top_rgb: [f32; 3],
    bot_rgb: [f32; 3],
    border_rgb: [f32; 3],
) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;

    for y in 0..h {
        let py = y as f32 + 0.5 - fh * 0.5;
        let v = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let px = x as f32 + 0.5 - fw * 0.5;
            let d = sd_rounded_box(px, py, hx, hy, r);
            let outer_a = 1.0 - smoothstep(-0.75, 0.85, d);
            if outer_a < 0.002 {
                continue;
            }
            let inner_a = 1.0 - smoothstep(-border_w - 0.7, -border_w + 0.7, d);
            let fill = [
                lerp(top_rgb[0], bot_rgb[0], v),
                lerp(top_rgb[1], bot_rgb[1], v),
                lerp(top_rgb[2], bot_rgb[2], v),
            ];
            let rgb = [
                lerp(border_rgb[0], fill[0], inner_a),
                lerp(border_rgb[1], fill[1], inner_a),
                lerp(border_rgb[2], fill[2], inner_a),
            ];
            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], outer_a]);
        }
    }
    buf
}

/// Architectural Steel-Framed Hero showcase bay with luminous KartRider sky-blue sunburst rings AND
/// a glowing cyan-white elliptical studio floor turntable ring right beneath the 3D kart!
fn rasterize_hero_showcase(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;
    let r = 6.0f32;
    let border_w = 3.0f32;

    for y in 0..h {
        let py = y as f32 + 0.5 - fh * 0.5;
        let ny = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let px = x as f32 + 0.5 - fw * 0.5;
            let nx = (x as f32 + 0.5) / fw;
            let d = sd_rounded_box(px, py, hx, hy, r);
            let outer_a = 1.0 - smoothstep(-0.75, 0.85, d);
            if outer_a < 0.002 {
                continue;
            }
            let inner_a = 1.0 - smoothstep(-border_w - 0.75, -border_w + 0.75, d);
            // Smooth luminous KartRider sky-blue / ice-white studio radial rings
            let dx = (nx - 0.50) * (fw / fh);
            let dy = ny - 0.44;
            let dist = (dx * dx + dy * dy).sqrt();
            let ring = 0.5 + 0.5 * (dist * 28.0).cos();
            let ring_s = smoothstep(0.24, 0.76, ring);
            let center_glow = (1.0 - smoothstep(0.0, 0.58, dist)) * 0.14;
            let mut sky_r = clamp01(lerp(0.38, 0.84, ring_s) + center_glow);
            let mut sky_g = clamp01(lerp(0.70, 0.95, ring_s) + center_glow * 0.9);
            let mut sky_b = clamp01(lerp(0.96, 1.00, ring_s) + center_glow * 0.4);

            // Studio floor steel-navy depth fade below the kart (`ny > 0.70`)
            let floor_t = smoothstep(0.68, 0.98, ny);
            sky_r = lerp(sky_r, 0.11, floor_t * 0.84);
            sky_g = lerp(sky_g, 0.20, floor_t * 0.80);
            sky_b = lerp(sky_b, 0.34, floor_t * 0.76);

            // Luminous glowing cyan-white elliptical turntable bay directly under Dao & Cotton7!
            let ex = (nx - 0.50) / 0.405;
            let ey = (ny - 0.845) / 0.092;
            let ed = (ex * ex + ey * ey).sqrt();
            // Soft cyan center pool inside the turntable disc
            let disc_pool = (1.0 - smoothstep(0.25, 0.92, ed)) * 0.26;
            sky_r = clamp01(lerp(sky_r, 0.62, disc_pool));
            sky_g = clamp01(lerp(sky_g, 0.92, disc_pool));
            sky_b = clamp01(lerp(sky_b, 1.00, disc_pool));
            // Outer luminous cyan halo around the ring (`ed ~ 1.0`)
            let halo_d = (ed - 0.98).abs();
            let halo_a = (1.0 - smoothstep(0.04, 0.24, halo_d)) * 0.65;
            sky_r = clamp01(lerp(sky_r, 0.34, halo_a));
            sky_g = clamp01(lerp(sky_g, 0.90, halo_a));
            sky_b = clamp01(lerp(sky_b, 1.00, halo_a));
            // Crisp pure-white neon turntable ring core
            let ring_core = 1.0 - smoothstep(0.025, 0.082, halo_d);
            sky_r = clamp01(lerp(sky_r, 0.97, ring_core * 0.96));
            sky_g = clamp01(lerp(sky_g, 0.99, ring_core * 0.96));
            sky_b = clamp01(lerp(sky_b, 1.00, ring_core * 0.96));
            // Delicate inner concentric cyan hairline
            let inner_d = (ed - 0.76).abs();
            let inner_ring = (1.0 - smoothstep(0.015, 0.045, inner_d)) * 0.32;
            sky_r = clamp01(lerp(sky_r, 0.85, inner_ring));
            sky_g = clamp01(lerp(sky_g, 0.98, inner_ring));
            sky_b = clamp01(lerp(sky_b, 1.00, inner_ring));

            // Crisp Login steel-slate frame (#334155) with subtle cool inner edge
            let rim = 1.0 - smoothstep(-0.75, 0.75, d + 1.6);
            let outer_rgb = [
                lerp(0.200, 0.580, rim),
                lerp(0.255, 0.675, rim),
                lerp(0.333, 0.785, rim),
            ];
            let rgb = [
                lerp(outer_rgb[0], sky_r, inner_a),
                lerp(outer_rgb[1], sky_g, inner_a),
                lerp(outer_rgb[2], sky_b, inner_a),
            ];
            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], outer_a]);
        }
    }
    buf
}

/// Vector-crisp Login-style brushed chrome dialog & main window shell (`#dce3ec -> #cbd5e1`, `#334155` border).
fn rasterize_chrome_panel(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;
    let r = 5.0f32;
    let border_w = 3.0f32;

    for y in 0..h {
        let py = y as f32 + 0.5 - fh * 0.5;
        let v = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let px = x as f32 + 0.5 - fw * 0.5;
            let d = sd_rounded_box(px, py, hx, hy, r);
            let outer_a = 1.0 - smoothstep(-0.75, 0.85, d);
            if outer_a < 0.002 {
                continue;
            }
            let inner_a = 1.0 - smoothstep(-border_w - 0.75, -border_w + 0.75, d);
            // Brushed Login Chrome gradient (#dce3ec -> #cbd5e1)
            let c_r = lerp(0.875, 0.805, v);
            let c_g = lerp(0.898, 0.838, v);
            let c_b = lerp(0.928, 0.882, v);
            let rgb = [
                lerp(0.200, c_r, inner_a),
                lerp(0.255, c_g, inner_a),
                lerp(0.333, c_b, inner_a),
            ];
            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], outer_a]);
        }
    }
    buf
}

/// Sunlit Boom Hill procedural summer sky, fluffy vector clouds, rolling emerald hills & track curb!
fn rasterize_backdrop_sky(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;

    // Fluffy vector cloud puffs `(cx, cy, rx, ry)`
    const CLOUDS: [(f32, f32, f32, f32); 11] = [
        (0.12, 0.14, 0.11, 0.048),
        (0.18, 0.12, 0.09, 0.052),
        (0.25, 0.15, 0.08, 0.040),
        (0.56, 0.09, 0.12, 0.046),
        (0.64, 0.08, 0.10, 0.054),
        (0.73, 0.11, 0.09, 0.042),
        (0.88, 0.16, 0.11, 0.048),
        (0.95, 0.14, 0.09, 0.045),
        (0.38, 0.22, 0.07, 0.030),
        (0.44, 0.21, 0.06, 0.034),
        (0.81, 0.24, 0.08, 0.032),
    ];

    for y in 0..h {
        let ny = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let nx = (x as f32 + 0.5) / fw;
            // Rich sunlit Boom Hill cerulean -> baby-blue -> horizon-mint sky gradient
            let t_sky = smoothstep(0.0, 0.72, ny);
            let mut rgb = [
                lerp(0.11, 0.72, t_sky),
                lerp(0.54, 0.91, t_sky),
                lerp(0.95, 1.00, t_sky),
            ];

            // Warm sunlit glow near upper-center-left
            let sdx = (nx - 0.34) * (fw / fh);
            let sdy = ny - 0.12;
            let sun_glow = (1.0 - smoothstep(0.0, 0.55, (sdx * sdx + sdy * sdy).sqrt())) * 0.22;
            rgb[0] = clamp01(rgb[0] + sun_glow * 0.95);
            rgb[1] = clamp01(rgb[1] + sun_glow * 0.92);
            rgb[2] = clamp01(rgb[2] + sun_glow * 0.65);

            // Soft anti-aliased cartoon white clouds
            let mut cloud_a = 0.0f32;
            for &(cx, cy, rx, ry) in &CLOUDS {
                let ex = (nx - cx) / rx;
                let ey = (ny - cy) / ry;
                let ed = (ex * ex + ey * ey).sqrt();
                let a = 1.0 - smoothstep(0.72, 1.05, ed);
                if a > cloud_a {
                    cloud_a = a;
                }
            }
            if cloud_a > 0.004 {
                let cloud_shade = lerp(1.0, 0.88, smoothstep(0.06, 0.26, ny));
                rgb[0] = lerp(rgb[0], cloud_shade * 0.98, cloud_a * 0.86);
                rgb[1] = lerp(rgb[1], cloud_shade * 0.99, cloud_a * 0.86);
                rgb[2] = lerp(rgb[2], 1.0, cloud_a * 0.86);
            }

            // Distant sunlit azure-green mountain ridge
            let ridge_y = 0.68 + 0.045 * (nx * 5.2 + 0.6).sin() + 0.025 * (nx * 11.4).cos();
            let ridge_a = smoothstep(ridge_y - 0.008, ridge_y + 0.008, ny);
            if ridge_a > 0.004 {
                let mt = clamp01((ny - ridge_y) / 0.25);
                let mr = lerp(0.32, 0.22, mt);
                let mg = lerp(0.72, 0.58, mt);
                let mb = lerp(0.68, 0.54, mt);
                rgb[0] = lerp(rgb[0], mr, ridge_a);
                rgb[1] = lerp(rgb[1], mg, ridge_a);
                rgb[2] = lerp(rgb[2], mb, ridge_a);
            }

            // Foreground rolling Boom Hill emerald grass slopes
            let hill_y = 0.77 + 0.038 * (nx * 4.4 - 0.9).cos() + 0.018 * (nx * 9.5).sin();
            let hill_a = smoothstep(hill_y - 0.006, hill_y + 0.006, ny);
            if hill_a > 0.004 {
                let gt = clamp01((ny - hill_y) / 0.22);
                let gr = lerp(0.34, 0.16, gt);
                let gg = lerp(0.80, 0.58, gt);
                let gb = lerp(0.28, 0.22, gt);
                rgb[0] = lerp(rgb[0], gr, hill_a);
                rgb[1] = lerp(rgb[1], gg, hill_a);
                rgb[2] = lerp(rgb[2], gb, hill_a);
            }

            // Iconic Boom Hill red & white racing curb band along the bottom road horizon
            if ny > 0.885 {
                let road_a = smoothstep(0.885, 0.892, ny);
                let is_curb = ny < 0.918;
                let (rr, rg, rb) = if is_curb {
                    let stripe = ((nx * 22.0).floor() as i32) & 1 == 0;
                    if stripe {
                        (0.92, 0.20, 0.22)
                    } else {
                        (0.97, 0.98, 1.00)
                    }
                } else {
                    let rt = clamp01((ny - 0.918) / 0.082);
                    (lerp(0.34, 0.22, rt), lerp(0.38, 0.26, rt), lerp(0.46, 0.34, rt))
                };
                rgb[0] = lerp(rgb[0], rr, road_a);
                rgb[1] = lerp(rgb[1], rg, road_a);
                rgb[2] = lerp(rgb[2], rb, road_a);
            }

            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], 1.0]);
        }
    }
    buf
}

/// Login-style brushed chrome bottom taskbar (`#dce3ec -> #cbd5e1` with crisp `#334155` border).
fn rasterize_taskbar_chrome(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fh = h as f32;
    for y in 0..h {
        let v = (y as f32 + 0.5) / fh;
        let rgb = if v < 0.055 {
            [0.200, 0.255, 0.333]
        } else if v < 0.115 {
            [0.955, 0.970, 0.990]
        } else if v < 0.94 {
            let t = smoothstep(0.115, 0.94, v);
            [
                lerp(0.875, 0.795, t),
                lerp(0.898, 0.835, t),
                lerp(0.928, 0.880, t),
            ]
        } else {
            [0.200, 0.255, 0.333]
        };
        for x in 0..w {
            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], 0.98]);
        }
    }
    buf
}

/// Login-style Architectural Waiting Room rider slot card (`123:225` aspect at 2x = `246x450`).
/// Crisp reduced-radius card (`r = 5px`) with steel-navy header strip, silver nameplate, and clean stage!
fn rasterize_rider_card(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.5;
    let hy = fh * 0.5 - 3.0;
    let r = 5.0f32;
    let border_w = 2.4f32;

    for y in 0..h {
        let py = y as f32 + 0.5 - fh * 0.5;
        let ny = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let px = x as f32 + 0.5 - fw * 0.5;
            let nx = (x as f32 + 0.5) / fw;
            let d = sd_rounded_box(px, py + 0.5, hx, hy, r);
            let d_sh = sd_rounded_box(px, py - 2.2, hx - 0.5, hy - 0.5, r);
            let sh_a = (1.0 - smoothstep(-1.0, 4.0, d_sh)) * 0.18;
            let outer_a = 1.0 - smoothstep(-0.75, 0.85, d);
            if outer_a < 0.002 && sh_a < 0.002 {
                continue;
            }
            let mut out = [0.0f32; 4];
            if sh_a > 0.002 {
                blend_over(&mut out, [0.06, 0.10, 0.18, sh_a]);
            }
            if outer_a > 0.002 {
                let inner_a = 1.0 - smoothstep(-border_w - 0.75, -border_w + 0.75, d);

                // Crisp snow-white to cool brushed chrome body (#FAFBFD -> #E4EBF4)
                let mut fill = [
                    lerp(0.985, 0.895, ny),
                    lerp(0.990, 0.922, ny),
                    lerp(0.996, 0.955, ny),
                ];

                // Login Steel-Navy top header strip (`ny < 0.118`)
                if ny < 0.124 {
                    let cap_t = clamp01(ny / 0.118);
                    let cap_mask = 1.0 - smoothstep(0.114, 0.123, ny);
                    let cap_col = [
                        lerp(0.208, 0.133, cap_t),
                        lerp(0.329, 0.188, cap_t),
                        lerp(0.486, 0.259, cap_t),
                    ];
                    fill[0] = lerp(fill[0], cap_col[0], cap_mask);
                    fill[1] = lerp(fill[1], cap_col[1], cap_mask);
                    fill[2] = lerp(fill[2], cap_col[2], cap_mask);
                }

                // Crisp steel hairline right under header strip
                let sep_a = 1.0 - smoothstep(0.0, 0.005, (ny - 0.120).abs());
                if sep_a > 0.01 {
                    fill[0] = lerp(fill[0], 0.28, sep_a * 0.65);
                    fill[1] = lerp(fill[1], 0.34, sep_a * 0.65);
                    fill[2] = lerp(fill[2], 0.42, sep_a * 0.65);
                }

                // Crisp rectangular name-plate (`ny in 0.132..0.236`, r = 3px)
                let d_plate = sd_rounded_box(
                    (nx - 0.5) * fw,
                    (ny - 0.180) * fh,
                    fw * 0.440,
                    fh * 0.050,
                    3.0,
                );
                let plate_rim = 1.0 - smoothstep(-0.6, 0.8, d_plate - 1.3);
                let plate_in = 1.0 - smoothstep(-0.7, 0.7, d_plate);
                if plate_rim > 0.004 {
                    fill[0] = lerp(fill[0], 0.58, plate_rim);
                    fill[1] = lerp(fill[1], 0.64, plate_rim);
                    fill[2] = lerp(fill[2], 0.72, plate_rim);
                }
                if plate_in > 0.004 {
                    fill[0] = lerp(fill[0], 0.992, plate_in);
                    fill[1] = lerp(fill[1], 0.996, plate_in);
                    fill[2] = lerp(fill[2], 1.000, plate_in);
                }

                // Clean soft studio glow across the portrait stage (`ny in 0.25..0.95`)
                if ny > 0.24 {
                    let rad = (((nx - 0.5) * 1.4).powi(2) + ((ny - 0.56) * 1.1).powi(2)).sqrt();
                    let glow = (1.0 - smoothstep(0.0, 0.78, rad)) * 0.06;
                    fill[0] = clamp01(fill[0] + glow);
                    fill[1] = clamp01(fill[1] + glow * 0.95);
                    fill[2] = clamp01(fill[2] + glow * 0.5);
                }

                // Crisp Login steel-slate outer border (#334155)
                let rgb = [
                    lerp(0.200, fill[0], inner_a),
                    lerp(0.255, fill[1], inner_a),
                    lerp(0.333, fill[2], inner_a),
                ];
                blend_over(&mut out, [rgb[0], rgb[1], rgb[2], outer_a]);
            }
            write_px(&mut buf, w, x, y, out);
        }
    }
    buf
}

/// Login-style Architectural Steel-Navy Waiting Room track showcase card (`299:225` aspect at 2x = `598x450`).
fn rasterize_track_card(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.5;
    let hy = fh * 0.5 - 3.0;
    let r = 6.0f32;
    let border_w = 2.6f32;

    for y in 0..h {
        let py = y as f32 + 0.5 - fh * 0.5;
        let ny = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let px = x as f32 + 0.5 - fw * 0.5;
            let nx = (x as f32 + 0.5) / fw;
            let d = sd_rounded_box(px, py + 0.5, hx, hy, r);
            let d_sh = sd_rounded_box(px, py - 2.4, hx - 0.5, hy - 0.5, r);
            let sh_a = (1.0 - smoothstep(-1.0, 4.0, d_sh)) * 0.22;
            let outer_a = 1.0 - smoothstep(-0.75, 0.85, d);
            if outer_a < 0.002 && sh_a < 0.002 {
                continue;
            }
            let mut out = [0.0f32; 4];
            if sh_a > 0.002 {
                blend_over(&mut out, [0.06, 0.10, 0.18, sh_a]);
            }
            if outer_a > 0.002 {
                let inner_a = 1.0 - smoothstep(-border_w - 0.75, -border_w + 0.75, d);

                // Login Steel-Navy gradient (#223042 -> #2b3d54 -> #3a5578)
                let top_sheen = (1.0 - smoothstep(0.01, 0.14, ny)) * 0.08;
                let mut fill = [
                    clamp01(lerp(0.169, 0.125, ny) + top_sheen * 0.5),
                    clamp01(lerp(0.245, 0.182, ny) + top_sheen * 0.6),
                    clamp01(lerp(0.355, 0.258, ny) + top_sheen * 0.8),
                ];

                // Recessed track preview viewport (`ny in 0.175..0.968`, crisp r = 3px)
                let d_view = sd_rounded_box(
                    (nx - 0.5) * fw,
                    (ny - 0.572) * fh,
                    fw * 0.478,
                    fh * 0.394,
                    3.0,
                );
                let v_rim = 1.0 - smoothstep(-0.7, 0.8, d_view - 1.8);
                let v_in = 1.0 - smoothstep(-0.7, 0.7, d_view);
                if v_rim > 0.004 {
                    fill[0] = lerp(fill[0], 0.42, v_rim * 0.65);
                    fill[1] = lerp(fill[1], 0.54, v_rim * 0.65);
                    fill[2] = lerp(fill[2], 0.68, v_rim * 0.65);
                }
                if v_in > 0.004 {
                    fill[0] = lerp(fill[0], 0.07, v_in);
                    fill[1] = lerp(fill[1], 0.11, v_in);
                    fill[2] = lerp(fill[2], 0.18, v_in);
                }

                let rgb = [
                    lerp(0.133, fill[0], inner_a),
                    lerp(0.188, fill[1], inner_a),
                    lerp(0.259, fill[2], inner_a),
                ];
                blend_over(&mut out, [rgb[0], rgb[1], rgb[2], outer_a]);
            }
            write_px(&mut buf, w, x, y, out);
        }
    }
    buf
}

/// Architectural Login-style Lobby room directory card (`254:78` at 2x = `508x156`).
/// Steel-Navy header (`Speed`) or Motorsport-Gold header (`Item`) + crisp white-chrome body + architectural CTA chip!
fn rasterize_lobby_room_card(w: u32, h: u32, is_item: bool) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 3.0;
    let hy = fh * 0.5 - 3.5;
    let r = 5.0f32;
    let border_w = 2.2f32;

    let (top_a, top_b, badge_a, badge_b, badge_rim) = if is_item {
        (
            [0.898, 0.745, 0.275],
            [0.780, 0.596, 0.145],
            [0.898, 0.745, 0.275],
            [0.780, 0.596, 0.145],
            [0.540, 0.400, 0.080],
        )
    } else {
        (
            [0.227, 0.349, 0.510],
            [0.133, 0.220, 0.337],
            [0.245, 0.388, 0.575],
            [0.145, 0.245, 0.380],
            [0.118, 0.161, 0.231],
        )
    };

    for y in 0..h {
        let py = y as f32 + 0.5 - fh * 0.5;
        let ny = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let px = x as f32 + 0.5 - fw * 0.5;
            let nx = (x as f32 + 0.5) / fw;
            let d = sd_rounded_box(px, py + 0.8, hx, hy, r);
            let d_sh = sd_rounded_box(px, py - 2.2, hx - 0.5, hy - 0.5, r);
            let sh_a = (1.0 - smoothstep(-1.0, 4.0, d_sh)) * 0.16;
            let outer_a = 1.0 - smoothstep(-0.75, 0.85, d);
            if outer_a < 0.002 && sh_a < 0.002 {
                continue;
            }
            let mut out = [0.0f32; 4];
            if sh_a > 0.002 {
                blend_over(&mut out, [0.06, 0.10, 0.18, sh_a]);
            }
            if outer_a > 0.002 {
                let inner_a = 1.0 - smoothstep(-border_w - 0.75, -border_w + 0.75, d);

                // Crisp snow-white to brushed silver card body (#F9FBFD -> #E6ECF4)
                let mut fill = [
                    lerp(0.985, 0.905, ny),
                    lerp(0.990, 0.928, ny),
                    lerp(0.996, 0.958, ny),
                ];

                // Top architectural room header strip (`ny in 0.07..0.48`, r = 3px)
                let d_top = sd_rounded_box(
                    (nx - 0.5) * fw,
                    (ny - 0.275) * fh,
                    fw * 0.464,
                    fh * 0.202,
                    3.0,
                );
                let top_in = 1.0 - smoothstep(-0.7, 0.7, d_top);
                if top_in > 0.004 {
                    let tt = clamp01((ny - 0.07) / 0.41);
                    let sheen = (1.0 - smoothstep(0.14, 0.36, tt)) * 0.10;
                    let c = [
                        lerp(lerp(top_a[0], top_b[0], tt), 1.0, sheen),
                        lerp(lerp(top_a[1], top_b[1], tt), 1.0, sheen),
                        lerp(lerp(top_a[2], top_b[2], tt), 1.0, sheen),
                    ];
                    fill[0] = lerp(fill[0], c[0], top_in);
                    fill[1] = lerp(fill[1], c[1], top_in);
                    fill[2] = lerp(fill[2], c[2], top_in);
                }

                // Bottom-right sleek architectural CTA arrow/diamond chip (`r = 3px`)
                let d_chip = sd_rounded_box(
                    (nx - 0.886) * fw,
                    (ny - 0.710) * fh,
                    fw * 0.074,
                    fh * 0.174,
                    3.0,
                );
                let chip_rim = 1.0 - smoothstep(-0.6, 0.8, d_chip - 1.6);
                let chip_in = 1.0 - smoothstep(-0.7, 0.7, d_chip);
                if chip_rim > 0.004 {
                    fill[0] = lerp(fill[0], badge_rim[0], chip_rim);
                    fill[1] = lerp(fill[1], badge_rim[1], chip_rim);
                    fill[2] = lerp(fill[2], badge_rim[2], chip_rim);
                }
                if chip_in > 0.004 {
                    let ct = clamp01((ny - 0.53) / 0.36);
                    let csheen = (1.0 - smoothstep(0.10, 0.38, ct)) * 0.12;
                    let mut cc = [
                        lerp(lerp(badge_a[0], badge_b[0], ct), 1.0, csheen),
                        lerp(lerp(badge_a[1], badge_b[1], ct), 1.0, csheen),
                        lerp(lerp(badge_a[2], badge_b[2], ct), 1.0, csheen),
                    ];
                    let lx = (nx - 0.886) / 0.074;
                    let ly = (ny - 0.710) / 0.174;
                    let d_sym = if is_item {
                        (lx.abs() * 0.82 + ly.abs() * 0.82 - 0.44).abs() - 0.115
                    } else {
                        let c1 = dist_segment(lx, ly, -0.34, -0.36, -0.04, 0.0)
                            .min(dist_segment(lx, ly, -0.04, 0.0, -0.34, 0.36));
                        let c2 = dist_segment(lx, ly, 0.06, -0.36, 0.36, 0.0)
                            .min(dist_segment(lx, ly, 0.36, 0.0, 0.06, 0.36));
                        c1.min(c2) - 0.125
                    };
                    let sym_a = 1.0 - smoothstep(-0.04, 0.04, d_sym);
                    cc[0] = lerp(cc[0], 1.0, sym_a * 0.96);
                    cc[1] = lerp(cc[1], 1.0, sym_a * 0.96);
                    cc[2] = lerp(cc[2], 1.0, sym_a * 0.96);
                    fill[0] = lerp(fill[0], cc[0], chip_in);
                    fill[1] = lerp(fill[1], cc[1], chip_in);
                    fill[2] = lerp(fill[2], cc[2], chip_in);
                }

                // Crisp Login steel-slate card border (#475569)
                let rgb = [
                    lerp(0.32, fill[0], inner_a),
                    lerp(0.39, fill[1], inner_a),
                    lerp(0.49, fill[2], inner_a),
                ];
                blend_over(&mut out, [rgb[0], rgb[1], rgb[2], outer_a]);
            }
            write_px(&mut buf, w, x, y, out);
        }
    }
    buf
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GarageCardVariant {
    Owned,
    Active,
    Locked,
}

/// Architectural Login-style Garage / Store showcase card (`204:120` at 2x = `408x240`).
/// Crisp reduced-radius card (`r = 5px`) with Steel-Navy header (Owned), Motorsport-Gold (Active),
/// or frosted brushed Cool-Slate (Locked / Unowned).
fn rasterize_garage_card(w: u32, h: u32, variant: GarageCardVariant) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;
    let r = 5.0f32;
    let border_w = match variant {
        GarageCardVariant::Active => 4.0f32,
        GarageCardVariant::Owned | GarageCardVariant::Locked => 2.4f32,
    };

    let border_rgb = match variant {
        GarageCardVariant::Active => [0.812, 0.635, 0.169],
        GarageCardVariant::Owned => [0.200, 0.255, 0.333],
        GarageCardVariant::Locked => [0.515, 0.555, 0.615],
    };

    for y in 0..h {
        let py = y as f32 + 0.5 - fh * 0.5;
        let ny = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let px = x as f32 + 0.5 - fw * 0.5;
            let nx = (x as f32 + 0.5) / fw;
            let d = sd_rounded_box(px, py, hx, hy, r);
            let outer_a = 1.0 - smoothstep(-0.75, 0.85, d);
            if outer_a < 0.002 {
                continue;
            }
            let inner_a = 1.0 - smoothstep(-border_w - 0.75, -border_w + 0.75, d);

            // Studio interior: bright ivory-gold (Active), crisp studio white (Owned), frosted cool-gray (Locked)
            let rad = (((nx - 0.5) * 1.2).powi(2) + ((ny - 0.52) * 1.4).powi(2)).sqrt();
            let glow = (1.0 - smoothstep(0.0, 0.75, rad)) * 0.05;
            let mut fill = match variant {
                GarageCardVariant::Active => [
                    clamp01(lerp(0.995, 0.965, ny) + glow * 0.3),
                    clamp01(lerp(0.985, 0.935, ny) + glow * 0.3),
                    clamp01(lerp(0.935, 0.855, ny) + glow * 0.2),
                ],
                GarageCardVariant::Owned => [
                    clamp01(lerp(0.985, 0.905, ny) + glow),
                    clamp01(lerp(0.990, 0.930, ny) + glow),
                    clamp01(lerp(0.996, 0.962, ny) + glow * 0.5),
                ],
                GarageCardVariant::Locked => [
                    clamp01(lerp(0.865, 0.785, ny) + glow * 0.25),
                    clamp01(lerp(0.880, 0.805, ny) + glow * 0.25),
                    clamp01(lerp(0.905, 0.835, ny) + glow * 0.25),
                ],
            };

            // Integrated top header bar (`ny < 0.255`)
            if ny < 0.262 {
                let ht = clamp01(ny / 0.255);
                let hmask = 1.0 - smoothstep(0.248, 0.260, ny);
                let hcol = match variant {
                    GarageCardVariant::Active => [
                        lerp(0.898, 0.780, ht),
                        lerp(0.745, 0.596, ht),
                        lerp(0.275, 0.145, ht),
                    ],
                    GarageCardVariant::Owned => [
                        lerp(0.215, 0.133, ht),
                        lerp(0.335, 0.188, ht),
                        lerp(0.490, 0.259, ht),
                    ],
                    GarageCardVariant::Locked => [
                        lerp(0.445, 0.340, ht),
                        lerp(0.485, 0.375, ht),
                        lerp(0.545, 0.425, ht),
                    ],
                };
                fill[0] = lerp(fill[0], hcol[0], hmask);
                fill[1] = lerp(fill[1], hcol[1], hmask);
                fill[2] = lerp(fill[2], hcol[2], hmask);
            }

            // Soft elliptical studio turntable glow beneath the 3D kart (muted neutral slate when locked)
            let ped_x = (nx - 0.5) / 0.31;
            let ped_y = (ny - 0.66) / 0.085;
            let ped_d = (ped_x * ped_x + ped_y * ped_y).sqrt();
            let ped_ring = (1.0 - smoothstep(0.05, 0.26, (ped_d - 0.88).abs())) * 0.20;
            let ped_a = (1.0 - smoothstep(0.35, 1.0, ped_d)) * 0.11;
            if variant == GarageCardVariant::Locked {
                fill[0] = lerp(fill[0], 0.56, ped_a + ped_ring * 0.35);
                fill[1] = lerp(fill[1], 0.60, ped_a + ped_ring * 0.35);
                fill[2] = lerp(fill[2], 0.66, ped_a + ped_ring * 0.35);
            } else {
                fill[0] = lerp(fill[0], 0.36, ped_a + ped_ring * 0.4);
                fill[1] = lerp(fill[1], 0.72, ped_a + ped_ring * 0.8);
                fill[2] = lerp(fill[2], 0.96, ped_a + ped_ring);
            }

            let rgb = [
                lerp(border_rgb[0], fill[0], inner_a),
                lerp(border_rgb[1], fill[1], inner_a),
                lerp(border_rgb[2], fill[2], inner_a),
            ];
            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], outer_a]);
        }
    }
    buf
}

/// Sleek 3D metallic brushed silver-blue circular pit-ring emblem for empty `OPEN` Waiting Room slots.
fn rasterize_open_silhouette(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let aa = 1.6 / fw.min(fh);

    for y in 0..h {
        let ny = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let nx = (x as f32 + 0.5) / fw;
            let dx = nx - 0.50;
            let dy = ny - 0.49;
            let r = (dx * dx + dy * dy).sqrt();

            // Soft offset drop shadow below the metallic ring
            let sdx = nx - 0.50;
            let sdy = ny - 0.53;
            let sr = (sdx * sdx + sdy * sdy).sqrt();
            let d_sh = (sr - 0.34).abs() - 0.052;
            let sh_a = (1.0 - smoothstep(-0.015, 0.055, d_sh)) * 0.26;

            let mut px = [0.0f32; 4];
            if sh_a > 0.002 {
                blend_over(&mut px, [0.16, 0.28, 0.48, sh_a]);
            }

            // Soft translucent ice-blue glass center pit well inside the ring
            let d_well = r - 0.30;
            let well_a = (1.0 - smoothstep(-aa, aa, d_well)) * 0.24;
            if well_a > 0.002 {
                let wt = clamp01((ny - 0.20) / 0.60);
                blend_over(
                    &mut px,
                    [lerp(0.84, 0.96, wt), lerp(0.90, 0.98, wt), 1.0, well_a],
                );
            }

            // Brushed metallic chrome torus ring (outer radius 0.39, inner radius 0.295)
            let ring_mid = 0.342;
            let ring_half = 0.048;
            let d_ring = (r - ring_mid).abs() - ring_half;
            let out_a = 1.0 - smoothstep(0.014 - aa, 0.014 + aa, d_ring);
            let in_a = 1.0 - smoothstep(-aa, aa, d_ring);
            if out_a > 0.002 {
                blend_over(&mut px, [0.40, 0.52, 0.70, out_a * 0.88]);
            }
            if in_a > 0.002 {
                // Cylindrical 3D metallic lighting across ring cross-section & top-left directional highlight
                let u = ((r - ring_mid) / ring_half).clamp(-1.0, 1.0);
                let cyl = (1.0 - u * u).max(0.0).sqrt();
                let dir = ((-dx - dy) * 0.9 + 0.5).clamp(0.0, 1.0);
                let spec = (cyl.powf(2.4) * (0.45 + 0.55 * dir)).clamp(0.0, 1.0);
                let c_r = lerp(0.56, 0.99, spec);
                let c_g = lerp(0.66, 0.995, spec);
                let c_b = lerp(0.80, 1.00, spec);
                blend_over(&mut px, [c_r, c_g, c_b, in_a]);
            }

            if px[3] > 0.002 {
                write_px(&mut buf, w, x, y, px);
            }
        }
    }
    buf
}

/// Glossy emerald-green Host checkmark badge (`bossTag` Sapphire-Mist redraw, `128x112`).
fn rasterize_host_badge(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let aa = 1.6 / fh;

    for y in 0..h {
        let ny = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let nx = (x as f32 + 0.5) / fw;
            let s1 = dist_segment(nx, ny, 0.16, 0.50, 0.41, 0.78);
            let s2 = dist_segment(nx, ny, 0.41, 0.78, 0.86, 0.20);
            let d = s1.min(s2) - 0.102;

            let mut px = [0.0f32; 4];
            let sh = dist_segment(nx - 0.03, ny - 0.05, 0.16, 0.50, 0.41, 0.78)
                .min(dist_segment(nx - 0.03, ny - 0.05, 0.41, 0.78, 0.86, 0.20))
                - 0.122;
            let sh_a = (1.0 - smoothstep(-0.04, 0.06, sh)) * 0.42;
            if sh_a > 0.004 {
                blend_over(&mut px, [0.02, 0.08, 0.06, sh_a]);
            }
            let out_a = 1.0 - smoothstep(0.036 - aa, 0.036 + aa, d);
            let in_a = 1.0 - smoothstep(-aa, aa, d);
            if out_a > 0.004 {
                blend_over(&mut px, [0.04, 0.26, 0.12, out_a]);
            }
            if in_a > 0.004 {
                let gloss = (1.0 - smoothstep(0.18, 0.52, ny)) * 0.34;
                let r_c = clamp01(lerp(0.32, 0.08, ny) + gloss * 0.85);
                let g_c = clamp01(lerp(0.94, 0.64, ny) + gloss * 0.55);
                let b_c = clamp01(lerp(0.46, 0.24, ny) + gloss * 0.75);
                blend_over(&mut px, [r_c, g_c, b_c, in_a]);
            }
            if px[3] > 0.002 {
                write_px(&mut buf, w, x, y, px);
            }
        }
    }
    buf
}

/// Helper: paints a glossy 3D enamel circular emblem disc + specular highlight + soft drop shadow.
#[inline]
fn blend_gloss_disc(
    px: &mut [f32; 4],
    nx: f32,
    ny: f32,
    cx: f32,
    cy: f32,
    rad: f32,
    aa: f32,
    top: [f32; 3],
    bot: [f32; 3],
    rim: [f32; 3],
) {
    let d_sh = ((nx - cx).powi(2) + (ny - (cy + 0.04)).powi(2)).sqrt() - (rad + 0.01);
    let sh_a = (1.0 - smoothstep(-0.02, 0.06, d_sh)) * 0.30;
    if sh_a > 0.003 {
        blend_over(px, [0.02, 0.06, 0.18, sh_a]);
    }
    let d = ((nx - cx).powi(2) + (ny - cy).powi(2)).sqrt() - rad;
    let out_a = 1.0 - smoothstep(0.026 - aa, 0.026 + aa, d);
    let in_a = 1.0 - smoothstep(-aa, aa, d);
    if out_a > 0.003 {
        blend_over(px, [rim[0], rim[1], rim[2], out_a]);
    }
    if in_a > 0.003 {
        let t = clamp01((ny - (cy - rad)) / (rad * 2.0));
        // Glossy upper oval specular dome
        let gx = (nx - cx) / (rad * 0.68);
        let gy = (ny - (cy - rad * 0.42)) / (rad * 0.34);
        let dome_hi = (1.0 - smoothstep(0.55, 1.05, (gx * gx + gy * gy).sqrt())) * 0.42;
        let spec = ((1.0 - smoothstep(0.06, 0.44, t)) * 0.24 + dome_hi).min(0.62);
        let c = [
            lerp(lerp(top[0], bot[0], t), 1.0, spec),
            lerp(lerp(top[1], bot[1], t), 1.0, spec),
            lerp(lerp(top[2], bot[2], t), 1.0, spec),
        ];
        blend_over(px, [c[0], c[1], c[2], in_a]);
    }
}

/// Retina 128x128 SDF Start Rail Icon (iconic KartRider play-disc + cheerful driver badge).
fn rasterize_rail_start_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.5 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let mut px = [0.0f32; 4];

            // Mini white-blue racer silhouette peeking top-left (classic `시작_1.png` charm!)
            let d_hd = ((nx - 0.31).powi(2) + (ny - 0.27).powi(2)).sqrt() - 0.11;
            let d_bd = sd_rounded_box(nx - 0.30, ny - 0.46, 0.13, 0.11, 0.07);
            let d_sil = d_hd.min(d_bd);
            let s_out = 1.0 - smoothstep(0.026 - aa, 0.026 + aa, d_sil);
            let s_in = 1.0 - smoothstep(-aa, aa, d_sil);
            if s_out > 0.003 {
                blend_over(&mut px, [0.05, 0.14, 0.32, s_out]);
            }
            if s_in > 0.003 {
                blend_over(&mut px, [0.84, 0.94, 1.0, s_in]);
            }

            // Glossy azure play disc centered bottom-right
            blend_gloss_disc(
                &mut px,
                nx,
                ny,
                0.56,
                0.56,
                0.32,
                aa,
                [0.42, 0.86, 1.0],
                [0.05, 0.44, 0.88],
                [0.04, 0.14, 0.32],
            );

            // Crisp white glossy Play triangle inside disc
            let d_tri = sd_triangle(nx, ny, 0.46, 0.38, 0.74, 0.56, 0.46, 0.74) - 0.022;
            let t_out = 1.0 - smoothstep(0.022 - aa, 0.022 + aa, d_tri);
            let t_in = 1.0 - smoothstep(-aa, aa, d_tri);
            if t_out > 0.003 {
                blend_over(&mut px, [0.03, 0.18, 0.45, t_out * 0.9]);
            }
            if t_in > 0.003 {
                let g = lerp(1.0, 0.88, clamp01((ny - 0.38) / 0.36));
                blend_over(&mut px, [g, g * 0.99, 1.0, t_in]);
            }

            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Retina 128x128 SDF Ready Rail Icon (glossy emerald-gold checkmark medal).
fn rasterize_rail_ready_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.5 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let mut px = [0.0f32; 4];

            blend_gloss_disc(
                &mut px,
                nx,
                ny,
                0.50,
                0.50,
                0.38,
                aa,
                [0.36, 0.94, 0.52],
                [0.08, 0.62, 0.24],
                [0.04, 0.22, 0.10],
            );

            let d_chk = dist_segment(nx, ny, 0.31, 0.52, 0.45, 0.67)
                .min(dist_segment(nx, ny, 0.45, 0.67, 0.72, 0.34))
                - 0.068;
            let c_out = 1.0 - smoothstep(0.024 - aa, 0.024 + aa, d_chk);
            let c_in = 1.0 - smoothstep(-aa, aa, d_chk);
            if c_out > 0.003 {
                blend_over(&mut px, [0.03, 0.22, 0.08, c_out]);
            }
            if c_in > 0.003 {
                blend_over(&mut px, [1.0, 1.0, 0.96, c_in]);
            }

            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Retina 128x128 SDF Track Rail Icon (iconic checkered racing flag + orange U-turn curve arrow).
fn rasterize_rail_track_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.5 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let mut px = [0.0f32; 4];

            // Sweeping golden-orange U-turn track arrow
            let d_arc = dist_arc(nx, ny, 0.56, 0.58, 0.23, 0.16, -90.0, 90.0) - 0.070;
            let d_top = dist_segment(nx, ny, 0.32, 0.42, 0.56, 0.42) - 0.070;
            let d_bot = dist_segment(nx, ny, 0.34, 0.74, 0.56, 0.74) - 0.070;
            let d_head = sd_triangle(nx, ny, 0.20, 0.74, 0.42, 0.58, 0.42, 0.90) - 0.015;
            let d_arrow = d_arc.min(d_top).min(d_bot).min(d_head);
            let a_out = 1.0 - smoothstep(0.026 - aa, 0.026 + aa, d_arrow);
            let a_in = 1.0 - smoothstep(-aa, aa, d_arrow);
            if a_out > 0.003 {
                blend_over(&mut px, [0.18, 0.07, 0.02, a_out]);
            }
            if a_in > 0.003 {
                let gt = clamp01((ny - 0.34) / 0.54);
                blend_over(
                    &mut px,
                    [1.0, lerp(0.76, 0.34, gt), lerp(0.18, 0.04, gt), a_in],
                );
            }

            // Crisp checkered racing flag waving top-left
            let wave = (nx * 14.0).sin() * 0.025;
            let fx = nx - 0.36;
            let fy = ny - (0.31 + wave);
            let d_flag = sd_rounded_box(fx, fy, 0.22, 0.14, 0.025);
            let f_out = 1.0 - smoothstep(0.024 - aa, 0.024 + aa, d_flag);
            let f_in = 1.0 - smoothstep(-aa, aa, d_flag);
            if f_out > 0.003 {
                blend_over(&mut px, [0.06, 0.10, 0.20, f_out]);
            }
            if f_in > 0.003 {
                let gx = ((fx + 0.22) / 0.11).floor() as i32;
                let gy = ((fy + 0.14) / 0.095).floor() as i32;
                let dark = ((gx + gy) & 1) == 0;
                let col = if dark {
                    [0.14, 0.18, 0.26, f_in]
                } else {
                    [0.98, 0.99, 1.00, f_in]
                };
                blend_over(&mut px, col);
            }

            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Retina 128x128 SDF Kart Rail Icon (sleek red/white/navy racing kart side-profile).
fn rasterize_rail_kart_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.5 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let mut px = [0.0f32; 4];

            // Rear spoiler wing
            let d_wing = sd_rounded_box(nx - 0.72, ny - 0.30, 0.13, 0.055, 0.022);
            let d_strut = dist_segment(nx, ny, 0.70, 0.34, 0.66, 0.46) - 0.032;
            // Aerodynamic chassis body + front nose + cockpit fairing
            let d_body = sd_rounded_box(nx - 0.50, ny - 0.56, 0.34, 0.11, 0.055);
            let d_nose = sd_triangle(nx, ny, 0.10, 0.61, 0.34, 0.44, 0.36, 0.67) - 0.022;
            let d_cowl = sd_rounded_box(nx - 0.56, ny - 0.44, 0.15, 0.09, 0.045);
            let d_chassis = d_wing.min(d_strut).min(d_body).min(d_nose).min(d_cowl);

            let c_out = 1.0 - smoothstep(0.026 - aa, 0.026 + aa, d_chassis);
            let c_in = 1.0 - smoothstep(-aa, aa, d_chassis);
            if c_out > 0.003 {
                blend_over(&mut px, [0.06, 0.09, 0.18, c_out]);
            }
            if c_in > 0.003 {
                let is_stripe = (ny - 0.55).abs() < 0.038 && nx > 0.18 && nx < 0.78;
                let gt = clamp01((ny - 0.25) / 0.44);
                let col = if is_stripe {
                    [0.98, 0.99, 1.0, c_in]
                } else {
                    [lerp(1.0, 0.76, gt), lerp(0.30, 0.08, gt), lerp(0.24, 0.10, gt), c_in]
                };
                blend_over(&mut px, col);
            }

            // Glossy front & rear racing tires with metallic rims
            for &(wx, wy, wr) in &[(0.31f32, 0.68f32, 0.135f32), (0.71, 0.66, 0.155)] {
                let d_tire = ((nx - wx).powi(2) + (ny - wy).powi(2)).sqrt() - wr;
                let t_out = 1.0 - smoothstep(0.022 - aa, 0.022 + aa, d_tire);
                let t_in = 1.0 - smoothstep(-aa, aa, d_tire);
                let d_rim = ((nx - wx).powi(2) + (ny - wy).powi(2)).sqrt() - wr * 0.48;
                let r_in = 1.0 - smoothstep(-aa, aa, d_rim);
                if t_out > 0.003 {
                    blend_over(&mut px, [0.04, 0.06, 0.12, t_out]);
                }
                if t_in > 0.003 {
                    blend_over(&mut px, [0.20, 0.24, 0.32, t_in]);
                }
                if r_in > 0.003 {
                    blend_over(&mut px, [0.88, 0.93, 1.0, r_in]);
                }
            }

            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Retina 128x128 SDF Character Rail Icon (cheerful Dao/Bazzi KartRider helmet face).
fn rasterize_rail_char_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.5 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let mut px = [0.0f32; 4];

            // Iconic KartRider helmet silhouette (central dome + cute side ear-bumps)
            let d_main = ((nx - 0.50).powi(2) / 1.15 + (ny - 0.52).powi(2)).sqrt() - 0.32;
            let d_ear_l = ((nx - 0.22).powi(2) + (ny - 0.42).powi(2)).sqrt() - 0.14;
            let d_ear_r = ((nx - 0.78).powi(2) + (ny - 0.42).powi(2)).sqrt() - 0.14;
            let d_helm = d_main.min(d_ear_l).min(d_ear_r);

            let h_out = 1.0 - smoothstep(0.028 - aa, 0.028 + aa, d_helm);
            let h_in = 1.0 - smoothstep(-aa, aa, d_helm);
            if h_out > 0.003 {
                blend_over(&mut px, [0.10, 0.04, 0.06, h_out]);
            }
            if h_in > 0.003 {
                // Warm cherry-red Bazzi helmet with top gloss highlight (matches classic `ready_캐릭터_1`!)
                let gt = clamp01((ny - 0.20) / 0.62);
                let hi = (1.0 - smoothstep(0.20, 0.40, ny)) * 0.25;
                blend_over(
                    &mut px,
                    [
                        clamp01(lerp(0.98, 0.74, gt) + hi),
                        clamp01(lerp(0.24, 0.08, gt) + hi),
                        clamp01(lerp(0.22, 0.10, gt) + hi * 0.6),
                        h_in,
                    ],
                );
            }

            // Friendly peach face cutout inside helmet
            let d_face = sd_rounded_box(nx - 0.50, ny - 0.60, 0.22, 0.15, 0.11);
            let f_out = 1.0 - smoothstep(0.020 - aa, 0.020 + aa, d_face);
            let f_in = 1.0 - smoothstep(-aa, aa, d_face);
            if f_out > 0.003 {
                blend_over(&mut px, [0.36, 0.14, 0.08, f_out * 0.85]);
            }
            if f_in > 0.003 {
                blend_over(&mut px, [1.0, 0.86, 0.72, f_in]);
                // Two cute dark racing eyes
                let d_el = dist_segment(nx, ny, 0.41, 0.56, 0.41, 0.64) - 0.028;
                let d_er = dist_segment(nx, ny, 0.59, 0.56, 0.59, 0.64) - 0.028;
                let eye_a = 1.0 - smoothstep(-aa, aa, d_el.min(d_er));
                if eye_a > 0.003 {
                    blend_over(&mut px, [0.10, 0.08, 0.14, eye_a]);
                }
            }

            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Retina 128x128 SDF Mode/Team Rail Icon (classic dual Blue & Red racer badges).
fn rasterize_rail_mode_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.5 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let mut px = [0.0f32; 4];

            // Blue racer badge (top-left)
            let d_bb = sd_rounded_box(nx - 0.36, ny - 0.62, 0.17, 0.15, 0.08);
            let bb_out = 1.0 - smoothstep(0.024 - aa, 0.024 + aa, d_bb);
            let bb_in = 1.0 - smoothstep(-aa, aa, d_bb);
            if bb_out > 0.003 {
                blend_over(&mut px, [0.04, 0.12, 0.28, bb_out]);
            }
            if bb_in > 0.003 {
                blend_over(&mut px, [0.22, 0.68, 1.0, bb_in]);
            }
            blend_gloss_disc(
                &mut px,
                nx,
                ny,
                0.36,
                0.36,
                0.15,
                aa,
                [0.48, 0.88, 1.0],
                [0.08, 0.48, 0.92],
                [0.04, 0.14, 0.32],
            );

            // Red racer badge (bottom-right)
            let d_rb = sd_rounded_box(nx - 0.66, ny - 0.70, 0.17, 0.15, 0.08);
            let rb_out = 1.0 - smoothstep(0.024 - aa, 0.024 + aa, d_rb);
            let rb_in = 1.0 - smoothstep(-aa, aa, d_rb);
            if rb_out > 0.003 {
                blend_over(&mut px, [0.26, 0.04, 0.06, rb_out]);
            }
            if rb_in > 0.003 {
                blend_over(&mut px, [0.96, 0.28, 0.26, rb_in]);
            }
            blend_gloss_disc(
                &mut px,
                nx,
                ny,
                0.66,
                0.44,
                0.15,
                aa,
                [1.0, 0.50, 0.44],
                [0.84, 0.14, 0.16],
                [0.26, 0.04, 0.06],
            );

            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Retina 128x128 SDF Back/Return Rail & Taskbar Icon (crisp bold left arrow).
fn rasterize_rail_back_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.5 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let mut px = [0.0f32; 4];

            let d_shaft = dist_segment(nx, ny, 0.36, 0.50, 0.78, 0.50) - 0.095;
            let d_head = sd_triangle(nx, ny, 0.18, 0.50, 0.48, 0.24, 0.48, 0.76) - 0.022;
            let d = d_shaft.min(d_head);
            let out_a = 1.0 - smoothstep(0.028 - aa, 0.028 + aa, d);
            let in_a = 1.0 - smoothstep(-aa, aa, d);
            if out_a > 0.003 {
                blend_over(&mut px, [0.03, 0.12, 0.30, out_a]);
            }
            if in_a > 0.003 {
                let g = lerp(1.0, 0.86, clamp01((ny - 0.24) / 0.52));
                blend_over(&mut px, [g * 0.94, g * 0.98, 1.0, in_a]);
            }

            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Vector-crisp SDF speaker (喇叭) icon with curved sound waves (or red mute slash).
fn rasterize_speaker_icon(sz: u32, muted: bool) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.4 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;

            // Speaker body silhouette in normalized [0..1] space:
            // left box x in [0.16, 0.34], y in [0.36, 0.64]
            let d_box = sd_rounded_box(nx - 0.25, ny - 0.50, 0.09, 0.14, 0.025);
            // flared horn trapezoid x in [0.30, 0.54], half-height linearly 0.14 -> 0.31
            let t_cone = ((nx - 0.30) / (0.54 - 0.30)).clamp(0.0, 1.0);
            let cone_hh = lerp(0.14, 0.31, t_cone);
            let dx_cone = (0.30 - nx).max(nx - 0.54);
            let dy_cone = (ny - 0.50).abs() - cone_hh;
            let d_cone = if nx >= 0.30 && nx <= 0.54 {
                dy_cone.max(dx_cone)
            } else {
                dx_cone.max(dy_cone)
            };
            let d_spk = d_box.min(d_cone);

            // Curved sound wave arcs on the right side (when unmuted)
            let d_wave = if muted {
                1.0
            } else {
                let d1 = dist_arc(nx, ny, 0.53, 0.50, 0.14, 0.16, -50.0, 50.0) - 0.036;
                let d2 = dist_arc(nx, ny, 0.54, 0.50, 0.27, 0.30, -54.0, 54.0) - 0.036;
                d1.min(d2)
            };

            let d_white = d_spk.min(d_wave);
            let fill_a = 1.0 - smoothstep(-aa, aa, d_white);
            let outline_a = 1.0 - smoothstep(0.030 - aa, 0.030 + aa, d_white);

            let mut px = [0.0f32; 4];
            if outline_a > 0.002 {
                blend_over(&mut px, [0.04, 0.10, 0.22, outline_a * 0.92]);
            }
            if fill_a > 0.002 {
                let hi = (1.0 - smoothstep(0.22, 0.65, ny)) * 0.15;
                let fill_rgb = if d_wave < d_spk && !muted {
                    [0.64, 0.94, 1.0]
                } else {
                    [0.95 + hi * 0.05, 0.98, 1.0]
                };
                blend_over(&mut px, [fill_rgb[0], fill_rgb[1], fill_rgb[2], fill_a]);
            }

            if muted {
                let d_slash = dist_segment(nx, ny, 0.60, 0.30, 0.86, 0.70)
                    .min(dist_segment(nx, ny, 0.86, 0.30, 0.60, 0.70))
                    - 0.045;
                let sa = 1.0 - smoothstep(-aa, aa, d_slash);
                let so = 1.0 - smoothstep(0.025 - aa, 0.025 + aa, d_slash);
                if so > 0.002 {
                    blend_over(&mut px, [0.22, 0.02, 0.02, so * 0.95]);
                }
                if sa > 0.002 {
                    blend_over(&mut px, [1.0, 0.32, 0.28, sa]);
                }
            }

            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Rasterizes a Retina 128x128 SDF 8-tooth gear icon matching `icon_speaker`'s crisp cobalt/white look.
fn rasterize_settings_gear_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.4 / f;
    const TEETH: f32 = 8.0;
    const STEP: f32 = std::f32::consts::TAU / TEETH;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let dx = nx - 0.50;
            let dy = ny - 0.50;
            let r = (dx * dx + dy * dy).sqrt();
            let ang = dy.atan2(dx);
            let folded = ((ang + STEP * 0.5).rem_euclid(STEP)) - STEP * 0.5;
            let tx = r * folded.cos();
            let ty = r * folded.sin();
            let d_ring = r - 0.285;
            let d_tooth = sd_rounded_box(tx - 0.305, ty, 0.082, 0.056, 0.022);
            let d_outer = d_ring.min(d_tooth);
            let d_hole = 0.130 - r;
            let d_gear = d_outer.max(d_hole);

            let fill_a = 1.0 - smoothstep(-aa, aa, d_gear);
            let outline_a = 1.0 - smoothstep(0.030 - aa, 0.030 + aa, d_gear);

            let mut px = [0.0f32; 4];
            if outline_a > 0.002 {
                blend_over(&mut px, [0.04, 0.10, 0.22, outline_a * 0.92]);
            }
            if fill_a > 0.002 {
                let hi = (1.0 - smoothstep(0.22, 0.72, ny)) * 0.14;
                let rim_tint = smoothstep(0.22, 0.36, r);
                let fill_rgb = [
                    lerp(0.76, 0.95 + hi * 0.05, rim_tint),
                    lerp(0.92, 0.98, rim_tint),
                    1.0,
                ];
                blend_over(&mut px, [fill_rgb[0], fill_rgb[1], fill_rgb[2], fill_a]);
            }
            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

#[inline]
fn sd_triangle(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    let e0x = bx - ax;
    let e0y = by - ay;
    let e1x = cx - bx;
    let e1y = cy - by;
    let e2x = ax - cx;
    let e2y = ay - cy;
    let v0x = px - ax;
    let v0y = py - ay;
    let v1x = px - bx;
    let v1y = py - by;
    let v2x = px - cx;
    let v2y = py - cy;
    let t0 = ((v0x * e0x + v0y * e0y) / (e0x * e0x + e0y * e0y).max(1e-6)).clamp(0.0, 1.0);
    let t1 = ((v1x * e1x + v1y * e1y) / (e1x * e1x + e1y * e1y).max(1e-6)).clamp(0.0, 1.0);
    let t2 = ((v2x * e2x + v2y * e2y) / (e2x * e2x + e2y * e2y).max(1e-6)).clamp(0.0, 1.0);
    let pq0x = v0x - e0x * t0;
    let pq0y = v0y - e0y * t0;
    let pq1x = v1x - e1x * t1;
    let pq1y = v1y - e1y * t1;
    let pq2x = v2x - e2x * t2;
    let pq2y = v2y - e2y * t2;
    let s = (e0x * e2y - e0y * e2x).signum();
    let d0 = pq0x * pq0x + pq0y * pq0y;
    let d1 = pq1x * pq1x + pq1y * pq1y;
    let d2 = pq2x * pq2x + pq2y * pq2y;
    let s0 = s * (v0x * e0y - v0y * e0x);
    let s1 = s * (v1x * e1y - v1y * e1x);
    let s2 = s * (v2x * e2y - v2y * e2x);
    let d = d0.min(d1).min(d2).sqrt();
    if s0.min(s1).min(s2) > 0.0 {
        -d
    } else {
        d
    }
}

/// Retina PopKart glossy circular blue Retry arrow (`重新挑战`) inside a crisp dark-rimmed badge.
fn rasterize_retry_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.4 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let dx = nx - 0.50;
            let dy = ny - 0.52;
            let r = (dx * dx + dy * dy).sqrt();

            // Subtle white glossy outer disc backing matching PopKart icon medal
            let d_bg = r - 0.42;
            // Curved 265-degree arc sweeping counter-clockwise upward-right to the top-right head
            let d_arc = dist_arc(nx, ny, 0.50, 0.52, 0.25, 0.25, 18.0, 290.0) - 0.072;
            // Bold arrowhead anchored at the 290-degree tip (approx (0.585, 0.285)) pointing down-right
            let d_head = sd_triangle(nx, ny, 0.56, 0.14, 0.77, 0.30, 0.53, 0.43) - 0.012;
            let d_arrow = d_arc.min(d_head);

            let mut px = [0.0f32; 4];
            let bg_rim = 1.0 - smoothstep(0.024 - aa, 0.024 + aa, d_bg);
            let bg_fill = 1.0 - smoothstep(-aa, aa, d_bg);
            if bg_rim > 0.002 {
                blend_over(&mut px, [0.06, 0.14, 0.28, bg_rim * 0.90]);
            }
            if bg_fill > 0.002 {
                let g = lerp(0.99, 0.84, clamp01((ny - 0.12) / 0.76));
                blend_over(&mut px, [g * 0.92, g * 0.97, 1.0, bg_fill]);
            }

            let out_a = 1.0 - smoothstep(0.026 - aa, 0.026 + aa, d_arrow);
            let in_a = 1.0 - smoothstep(-aa, aa, d_arrow);
            if out_a > 0.002 {
                blend_over(&mut px, [0.03, 0.10, 0.24, out_a]);
            }
            if in_a > 0.002 {
                let gy = clamp01((ny - 0.18) / 0.64);
                let top_sheen = (1.0 - smoothstep(0.20, 0.44, ny)) * 0.22;
                let r_c = clamp01(lerp(0.32, 0.06, gy) + top_sheen);
                let g_c = clamp01(lerp(0.84, 0.46, gy) + top_sheen);
                let b_c = clamp01(lerp(1.00, 0.92, gy) + top_sheen * 0.5);
                blend_over(&mut px, [r_c, g_c, b_c, in_a]);
            }

            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Retina PopKart monitor + mini lobby card (`回到主画面` / Return to Room) icon.
fn rasterize_return_room_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.4 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let mut px = [0.0f32; 4];

            // Monitor stand + base (behind monitor chassis)
            let d_neck = sd_rounded_box(nx - 0.44, ny - 0.72, 0.06, 0.08, 0.015);
            let d_base = sd_rounded_box(nx - 0.44, ny - 0.79, 0.19, 0.038, 0.025);
            let d_stand = d_neck.min(d_base);
            let st_out = 1.0 - smoothstep(0.022 - aa, 0.022 + aa, d_stand);
            let st_in = 1.0 - smoothstep(-aa, aa, d_stand);
            if st_out > 0.002 {
                blend_over(&mut px, [0.08, 0.14, 0.24, st_out]);
            }
            if st_in > 0.002 {
                blend_over(&mut px, [0.68, 0.78, 0.90, st_in]);
            }

            // Main rounded blue-rimmed LCD monitor screen
            let d_mon = sd_rounded_box(nx - 0.44, ny - 0.44, 0.30, 0.24, 0.055);
            let m_out = 1.0 - smoothstep(0.024 - aa, 0.024 + aa, d_mon);
            let m_in = 1.0 - smoothstep(-aa, aa, d_mon);
            if m_out > 0.002 {
                blend_over(&mut px, [0.05, 0.12, 0.25, m_out]);
            }
            if m_in > 0.002 {
                let d_scr = sd_rounded_box(nx - 0.44, ny - 0.44, 0.245, 0.185, 0.035);
                let scr_a = 1.0 - smoothstep(-aa, aa, d_scr);
                let frame_gy = clamp01((ny - 0.20) / 0.48);
                let fcol = [
                    lerp(0.36, 0.12, frame_gy),
                    lerp(0.76, 0.44, frame_gy),
                    lerp(0.98, 0.84, frame_gy),
                    m_in,
                ];
                blend_over(&mut px, fcol);
                if scr_a > 0.002 {
                    let s_gy = clamp01((ny - 0.25) / 0.38);
                    let scol = [
                        lerp(0.94, 0.42, s_gy),
                        lerp(0.99, 0.86, s_gy),
                        1.0,
                        scr_a,
                    ];
                    blend_over(&mut px, scol);
                }
            }

            // Bottom-right mini Waiting Room card emblem (orange/red pill + tiny sky avatar tile)
            let d_badge = sd_rounded_box(nx - 0.67, ny - 0.69, 0.22, 0.13, 0.032);
            let b_out = 1.0 - smoothstep(0.022 - aa, 0.022 + aa, d_badge);
            let b_in = 1.0 - smoothstep(-aa, aa, d_badge);
            if b_out > 0.002 {
                blend_over(&mut px, [0.06, 0.10, 0.20, b_out]);
            }
            if b_in > 0.002 {
                blend_over(&mut px, [0.95, 0.96, 0.98, b_in]);
                // Left mini crimson icon chip
                let d_red = sd_rounded_box(nx - 0.56, ny - 0.69, 0.085, 0.085, 0.022);
                let r_a = 1.0 - smoothstep(-aa, aa, d_red);
                if r_a > 0.002 {
                    blend_over(&mut px, [0.92, 0.26, 0.18, r_a]);
                }
                // Right mini cyan rider-card chip
                let d_cyan = sd_rounded_box(nx - 0.76, ny - 0.69, 0.085, 0.085, 0.022);
                let c_a = 1.0 - smoothstep(-aa, aa, d_cyan);
                if c_a > 0.002 {
                    blend_over(&mut px, [0.34, 0.78, 0.98, c_a]);
                }
            }

            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Crisp 64x64 SDF embossed golden Lucci coin micro-icon (for the royal-sapphire header `LUCCI` pill).
fn rasterize_coin_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.4 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let dx = nx - 0.50;
            let dy = ny - 0.50;
            let r = (dx * dx + dy * dy).sqrt();
            let d = r - 0.41;

            let mut px = [0.0f32; 4];
            let rim_a = 1.0 - smoothstep(0.036 - aa, 0.036 + aa, d);
            let in_a = 1.0 - smoothstep(-aa, aa, d);
            if rim_a > 0.002 {
                blend_over(&mut px, [0.42, 0.22, 0.02, rim_a]);
            }
            if in_a > 0.002 {
                let t = clamp01((ny - 0.10) / 0.80);
                let hi = (1.0 - smoothstep(0.10, 0.44, ny)) * 0.28;
                let outer_ring = smoothstep(0.28, 0.34, r);
                let c_r = clamp01(lerp(1.00, 0.88, t) + hi * 0.4 - outer_ring * 0.06);
                let c_g = clamp01(lerp(0.86, 0.58, t) + hi * 0.5 - outer_ring * 0.10);
                let c_b = clamp01(lerp(0.28, 0.08, t) + hi * 0.4);
                blend_over(&mut px, [c_r, c_g, c_b, in_a]);

                // Embossed inner ring + center gold triangle coin emblem
                let d_inner = (r - 0.31).abs() - 0.022;
                let inner_a = (1.0 - smoothstep(-aa, aa, d_inner)) * 0.55;
                if inner_a > 0.002 {
                    blend_over(&mut px, [0.64, 0.38, 0.04, inner_a]);
                }
                let d_tri = sd_triangle(nx, ny, 0.50, 0.29, 0.67, 0.63, 0.33, 0.63) - 0.015;
                let tri_a = 1.0 - smoothstep(-aa, aa, d_tri);
                if tri_a > 0.002 {
                    blend_over(&mut px, [0.76, 0.46, 0.04, tri_a * 0.85]);
                }
            }
            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Crisp 64x64 SDF glossy white key icon (for Lobby `JOIN CODE` pill button).
fn rasterize_key_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.5 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            // Diagonal key oriented bottom-left blade -> top-right bow
            let d_bow_out = ((nx - 0.64).powi(2) + (ny - 0.34).powi(2)).sqrt() - 0.20;
            let d_bow_in = ((nx - 0.64).powi(2) + (ny - 0.34).powi(2)).sqrt() - 0.085;
            let d_bow = d_bow_out.max(-d_bow_in);
            let d_shaft = dist_segment(nx, ny, 0.20, 0.78, 0.51, 0.47) - 0.058;
            let d_t1 = dist_segment(nx, ny, 0.25, 0.73, 0.33, 0.81) - 0.046;
            let d_t2 = dist_segment(nx, ny, 0.36, 0.62, 0.43, 0.69) - 0.044;
            let d = d_bow.min(d_shaft).min(d_t1).min(d_t2);

            let mut px = [0.0f32; 4];
            let out_a = 1.0 - smoothstep(0.035 - aa, 0.035 + aa, d);
            let in_a = 1.0 - smoothstep(-aa, aa, d);
            if out_a > 0.002 {
                blend_over(&mut px, [0.04, 0.16, 0.42, out_a * 0.90]);
            }
            if in_a > 0.002 {
                let g = lerp(1.00, 0.86, ny);
                blend_over(&mut px, [g * 0.96, g * 0.99, 1.0, in_a]);
            }
            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Crisp 64x64 SDF waving checkered racing flag icon (for Lobby `SOLO RACE` pill button).
fn rasterize_flag_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.5 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let mut px = [0.0f32; 4];

            // Slightly tilted flag pole on the left
            let d_pole = dist_segment(nx, ny, 0.24, 0.20, 0.34, 0.82) - 0.036;
            let p_out = 1.0 - smoothstep(0.030 - aa, 0.030 + aa, d_pole);
            let p_in = 1.0 - smoothstep(-aa, aa, d_pole);
            if p_out > 0.002 {
                blend_over(&mut px, [0.03, 0.18, 0.38, p_out * 0.92]);
            }
            if p_in > 0.002 {
                blend_over(&mut px, [0.95, 0.99, 1.0, p_in]);
            }

            // Crisp waving checkered cloth attached to upper pole
            let wave = ((nx - 0.28) * 11.0).sin() * 0.032;
            let fx = nx - 0.56;
            let fy = ny - (0.37 + wave);
            let d_flag = sd_rounded_box(fx, fy, 0.27, 0.17, 0.025);
            let f_out = 1.0 - smoothstep(0.030 - aa, 0.030 + aa, d_flag);
            let f_in = 1.0 - smoothstep(-aa, aa, d_flag);
            if f_out > 0.002 {
                blend_over(&mut px, [0.03, 0.18, 0.38, f_out * 0.92]);
            }
            if f_in > 0.002 {
                let gx = ((fx + 0.27) / 0.135).floor() as i32;
                let gy = ((fy + 0.17) / 0.114).floor() as i32;
                let dark = ((gx + gy) & 1) == 0;
                let col = if dark {
                    [0.06, 0.30, 0.54, f_in]
                } else {
                    [0.99, 1.00, 1.00, f_in]
                };
                blend_over(&mut px, col);
            }
            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

/// Crisp 64x64 SDF dark-sapphire circular dual refresh arrows icon (for Lobby `REFRESH` pearl button).
/// Crisp 64x64 SDF stopwatch / chronometer icon for the Lobby `计时赛` (`Time Attack`) button.
fn rasterize_timer_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.4 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let cx = 0.50;
            let cy = 0.56;
            let dx = nx - cx;
            let dy = ny - cy;
            let r = (dx * dx + dy * dy).sqrt();

            // Top plunger crown + stem + right side pusher button
            let d_crown = sd_rounded_box(nx - cx, ny - 0.135, 0.115, 0.036, 0.022);
            let d_stem = sd_rounded_box(nx - cx, ny - 0.195, 0.045, 0.045, 0.015);
            let d_side = dist_segment(nx, ny, 0.72, 0.34, 0.80, 0.26) - 0.038;
            // Circular stopwatch bezel + recessed light dial
            let d_bezel = r - 0.335;
            let d_body = d_bezel.min(d_crown).min(d_stem).min(d_side);
            let d_dial = r - 0.245;

            // Crisp clock hands (12 o'clock upright + 2 o'clock stopwatch needle)
            let d_hand1 = dist_segment(nx, ny, cx, cy, cx, cy - 0.165) - 0.024;
            let d_hand2 = dist_segment(nx, ny, cx, cy, cx + 0.130, cy - 0.085) - 0.022;
            let d_hub = r - 0.042;
            let d_hands = d_hand1.min(d_hand2).min(d_hub);

            let outline_a = 1.0 - smoothstep(0.032 - aa, 0.032 + aa, d_body);
            let body_a = 1.0 - smoothstep(-aa, aa, d_body);
            let dial_a = 1.0 - smoothstep(-aa, aa, d_dial);
            let hands_a = 1.0 - smoothstep(-aa, aa, d_hands);

            let mut px = [0.0f32; 4];
            if outline_a > 0.002 {
                blend_over(&mut px, [0.04, 0.10, 0.24, outline_a * 0.92]);
            }
            if body_a > 0.002 {
                let t = clamp01((ny - 0.12) / 0.78);
                blend_over(
                    &mut px,
                    [lerp(0.96, 0.76, t), lerp(0.99, 0.90, t), 1.0, body_a],
                );
            }
            if dial_a > 0.002 {
                let t = clamp01((ny - 0.32) / 0.48);
                blend_over(
                    &mut px,
                    [lerp(0.14, 0.08, t), lerp(0.32, 0.20, t), lerp(0.62, 0.44, t), dial_a],
                );
            }
            if hands_a > 0.002 {
                blend_over(&mut px, [1.0, 0.92, 0.42, hands_a]);
            }
            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

fn rasterize_refresh_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.5 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            // Upper clockwise arc + arrowhead on right
            let d_a1 = dist_arc(nx, ny, 0.50, 0.50, 0.27, 0.27, 210.0, 352.0) - 0.056;
            let d_h1 = sd_triangle(nx, ny, 0.84, 0.48, 0.66, 0.30, 0.85, 0.26) - 0.012;
            // Lower clockwise arc + arrowhead on left
            let d_a2 = dist_arc(nx, ny, 0.50, 0.50, 0.27, 0.27, 30.0, 172.0) - 0.056;
            let d_h2 = sd_triangle(nx, ny, 0.16, 0.52, 0.34, 0.70, 0.15, 0.74) - 0.012;
            let d = d_a1.min(d_h1).min(d_a2).min(d_h2);

            let in_a = 1.0 - smoothstep(-aa, aa, d);
            if in_a > 0.002 {
                let t = clamp01((ny - 0.18) / 0.64);
                write_px(
                    &mut buf,
                    sz,
                    x,
                    y,
                    [lerp(0.14, 0.08, t), lerp(0.28, 0.18, t), lerp(0.54, 0.38, t), in_a],
                );
            }
        }
    }
    buf
}

/// Crisp 64x64 SDF golden 3-point Host crown icon (sits next to room owner's name on Hero card!).
fn rasterize_crown_icon(sz: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (sz * sz * 4) as usize];
    let f = sz as f32;
    let aa = 1.5 / f;

    for y in 0..sz {
        let ny = (y as f32 + 0.5) / f;
        for x in 0..sz {
            let nx = (x as f32 + 0.5) / f;
            let d_base = sd_rounded_box(nx - 0.50, ny - 0.72, 0.32, 0.075, 0.032);
            let d_left = sd_triangle(nx, ny, 0.16, 0.34, 0.38, 0.70, 0.18, 0.70) - 0.012;
            let d_mid = sd_triangle(nx, ny, 0.50, 0.22, 0.68, 0.70, 0.32, 0.70) - 0.012;
            let d_right = sd_triangle(nx, ny, 0.84, 0.34, 0.82, 0.70, 0.62, 0.70) - 0.012;
            let d_jewel1 = ((nx - 0.16).powi(2) + (ny - 0.31).powi(2)).sqrt() - 0.055;
            let d_jewel2 = ((nx - 0.50).powi(2) + (ny - 0.20).powi(2)).sqrt() - 0.062;
            let d_jewel3 = ((nx - 0.84).powi(2) + (ny - 0.31).powi(2)).sqrt() - 0.055;
            let d = d_base
                .min(d_left)
                .min(d_mid)
                .min(d_right)
                .min(d_jewel1)
                .min(d_jewel2)
                .min(d_jewel3);

            let mut px = [0.0f32; 4];
            let out_a = 1.0 - smoothstep(0.036 - aa, 0.036 + aa, d);
            let in_a = 1.0 - smoothstep(-aa, aa, d);
            if out_a > 0.002 {
                blend_over(&mut px, [0.36, 0.18, 0.02, out_a]);
            }
            if in_a > 0.002 {
                let t = clamp01((ny - 0.18) / 0.62);
                let hi = (1.0 - smoothstep(0.18, 0.48, ny)) * 0.22;
                blend_over(
                    &mut px,
                    [
                        clamp01(lerp(1.00, 0.90, t) + hi * 0.3),
                        clamp01(lerp(0.88, 0.60, t) + hi * 0.4),
                        clamp01(lerp(0.28, 0.06, t) + hi * 0.4),
                        in_a,
                    ],
                );
            }
            if px[3] > 0.002 {
                write_px(&mut buf, sz, x, y, px);
            }
        }
    }
    buf
}

#[inline]
fn is_kart_ui_font(font: UiTexMeta) -> bool {
    font.width == UI_FONT_W && font.height == UI_FONT_H
}

#[inline]
fn kart_ui_slot(ch: char) -> Option<u32> {
    let code = ch as u32;
    if (0x20..=0x7E).contains(&code) {
        Some(code - 0x20)
    } else if ch == '•' {
        Some((b'*' as u32) - 0x20)
    } else {
        Some((b'?' as u32) - 0x20)
    }
}

#[inline]
fn kart_ui_advance_ratio(ch: char) -> f32 {
    kart_ui_slot(ch)
        .and_then(|s| KART_UI_ADVANCES.get(s as usize).copied())
        .unwrap_or(0.36)
}

/// Measures width in screen pixels of `text` rendered with the racing banner font at `height_px`.
pub fn measure_hd_text(height_px: f32, text: &str) -> f32 {
    let mut w = 0.0f32;
    for ch in text.chars() {
        w += glyph_advance_ratio(ch) * height_px;
    }
    w
}

/// Measures width in screen pixels of `text` using the KartRider UI font + CJK/Unicode metrics.
pub fn measure_ui_font_text(height_px: f32, text: &str) -> f32 {
    text.chars()
        .map(|ch| {
            if ch as u32 > 0x7E {
                if let Some((_, adv)) = cjk_slot(ch) {
                    adv * height_px
                } else if let Some((_, adv)) = namefont_slot(ch) {
                    adv * height_px
                } else {
                    0.96 * height_px
                }
            } else {
                kart_ui_advance_ratio(ch) * height_px
            }
        })
        .sum()
}

/// Measures width in screen pixels of `text` for a specific font atlas (`ui_font`, `ui_font_clean`, or racing `font`).
pub fn measure_hd_text_for(font: UiTexMeta, height_px: f32, text: &str) -> f32 {
    if is_kart_ui_font(font) {
        measure_ui_font_text(height_px, text)
    } else {
        measure_hd_text(height_px, text)
    }
}

/// Emits Retina-crisp text quads using Nexon's official KartRider UI atlas (ASCII) seamlessly
/// paired with the Retina Noto Sans CJK SC Bold CJK atlas (full CJK/Hangul/kana coverage), or the italic racing banner font.
#[allow(clippy::too_many_arguments)]
pub fn draw_hd_text(
    quads: &mut Vec<UiQuad>,
    font: UiTexMeta,
    x: f32,
    y: f32,
    height_px: f32,
    text: &str,
    color: [f32; 4],
) {
    let is_ui = is_kart_ui_font(font);
    let (cols, rows, atlas_w, atlas_h) = if is_ui {
        (UI_FONT_COLS, UI_FONT_ROWS, UI_FONT_W, UI_FONT_H)
    } else {
        (FONT_COLS, FONT_ROWS, FONT_W, FONT_H)
    };
    let cjk_tex_id = if is_ui {
        resolve_cjk_font_id(font.id)
    } else {
        None
    };
    let mut cx = x;
    let sy = y.round();
    let cell_u = 1.0 / cols as f32;
    let cell_v = 1.0 / rows as f32;
    let pad_u = if is_ui { 2.0 } else { 0.5 } / atlas_w as f32;
    let pad_v = if is_ui { 2.0 } else { 0.5 } / atlas_h as f32;

    let cjk_cell_u = 1.0 / CJK_COLS as f32;
    let cjk_cell_v = 1.0 / CJK_ROWS as f32;
    let cjk_pad_u = 1.0 / CJK_ATLAS_W as f32;
    let cjk_pad_v = 1.0 / CJK_ATLAS_H as f32;

    // Fast path for pure ASCII or non-UI fonts: single pass, 1 texture batch.
    if !is_ui || cjk_tex_id.is_none() || text.is_ascii() {
        for ch in text.chars() {
            let (slot_opt, adv_ratio) = if is_ui {
                (kart_ui_slot(ch), kart_ui_advance_ratio(ch))
            } else {
                (glyph_slot(ch).map(|s| s as u32), glyph_advance_ratio(ch))
            };
            let adv = adv_ratio * height_px;
            if ch != ' ' {
                if let Some(slot) = slot_opt {
                    let col = slot % cols;
                    let row = slot / cols;
                    let u0 = col as f32 * cell_u + pad_u;
                    let v0 = row as f32 * cell_v + pad_v;
                    let u1 = (col + 1) as f32 * cell_u - pad_u;
                    let v1 = (row + 1) as f32 * cell_v - pad_v;
                    let gx = cx + (adv - height_px) * 0.5;
                    quads.push(UiQuad::sprite(
                        font.id,
                        gx,
                        sy,
                        height_px,
                        height_px,
                        [u0, v0, u1, v1],
                        color,
                    ));
                }
            }
            cx += adv;
        }
        return;
    }

    // Multi-pass emit for mixed CJK + ASCII strings (non-overlapping horizontal columns):
    // emits all ASCII glyphs (font.id) first, then all CJK glyphs (cjk_id), then any
    // remaining Unicode nickname characters (Hangul/kana/full CJK) via the fallback atlas.
    let cjk_id = cjk_tex_id.expect("checked above");
    let name_id = resolve_namefont_id(font.id);
    let mut has_cjk = false;
    let mut has_name = false;
    let start_x = cx;
    for ch in text.chars() {
        if ch as u32 > 0x7E {
            if let Some((_, adv_ratio)) = cjk_slot(ch) {
                has_cjk = true;
                cx += adv_ratio * height_px;
                continue;
            }
            if let Some((_, adv_ratio)) = namefont_slot(ch) {
                has_name = true;
                cx += adv_ratio * height_px;
                continue;
            }
        }
        let (slot_opt, adv_ratio) = (kart_ui_slot(ch), kart_ui_advance_ratio(ch));
        let adv = adv_ratio * height_px;
        if ch != ' ' {
            if let Some(slot) = slot_opt {
                let col = slot % cols;
                let row = slot / cols;
                let u0 = col as f32 * cell_u + pad_u;
                let v0 = row as f32 * cell_v + pad_v;
                let u1 = (col + 1) as f32 * cell_u - pad_u;
                let v1 = (row + 1) as f32 * cell_v - pad_v;
                let gx = cx + (adv - height_px) * 0.5;
                quads.push(UiQuad::sprite(
                    font.id,
                    gx,
                    sy,
                    height_px,
                    height_px,
                    [u0, v0, u1, v1],
                    color,
                ));
            }
        }
        cx += adv;
    }
    if has_cjk {
        let mut cx2 = start_x;
        let gsz = height_px * 1.06;
        let gy = sy - height_px * 0.04;
        for ch in text.chars() {
            if ch as u32 > 0x7E {
                if let Some((slot, adv_ratio)) = cjk_slot(ch) {
                    let adv = adv_ratio * height_px;
                    let col = slot % CJK_COLS;
                    let row = slot / CJK_COLS;
                    let u0 = col as f32 * cjk_cell_u + cjk_pad_u;
                    let v0 = row as f32 * cjk_cell_v + cjk_pad_v;
                    let u1 = (col + 1) as f32 * cjk_cell_u - cjk_pad_u;
                    let v1 = (row + 1) as f32 * cjk_cell_v - cjk_pad_v;
                    let gx = cx2 + (adv - gsz) * 0.5;
                    quads.push(UiQuad::sprite(
                        cjk_id,
                        gx,
                        gy,
                        gsz,
                        gsz,
                        [u0, v0, u1, v1],
                        color,
                    ));
                    cx2 += adv;
                    continue;
                }
                if let Some((_, adv_ratio)) = namefont_slot(ch) {
                    cx2 += adv_ratio * height_px;
                    continue;
                }
            }
            cx2 += kart_ui_advance_ratio(ch) * height_px;
        }
    }
    if has_name {
        if let Some(name_id) = name_id {
            let mut cx3 = start_x;
            let gsz = height_px * 1.06;
            let gy = sy - height_px * 0.04;
            let nf_cell_u = 1.0 / NAMEFONT_COLS as f32;
            let nf_cell_v = 1.0 / NAMEFONT_ROWS as f32;
            let nf_pad_u = 1.0 / NAMEFONT_ATLAS_W as f32;
            let nf_pad_v = 1.0 / NAMEFONT_ATLAS_H as f32;
            for ch in text.chars() {
                if ch as u32 > 0x7E {
                    if let Some((slot, adv_ratio)) = namefont_slot(ch) {
                        let adv = adv_ratio * height_px;
                        let col = slot % NAMEFONT_COLS;
                        let row = slot / NAMEFONT_COLS;
                        let u0 = col as f32 * nf_cell_u + nf_pad_u;
                        let v0 = row as f32 * nf_cell_v + nf_pad_v;
                        let u1 = (col + 1) as f32 * nf_cell_u - nf_pad_u;
                        let v1 = (row + 1) as f32 * nf_cell_v - nf_pad_v;
                        let gx = cx3 + (adv - gsz) * 0.5;
                        quads.push(UiQuad::sprite(
                            name_id,
                            gx,
                            gy,
                            gsz,
                            gsz,
                            [u0, v0, u1, v1],
                            color,
                        ));
                        cx3 += adv;
                        continue;
                    }
                    if let Some((_, adv_ratio)) = cjk_slot(ch) {
                        cx3 += adv_ratio * height_px;
                        continue;
                    }
                }
                cx3 += kart_ui_advance_ratio(ch) * height_px;
            }
        }
    }
}

/// Right-aligned variant of `draw_hd_text` ending cleanly at `right_x`.
pub fn draw_hd_text_right(
    quads: &mut Vec<UiQuad>,
    font: UiTexMeta,
    right_x: f32,
    y: f32,
    height_px: f32,
    text: &str,
    color: [f32; 4],
) {
    let w = measure_hd_text_for(font, height_px, text);
    draw_hd_text(quads, font, right_x - w, y, height_px, text, color);
}

/// Center-aligned variant of `draw_hd_text` centered horizontally around `center_x`.
pub fn draw_hd_text_center(
    quads: &mut Vec<UiQuad>,
    font: UiTexMeta,
    center_x: f32,
    y: f32,
    height_px: f32,
    text: &str,
    color: [f32; 4],
) {
    let w = measure_hd_text_for(font, height_px, text);
    draw_hd_text(quads, font, center_x - w * 0.5, y, height_px, text, color);
}

#[inline]
fn kart_banner_advance_ratio(ch: char) -> f32 {
    kart_ui_slot(ch)
        .and_then(|s| KART_BANNER_ADVANCES.get(s as usize).copied())
        .unwrap_or(0.46)
}

/// Measures width in screen pixels of `text` rendered with the thick-outlined KartRider racing banner atlas.
pub fn measure_banner_text(height_px: f32, text: &str) -> f32 {
    text.chars()
        .map(|ch| kart_banner_advance_ratio(ch) * height_px)
        .sum()
}

/// Emits centered Retina-crisp arcade banner text (`READY`, `3`, `2`, `1`, `GO!`, `10..1`, `FINISH!`, `WRONG WAY!`)
/// using Nexon's official `KartriderKor-Bold` styled with sporty racing italic, thick dark outline, and glossy bevel.
#[allow(clippy::too_many_arguments)]
pub fn draw_banner_text_center(
    quads: &mut Vec<UiQuad>,
    font: UiTexMeta,
    center_x: f32,
    y: f32,
    height_px: f32,
    text: &str,
    color: [f32; 4],
) {
    let total_w = measure_banner_text(height_px, text);
    let mut cx = center_x - total_w * 0.5;
    let sy = y.round();
    let cell_u = 1.0 / UI_FONT_COLS as f32;
    let cell_v = 1.0 / UI_FONT_ROWS as f32;
    let pad_u = 2.0 / UI_FONT_W as f32;
    let pad_v = 2.0 / UI_FONT_H as f32;
    for ch in text.chars() {
        let adv = kart_banner_advance_ratio(ch) * height_px;
        if ch != ' ' {
            if let Some(slot) = kart_ui_slot(ch) {
                let col = slot % UI_FONT_COLS;
                let row = slot / UI_FONT_COLS;
                let u0 = col as f32 * cell_u + pad_u;
                let v0 = row as f32 * cell_v + pad_v;
                let u1 = (col + 1) as f32 * cell_u - pad_u;
                let v1 = (row + 1) as f32 * cell_v - pad_v;
                let gx = cx + (adv - height_px) * 0.5;
                quads.push(UiQuad::sprite(
                    font.id,
                    gx,
                    sy,
                    height_px,
                    height_px,
                    [u0, v0, u1, v1],
                    color,
                ));
            }
        }
        cx += adv;
    }
}

/// Draws a crisp 9-slice scalable rounded button or panel without corner distortion across
/// both 1x non-Retina and 2x/3x Retina viewports.
#[allow(clippy::too_many_arguments)]
pub fn draw_nine_slice(
    quads: &mut Vec<UiQuad>,
    tex: UiTexMeta,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    cap_x: f32,
    cap_y: f32,
    tint: [f32; 4],
) {
    let cx = cap_x.min(w * 0.48);
    let cy = cap_y.min(h * 0.48);
    // Corner UV caps depend solely on the texture's own SDF corner radius (invariant to viewport DPI!).
    let tex_w = tex.width.max(1) as f32;
    let tex_h = tex.height.max(1) as f32;
    let tex_corner = (tex_w.min(tex_h) * 0.34).min(48.0);
    let u_cap = (tex_corner / tex_w).clamp(0.06, 0.44);
    let v_cap = (tex_corner / tex_h).clamp(0.06, 0.44);
    let xs = [x, x + cx, x + w - cx, x + w];
    let ys = [y, y + cy, y + h - cy, y + h];
    let us = [0.0, u_cap, 1.0 - u_cap, 1.0];
    let vs = [0.0, v_cap, 1.0 - v_cap, 1.0];
    for row in 0..3 {
        let rh = ys[row + 1] - ys[row];
        if rh <= 0.1 {
            continue;
        }
        for col in 0..3 {
            let cw = xs[col + 1] - xs[col];
            if cw <= 0.1 {
                continue;
            }
            quads.push(UiQuad::sprite(
                tex.id,
                xs[col],
                ys[row],
                cw,
                rh,
                [us[col], vs[row], us[col + 1], vs[row + 1]],
                tint,
            ));
        }
    }
}

// ---------------------------------------------------------------------------
// 4x Retina Tachometer Sub-Element Atlas (digits, N2O badges, needle, jewel)
// ---------------------------------------------------------------------------

pub const TACHO_FX_W: u32 = 560;
pub const TACHO_FX_H: u32 = 464;

fn rasterize_tacho_fx_atlas() -> Vec<u8> {
    let w = TACHO_FX_W;
    let h = TACHO_FX_H;
    let mut buf = vec![0u8; (w * h * 4) as usize];

    // 7-segment bitmasks: bit0=A(top), 1=B(UR), 2=C(LR), 3=D(bot), 4=E(LL), 5=F(UL), 6=G(mid)
    const SEG7: [u8; 10] = [
        0b011_1111, // 0
        0b000_0110, // 1
        0b101_1011, // 2
        0b100_1111, // 3
        0b110_0110, // 4
        0b110_1101, // 5
        0b111_1101, // 6
        0b000_0111, // 7
        0b111_1111, // 8
        0b110_1111, // 9
    ];

    let paint_led_sdf = |buf: &mut [u8], px: u32, py: u32, dist: f32, stroke_r: f32, glow_r: f32, alpha_scale: f32| {
        let core = 1.0 - smoothstep(stroke_r - 0.7, stroke_r + 0.7, dist);
        let glow_t = (1.0 - ((dist - stroke_r) / glow_r).clamp(0.0, 1.0)).max(0.0);
        let glow = glow_t * glow_t * 0.62;
        let a = core.max(glow) * alpha_scale;
        if a > 0.002 {
            // Bright incandescent core + luminous outer aura (tintable via UiQuad::color)
            let bright = lerp(0.88, 1.0, core);
            write_px(buf, w, px, py, [bright, bright, bright, a]);
        }
    };

    // Row 0 (`y = 0..88`, 10 cells of `50x88`): Slanted 7-segment LED digits `0..9` (`cotton` & `pylon`)
    for d in 0..10u32 {
        let mask = SEG7[d as usize];
        let ox = d * 50;
        for ly in 0..88u32 {
            for lx in 0..50u32 {
                let y = ly as f32 + 0.5;
                // Italic slant rightwards at top
                let sx = (lx as f32 + 0.5) + (y - 44.0) * 0.14;
                let mut md = f32::MAX;
                if (mask & (1 << 0)) != 0 {
                    md = md.min(dist_segment(sx, y, 15.0, 14.5, 35.0, 14.5)); // A
                }
                if (mask & (1 << 1)) != 0 {
                    md = md.min(dist_segment(sx, y, 38.0, 18.0, 38.0, 40.5)); // B
                }
                if (mask & (1 << 2)) != 0 {
                    md = md.min(dist_segment(sx, y, 38.0, 47.5, 38.0, 70.0)); // C
                }
                if (mask & (1 << 3)) != 0 {
                    md = md.min(dist_segment(sx, y, 15.0, 73.5, 35.0, 73.5)); // D
                }
                if (mask & (1 << 4)) != 0 {
                    md = md.min(dist_segment(sx, y, 12.0, 47.5, 12.0, 70.0)); // E
                }
                if (mask & (1 << 5)) != 0 {
                    md = md.min(dist_segment(sx, y, 12.0, 18.0, 12.0, 40.5)); // F
                }
                if (mask & (1 << 6)) != 0 {
                    md = md.min(dist_segment(sx, y, 15.0, 44.0, 35.0, 44.0)); // G
                }
                paint_led_sdf(&mut buf, ox + lx, ly, md, 3.2, 6.5, 1.0);
            }
        }
    }

    // Row 1 (`y = 92..168`, 11 cells of `50x76`): Wide boxy sci-fi LCD digits `0..9` (`bike` & `angel`)
    // + cell 10 (`x = 500..550`) = Angel's signature heart-inside-`0`!
    for d in 0..11u32 {
        let mask = if d == 10 { SEG7[0] } else { SEG7[d as usize] };
        let ox = d * 50;
        let oy = 92u32;
        for ly in 0..76u32 {
            for lx in 0..50u32 {
                let x = lx as f32 + 0.5;
                let y = ly as f32 + 0.5;
                let mut md = f32::MAX;
                if d == 1 {
                    // Clean centered boxy `1` with top serif (matches original bike/angel `1`)
                    md = md.min(dist_segment(x, y, 29.0, 14.0, 29.0, 62.0));
                    md = md.min(dist_segment(x, y, 20.0, 14.0, 29.0, 14.0));
                } else {
                    // Connected rounded-square futuristic segments (no gaps between corners!)
                    if (mask & (1 << 0)) != 0 {
                        md = md.min(dist_segment(x, y, 10.5, 14.0, 39.5, 14.0)); // A
                    }
                    if (mask & (1 << 1)) != 0 {
                        md = md.min(dist_segment(x, y, 39.5, 14.0, 39.5, 38.0)); // B
                    }
                    if (mask & (1 << 2)) != 0 {
                        md = md.min(dist_segment(x, y, 39.5, 38.0, 39.5, 62.0)); // C
                    }
                    if (mask & (1 << 3)) != 0 {
                        md = md.min(dist_segment(x, y, 10.5, 62.0, 39.5, 62.0)); // D
                    }
                    if (mask & (1 << 4)) != 0 {
                        md = md.min(dist_segment(x, y, 10.5, 38.0, 10.5, 62.0)); // E
                    }
                    if (mask & (1 << 5)) != 0 {
                        md = md.min(dist_segment(x, y, 10.5, 14.0, 10.5, 38.0)); // F
                    }
                    if (mask & (1 << 6)) != 0 {
                        md = md.min(dist_segment(x, y, 10.5, 38.0, 39.5, 38.0)); // G
                    }
                    if d == 7 {
                        md = md.min(dist_segment(x, y, 10.5, 14.0, 10.5, 25.0)); // short hook on 7
                    }
                    if d == 10 {
                        // Cute tiny heart inside Angel's `0` (`cx = 25, cy = 38`)
                        let hx = (x - 25.0) / 7.2;
                        let hy = -(y - 39.5) / 7.2;
                        let a = hx * hx + hy * hy - 0.68;
                        let h_imp = a * a * a - hx * hx * hy * hy * hy;
                        if h_imp < 0.08 {
                            md = md.min((h_imp.max(0.0) * 6.0).min(2.2));
                        }
                    }
                }
                paint_led_sdf(&mut buf, ox + lx, oy + ly, md, 3.6, 6.2, 1.0);
            }
        }
    }

    // Row 2 (`y = 176..256`): Slanted & Boxy `N2O` off/on badges
    let draw_n2o_badge = |buf: &mut [u8], ox: u32, oy: u32, slanted: bool, lit: bool| {
        let bw = 144u32;
        let bh = 38u32;
        let stroke = if lit { 3.1 } else { 1.9 };
        let glow = if lit { 6.5 } else { 2.5 };
        let a_scale = if lit { 1.0 } else { 0.62 };
        for ly in 0..bh {
            for lx in 0..bw {
                let y = ly as f32 + 0.5;
                let x = (lx as f32 + 0.5) + if slanted { (y - 19.0) * 0.16 } else { 0.0 };
                let mut md = f32::MAX;
                // Letter 'N' (`x = 16..46, y = 7..31`)
                md = md.min(dist_segment(x, y, 16.0, 7.5, 16.0, 30.5));
                md = md.min(dist_segment(x, y, 45.0, 7.5, 45.0, 30.5));
                if slanted {
                    md = md.min(dist_segment(x, y, 16.0, 7.5, 45.0, 30.5));
                } else {
                    md = md.min(dist_segment(x, y, 16.0, 7.5, 45.0, 7.5));
                }
                // Digit '2' (`x = 58..86, y = 11..31`)
                md = md.min(dist_segment(x, y, 59.0, 12.0, 84.0, 12.0));
                md = md.min(dist_segment(x, y, 84.0, 12.0, 84.0, 21.0));
                md = md.min(dist_segment(x, y, 59.0, 21.0, 84.0, 21.0));
                md = md.min(dist_segment(x, y, 59.0, 21.0, 59.0, 30.5));
                md = md.min(dist_segment(x, y, 59.0, 30.5, 84.0, 30.5));
                // Letter 'O' (`x = 98..126, y = 7.5..30.5`)
                md = md.min(dist_segment(x, y, 99.0, 7.5, 125.0, 7.5));
                md = md.min(dist_segment(x, y, 125.0, 7.5, 125.0, 30.5));
                md = md.min(dist_segment(x, y, 99.0, 30.5, 125.0, 30.5));
                md = md.min(dist_segment(x, y, 99.0, 7.5, 99.0, 30.5));

                paint_led_sdf(buf, ox + lx, oy + ly, md, stroke, glow, a_scale);
            }
        }
    };
    draw_n2o_badge(&mut buf, 0, 176, true, false);
    draw_n2o_badge(&mut buf, 0, 216, true, true);
    draw_n2o_badge(&mut buf, 152, 176, false, false);
    draw_n2o_badge(&mut buf, 152, 216, false, true);

    // Row 2 right (`x = 320..548, y = 188..244`, `228x56`): Glossy tapered 3D needle pointing LEFT.
    // Pivot sits at `(202, 28)` inside the `228x56` rect (`u_pivot = 202/228`, `v_pivot = 0.5`).
    {
        let ox = 320u32;
        let oy = 188u32;
        let nw = 228u32;
        let nh = 56u32;
        let tip_x = 12.0f32;
        let butt_x = 216.0f32;
        let cy = 28.0f32;
        for ly in 0..nh {
            for lx in 0..nw {
                let x = lx as f32 + 0.5;
                let y = ly as f32 + 0.5;
                let t = ((x - tip_x) / (butt_x - tip_x)).clamp(0.0, 1.0);
                // Smoothly tapered half-thickness: 2.2px at tip -> 10.5px at hub butt
                let half_h = lerp(2.2, 10.5, t.powf(0.82));
                // Distance from tapered capsule
                let dx_end = if x < tip_x {
                    tip_x - x
                } else if x > butt_x {
                    x - butt_x
                } else {
                    0.0
                };
                let dy = (y - cy).abs();
                let sd = if dx_end > 0.0 {
                    (dx_end * dx_end + (dy - half_h).max(0.0).powi(2)).sqrt() - 0.5
                } else {
                    dy - half_h
                };
                let edge_a = 1.0 - smoothstep(1.8, 3.2, sd);
                if edge_a > 0.002 {
                    // Outer dark metallic contour (`sd in [0.0..2.2]`)
                    let rim_k = smoothstep(-0.6, 1.4, sd);
                    // 3D beveled shading across thickness (`ny = -1` top highlight .. `+1` bottom shadow)
                    let ny = ((y - cy) / half_h.max(1.0)).clamp(-1.0, 1.0);
                    let spec = (-((ny + 0.35) * 2.6).powi(2)).exp();
                    let base_l = lerp(0.95, 0.52, (ny + 1.0) * 0.5);
                    let lum = (base_l + spec * 0.42).min(1.0);
                    let r = lerp(lum, 0.08, rim_k);
                    let g = lerp(lum, 0.06, rim_k);
                    let b = lerp(lum, 0.07, rim_k);
                    write_px(&mut buf, w, ox + lx, oy + ly, [r, g, b, edge_a]);
                }
            }
        }
    }

    // Row 3 left (`x = 8..104, y = 264..360`, `96x96`): Glossy 3D spherical center jewel cap
    {
        let ox = 8u32;
        let oy = 264u32;
        let sz = 96u32;
        let c = 48.0f32;
        let r_outer = 43.0f32;
        for ly in 0..sz {
            for lx in 0..sz {
                let dx = (lx as f32 + 0.5) - c;
                let dy = (ly as f32 + 0.5) - c;
                let dist = (dx * dx + dy * dy).sqrt();
                let a = 1.0 - smoothstep(r_outer - 1.2, r_outer + 1.0, dist);
                if a > 0.002 {
                    let rn = (dist / r_outer).clamp(0.0, 1.0);
                    // Dark chrome bezel rim (`rn > 0.84`), smooth 3D shaded dome inside
                    let rim = smoothstep(0.80, 0.92, rn);
                    let shade = (1.0 - rn * rn * 0.58).max(0.22);
                    // Upper-left crisp glassy specular oval
                    let sx = (dx + 12.0) / 14.0;
                    let sy = (dy + 14.0) / 10.0;
                    let spec = (-(sx * sx + sy * sy) * 1.4).exp() * 0.88;
                    // Subtle lower crescent bounce light
                    let bx = dx / 22.0;
                    let by = (dy - 19.0) / 10.0;
                    let bounce = (-(bx * bx + by * by) * 1.6).exp() * 0.28;
                    let body_l = (shade + bounce).min(1.0);
                    let mut rgb = [
                        lerp(body_l, 0.14, rim),
                        lerp(body_l, 0.14, rim),
                        lerp(body_l, 0.16, rim),
                    ];
                    // Add pure white glass specular on top (slightly tintable so red/pink jewel shines)
                    for ch in &mut rgb {
                        *ch = (*ch + spec * (1.0 - rim)).min(1.0);
                    }
                    write_px(&mut buf, w, ox + lx, oy + ly, [rgb[0], rgb[1], rgb[2], a]);
                }
            }
        }
    }

    // Row 3 mid (`x = 112..208, y = 264..360`, `96x96`): Soft radial neon glow bloom
    {
        let ox = 112u32;
        let oy = 264u32;
        let sz = 96u32;
        let c = 48.0f32;
        for ly in 0..sz {
            for lx in 0..sz {
                let dx = ((lx as f32 + 0.5) - c) / 44.0;
                let dy = ((ly as f32 + 0.5) - c) / 44.0;
                let r2 = dx * dx + dy * dy;
                if r2 < 1.0 {
                    let g = (-4.2 * r2).exp() * (1.0 - r2);
                    write_px(&mut buf, w, ox + lx, oy + ly, [1.0, 1.0, 1.0, g]);
                }
            }
        }
    }

    // Row 4 (`y = 384..458`, 10 cells of `56x74`): 4x Retina Classic KartRider outlined LCD digits `0..9`
    // Matching iconic `aw_02` 29x38 silhouettes (slashed `0`, serif+foot `1`, slanted `7`, rounded-bar `2..9`)
    // with razor-sharp anti-aliased black outline & tintable pure-white interior.
    for d in 0..10u32 {
        let mask = SEG7[d as usize];
        let ox = d * 56;
        let oy = 384u32;
        let fill_r = 4.2f32;
        let out_r = 7.4f32;
        for ly in 0..74u32 {
            for lx in 0..56u32 {
                let x = lx as f32 + 0.5;
                let y = ly as f32 + 0.5;
                let mut md = f32::MAX;
                if d == 1 {
                    // Iconic `aw_02` bold digital `1` (top-left flag + split vertical stem + horizontal base)
                    md = md.min(dist_segment(x, y, 17.5, 11.5, 28.5, 11.5));
                    md = md.min(dist_segment(x, y, 28.5, 15.0, 28.5, 32.0));
                    md = md.min(dist_segment(x, y, 28.5, 41.5, 28.5, 58.0));
                    md = md.min(dist_segment(x, y, 14.5, 62.5, 41.5, 62.5));
                } else if d == 7 {
                    // Iconic `aw_02` slanted digital `7` (top bar + angled diagonal stem)
                    md = md.min(dist_segment(x, y, 13.5, 11.5, 42.5, 11.5));
                    md = md.min(dist_segment(x, y, 42.5, 16.0, 34.5, 32.5));
                    md = md.min(dist_segment(x, y, 30.5, 41.5, 21.5, 62.0));
                } else {
                    if (mask & (1 << 0)) != 0 {
                        md = md.min(dist_segment(x, y, 17.5, 11.5, 38.5, 11.5)); // A
                    }
                    if (mask & (1 << 1)) != 0 {
                        md = md.min(dist_segment(x, y, 44.0, 17.0, 44.0, 31.5)); // B
                    }
                    if (mask & (1 << 2)) != 0 {
                        md = md.min(dist_segment(x, y, 44.0, 42.5, 44.0, 57.0)); // C
                    }
                    if (mask & (1 << 3)) != 0 {
                        md = md.min(dist_segment(x, y, 17.5, 62.5, 38.5, 62.5)); // D
                    }
                    if (mask & (1 << 4)) != 0 {
                        md = md.min(dist_segment(x, y, 12.0, 42.5, 12.0, 57.0)); // E
                    }
                    if (mask & (1 << 5)) != 0 {
                        md = md.min(dist_segment(x, y, 12.0, 17.0, 12.0, 31.5)); // F
                    }
                    if (mask & (1 << 6)) != 0 {
                        md = md.min(dist_segment(x, y, 17.5, 37.0, 38.5, 37.0)); // G
                    }
                    if d == 0 {
                        // Signature diagonal slash inside Classic `0`
                        let slash_d = dist_segment(x, y, 19.0, 51.0, 37.0, 23.0) + 0.9;
                        md = md.min(slash_d);
                    }
                }
                let a = 1.0 - smoothstep(out_r - 0.85, out_r + 0.85, md);
                if a > 0.002 {
                    let fill = 1.0 - smoothstep(fill_r - 0.75, fill_r + 0.75, md);
                    let lum = lerp(0.05, 1.0, fill);
                    write_px(&mut buf, w, ox + lx, oy + ly, [lum, lum, lum, a]);
                }
            }
        }
    }

    buf
}

#[cfg(test)]
mod namefont_measure_tests {
    use super::*;

    #[test]
    fn ui_text_measure_uses_fallback_glyph_advances() {
        let h = 20.0f32;
        for ch in ['한', 'さ', '张'] {
            let adv = crate::name_font::namefont_slot(ch)
                .map(|(_, a)| a)
                .unwrap_or_else(|| crate::cjk_font::cjk_slot(ch).unwrap().1);
            let w = measure_ui_font_text(h, &ch.to_string());
            assert!((w - adv * h).abs() < 1e-3, "{ch}: {w} vs {}", adv * h);
        }
    }
}
