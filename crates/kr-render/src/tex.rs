//! Texture resolution across KartRider VFS packs and decoding (DDS + PNG/JPG/TGA).

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use kr_rho::Vfs;

/// Native GPU block-compressed texture format for DDS textures uploaded without CPU decompression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BcFormat {
    /// DXT1 (`BC1` sRGB, 8 bytes per 4×4 block; strictly opaque when uploaded natively).
    Bc1Srgb,
    /// DXT2 / DXT3 (`BC2` sRGB, 16 bytes per 4×4 block, explicit 4-bit alpha).
    Bc2Srgb,
    /// DXT4 / DXT5 (`BC3` sRGB, 16 bytes per 4×4 block, interpolated 8-bit alpha).
    Bc3Srgb,
}

impl BcFormat {
    #[inline]
    pub fn block_bytes(self) -> u32 {
        match self {
            Self::Bc1Srgb => 8,
            Self::Bc2Srgb | Self::Bc3Srgb => 16,
        }
    }
}

/// Pre-compressed DDS mip chain ready for direct `Bc1`/`Bc2`/`Bc3` GPU upload.
#[derive(Debug, Clone)]
pub struct BcTextureData {
    pub format: BcFormat,
    pub width: u32,
    pub height: u32,
    /// `(mip_width, mip_height, raw_block_bytes)` starting at mip 0.
    pub mips: Vec<(u32, u32, Vec<u8>)>,
}

/// Decoded RGBA8 (or native BC1/BC2/BC3 compressed) texture with mip-friendly dimensions and alpha stats.
#[derive(Debug, Clone)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
    pub has_alpha: bool,
    pub source_path: String,
    /// Present when a multi-mip DXT1/DXT3/DXT5 `.dds` passed all native-BC safety checks
    /// (4×4 aligned, valid mip chain, no `#FF00FF` chroma-key, no DXT1 1-bit alpha fringe).
    pub bc: Option<BcTextureData>,
}

/// Fast stem -> candidate VFS paths index + per-context search precedence.
pub struct TextureResolver<'a> {
    vfs: &'a Vfs,
    by_stem: HashMap<String, Vec<String>>,
    cache: HashMap<String, Option<DecodedTexture>>,
}

impl<'a> TextureResolver<'a> {
    pub fn new(vfs: &'a Vfs) -> Self {
        let mut by_stem: HashMap<String, Vec<String>> = HashMap::new();
        for pack in vfs.packs() {
            let prefix = pack.meta.vfs_prefix.trim_end_matches('/');
            for entry in pack.archive.files() {
                let ext = entry.ext.to_ascii_lowercase();
                if matches!(ext.as_str(), "dds" | "png" | "jpg" | "jpeg" | "tga") {
                    let full = format!("{prefix}/{}", entry.rel_path);
                    let stem = Path::new(&entry.name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&entry.name)
                        .to_ascii_lowercase();
                    by_stem.entry(stem.clone()).or_default().push(full.clone());
                    for suffix in ["@zz", "@cn"] {
                        if let Some(base) = stem.strip_suffix(suffix) {
                            by_stem
                                .entry(base.to_string())
                                .or_default()
                                .push(full.clone());
                        }
                    }
                    let bare = entry.name.to_ascii_lowercase();
                    if bare != stem {
                        by_stem.entry(bare).or_default().push(full);
                    }
                }
            }
        }
        for hits in by_stem.values_mut() {
            hits.sort();
            hits.dedup();
        }
        Self {
            vfs,
            by_stem,
            cache: HashMap::new(),
        }
    }

    /// Resolve a texture reference (e.g. `"cement01"`, `"sign00.dds"`) for a track/theme/model context.
    pub fn load(
        &mut self,
        name: &str,
        track_id: Option<&str>,
        theme: Option<&str>,
        extra_dirs: &[&str],
    ) -> Option<DecodedTexture> {
        self.load_with_bc(name, track_id, theme, extra_dirs, false)
    }

    /// Like [`Self::load`], optionally keeping eligible multi-mip DXT1/DXT3/DXT5 `.dds` textures
    /// in native GPU block-compressed format (`DecodedTexture::bc = Some(...)`) instead of
    /// decompressing to 4–8× larger RGBA8.
    pub fn load_with_bc(
        &mut self,
        name: &str,
        track_id: Option<&str>,
        theme: Option<&str>,
        extra_dirs: &[&str],
        allow_bc: bool,
    ) -> Option<DecodedTexture> {
        let cache_key = format!(
            "{}|{}|{}|{}|bc={}",
            track_id.unwrap_or(""),
            theme.unwrap_or(""),
            extra_dirs.join(","),
            name.to_ascii_lowercase(),
            allow_bc as u8,
        );
        if let Some(hit) = self.cache.get(&cache_key) {
            return hit.clone();
        }
        let decoded = self.resolve_path(name, track_id, theme, extra_dirs).and_then(|p| {
            let bytes = self.vfs.read(&p).ok()?;
            if allow_bc {
                if let Some(bc_tex) = try_parse_native_bc_dds(&bytes, &p) {
                    return Some(bc_tex);
                }
            }
            decode_image_bytes(&bytes, &p)
        });
        self.cache.insert(cache_key, decoded.clone());
        decoded
    }

    /// Loads a KartRider `D3DTOP_BLENDTEXTUREALPHA` character texture (`character/<name>/1.png`),
    /// preserving `#FF00FF` face-cutout chroma-key as `alpha = 0` and compositing all other pixels
    /// as `mix(paint_srgb, tex.rgb, tex.a)` with `alpha = 255` so helmet/suit shading & trim stay opaque.
    pub fn load_paint_masked(
        &mut self,
        name: &str,
        track_id: Option<&str>,
        theme: Option<&str>,
        extra_dirs: &[&str],
        paint_srgb: [f32; 4],
    ) -> Option<DecodedTexture> {
        let p = self.resolve_path(name, track_id, theme, extra_dirs)?;
        let bytes = self.vfs.read(&p).ok()?;
        let (width, height, mut rgba8) = if bytes.len() >= 128 && &bytes[0..4] == b"DDS " {
            decode_dds(&bytes)?
        } else {
            let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
            let (w, h) = img.dimensions();
            (w, h, img.into_raw())
        };
        let pr = paint_srgb[0].clamp(0.0, 1.0) * 255.0;
        let pg = paint_srgb[1].clamp(0.0, 1.0) * 255.0;
        let pb = paint_srgb[2].clamp(0.0, 1.0) * 255.0;
        let mut has_cutout = false;
        for px in rgba8.chunks_exact_mut(4) {
            if px[0] >= 240 && px[1] <= 24 && px[2] >= 240 && px[3] >= 128 {
                // Face-opening chroma key (`#FF00FF`) -> punch crisp alpha cutout so `face` mesh shows!
                px[0] = 0;
                px[1] = 0;
                px[2] = 0;
                px[3] = 0;
                has_cutout = true;
            } else {
                let a = px[3] as f32 / 255.0;
                let inv = 1.0 - a;
                px[0] = (pr * inv + px[0] as f32 * a).round().clamp(0.0, 255.0) as u8;
                px[1] = (pg * inv + px[1] as f32 * a).round().clamp(0.0, 255.0) as u8;
                px[2] = (pb * inv + px[2] as f32 * a).round().clamp(0.0, 255.0) as u8;
                px[3] = 255;
            }
        }
        if has_cutout {
            dilate_transparent_rgb(width, height, &mut rgba8);
        }
        Some(DecodedTexture {
            width,
            height,
            rgba8,
            has_alpha: has_cutout,
            source_path: p,
            bc: None,
        })
    }

    fn resolve_path(
        &self,
        raw_name: &str,
        track_id: Option<&str>,
        theme: Option<&str>,
        extra_dirs: &[&str],
    ) -> Option<String> {
        let clean = raw_name.replace('\\', "/");
        let clean = clean.trim_start_matches('/');
        // Strip extension if present so we can try preferred directories cleanly.
        let (stem, explicit_ext) = match clean.rsplit_once('.') {
            Some((s, e)) if matches!(e.to_ascii_lowercase().as_str(), "dds" | "png" | "jpg" | "jpeg" | "tga") => {
                (s, Some(e))
            }
            _ => (clean, None),
        };
        let exts: Vec<&str> = match explicit_ext {
            Some(e) => vec![e, "dds", "png", "tga", "jpg"],
            None => vec!["dds", "png", "tga", "jpg"],
        };

        let mut candidates = Vec::new();
        if clean.contains('/') {
            for ext in &exts {
                candidates.push(format!("{stem}.{ext}"));
            }
            candidates.push(clean.to_string());
        }
        for dir in extra_dirs {
            let dir = dir.trim_end_matches('/');
            for ext in &exts {
                candidates.push(format!("{dir}/{stem}.{ext}"));
                candidates.push(format!("{dir}/{stem}@cn.{ext}"));
                candidates.push(format!("{dir}/{stem}@zz.{ext}"));
            }
        }
        if let Some(tid) = track_id {
            for ext in &exts {
                candidates.push(format!("KartRider/track/{tid}/{stem}.{ext}"));
                candidates.push(format!("KartRider/track/{tid}/{stem}@cn.{ext}"));
                candidates.push(format!("KartRider/track/{tid}/{stem}@zz.{ext}"));
            }
        }
        if let Some(th) = theme {
            for ext in &exts {
                candidates.push(format!("KartRider/zeta/cn/ppl/ingame/default/{th}/{stem}.{ext}"));
                candidates.push(format!("KartRider/theme/{th}/texture/{stem}.{ext}"));
                candidates.push(format!("KartRider/theme/{th}/texture/{stem}@cn.{ext}"));
                candidates.push(format!("KartRider/theme/{th}/texture/{stem}@zz.{ext}"));
            }
        }
        for ext in &exts {
            candidates.push(format!("KartRider/theme/common/texture/{stem}.{ext}"));
            candidates.push(format!("KartRider/theme/common/texture/{stem}@cn.{ext}"));
            candidates.push(format!("KartRider/theme/common/texture/{stem}@zz.{ext}"));
        }

        for cand in candidates {
            if self.vfs.contains(&cand) {
                return Some(cand);
            }
        }

        // Stem fallback across mounted VFS packs, preferring current theme, common, then ppl default.
        let key = Path::new(stem)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(stem)
            .to_ascii_lowercase();
        let hits = self.by_stem.get(&key)?;
        let score = |p: &str| -> i32 {
            let pl = p.to_ascii_lowercase();
            let mut s = 0;
            if let Some(tid) = track_id {
                if pl.contains(&format!("/track/{}/", tid.to_ascii_lowercase())) {
                    s += 1000;
                }
            }
            if let Some(th) = theme {
                let tl = th.to_ascii_lowercase();
                if pl.contains(&format!("/theme/{tl}/")) {
                    s += 500;
                }
                if pl.contains(&format!("/ppl/ingame/default/{tl}/")) {
                    s += 450;
                }
            }
            if pl.contains("/theme/common/") {
                s += 300;
            }
            if pl.contains("/ppl/ingame/default/") {
                s += 200;
            }
            if pl.ends_with(".dds") {
                s += 20;
            } else if pl.ends_with(".png") {
                s += 15;
            }
            s
        };
        hits.iter().max_by_key(|p| score(p)).cloned()
    }
}

/// Decode DDS, PNG, JPEG, or TGA bytes into tightly packed RGBA8.
pub fn decode_image_bytes(bytes: &[u8], source_path: &str) -> Option<DecodedTexture> {
    let (width, height, mut rgba8) = if bytes.len() >= 128 && &bytes[0..4] == b"DDS " {
        decode_dds(bytes)?
    } else {
        let img = image::load_from_memory(bytes)
            .or_else(|_| image::load_from_memory_with_format(bytes, image::ImageFormat::Tga))
            .ok()?
            .to_rgba8();
        let (w, h) = img.dimensions();
        (w, h, img.into_raw())
    };
    // Authentic KartRider kart license plate compositing: kart textures (`kart/*/1.png`) ship with
    // a pure `#0000FF` placeholder slot (`45x20` on Cotton SR-X9) replaced at runtime with the
    // rider's plate (`世纪天成` golden-yellow plate in `verify_town_drive.png`).
    let low_src = source_path.to_ascii_lowercase();
    if low_src.contains("/kart/") && low_src.ends_with("/1.png") {
        composite_classic_yellow_plate(width, height, &mut rgba8);
    }
    // Direct3D9 / KartRider treats pure #FF00FF chroma-key pixels as transparent alpha cutouts.
    // Clear their RGB to avoid magenta fringe and dilate adjacent opaque RGB into alpha=0 texels.
    let mut masked_any = false;
    for px in rgba8.chunks_exact_mut(4) {
        if (px[0] >= 245 && px[1] <= 18 && px[2] >= 245) || px[3] == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            if px[3] != 0 {
                px[3] = 0;
                masked_any = true;
            }
        }
    }
    let has_alpha = masked_any || rgba8.chunks_exact(4).any(|px| px[3] < 250);
    if has_alpha {
        dilate_transparent_rgb(width, height, &mut rgba8);
    }
    // Upscale the compact shipped 3D Award Pedestal artwork (`award_indi.png` 256×128 &
    // `award_team.png` 128×128) with our 4× edge-directed sharpener so the ornate gold filigree
    // and 1/2/3/冠军 emblems look razor-sharp on 1080p/Retina displays during `FinalCameraman`!
    let (width, height, rgba8) = if width <= 512
        && height <= 512
        && (low_src.ends_with("/award_indi.png")
            || low_src.ends_with("/award_team.png")
            || low_src == "award_indi.png"
            || low_src == "award_team.png")
    {
        crate::overlay::upscale_ui_rgba_4x(&rgba8, width, height)
    } else {
        (width, height, rgba8)
    };
    Some(DecodedTexture {
        width,
        height,
        rgba8,
        has_alpha,
        source_path: source_path.to_string(),
        bc: None,
    })
}

/// Replaces KartRider's pure-blue (`#0000FF`) license plate placeholder rectangle inside `kart/*/1.png`
/// with the iconic golden-yellow `世纪天成` PopKart license plate matching `verify_town_drive.png`.
fn composite_classic_yellow_plate(width: u32, height: u32, rgba: &mut [u8]) {
    let w = width as usize;
    let h = height as usize;
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    let mut blue_cnt = 0usize;
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) * 4;
            if rgba[o] < 28 && rgba[o + 1] < 28 && rgba[o + 2] > 220 && rgba[o + 3] > 200 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
                blue_cnt += 1;
            }
        }
    }
    if blue_cnt < 180 || x1 <= x0 + 18 || y1 <= y0 + 8 {
        return;
    }
    let pw = x1 - x0 + 1;
    let ph = y1 - y0 + 1;

    // 4-character pixel-art glyph mask for `世 纪 天 成` (each glyph 8x10 inside 45x20 plate)
    #[rustfmt::skip]
    const GLYPHS: [[&str; 10]; 4] = [
        // 世
        [
            "....#...",
            "..#.#.#.",
            "########",
            "..#.#.#.",
            "..#.#.#.",
            "..#####.",
            "..#.....",
            "..#.....",
            "..#####.",
            "........",
        ],
        // 纪
        [
            "..#.....",
            ".#..####",
            "###....#",
            ".#..####",
            "#.#.#...",
            "..#.#...",
            ".#..#...",
            "#.#.#..#",
            "..#.####",
            "........",
        ],
        // 天
        [
            ".######.",
            "....#...",
            "....#...",
            "########",
            "....#...",
            "...#.#..",
            "..#...#.",
            ".#.....#",
            "#.......",
            "........",
        ],
        // 成
        [
            ".....#.#",
            ".#######",
            ".#...#..",
            ".#...#..",
            ".####.#.",
            ".#..#.#.",
            ".#..##..",
            ".#.#..#.",
            "#......#",
            "........",
        ],
    ];

    for dy in 0..ph {
        for dx in 0..pw {
            let x = x0 + dx;
            let y = y0 + dy;
            let o = (y * w + x) * 4;
            // Only overwrite placeholder blue / plate interior pixels
            let is_border = dx == 0 || dy == 0 || dx + 1 == pw || dy + 1 == ph;
            let is_inner_rim = dx == 1 || dy == 1 || dx + 2 == pw || dy + 2 == ph;
            let is_rivet = (dx == 2 || dx + 3 == pw) && (dy == 2 || dy + 3 == ph);
            let col: [u8; 3] = if is_border {
                [52, 34, 10] // dark ink border
            } else if is_inner_rim {
                [214, 152, 22] // warm golden trim
            } else if is_rivet {
                [120, 88, 28] // corner bolt
            } else {
                // Smooth golden-yellow plate gradient matching `verify_town_drive.png`
                let v = dy as f32 / ph.max(1) as f32;
                let r = (255.0 - v * 12.0) as u8;
                let g = (224.0 - v * 30.0) as u8;
                let b = (56.0 - v * 22.0) as u8;
                [r, g, b]
            };
            rgba[o] = col[0];
            rgba[o + 1] = col[1];
            rgba[o + 2] = col[2];
            rgba[o + 3] = 255;
        }
    }

    // Stamp `世纪天成` centered cleanly inside the plate
    let pad_x = (pw.saturating_sub(38)) / 2;
    let pad_y = (ph.saturating_sub(10)) / 2;
    for (gi, glyph) in GLYPHS.iter().enumerate() {
        let gx0 = x0 + pad_x + gi * 10;
        for (ry, row) in glyph.iter().enumerate() {
            let py = y0 + pad_y + ry;
            if py >= y1 {
                continue;
            }
            for (rx, ch) in row.bytes().enumerate() {
                if ch == b'#' {
                    let px = gx0 + rx;
                    if px > x0 + 1 && px + 1 < x1 {
                        let o = (py * w + px) * 4;
                        rgba[o] = 26;
                        rgba[o + 1] = 22;
                        rgba[o + 2] = 16;
                        rgba[o + 3] = 255;
                    }
                }
            }
        }
    }
}

/// Propagate opaque neighbor RGB into transparent texels (`a == 0`) so bilinear/mip filtering
/// does not bleed magenta or black fringes into foliage/cutout edges.
fn dilate_transparent_rgb(width: u32, height: u32, rgba: &mut [u8]) {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 {
        return;
    }
    for _pass in 0..2 {
        let src = rgba.to_vec();
        for y in 0..h {
            for x in 0..w {
                let o = (y * w + x) * 4;
                if src[o + 3] > 0 {
                    continue;
                }
                let mut sum = [0u32; 3];
                let mut cnt = 0u32;
                for (dx, dy) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx >= 0 && nx < w as isize && ny >= 0 && ny < h as isize {
                        let no = (ny as usize * w + nx as usize) * 4;
                        if src[no + 3] >= 64 {
                            sum[0] += src[no] as u32;
                            sum[1] += src[no + 1] as u32;
                            sum[2] += src[no + 2] as u32;
                            cnt += 1;
                        }
                    }
                }
                if cnt > 0 {
                    rgba[o] = (sum[0] / cnt) as u8;
                    rgba[o + 1] = (sum[1] / cnt) as u8;
                    rgba[o + 2] = (sum[2] / cnt) as u8;
                }
            }
        }
    }
}

/// Cached 256-entry exact sRGB `u8` -> linear `f32` LUT (eliminates per-texture `powf(2.4)`).
pub(crate) fn srgb_u8_to_lin_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0.0f32; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            let x = i as f32 / 255.0;
            *slot = if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            };
        }
        table
    })
}

/// Fast piecewise linear -> sRGB `u8` converter using the exact linear segment `<= 0.0031308`
/// and a cached 4096-entry LUT above it (`<= 1` LSB max error, zero software `powf(1/2.4)`).
#[inline]
pub(crate) fn lin_to_srgb_u8_fast(v: f32) -> u8 {
    static LUT: OnceLock<[u8; 4096]> = OnceLock::new();
    let x = v.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        return (x * 12.92 * 255.0 + 0.5) as u8;
    }
    let table = LUT.get_or_init(|| {
        let mut t = [0u8; 4096];
        for (i, slot) in t.iter_mut().enumerate() {
            let f = i as f32 / 4095.0;
            let s = if f <= 0.0031308 {
                f * 12.92
            } else {
                1.055 * f.powf(1.0 / 2.4) - 0.055
            };
            *slot = (s.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
        t
    });
    table[(x * 4095.0 + 0.5) as usize]
}

/// Build full 2x2 gamma-correct (linear-light) alpha-weighted box-filtered mip chain starting from mip 0.
pub fn build_mip_chain(width: u32, height: u32, base_rgba: &[u8]) -> Vec<(u32, u32, Vec<u8>)> {
    let srgb_to_lin = srgb_u8_to_lin_lut();

    let mut mips = vec![(width, height, base_rgba.to_vec())];
    let mut w = width;
    let mut h = height;
    while w > 1 || h > 1 {
        let nw = (w / 2).max(1);
        let nh = (h / 2).max(1);
        let prev = &mips.last().expect("mip 0").2;
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let sx0 = (x * 2).min(w - 1);
                let sx1 = (x * 2 + 1).min(w - 1);
                let sy0 = (y * 2).min(h - 1);
                let sy1 = (y * 2 + 1).min(h - 1);
                let coords = [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)];
                let mut rgb_w = [0.0f32; 3];
                let mut rgb_u = [0.0f32; 3];
                let mut a_sum = 0u32;
                let mut w_sum = 0.0f32;
                for &(sx, sy) in &coords {
                    let i = ((sy * w + sx) * 4) as usize;
                    let a_u8 = prev[i + 3];
                    let a = a_u8 as f32 * (1.0 / 255.0);
                    a_sum += a_u8 as u32;
                    for c in 0..3 {
                        let lin = srgb_to_lin[prev[i + c] as usize];
                        rgb_w[c] += lin * a;
                        rgb_u[c] += lin;
                    }
                    w_sum += a;
                }
                let o = ((y * nw + x) * 4) as usize;
                for c in 0..3 {
                    let avg_lin = if w_sum > 1e-4 {
                        rgb_w[c] / w_sum
                    } else {
                        rgb_u[c] * 0.25
                    };
                    next[o + c] = lin_to_srgb_u8_fast(avg_lin);
                }
                next[o + 3] = ((a_sum + 2) / 4).min(255) as u8;
            }
        }
        mips.push((nw, nh, next));
        w = nw;
        h = nh;
    }
    mips
}

#[inline]
fn rgb565_is_magenta_chroma(c: u16) -> bool {
    let r = (((c >> 11) & 31) as u32 * 255 + 15) / 31;
    let g = (((c >> 5) & 63) as u32 * 255 + 31) / 63;
    let b = ((c & 31) as u32 * 255 + 15) / 31;
    r >= 240 && g <= 20 && b >= 240
}

/// Parses a multi-mip DXT1/DXT2/DXT3/DXT4/DXT5 `.dds` into raw native GPU block-compressed data
/// when all 5 safety checks pass (4×4 aligned base size, >= 2 valid mip levels, exact byte length,
/// no `#FF00FF` chroma-key endpoints, and no DXT1 1-bit alpha cutouts that need RGB dilation).
pub fn try_parse_native_bc_dds(bytes: &[u8], source_path: &str) -> Option<DecodedTexture> {
    if bytes.len() < 128 || &bytes[0..4] != b"DDS " {
        return None;
    }
    if u32_le(bytes, 4) != 124 {
        return None;
    }
    let height = u32_le(bytes, 12);
    let width = u32_le(bytes, 16);
    if width < 4 || height < 4 || width > 8192 || height > 8192 || width % 4 != 0 || height % 4 != 0
    {
        return None;
    }
    // Require a real multi-level mip chain in the DDS file; single-mip DDS fall back to RGBA8 + mipgen
    // so distant roads and signs retain smooth trilinear/anisotropic mipmapping.
    let raw_mip_count = u32_le(bytes, 28);
    if raw_mip_count < 2 {
        return None;
    }
    let pf_flags = u32_le(bytes, 80);
    if (pf_flags & 0x4) == 0 {
        return None;
    }
    let format = match &bytes[84..88] {
        b"DXT1" => BcFormat::Bc1Srgb,
        b"DXT2" | b"DXT3" => BcFormat::Bc2Srgb,
        b"DXT4" | b"DXT5" => BcFormat::Bc3Srgb,
        _ => return None,
    };
    let max_mips = (width.max(height) as f32).log2().floor() as u32 + 1;
    let mip_count = raw_mip_count.min(max_mips);
    let block_bytes = format.block_bytes() as usize;
    let src = &bytes[128..];

    let mut mips = Vec::with_capacity(mip_count as usize);
    let mut off = 0usize;
    let (mut mw, mut mh) = (width, height);
    for _ in 0..mip_count {
        let bx = mw.div_ceil(4) as usize;
        let by = mh.div_ceil(4) as usize;
        let len = bx.checked_mul(by)?.checked_mul(block_bytes)?;
        let end = off.checked_add(len)?;
        if end > src.len() {
            return None;
        }
        mips.push((mw, mh, src[off..end].to_vec()));
        off = end;
        mw = (mw / 2).max(1);
        mh = (mh / 2).max(1);
    }

    // Scan mip-0 block headers for `#FF00FF` chroma-key, DXT1 1-bit alpha cutouts, and `has_alpha`.
    let mip0 = &mips[0].2;
    let mut has_alpha = false;
    match format {
        BcFormat::Bc1Srgb => {
            for blk in mip0.chunks_exact(8) {
                let c0 = u16_le(blk, 0);
                let c1 = u16_le(blk, 2);
                if rgb565_is_magenta_chroma(c0) || rgb565_is_magenta_chroma(c1) {
                    return None;
                }
                if c0 <= c1 {
                    let bits = u32_le(blk, 4);
                    // Reject DXT1 1-bit alpha cutout blocks so RGBA8 decode can dilate RGB around
                    // transparent pixels and avoid dark bilinear fringes.
                    for i in 0..16 {
                        if ((bits >> (i * 2)) & 3) == 3 {
                            return None;
                        }
                    }
                }
            }
        }
        BcFormat::Bc2Srgb => {
            for blk in mip0.chunks_exact(16) {
                let c0 = u16_le(blk, 8);
                let c1 = u16_le(blk, 10);
                if rgb565_is_magenta_chroma(c0) || rgb565_is_magenta_chroma(c1) {
                    return None;
                }
                if !has_alpha && blk[0..8].iter().any(|&b| b != 0xFF) {
                    has_alpha = true;
                }
            }
        }
        BcFormat::Bc3Srgb => {
            for blk in mip0.chunks_exact(16) {
                let c0 = u16_le(blk, 8);
                let c1 = u16_le(blk, 10);
                if rgb565_is_magenta_chroma(c0) || rgb565_is_magenta_chroma(c1) {
                    return None;
                }
                if !has_alpha && (blk[0] < 250 || blk[1] < 250) {
                    has_alpha = true;
                }
            }
        }
    }

    Some(DecodedTexture {
        width,
        height,
        rgba8: Vec::new(),
        has_alpha,
        source_path: source_path.to_string(),
        bc: Some(BcTextureData {
            format,
            width,
            height,
            mips,
        }),
    })
}

fn u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn u16_le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn decode_dds(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.len() < 128 || &bytes[0..4] != b"DDS " {
        return None;
    }
    let header_size = u32_le(bytes, 4);
    if header_size != 124 {
        return None;
    }
    let height = u32_le(bytes, 12);
    let width = u32_le(bytes, 16);
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return None;
    }
    let pf_flags = u32_le(bytes, 80);
    let fourcc = &bytes[84..88];
    let rgb_bit_count = u32_le(bytes, 88);
    let r_mask = u32_le(bytes, 92);
    let g_mask = u32_le(bytes, 96);
    let b_mask = u32_le(bytes, 100);
    let a_mask = u32_le(bytes, 104);

    let mut data_off = 128usize;
    if (pf_flags & 0x4) != 0 && fourcc == b"DX10" {
        if bytes.len() < 148 {
            return None;
        }
        data_off = 148;
    }
    let src = &bytes[data_off..];

    if (pf_flags & 0x4) != 0 {
        match fourcc {
            b"DXT1" => Some((width, height, decode_dxt1(width, height, src))),
            b"DXT2" | b"DXT3" => Some((width, height, decode_dxt3(width, height, src))),
            b"DXT4" | b"DXT5" => Some((width, height, decode_dxt5(width, height, src))),
            _ => None,
        }
    } else {
        decode_uncompressed_dds(
            width,
            height,
            pf_flags,
            rgb_bit_count,
            r_mask,
            g_mask,
            b_mask,
            a_mask,
            src,
        )
        .map(|buf| (width, height, buf))
    }
}

fn unpack_rgb565(c: u16) -> [u8; 3] {
    let r5 = ((c >> 11) & 0x1f) as u8;
    let g6 = ((c >> 5) & 0x3f) as u8;
    let b5 = (c & 0x1f) as u8;
    [
        (r5 << 3) | (r5 >> 2),
        (g6 << 2) | (g6 >> 4),
        (b5 << 3) | (b5 >> 2),
    ]
}

fn decode_dxt1(width: u32, height: u32, src: &[u8]) -> Vec<u8> {
    let bx = (width + 3) / 4;
    let by = (height + 3) / 4;
    let mut out = vec![0u8; (width * height * 4) as usize];
    for ty in 0..by {
        for tx in 0..bx {
            let boff = ((ty * bx + tx) * 8) as usize;
            if boff + 8 > src.len() {
                break;
            }
            let c0_raw = u16_le(src, boff);
            let c1_raw = u16_le(src, boff + 2);
            let c0 = unpack_rgb565(c0_raw);
            let c1 = unpack_rgb565(c1_raw);
            let mut pal = [[0u8; 4]; 4];
            pal[0] = [c0[0], c0[1], c0[2], 255];
            pal[1] = [c1[0], c1[1], c1[2], 255];
            if c0_raw > c1_raw {
                for ch in 0..3 {
                    pal[2][ch] = ((2 * c0[ch] as u16 + c1[ch] as u16) / 3) as u8;
                    pal[3][ch] = ((c0[ch] as u16 + 2 * c1[ch] as u16) / 3) as u8;
                }
                pal[2][3] = 255;
                pal[3][3] = 255;
            } else {
                for ch in 0..3 {
                    pal[2][ch] = ((c0[ch] as u16 + c1[ch] as u16) / 2) as u8;
                }
                pal[2][3] = 255;
                pal[3] = [0, 0, 0, 0];
            }
            let bits = u32_le(src, boff + 4);
            for py in 0..4 {
                let y = ty * 4 + py;
                if y >= height {
                    continue;
                }
                for px in 0..4 {
                    let x = tx * 4 + px;
                    if x >= width {
                        continue;
                    }
                    let idx = ((bits >> (2 * (py * 4 + px))) & 3) as usize;
                    let o = ((y * width + x) * 4) as usize;
                    out[o..o + 4].copy_from_slice(&pal[idx]);
                }
            }
        }
    }
    out
}

fn decode_dxt_color_block(c0_raw: u16, c1_raw: u16, bits: u32) -> [[u8; 3]; 16] {
    let c0 = unpack_rgb565(c0_raw);
    let c1 = unpack_rgb565(c1_raw);
    let mut pal = [[0u8; 3]; 4];
    pal[0] = c0;
    pal[1] = c1;
    for ch in 0..3 {
        pal[2][ch] = ((2 * c0[ch] as u16 + c1[ch] as u16) / 3) as u8;
        pal[3][ch] = ((c0[ch] as u16 + 2 * c1[ch] as u16) / 3) as u8;
    }
    let mut res = [[0u8; 3]; 16];
    for i in 0..16 {
        res[i] = pal[((bits >> (2 * i)) & 3) as usize];
    }
    res
}

fn decode_dxt3(width: u32, height: u32, src: &[u8]) -> Vec<u8> {
    let bx = (width + 3) / 4;
    let by = (height + 3) / 4;
    let mut out = vec![0u8; (width * height * 4) as usize];
    for ty in 0..by {
        for tx in 0..bx {
            let boff = ((ty * bx + tx) * 16) as usize;
            if boff + 16 > src.len() {
                break;
            }
            let alpha_q = u64::from_le_bytes(src[boff..boff + 8].try_into().unwrap());
            let c0_raw = u16_le(src, boff + 8);
            let c1_raw = u16_le(src, boff + 10);
            let bits = u32_le(src, boff + 12);
            let rgb = decode_dxt_color_block(c0_raw, c1_raw, bits);
            for py in 0..4 {
                let y = ty * 4 + py;
                if y >= height {
                    continue;
                }
                for px in 0..4 {
                    let x = tx * 4 + px;
                    if x >= width {
                        continue;
                    }
                    let i = (py * 4 + px) as usize;
                    let a4 = ((alpha_q >> (i * 4)) & 0xf) as u8;
                    let a = (a4 << 4) | a4;
                    let o = ((y * width + x) * 4) as usize;
                    out[o] = rgb[i][0];
                    out[o + 1] = rgb[i][1];
                    out[o + 2] = rgb[i][2];
                    out[o + 3] = a;
                }
            }
        }
    }
    out
}

fn decode_dxt5(width: u32, height: u32, src: &[u8]) -> Vec<u8> {
    let bx = (width + 3) / 4;
    let by = (height + 3) / 4;
    let mut out = vec![0u8; (width * height * 4) as usize];
    for ty in 0..by {
        for tx in 0..bx {
            let boff = ((ty * bx + tx) * 16) as usize;
            if boff + 16 > src.len() {
                break;
            }
            let a0 = src[boff] as u16;
            let a1 = src[boff + 1] as u16;
            let mut apal = [0u8; 8];
            apal[0] = a0 as u8;
            apal[1] = a1 as u8;
            if a0 > a1 {
                for k in 1..=6 {
                    apal[k + 1] = (((7 - k as u16) * a0 + (k as u16) * a1) / 7) as u8;
                }
            } else {
                for k in 1..=4 {
                    apal[k + 1] = (((5 - k as u16) * a0 + (k as u16) * a1) / 5) as u8;
                }
                apal[6] = 0;
                apal[7] = 255;
            }
            let mut abits = 0u64;
            for b in 0..6 {
                abits |= (src[boff + 2 + b] as u64) << (8 * b);
            }
            let c0_raw = u16_le(src, boff + 8);
            let c1_raw = u16_le(src, boff + 10);
            let bits = u32_le(src, boff + 12);
            let rgb = decode_dxt_color_block(c0_raw, c1_raw, bits);
            for py in 0..4 {
                let y = ty * 4 + py;
                if y >= height {
                    continue;
                }
                for px in 0..4 {
                    let x = tx * 4 + px;
                    if x >= width {
                        continue;
                    }
                    let i = (py * 4 + px) as usize;
                    let a = apal[((abits >> (3 * i)) & 7) as usize];
                    let o = ((y * width + x) * 4) as usize;
                    out[o] = rgb[i][0];
                    out[o + 1] = rgb[i][1];
                    out[o + 2] = rgb[i][2];
                    out[o + 3] = a;
                }
            }
        }
    }
    out
}

fn extract_channel(val: u32, mask: u32, default: u8) -> u8 {
    if mask == 0 {
        return default;
    }
    let shift = mask.trailing_zeros();
    let maxv = mask >> shift;
    let raw = (val & mask) >> shift;
    ((raw * 255 + maxv / 2) / maxv).min(255) as u8
}

#[allow(clippy::too_many_arguments)]
fn decode_uncompressed_dds(
    width: u32,
    height: u32,
    pf_flags: u32,
    bit_count: u32,
    r_mask: u32,
    g_mask: u32,
    b_mask: u32,
    a_mask: u32,
    src: &[u8],
) -> Option<Vec<u8>> {
    let bpp = (bit_count / 8) as usize;
    if !matches!(bpp, 1 | 2 | 3 | 4) {
        return None;
    }
    let count = (width * height) as usize;
    if src.len() < count * bpp {
        return None;
    }
    let has_alpha_flag = (pf_flags & 0x1) != 0 || a_mask != 0;
    let is_luma = (pf_flags & 0x20000) != 0 && (pf_flags & 0x40) == 0;
    let mut out = vec![0u8; count * 4];
    for i in 0..count {
        let p = i * bpp;
        let v = match bpp {
            1 => src[p] as u32,
            2 => u16::from_le_bytes([src[p], src[p + 1]]) as u32,
            3 => (src[p] as u32) | ((src[p + 1] as u32) << 8) | ((src[p + 2] as u32) << 16),
            4 => u32_le(src, p),
            _ => unreachable!(),
        };
        let o = i * 4;
        if is_luma {
            let l = extract_channel(v, r_mask.max(0xff), 255);
            out[o] = l;
            out[o + 1] = l;
            out[o + 2] = l;
            out[o + 3] = if has_alpha_flag {
                extract_channel(v, a_mask, 255)
            } else {
                255
            };
        } else {
            out[o] = extract_channel(v, r_mask, 0);
            out[o + 1] = extract_channel(v, g_mask, 0);
            out[o + 2] = extract_channel(v, b_mask, 0);
            out[o + 3] = if has_alpha_flag {
                extract_channel(v, a_mask, 255)
            } else {
                255
            };
        }
    }
    Some(out)
}


#[cfg(test)]
mod tests {
    use super::*;
    use kr_rho::{parse_reobject, reobject::ReObjectKind};

    #[test]
    fn resolves_and_decodes_village_and_castle_textures() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        let mut resolver = TextureResolver::new(&vfs);

        for (stem, tid, th) in [
            ("V_backs", Some("village_R01"), Some("village")),
            ("skydome00", Some("village_R01"), Some("village")),
            ("sign00", Some("village_R01"), Some("village")),
            ("ad_fence_a", Some("village_R01"), Some("village")),
            ("cement01", Some("village_R01"), Some("village")),
        ] {
            let tex = resolver
                .load(stem, tid, th, &[])
                .unwrap_or_else(|| panic!("failed to load {stem}"));
            assert!(tex.width > 0 && tex.height > 0);
            assert_eq!(tex.rgba8.len(), (tex.width * tex.height * 4) as usize);
            eprintln!("decoded {stem} -> {} ({}x{}, alpha={})", tex.source_path, tex.width, tex.height, tex.has_alpha);
        }

        // Inspect AlphaProperty / ToonProperty / ToonRigid corners on real assets.
        let track_bytes = vfs.read("track/village_R01/track_cn.1s").expect("track_cn");
        let root = parse_reobject(&track_bytes).expect("parse track_cn");
        let mut alpha_samples = Vec::new();
        let mut bf_samples = std::collections::BTreeSet::new();
        let mut zbuf_samples = std::collections::BTreeSet::new();
        let mut strip_count = 0usize;
        let mut bill_count = 0usize;
        fn walk_props(
            o: &kr_rho::ReObject,
            alphas: &mut Vec<String>,
            bfs: &mut std::collections::BTreeSet<u32>,
            zbufs: &mut std::collections::BTreeSet<(u32, u8)>,
            strips: &mut usize,
            bills: &mut usize,
        ) {
            match &o.kind {
                ReObjectKind::TrackContainer { scene, .. } => walk_props(scene, alphas, bfs, zbufs, strips, bills),
                ReObjectKind::ReBillboard(n) => {
                    *bills += 1;
                    walk_node_p(n, alphas, bfs, zbufs, strips, bills);
                }
                ReObjectKind::ReTriStrip { node, .. } => {
                    *strips += 1;
                    walk_node_p(node, alphas, bfs, zbufs, strips, bills);
                }
                ReObjectKind::Relement(node)
                | ReObjectKind::ReTriList { node, .. }
                | ReObjectKind::ReToonRigid { node, .. }
                | ReObjectKind::ReKart { node, .. } => walk_node_p(node, alphas, bfs, zbufs, strips, bills),
                ReObjectKind::AlphaProperty(a) if alphas.len() < 8 => {
                    alphas.push(format!("{a:?}"));
                }
                ReObjectKind::BackFaceProperty(b) => {
                    bfs.insert(*b);
                }
                ReObjectKind::ZBufProperty { func, write_enable } => {
                    zbufs.insert((*func, *write_enable));
                }
                _ => {}
            }
        }
        fn walk_node_p(
            n: &kr_rho::ReNode,
            alphas: &mut Vec<String>,
            bfs: &mut std::collections::BTreeSet<u32>,
            zbufs: &mut std::collections::BTreeSet<(u32, u8)>,
            strips: &mut usize,
            bills: &mut usize,
        ) {
            for p in n.properties.iter().flatten() {
                walk_props(p, alphas, bfs, zbufs, strips, bills);
            }
            for c in &n.children {
                walk_props(c, alphas, bfs, zbufs, strips, bills);
            }
        }
        walk_props(&root, &mut alpha_samples, &mut bf_samples, &mut zbuf_samples, &mut strip_count, &mut bill_count);
        eprintln!("village_R01: strips={strip_count} billboards={bill_count} bf={bf_samples:?} zbuf={zbuf_samples:?}");
        for a in alpha_samples {
            eprintln!("  alpha: {a}");
        }

        // Inspect Kart Brutus_Z7 ToonProperty + ToonRigid corner decoding.
        let kart_bytes = vfs.read("kart/Brutus_Z7/model.1s").expect("brutus");
        let kart = parse_reobject(&kart_bytes).expect("parse brutus");
        fn walk_kart(o: &kr_rho::ReObject) {
            match &o.kind {
                ReObjectKind::ReKart { node, .. } | ReObjectKind::Relement(node) => {
                    for p in node.properties.iter().flatten() {
                        if let ReObjectKind::ToonProperty(tp) = &p.kind {
                            eprintln!("Kart node {:?} ToonProperty: {tp:?}", node.name);
                        }
                    }
                    for c in &node.children {
                        walk_kart(c);
                    }
                }
                ReObjectKind::ReToonRigid { node, data } => {
                    for p in node.properties.iter().flatten() {
                        match &p.kind {
                            ReObjectKind::ToonProperty(tp) => eprintln!("ToonRigid {:?} ToonProp: {tp:?}", node.name),
                            ReObjectKind::MtlProperty(mp) => eprintln!("ToonRigid {:?} MtlProp: {mp:?}", node.name),
                            _ => {}
                        }
                    }
                    if let Some(first_c) = data.normals.first() {
                        let b: Vec<u8> = first_c.iter().flat_map(|f| f.to_le_bytes()).collect();
                        let u0 = u16::from_le_bytes([b[0], b[1]]);
                        let u1 = u16::from_le_bytes([b[2], b[3]]);
                        let uv0 = f32::from_le_bytes([b[4], b[5], b[6], b[7]]);
                        let uv1 = f32::from_le_bytes([b[8], b[9], b[10], b[11]]);
                        let n0 = data.aux_vecs2.get(u1 as usize);
                        eprintln!("ToonRigid {:?}: c0 unk={u0} nidx={u1} uv=({uv0:.3},{uv1:.3}) norm={n0:?}", node.name);
                    }
                    for c in &node.children {
                        walk_kart(c);
                    }
                }
                _ => {}
            }
        }
        walk_kart(&kart);
    }

    #[test]
    fn fast_srgb_lut_and_native_bc_dds_guards() {
        // 1) Verify fast piecewise linear->sRGB LUT matches exact formula within <= 1 LSB across [0..1].
        for i in 0..=4096 {
            let x = i as f32 / 4096.0;
            let exact = {
                let s = if x <= 0.0031308 {
                    x * 12.92
                } else {
                    1.055 * x.powf(1.0 / 2.4) - 0.055
                };
                (s.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
            };
            let fast = lin_to_srgb_u8_fast(x);
            assert!(
                fast.abs_diff(exact) <= 1,
                "LUT drift > 1 LSB at x={x}: exact={exact}, fast={fast}"
            );
        }

        // 2) Verify native BC DDS parser on real theme_china.rho textures:
        //    - Multi-mip opaque DXT1 and DXT3 textures parse into `Bc1Srgb` / `Bc2Srgb`.
        //    - Single-mip DDS (`dwMipMapCount <= 1`) and DXT1 1-bit alpha reject cleanly to None.
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        let mut resolver = TextureResolver::new(&vfs);
        let mut bc1_cnt = 0usize;
        let mut bc2_cnt = 0usize;
        let mut bc3_cnt = 0usize;
        let mut fallback_cnt = 0usize;
        for pack in vfs.packs() {
            if !pack.meta.file_name.eq_ignore_ascii_case("theme_china.rho") {
                continue;
            }
            for entry in pack.archive.files() {
                if !entry.ext.eq_ignore_ascii_case("dds") {
                    continue;
                }
                let prefix = pack.meta.vfs_prefix.trim_end_matches('/');
                let full = format!("{prefix}/{}", entry.rel_path);
                if let Ok(bytes) = vfs.read(&full) {
                    if let Some(dec) = try_parse_native_bc_dds(&bytes, &full) {
                        let bc = dec.bc.expect("bc present");
                        assert!(bc.mips.len() >= 2, "{full} must have >=2 mips");
                        assert!(bc.width % 4 == 0 && bc.height % 4 == 0);
                        match bc.format {
                            BcFormat::Bc1Srgb => {
                                assert!(!dec.has_alpha, "native BC1 must be opaque");
                                bc1_cnt += 1;
                            }
                            BcFormat::Bc2Srgb => bc2_cnt += 1,
                            BcFormat::Bc3Srgb => bc3_cnt += 1,
                        }
                    } else {
                        fallback_cnt += 1;
                    }
                }
            }
        }
        eprintln!(
            "theme_china.rho native BC coverage: bc1={bc1_cnt}, bc2={bc2_cnt}, bc3={bc3_cnt}, fallback={fallback_cnt}"
        );
        assert!(
            bc1_cnt > 100 && bc2_cnt >= 4 && fallback_cnt > 0,
            "expected substantial BC1/BC2 coverage + guard fallbacks in theme_china.rho (bc1={bc1_cnt}, bc2={bc2_cnt}, bc3={bc3_cnt}, fallback={fallback_cnt})"
        );
        let loaded = resolver
            .load_with_bc("cement01", Some("village_R01"), Some("village"), &[], true)
            .expect("cement01");
        assert!(loaded.width >= 4 && loaded.height >= 4);
    }
}