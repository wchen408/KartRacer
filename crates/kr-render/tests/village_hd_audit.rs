use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use glam::Mat4;
use image::{ImageBuffer, Rgba};
use kr_render::camera::Camera;
use kr_render::renderer::{KrGpu, RenderOptions};
use kr_render::scene::{CompiledScene, compile_scene};
use kr_render::tex::TextureResolver;
use kr_render::upscale::{UpscaleBatch, VillageTexClass, detect_tile_axes};
use kr_rho::{Vfs, parse_reobject};

fn data_dir() -> &'static Path {
    Path::new("/Users/t/.gemini/antigravity/scratch/KartRider-Native/data")
}

#[test]
fn audit_village_theme_textures_and_renders() {
    if !data_dir().join("aaa.pk").exists() {
        return;
    }
    let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
    let mut resolver = TextureResolver::new(&vfs);

    // 1) Discover all village tracks in VFS.
    let mut village_tracks: BTreeSet<String> = BTreeSet::new();
    for pack in vfs.packs() {
        let fname = pack.meta.file_name.to_ascii_lowercase();
        if let Some(rest) = fname.strip_prefix("track_village_") {
            if let Some(stem) = rest.strip_suffix(".rho") {
                village_tracks.insert(format!("village_{}", stem.to_ascii_uppercase()));
            }
        }
    }
    // Resolve canonical folder casing from actual pack prefixes
    let mut folders: Vec<String> = Vec::new();
    for pack in vfs.packs() {
        let pfx = pack.meta.vfs_prefix.trim_end_matches('/');
        if let Some(folder) = pfx.strip_prefix("KartRider/track/") {
            if folder.to_ascii_lowercase().starts_with("village_") {
                folders.push(folder.to_string());
            }
        }
    }
    folders.sort();
    folders.dedup();
    println!("Found {} village track folders: {:?}", folders.len(), folders);

    // 2) Scan every village track + skydome to catalog EVERY unique texture resolved under theme="village".
    let mut tex_stats: BTreeMap<String, (u32, u32, bool, usize, BTreeSet<(u32, u32)>)> =
        BTreeMap::new();
    let mut per_track_tex_count: Vec<(String, usize, u64)> = Vec::new();

    for folder in &folders {
        let mut track_unique: BTreeSet<String> = BTreeSet::new();
        let mut track_raw_pixels: u64 = 0;
        for fname in ["track.1s", "track_cn.1s", "skydome.1s", "skydome_cn.1s"] {
            let path = format!("KartRider/track/{folder}/{fname}");
            let Ok(bytes) = vfs.read(&path) else { continue };
            let Ok(obj) = parse_reobject(&bytes) else { continue };
            let scene = compile_scene(&obj, Mat4::IDENTITY);
            for b in &scene.batches {
                if let Some(ref tname) = b.material.texture_name {
                    if let Some(dec) = resolver.load(tname, Some(folder), Some("village"), &[]) {
                        let entry = tex_stats.entry(dec.source_path.clone()).or_insert((
                            dec.width,
                            dec.height,
                            dec.has_alpha,
                            0,
                            BTreeSet::new(),
                        ));
                        if track_unique.insert(dec.source_path.clone()) {
                            entry.3 += 1;
                            track_raw_pixels += dec.width as u64 * dec.height as u64;
                        }
                        entry.4.insert((b.material.wrap_u, b.material.wrap_v));
                    }
                }
            }
        }
        per_track_tex_count.push((folder.clone(), track_unique.len(), track_raw_pixels));
    }

    // Also count every texture inside theme_village.rho
    let mut theme_village_files = 0usize;
    if let Some(pack) = vfs.pack_by_filename("theme_village.rho") {
        for f in pack.archive.files() {
            let ext = f.ext.to_ascii_lowercase();
            if matches!(ext.as_str(), "dds" | "png" | "jpg" | "jpeg" | "tga") {
                theme_village_files += 1;
            }
        }
    }

    let mut by_size: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut total_pixels: u64 = 0;
    for (w, h, _, _, _) in tex_stats.values() {
        *by_size.entry((*w, *h)).or_default() += 1;
        total_pixels += (*w as u64) * (*h as u64);
    }
    println!(
        "Total unique textures referenced across all {} village tracks: {} (theme_village.rho has {} image files), total raw pixels = {:.2} MP",
        folders.len(),
        tex_stats.len(),
        theme_village_files,
        total_pixels as f64 / 1e6
    );
    println!("Resolution histogram:");
    for ((w, h), cnt) in &by_size {
        println!("  {w}x{h}: {cnt} textures");
    }

    // Print top 45 most-used textures across village tracks
    let mut sorted: Vec<_> = tex_stats.iter().collect();
    sorted.sort_by(|a, b| b.1.3.cmp(&a.1.3).then_with(|| a.0.cmp(b.0)));
    println!("Top 45 textures across village maps:");
    for (path, (w, h, alpha, used_in, wraps)) in sorted.iter().take(45) {
        println!(
            "  [{used_in:2} tracks] {w:4}x{h:<4} alpha={alpha:<5} wraps={wraps:?}  {path}"
        );
    }

    // Print per-track pixel budgets for main playable tracks
    println!("Per-track unique texture counts (R/I/S/F):");
    for (folder, cnt, px) in &per_track_tex_count {
        if folder.contains("_R") || folder.contains("_I") || folder.contains("_S") || folder.contains("_F") {
            println!("  {folder:<14}: {cnt:3} textures, raw={:.2} MP", *px as f64 / 1e6);
        }
    }

    // 3) Optionally capture before/after renders if KR_VILLAGE_DUMP_DIR is set.
    if let Ok(dump_dir) = std::env::var("KR_VILLAGE_DUMP_DIR") {
        let out_dir = PathBuf::from(dump_dir);
        let _ = std::fs::create_dir_all(&out_dir);
        let gpu = KrGpu::new_headless();
        let opts = RenderOptions {
            clear_color: [0.46, 0.74, 0.96, 1.0],
            ..RenderOptions::default()
        };
        for tid in ["village_R01", "village_R02", "village_I01", "village_R09"] {
            let track_bytes = ["track.1s", "track_cn.1s"]
                .iter()
                .find_map(|f| vfs.read(&format!("KartRider/track/{tid}/{f}")).ok());
            let Some(tb) = track_bytes else { continue };
            let track_obj = parse_reobject(&tb).expect("parse track");
            let mut track_s = compile_scene(&track_obj, Mat4::IDENTITY);
            let start = track_s
                .dummies
                .iter()
                .find(|d| d.name.to_ascii_lowercase().contains("start"))
                .cloned();
            track_s.merge_static_batches();
            let sky_s = ["skydome.1s", "skydome_cn.1s"]
                .iter()
                .find_map(|f| vfs.read(&format!("KartRider/track/{tid}/{f}")).ok())
                .and_then(|b| parse_reobject(&b).ok())
                .map(|o| {
                    let mut sc = compile_scene(&o, Mat4::IDENTITY);
                    sc.merge_static_batches();
                    sc
                });
            let mut list: Vec<(&CompiledScene, Option<&str>, Option<&str>, Vec<&str>)> = Vec::new();
            if let Some(ref sky) = sky_s {
                list.push((sky, Some(tid), Some("village"), vec![]));
            }
            list.push((&track_s, Some(tid), Some("village"), vec![]));
            let t_up = Instant::now();
            let gpu_scene = gpu.upload_scenes(&vfs, &list);
            let up_ms = t_up.elapsed().as_secs_f64() * 1000.0;

            let cam = if let Some(st) = start {
                Camera::behind_kart(st.pos, st.rot_3x3, 16.0 / 9.0)
            } else {
                Camera::behind_kart(
                    [0.0, 0.0, 2.0],
                    [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
                    16.0 / 9.0,
                )
            };
            let out_path = out_dir.join(format!("{tid}_1080p.png"));
            gpu.capture_1080p(&gpu_scene, &cam, &opts, &out_path);
            println!("Saved 1080p render (upload+upscale={up_ms:.1} ms) -> {}", out_path.display());
        }

        // If `village_before` sibling exists, generate crisp 1:1 BEFORE|AFTER side-by-side detail crops!
        if let Some(parent) = out_dir.parent() {
            let before_dir = parent.join("village_before");
            if before_dir.exists() && out_dir != before_dir {
                let crops: &[(&str, &str, u32, u32, u32, u32)] = &[
                    ("village_R01", "r01_gantry_and_houses", 420, 120, 820, 440),
                    ("village_R01", "r01_road_and_curb", 240, 560, 900, 460),
                    ("village_R02", "r02_banners_and_windmills", 260, 200, 900, 460),
                    ("village_R02", "r02_cobble_and_road", 680, 560, 840, 480),
                    ("village_I01", "i01_billboard_and_road", 0, 220, 960, 540),
                    ("village_R09", "r09_startline_and_stands", 440, 260, 900, 520),
                ];
                for &(tid, cname, x, y, w, h) in crops {
                    let bp = before_dir.join(format!("{tid}_1080p.png"));
                    let ap = out_dir.join(format!("{tid}_1080p.png"));
                    if let (Ok(bi), Ok(ai)) = (image::open(&bp), image::open(&ap)) {
                        let b = bi.to_rgba8();
                        let a = ai.to_rgba8();
                        let cw = w.min(b.width().saturating_sub(x));
                        let ch = h.min(b.height().saturating_sub(y));
                        let mut cmp: ImageBuffer<Rgba<u8>, Vec<u8>> =
                            ImageBuffer::new(cw * 2 + 4, ch);
                        for py in 0..ch {
                            for px in 0..cw {
                                cmp.put_pixel(px, py, *b.get_pixel(x + px, y + py));
                                cmp.put_pixel(cw + 4 + px, py, *a.get_pixel(x + px, y + py));
                            }
                            for sep in 0..4 {
                                cmp.put_pixel(cw + sep, py, Rgba([255, 220, 0, 255]));
                            }
                        }
                        let cmp_path = out_dir.join(format!("cmp_{cname}.png"));
                        let _ = cmp.save(&cmp_path);
                    }
                }
            }
        }
    }
}

fn readback_texture_mip0(gpu: &KrGpu, tex: &wgpu::Texture, w: u32, h: u32) -> Vec<u8> {
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bpr = ((w * 4 + align - 1) / align) * align;
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("kr-readback"),
        size: (padded_bpr * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("kr-readback-enc"),
        });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue.submit(std::iter::once(enc.finish()));
    let slice = buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = gpu.device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    rx.recv().expect("map").expect("map ok");
    let mapped = slice.get_mapped_range().expect("mapped");
    let mut out = vec![0u8; (w * h * 4) as usize];
    for row in 0..h as usize {
        let src_off = row * padded_bpr as usize;
        let dst_off = row * (w as usize * 4);
        out[dst_off..dst_off + w as usize * 4]
            .copy_from_slice(&mapped[src_off..src_off + w as usize * 4]);
    }
    drop(mapped);
    buf.unmap();
    out
}

#[test]
fn village_hd_upscaler_preserves_color_palette_and_tiling() {
    if !data_dir().join("aaa.pk").exists() {
        return;
    }
    let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
    let mut resolver = TextureResolver::new(&vfs);
    let gpu = KrGpu::new_headless();
    assert!(gpu.upscaler.can_render_srgb, "adapter must support sRGB render targets");

    let samples = [
        ("cement06_start", "village_R01", true, true, 4u32),
        ("cement_16", "village_R01", true, true, 4u32),
        ("ad_board_b", "village_R01", false, false, 4u32),
        ("V_backs", "village_R01", true, false, 4u32),
        ("v_tree_set", "village_R01", false, false, 4u32),
        ("skydome", "village_R01", false, false, 2u32),
    ];

    for (name, tid, rep_u, rep_v, expected_scale) in samples {
        let dec = resolver
            .load(name, Some(tid), Some("village"), &[])
            .unwrap_or_else(|| panic!("missing sample {name}"));
        let class = VillageTexClass::classify(&dec.source_path, dec.width, dec.height, dec.has_alpha);
        let scale = class.target_scale(dec.width, dec.height, gpu.upscaler.max_dim);
        assert_eq!(scale, expected_scale, "{name} ({class:?}) unexpected scale");

        let mut batch = UpscaleBatch::new(&gpu.device);
        let (tex, _) =
            gpu.upscaler
                .upscale_texture(&gpu.device, &gpu.queue, &mut batch, &dec, rep_u, rep_v);
        batch.finish(&gpu.device, &gpu.queue);

        let dw = dec.width * scale;
        let dh = dec.height * scale;
        assert_eq!(tex.width(), dw);
        assert_eq!(tex.height(), dh);
        let hd_rgba = readback_texture_mip0(&gpu, &tex, dw, dh);

        // Verify mean RGB fidelity against original decoded pixels (opaque pixels weighted by alpha).
        let mean_rgb = |buf: &[u8]| -> [f64; 3] {
            let mut sum = [0.0f64; 3];
            let mut wsum = 0.0f64;
            for px in buf.chunks_exact(4) {
                let a = px[3] as f64 / 255.0;
                for c in 0..3 {
                    sum[c] += px[c] as f64 * a;
                }
                wsum += a;
            }
            let d = wsum.max(1.0);
            [sum[0] / d, sum[1] / d, sum[2] / d]
        };
        let orig_m = mean_rgb(&dec.rgba8);
        let hd_m = mean_rgb(&hd_rgba);
        let max_ch_drift = (orig_m[0] - hd_m[0])
            .abs()
            .max((orig_m[1] - hd_m[1]).abs())
            .max((orig_m[2] - hd_m[2]).abs());
        let (tile_u, tile_v) = detect_tile_axes(&dec, rep_u, rep_v);
        println!(
            "[HD CHECK {name:<14}] {:?} {}x{} -> {}x{} tile=({tile_u},{tile_v}) mean_orig=({:.1},{:.1},{:.1}) mean_hd=({:.1},{:.1},{:.1}) drift={max_ch_drift:.2}/255",
            class, dec.width, dec.height, dw, dh, orig_m[0], orig_m[1], orig_m[2], hd_m[0], hd_m[1], hd_m[2]
        );
        assert!(
            max_ch_drift < 3.5,
            "{name}: color palette drifted too far ({max_ch_drift:.2}/255)!"
        );

        // If detected as seamlessly tiling on U, verify left/right boundary continuity stayed tight!
        if tile_u {
            let border_diff = |buf: &[u8], w: usize, h: usize| -> f64 {
                let mut acc = 0.0f64;
                for y in 0..h {
                    let l = (y * w) * 4;
                    let r = (y * w + (w - 1)) * 4;
                    for c in 0..3 {
                        acc += (buf[l + c] as f64 - buf[r + c] as f64).abs();
                    }
                }
                acc / (h * 3) as f64
            };
            let b_orig = border_diff(&dec.rgba8, dec.width as usize, dec.height as usize);
            let b_hd = border_diff(&hd_rgba, dw as usize, dh as usize);
            assert!(
                b_hd <= b_orig + 8.0,
                "{name}: horizontal tile seam regressed (orig={b_orig:.2} -> hd={b_hd:.2})"
            );
        }
    }
}
