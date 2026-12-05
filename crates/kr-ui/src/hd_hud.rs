//! Procedural Retina-crisp (SDF anti-aliased) font atlas for dynamic race banners
//! (`READY`, `3/2/1/GO!`, `FINISH!`, `WRONG WAY!`).
//!
//! Zero external font or image dependencies — runs identically on native macOS Metal and WebAssembly.

use kr_render::overlay::{OverlayRenderer, UiQuad, UiTexMeta};
use kr_render::tex::decode_image_bytes;
use wgpu::{Device, Queue};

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
    /// Glossy cobalt-blue KartRider pill button (`01_main_menu.png` taskbar & action buttons).
    pub pill_blue: UiTexMeta,
    /// Glossy orange-gold KartRider START / READY button.
    pub pill_gold: UiTexMeta,
    /// Glossy metallic silver-gray KartRider tab / secondary button.
    pub pill_silver: UiTexMeta,
    /// Glossy crimson-red KartRider danger / cancel / kick button.
    pub pill_red: UiTexMeta,
    /// Metallic silver-chrome rounded KartRider dialog & main window shell.
    pub panel_chrome: UiTexMeta,
    /// Glossy dark-navy KartRider title pill bar.
    pub title_bar: UiTexMeta,
    /// Sky-blue radial sunburst showcase panel for the Waiting Room local Hero card.
    pub hero_showcase: UiTexMeta,
    /// Sunlit Boom Hill procedural summer sky, clouds & emerald hills backdrop behind the main chrome shell.
    pub backdrop_sky: UiTexMeta,
    /// Brushed pearl-silver metallic strip for the classic bottom taskbar.
    pub taskbar_chrome: UiTexMeta,
    /// Retina vector Waiting Room rider slot card (`123:225` aspect at 2x).
    pub rider_card: UiTexMeta,
    /// Retina vector Waiting Room track showcase card (`299:225` aspect at 2x).
    pub track_card: UiTexMeta,
    /// Retina vector Lobby Speed Room directory card (`254:78` aspect at 2x).
    pub lobby_slot_speed: UiTexMeta,
    /// Retina vector Lobby Item Room directory card (`254:78` aspect at 2x).
    pub lobby_slot_item: UiTexMeta,
    /// Retina vector Garage / Kart Picker card (`204:120` aspect at 2x) & gold active/hover variant.
    pub garage_card: UiTexMeta,
    pub garage_card_active: UiTexMeta,
    /// Clean frosted-blue racer silhouette for empty `OPEN` Waiting Room slots.
    pub open_silhouette: UiTexMeta,
    /// Glossy crimson-gold Host checkmark badge (`bossTag` Retina redraw).
    pub host_badge: UiTexMeta,
    /// Glossy orange-gold `READY` capsule ribbon backing.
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
    /// Retina PopKart in-race Esc menu icons (circular blue retry arrow & monitor+room return).
    pub icon_retry: UiTexMeta,
    pub icon_return_room: UiTexMeta,
}

impl HdHudAssets {
    /// Creates a placeholder `HdHudAssets` filled with `meta` for headless unit tests.
    pub fn dummy(meta: UiTexMeta) -> Self {
        Self {
            font: meta,
            ui_font: meta,
            ui_font_clean: meta,
            pill_blue: meta,
            pill_gold: meta,
            pill_silver: meta,
            pill_red: meta,
            panel_chrome: meta,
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
            icon_retry: meta,
            icon_return_room: meta,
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

        let pill_blue_rgba = rasterize_gloss_pill(
            256,
            96,
            [0.24, 0.64, 1.00],
            [0.08, 0.42, 0.88],
            [0.04, 0.25, 0.66],
            [0.03, 0.10, 0.26],
        );
        let pill_blue =
            ov.register_rgba_texture(dev, q, "__hd_pill_blue__", 256, 96, &pill_blue_rgba);

        let pill_gold_rgba = rasterize_gloss_pill(
            256,
            96,
            [0.98, 0.68, 0.10],
            [0.92, 0.46, 0.03],
            [0.74, 0.27, 0.02],
            [0.24, 0.08, 0.02],
        );
        let pill_gold =
            ov.register_rgba_texture(dev, q, "__hd_pill_gold__", 256, 96, &pill_gold_rgba);

        let pill_silver_rgba = rasterize_gloss_pill(
            256,
            96,
            [0.98, 0.99, 1.00],
            [0.84, 0.88, 0.93],
            [0.68, 0.73, 0.81],
            [0.14, 0.18, 0.28],
        );
        let pill_silver =
            ov.register_rgba_texture(dev, q, "__hd_pill_silver__", 256, 96, &pill_silver_rgba);

        let pill_red_rgba = rasterize_gloss_pill(
            256,
            96,
            [0.98, 0.38, 0.36],
            [0.84, 0.14, 0.16],
            [0.58, 0.06, 0.09],
            [0.22, 0.03, 0.05],
        );
        let pill_red =
            ov.register_rgba_texture(dev, q, "__hd_pill_red__", 256, 96, &pill_red_rgba);

        let panel_chrome_rgba = rasterize_chrome_panel(256, 256);
        let panel_chrome =
            ov.register_rgba_texture(dev, q, "__hd_panel_chrome__", 256, 256, &panel_chrome_rgba);

        let title_bar_rgba = rasterize_gloss_pill(
            384,
            72,
            [0.24, 0.36, 0.58],
            [0.11, 0.19, 0.36],
            [0.06, 0.11, 0.24],
            [0.03, 0.06, 0.14],
        );
        let title_bar =
            ov.register_rgba_texture(dev, q, "__hd_title_bar__", 384, 72, &title_bar_rgba);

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

        let garage_card_rgba = rasterize_garage_card(408, 240, false);
        let garage_card =
            ov.register_rgba_texture(dev, q, "__hd_garage_card__", 408, 240, &garage_card_rgba);

        let garage_active_rgba = rasterize_garage_card(408, 240, true);
        let garage_card_active = ov.register_rgba_texture(
            dev,
            q,
            "__hd_garage_card_active__",
            408,
            240,
            &garage_active_rgba,
        );

        let open_sil_rgba = rasterize_open_silhouette(128, 160);
        let open_silhouette = ov.register_rgba_texture(
            dev,
            q,
            "__hd_open_silhouette__",
            128,
            160,
            &open_sil_rgba,
        );

        let host_badge_rgba = rasterize_host_badge(128, 96);
        let host_badge =
            ov.register_rgba_texture(dev, q, "__hd_host_badge__", 128, 96, &host_badge_rgba);

        let ready_badge_rgba = rasterize_gloss_pill(
            256,
            64,
            [1.00, 0.84, 0.24],
            [0.98, 0.56, 0.06],
            [0.84, 0.34, 0.02],
            [0.24, 0.08, 0.02],
        );
        let ready_badge =
            ov.register_rgba_texture(dev, q, "__hd_ready_badge__", 256, 64, &ready_badge_rgba);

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

        Self {
            font,
            ui_font,
            ui_font_clean,
            pill_blue,
            pill_gold,
            pill_silver,
            pill_red,
            panel_chrome,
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
            icon_retry,
            icon_return_room,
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

#[inline]
fn sd_rounded_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = px.abs() - (hx - r);
    let qy = py.abs() - (hy - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// Vector-crisp SDF glossy KartRider pill button with refined modern candy-glass sheen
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
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;
    let r = (hy * 0.56).min(26.0);
    let border_w = 2.8f32;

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
            // Refined top-edge glass crescent (peaks near top, fades smoothly before center text!)
            let gloss_band = (1.0 - smoothstep(0.24, 0.42, v)) * smoothstep(0.04, 0.11, v);
            let top_rim = (1.0 - smoothstep(-border_w - 3.6, -border_w, d))
                * (1.0 - smoothstep(-border_w, -border_w + 1.0, d))
                * (1.0 - smoothstep(0.28, 0.72, v));
            let bot_bounce = smoothstep(0.76, 0.92, v) * (1.0 - smoothstep(0.92, 0.98, v)) * 0.14;
            let spec = (gloss_band * 0.22 + top_rim * 0.34 + bot_bounce).min(0.46);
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
            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], outer_a]);
        }
    }
    buf
}

/// Clean unified rounded Hero showcase card with crisp Retina concentric sky-blue sunburst backdrop.
fn rasterize_hero_showcase(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;
    let r = 16.0f32;
    let border_w = 4.5f32;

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
            // Smooth concentric KartRider sky-blue / ice-white sunburst rings radiating from center
            let dx = (nx - 0.50) * (fw / fh);
            let dy = ny - 0.52;
            let dist = (dx * dx + dy * dy).sqrt();
            let ring = 0.5 + 0.5 * (dist * 38.0).cos();
            let ring_s = smoothstep(0.28, 0.72, ring);
            let center_glow = (1.0 - smoothstep(0.0, 0.65, dist)) * 0.14;
            let sky_r = clamp01(lerp(0.36, 0.90, ring_s) + center_glow);
            let sky_g = clamp01(lerp(0.70, 0.96, ring_s) + center_glow * 0.8);
            let sky_b = clamp01(lerp(0.96, 1.00, ring_s) + center_glow * 0.4);
            // Refined pearl-silver metallic frame with crisp navy outer edge
            let frame_rgb = [
                lerp(0.95, 0.74, ny),
                lerp(0.97, 0.79, ny),
                lerp(1.00, 0.86, ny),
            ];
            let rim = 1.0 - smoothstep(-0.75, 0.75, d + 1.5);
            let outer_rgb = [
                lerp(0.14, frame_rgb[0], rim),
                lerp(0.22, frame_rgb[1], rim),
                lerp(0.36, frame_rgb[2], rim),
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

/// Vector-crisp SDF metallic pearl-silver rounded KartRider dialog & main window shell.
fn rasterize_chrome_panel(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;
    let r = 24.0f32;
    let border_w = 3.2f32;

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
            // Smooth pearl-silver metallic gradient with cool sapphire tint
            let chrome = lerp(0.93, 0.80, v);
            let top_bevel = (1.0 - smoothstep(-border_w - 5.0, -border_w, d))
                * (1.0 - smoothstep(-border_w, -border_w + 0.8, d))
                * (1.0 - smoothstep(-0.1, 0.4, py / fh));
            let bot_bevel = (1.0 - smoothstep(-border_w - 5.0, -border_w, d))
                * (1.0 - smoothstep(-border_w, -border_w + 0.8, d))
                * smoothstep(0.0, 0.4, py / fh);
            let bevel = top_bevel * 0.09 - bot_bevel * 0.08;
            let c_r = (chrome + bevel).clamp(0.0, 1.0);
            let c_g = (chrome + 0.018 + bevel).clamp(0.0, 1.0);
            let c_b = (chrome + 0.048 + bevel).clamp(0.0, 1.0);
            let rgb = [
                lerp(0.11, c_r, inner_a),
                lerp(0.17, c_g, inner_a),
                lerp(0.28, c_b, inner_a),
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

/// Silky brushed metallic pearl-silver vertical gradient strip for the slim bottom taskbar.
fn rasterize_taskbar_chrome(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fh = h as f32;
    for y in 0..h {
        let v = (y as f32 + 0.5) / fh;
        let rgb = if v < 0.055 {
            [0.10, 0.16, 0.26]
        } else if v < 0.115 {
            [0.98, 0.99, 1.00]
        } else if v < 0.92 {
            let t = smoothstep(0.115, 0.92, v);
            let mid_sheen = (1.0 - smoothstep(0.36, 0.52, v)) * 0.05;
            [
                clamp01(lerp(0.91, 0.74, t) + mid_sheen),
                clamp01(lerp(0.93, 0.78, t) + mid_sheen),
                clamp01(lerp(0.96, 0.84, t) + mid_sheen),
            ]
        } else {
            [0.14, 0.19, 0.29]
        };
        for x in 0..w {
            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], 0.98]);
        }
    }
    buf
}

/// Sleek Retina vector Waiting Room rider slot card (`123:225` aspect at 2x = `246x450`).
/// Pixel-aligned with `menu_ui.rs` header cap (`y=0..26`), white name plate (`y=27..52`), and bright portrait stage.
fn rasterize_rider_card(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;
    let r = 14.0f32;
    let border_w = 2.6f32;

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

            // Base pearl-silver chassis
            let mut fill = [
                lerp(0.94, 0.85, ny),
                lerp(0.96, 0.89, ny),
                lerp(0.99, 0.94, ny),
            ];

            // Glossy cool-blue top cap (`ny < 0.118`, holds Host crown / Kick X cleanly)
            if ny < 0.122 {
                let cap_t = clamp01(ny / 0.118);
                let cap_mask = 1.0 - smoothstep(0.112, 0.122, ny);
                let cap_col = [
                    lerp(0.84, 0.72, cap_t),
                    lerp(0.90, 0.80, cap_t),
                    lerp(0.98, 0.91, cap_t),
                ];
                fill[0] = lerp(fill[0], cap_col[0], cap_mask);
                fill[1] = lerp(fill[1], cap_col[1], cap_mask);
                fill[2] = lerp(fill[2], cap_col[2], cap_mask);
            }

            // Crisp white recessed name-plate bar (`ny in 0.122..0.236`, matches `ry+31..50`)
            let d_plate = sd_rounded_box(
                (nx - 0.5) * fw,
                (ny - 0.178) * fh,
                fw * 0.445,
                fh * 0.052,
                6.0,
            );
            let plate_rim = 1.0 - smoothstep(-0.6, 0.8, d_plate - 1.4);
            let plate_in = 1.0 - smoothstep(-0.7, 0.7, d_plate);
            if plate_rim > 0.004 {
                fill[0] = lerp(fill[0], 0.58, plate_rim);
                fill[1] = lerp(fill[1], 0.68, plate_rim);
                fill[2] = lerp(fill[2], 0.82, plate_rim);
            }
            if plate_in > 0.004 {
                let pt = clamp01((ny - 0.126) / 0.104);
                fill[0] = lerp(fill[0], lerp(1.0, 0.95, pt), plate_in);
                fill[1] = lerp(fill[1], lerp(1.0, 0.97, pt), plate_in);
                fill[2] = lerp(fill[2], lerp(1.0, 1.00, pt), plate_in);
            }

            // Bright soft-sky inset portrait stage (`ny in 0.248..0.962`)
            let d_stage = sd_rounded_box(
                (nx - 0.5) * fw,
                (ny - 0.605) * fh,
                fw * 0.445,
                fh * 0.354,
                8.0,
            );
            let st_rim = 1.0 - smoothstep(-0.6, 0.8, d_stage - 1.5);
            let st_in = 1.0 - smoothstep(-0.7, 0.7, d_stage);
            if st_rim > 0.004 {
                fill[0] = lerp(fill[0], 0.64, st_rim);
                fill[1] = lerp(fill[1], 0.73, st_rim);
                fill[2] = lerp(fill[2], 0.86, st_rim);
            }
            if st_in > 0.004 {
                let st = clamp01((ny - 0.25) / 0.71);
                let rad = (((nx - 0.5) * 1.4).powi(2) + ((ny - 0.56) * 1.1).powi(2)).sqrt();
                let glow = (1.0 - smoothstep(0.0, 0.72, rad)) * 0.08;
                fill[0] = lerp(fill[0], clamp01(lerp(0.97, 0.89, st) + glow), st_in);
                fill[1] = lerp(fill[1], clamp01(lerp(0.99, 0.93, st) + glow), st_in);
                fill[2] = lerp(fill[2], clamp01(lerp(1.00, 0.98, st) + glow * 0.5), st_in);
            }

            let rgb = [
                lerp(0.16, fill[0], inner_a),
                lerp(0.24, fill[1], inner_a),
                lerp(0.38, fill[2], inner_a),
            ];
            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], outer_a]);
        }
    }
    buf
}

/// Sleek Retina vector Waiting Room track card frame (`299:225` aspect at 2x = `598x450`).
fn rasterize_track_card(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;
    let r = 14.0f32;
    let border_w = 2.8f32;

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

            let mut fill = [
                lerp(0.94, 0.84, ny),
                lerp(0.96, 0.88, ny),
                lerp(0.99, 0.94, ny),
            ];

            // Crisp white recessed track header bar (`ny in 0.045..0.165`, matches `ty+21`)
            let d_hdr = sd_rounded_box(
                (nx - 0.5) * fw,
                (ny - 0.105) * fh,
                fw * 0.478,
                fh * 0.056,
                7.0,
            );
            let hdr_rim = 1.0 - smoothstep(-0.6, 0.8, d_hdr - 1.5);
            let hdr_in = 1.0 - smoothstep(-0.7, 0.7, d_hdr);
            if hdr_rim > 0.004 {
                fill[0] = lerp(fill[0], 0.56, hdr_rim);
                fill[1] = lerp(fill[1], 0.66, hdr_rim);
                fill[2] = lerp(fill[2], 0.80, hdr_rim);
            }
            if hdr_in > 0.004 {
                fill[0] = lerp(fill[0], 0.99, hdr_in);
                fill[1] = lerp(fill[1], 0.995, hdr_in);
                fill[2] = lerp(fill[2], 1.0, hdr_in);
            }

            // Recessed dark-navy bezel framing the track preview (`ny in 0.178..0.974`)
            let d_view = sd_rounded_box(
                (nx - 0.5) * fw,
                (ny - 0.576) * fh,
                fw * 0.482,
                fh * 0.396,
                7.0,
            );
            let v_in = 1.0 - smoothstep(-0.7, 0.7, d_view);
            if v_in > 0.004 {
                fill[0] = lerp(fill[0], 0.07, v_in);
                fill[1] = lerp(fill[1], 0.13, v_in);
                fill[2] = lerp(fill[2], 0.24, v_in);
            }

            let rgb = [
                lerp(0.16, fill[0], inner_a),
                lerp(0.24, fill[1], inner_a),
                lerp(0.38, fill[2], inner_a),
            ];
            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], outer_a]);
        }
    }
    buf
}

/// Sleek Retina vector Lobby room directory card (`254:78` at 2x = `508x156`) for Speed (cobalt) or Item (amber).
fn rasterize_lobby_room_card(w: u32, h: u32, is_item: bool) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;
    let r = 14.0f32;
    let border_w = 2.6f32;

    let (top_a, top_b, bot_a, bot_b, badge_a, badge_b) = if is_item {
        (
            [0.92, 0.46, 0.06],
            [0.72, 0.28, 0.03],
            [0.36, 0.18, 0.06],
            [0.24, 0.11, 0.04],
            [1.00, 0.78, 0.18],
            [0.90, 0.44, 0.04],
        )
    } else {
        (
            [0.10, 0.48, 0.92],
            [0.05, 0.30, 0.72],
            [0.08, 0.20, 0.42],
            [0.05, 0.13, 0.30],
            [0.32, 0.80, 1.00],
            [0.08, 0.46, 0.90],
        )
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

            // Pearl-silver outer chassis
            let mut fill = [
                lerp(0.95, 0.83, ny),
                lerp(0.97, 0.87, ny),
                lerp(1.00, 0.93, ny),
            ];

            // Top glossy high-contrast room title strip (`ny in 0.08..0.49`)
            let d_top = sd_rounded_box(
                (nx - 0.5) * fw,
                (ny - 0.285) * fh,
                fw * 0.465,
                fh * 0.205,
                8.0,
            );
            let top_in = 1.0 - smoothstep(-0.7, 0.7, d_top);
            if top_in > 0.004 {
                let tt = clamp01((ny - 0.08) / 0.41);
                let sheen = (1.0 - smoothstep(0.18, 0.42, tt)) * 0.16;
                let c = [
                    lerp(lerp(top_a[0], top_b[0], tt), 1.0, sheen),
                    lerp(lerp(top_a[1], top_b[1], tt), 1.0, sheen),
                    lerp(lerp(top_a[2], top_b[2], tt), 1.0, sheen),
                ];
                fill[0] = lerp(fill[0], c[0], top_in);
                fill[1] = lerp(fill[1], c[1], top_in);
                fill[2] = lerp(fill[2], c[2], top_in);
            }

            // Bottom dark-tinted metadata strip (`ny in 0.54..0.90`, `nx in 0.035..0.79`)
            let d_bot = sd_rounded_box(
                (nx - 0.415) * fw,
                (ny - 0.72) * fh,
                fw * 0.380,
                fh * 0.180,
                7.0,
            );
            let bot_in = 1.0 - smoothstep(-0.7, 0.7, d_bot);
            if bot_in > 0.004 {
                let bt = clamp01((ny - 0.54) / 0.36);
                fill[0] = lerp(fill[0], lerp(bot_a[0], bot_b[0], bt), bot_in);
                fill[1] = lerp(fill[1], lerp(bot_a[1], bot_b[1], bt), bot_in);
                fill[2] = lerp(fill[2], lerp(bot_a[2], bot_b[2], bt), bot_in);
            }

            // Bottom-right sleek mode emblem chip (`nx in 0.81..0.965, ny in 0.54..0.90`)
            let d_chip = sd_rounded_box(
                (nx - 0.888) * fw,
                (ny - 0.72) * fh,
                fw * 0.076,
                fh * 0.180,
                8.0,
            );
            let chip_in = 1.0 - smoothstep(-0.7, 0.7, d_chip);
            if chip_in > 0.004 {
                let ct = clamp01((ny - 0.54) / 0.36);
                let mut cc = [
                    lerp(badge_a[0], badge_b[0], ct),
                    lerp(badge_a[1], badge_b[1], ct),
                    lerp(badge_a[2], badge_b[2], ct),
                ];
                // Vector glyph inside the chip: double speed chevron (`>>`) or mystery box diamond
                let lx = (nx - 0.888) / 0.076;
                let ly = (ny - 0.72) / 0.180;
                let d_sym = if is_item {
                    // Crisp centered diamond / cube icon
                    (lx.abs() * 0.85 + ly.abs() * 0.85 - 0.44).abs() - 0.11
                } else {
                    // Crisp racing speed chevrons `>>`
                    let c1 = dist_segment(lx, ly, -0.34, -0.36, -0.04, 0.0)
                        .min(dist_segment(lx, ly, -0.04, 0.0, -0.34, 0.36));
                    let c2 = dist_segment(lx, ly, 0.06, -0.36, 0.36, 0.0)
                        .min(dist_segment(lx, ly, 0.36, 0.0, 0.06, 0.36));
                    c1.min(c2) - 0.12
                };
                let sym_a = 1.0 - smoothstep(-0.04, 0.04, d_sym);
                cc[0] = lerp(cc[0], 1.0, sym_a * 0.95);
                cc[1] = lerp(cc[1], 1.0, sym_a * 0.95);
                cc[2] = lerp(cc[2], 1.0, sym_a * 0.95);
                fill[0] = lerp(fill[0], cc[0], chip_in);
                fill[1] = lerp(fill[1], cc[1], chip_in);
                fill[2] = lerp(fill[2], cc[2], chip_in);
            }

            let rgb = [
                lerp(0.10, fill[0], inner_a),
                lerp(0.18, fill[1], inner_a),
                lerp(0.32, fill[2], inner_a),
            ];
            write_px(&mut buf, w, x, y, [rgb[0], rgb[1], rgb[2], outer_a]);
        }
    }
    buf
}

/// Sleek Retina vector Garage / Kart Picker showcase card (`204:120` at 2x = `408x240`).
fn rasterize_garage_card(w: u32, h: u32, active: bool) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let hx = fw * 0.5 - 2.0;
    let hy = fh * 0.5 - 2.0;
    let r = 14.0f32;
    let border_w = if active { 4.0f32 } else { 2.6f32 };

    let border_rgb = if active {
        [0.98, 0.66, 0.08]
    } else {
        [0.20, 0.28, 0.42]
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

            // Soft studio card background
            let rad = (((nx - 0.5) * 1.2).powi(2) + ((ny - 0.52) * 1.4).powi(2)).sqrt();
            let glow = (1.0 - smoothstep(0.0, 0.75, rad)) * 0.09;
            let mut fill = if active {
                [
                    clamp01(lerp(1.00, 0.96, ny) + glow * 0.4),
                    clamp01(lerp(0.98, 0.92, ny) + glow * 0.4),
                    clamp01(lerp(0.90, 0.82, ny) + glow * 0.2),
                ]
            } else {
                [
                    clamp01(lerp(0.96, 0.88, ny) + glow),
                    clamp01(lerp(0.98, 0.92, ny) + glow),
                    clamp01(lerp(1.00, 0.97, ny) + glow * 0.5),
                ]
            };

            // Clean recessed white kart title strip (`ny in 0.09..0.24`, matches `cy+16.5`)
            let d_hdr = sd_rounded_box(
                (nx - 0.5) * fw,
                (ny - 0.165) * fh,
                fw * 0.455,
                fh * 0.082,
                7.0,
            );
            let hdr_rim = 1.0 - smoothstep(-0.6, 0.8, d_hdr - 1.4);
            let hdr_in = 1.0 - smoothstep(-0.7, 0.7, d_hdr);
            if hdr_rim > 0.004 {
                fill[0] = lerp(fill[0], if active { 0.88 } else { 0.62 }, hdr_rim);
                fill[1] = lerp(fill[1], if active { 0.70 } else { 0.72 }, hdr_rim);
                fill[2] = lerp(fill[2], if active { 0.30 } else { 0.86 }, hdr_rim);
            }
            if hdr_in > 0.004 {
                fill[0] = lerp(fill[0], 1.0, hdr_in);
                fill[1] = lerp(fill[1], 1.0, hdr_in);
                fill[2] = lerp(fill[2], 1.0, hdr_in);
            }

            // Soft elliptical studio pedestal reflection beneath the 3D kart
            let ped_x = (nx - 0.5) / 0.30;
            let ped_y = (ny - 0.64) / 0.08;
            let ped_a = (1.0 - smoothstep(0.4, 1.0, (ped_x * ped_x + ped_y * ped_y).sqrt())) * 0.12;
            fill[0] = lerp(fill[0], 0.55, ped_a);
            fill[1] = lerp(fill[1], 0.66, ped_a);
            fill[2] = lerp(fill[2], 0.82, ped_a);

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

/// Clean anti-aliased frosted-blue driver bust silhouette for empty `OPEN` Waiting Room slots.
fn rasterize_open_silhouette(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let aa = 1.6 / fw.min(fh);

    for y in 0..h {
        let ny = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let nx = (x as f32 + 0.5) / fw;
            // Friendly KartRider-proportioned circular helmet head + rounded shoulder torso
            let dx_h = (nx - 0.50) * (fw / fh);
            let dy_h = ny - 0.32;
            let d_head = (dx_h * dx_h + dy_h * dy_h).sqrt() - 0.19;
            // Rounded torso dome below head
            let dx_b = (nx - 0.50) * (fw / fh) / 1.12;
            let dy_b = (ny - 0.84) / 0.95;
            let d_body_ell = (dx_b * dx_b + dy_b * dy_b).sqrt() - 0.34;
            let d_body = d_body_ell.max(ny - 0.88);
            let d = d_head.min(d_body);
            let a = 1.0 - smoothstep(-aa, aa, d);
            if a > 0.002 {
                let grad = lerp(0.76, 0.64, ny);
                write_px(&mut buf, w, x, y, [grad * 0.90, grad * 0.95, 1.0, a]);
            }
        }
    }
    buf
}

/// Glossy crimson-red & gold Host checkmark badge (`bossTag` Retina vector redraw, `128x96`).
fn rasterize_host_badge(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let fw = w as f32;
    let fh = h as f32;
    let aa = 1.6 / fh;

    for y in 0..h {
        let ny = (y as f32 + 0.5) / fh;
        for x in 0..w {
            let nx = (x as f32 + 0.5) / fw;
            let s1 = dist_segment(nx, ny, 0.16, 0.48, 0.42, 0.78);
            let s2 = dist_segment(nx, ny, 0.42, 0.78, 0.86, 0.20);
            let d = s1.min(s2) - 0.105;

            let mut px = [0.0f32; 4];
            let sh = dist_segment(nx - 0.03, ny - 0.05, 0.16, 0.48, 0.42, 0.78)
                .min(dist_segment(nx - 0.03, ny - 0.05, 0.42, 0.78, 0.86, 0.20))
                - 0.125;
            let sh_a = (1.0 - smoothstep(-0.04, 0.06, sh)) * 0.45;
            if sh_a > 0.004 {
                blend_over(&mut px, [0.05, 0.02, 0.04, sh_a]);
            }
            let out_a = 1.0 - smoothstep(0.038 - aa, 0.038 + aa, d);
            let in_a = 1.0 - smoothstep(-aa, aa, d);
            if out_a > 0.004 {
                blend_over(&mut px, [0.32, 0.03, 0.05, out_a]);
            }
            if in_a > 0.004 {
                let gloss = (1.0 - smoothstep(0.18, 0.55, ny)) * 0.30;
                let r_c = clamp01(lerp(1.00, 0.84, ny) + gloss * 0.4);
                let g_c = clamp01(lerp(0.32, 0.10, ny) + gloss);
                let b_c = clamp01(lerp(0.28, 0.12, ny) + gloss * 0.6);
                blend_over(&mut px, [r_c, g_c, b_c, in_a]);
            }
            if px[3] > 0.002 {
                write_px(&mut buf, w, x, y, px);
            }
        }
    }
    buf
}

/// Helper: paints a glossy circular emblem disc + inner highlight used by classic KartRider rail icons.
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
    let d = ((nx - cx).powi(2) + (ny - cy).powi(2)).sqrt() - rad;
    let out_a = 1.0 - smoothstep(0.026 - aa, 0.026 + aa, d);
    let in_a = 1.0 - smoothstep(-aa, aa, d);
    if out_a > 0.003 {
        blend_over(px, [rim[0], rim[1], rim[2], out_a]);
    }
    if in_a > 0.003 {
        let t = clamp01((ny - (cy - rad)) / (rad * 2.0));
        let spec = (1.0 - smoothstep(0.08, 0.46, t)) * 0.28;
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

/// Measures width in screen pixels of `text` for a specific font atlas (`ui_font`, `ui_font_clean`, or racing `font`).
pub fn measure_hd_text_for(font: UiTexMeta, height_px: f32, text: &str) -> f32 {
    if is_kart_ui_font(font) {
        text.chars()
            .map(|ch| kart_ui_advance_ratio(ch) * height_px)
            .sum()
    } else {
        measure_hd_text(height_px, text)
    }
}

/// Emits Retina-crisp text quads using either Nexon's official KartRider UI atlas or the italic racing banner font.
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
    let mut cx = x;
    let sy = y.round();
    let cell_u = 1.0 / cols as f32;
    let cell_v = 1.0 / rows as f32;
    let pad_u = if is_ui { 2.0 } else { 0.5 } / atlas_w as f32;
    let pad_v = if is_ui { 2.0 } else { 0.5 } / atlas_h as f32;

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
