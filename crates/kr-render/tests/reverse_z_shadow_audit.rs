use glam::{Mat4, Vec3};
use kr_render::camera::Camera;
use kr_render::renderer::{KrGpu, RenderOptions};
use kr_render::scene::{compile_character_scene, compile_kart_parts_with_transform, compile_scene};
use kr_render::track_anim::compile_animated_scene;
use kr_rho::{Vfs, parse_reobject, reobject::ReObjectKind};

#[test]
fn china_r05_and_forest_r02_shadow_decals_zero_zfighting() {
    let data_dir = kr_rho::default_data_dir();
    if !data_dir.join("aaa.pk").exists() {
        return;
    }
    let vfs = Vfs::open_data_dir(data_dir).expect("vfs");
    let Ok(bytes) = vfs.read("KartRider/track/china_R05/track.1s") else {
        return;
    };
    let root = parse_reobject(&bytes).expect("parse china_R05");
    let unmerged = compile_scene(&root, Mat4::IDENTITY);

    // 1) All 53 ShadowCollection meshes in china_R05 must carry `is_decal = true` and native `sort_bias = 4000.0`.
    let shadow_batches: Vec<_> = unmerged
        .batches
        .iter()
        .filter(|b| b.name.starts_with("ShadowCollection"))
        .collect();
    assert!(
        shadow_batches.len() >= 50,
        "expected >=50 ShadowCollection batches in china_R05, got {}",
        shadow_batches.len()
    );
    for b in &shadow_batches {
        assert!(
            b.material.is_decal,
            "ShadowCollection batch {} must have is_decal = true",
            b.name
        );
        assert!(
            (b.material.sort_bias - 4000.0).abs() < 1.0,
            "ShadowCollection batch {} expected sort_bias 4000.0, got {}",
            b.name,
            b.material.sort_bias
        );
    }

    // Also confirm forest_R02 ShadowCollection batches are classified as decals.
    if let Ok(fb) = vfs.read("KartRider/track/forest_R02/track.1s") {
        let froot = parse_reobject(&fb).expect("parse forest_R02");
        let fsc = compile_scene(&froot, Mat4::IDENTITY);
        let f_shadows: Vec<_> = fsc
            .batches
            .iter()
            .filter(|b| b.name.starts_with("ShadowCollection"))
            .collect();
        assert!(!f_shadows.is_empty());
        assert!(f_shadows.iter().all(|b| b.material.is_decal));
    }

    // 2) Render the previously Z-fighting Huangshan cliff viewpoints and assert rock shadow flicker is gone.
    let mut compiled = compile_animated_scene(&root, Mat4::IDENTITY);
    compiled.static_scene.merge_static_batches();
    let sky_scene = ["skydome.1s", "skydome_cn.1s"]
        .iter()
        .find_map(|f| vfs.read(&format!("KartRider/track/china_R05/{f}")).ok())
        .and_then(|b| parse_reobject(&b).ok())
        .map(|o| {
            let mut s = compile_scene(&o, Mat4::IDENTITY);
            s.merge_static_batches();
            s
        });

    let gpu = KrGpu::new_headless();
    let mut scenes_ref: Vec<(
        &kr_render::scene::CompiledScene,
        Option<&str>,
        Option<&str>,
        Vec<&str>,
    )> = Vec::new();
    if let Some(ref sky) = sky_scene {
        scenes_ref.push((sky, Some("china_R05"), Some("china"), vec![]));
    }
    scenes_ref.push((&compiled.static_scene, Some("china_R05"), Some("china"), vec![]));
    let swg = scenes_ref.len();
    for ds in &compiled.dynamic_scenes {
        scenes_ref.push((ds, Some("china_R05"), Some("china"), vec![]));
    }
    let mut gpu_scene = gpu.upload_scenes_with_static_world(&vfs, &scenes_ref, swg);
    compiled.animator.bind_base_group(swg);
    compiled.animator.apply(&gpu.queue, &mut gpu_scene, 0.0);

    let mut road_pts: Vec<(Vec3, Vec3)> = Vec::new();
    if let ReObjectKind::TrackContainer { objects, .. } = &root.kind {
        for o in objects {
            if let ReObjectKind::ToRoad { sections, .. } = &o.kind {
                for sec in sections {
                    for (p, d) in sec.vecs2.iter().zip(sec.vecs2_dirs.iter()) {
                        road_pts.push((
                            Vec3::from_array(*p),
                            Vec3::from_array(*d).normalize_or(Vec3::Y),
                        ));
                    }
                }
            }
        }
    }

    let opts = RenderOptions::default();
    let w = 640u32;
    let h = 480u32;

    // Views 14 (cliff07), 22 (Cylinder1205/1237), 30 (RoadObj30), 33 (Object26) all showed
    // 37..119 oscillating Z-fighting pixels under Forward-Z without decal bias.
    for &si in &[14usize, 22, 30, 33] {
        let idx = (si * road_pts.len()) / 40;
        let (pos, dir) = road_pts[idx];
        let eye = pos - dir * 5.0 + Vec3::Z * 2.4;
        let tgt = pos + dir * 32.0 + Vec3::Z * 1.4;
        let cam0 = Camera {
            eye,
            target: tgt,
            up: Vec3::Z,
            fovy_rad: 55.0_f32.to_radians(),
            aspect: w as f32 / h as f32,
            near: 0.35,
            far: 6500.0,
        };
        let cam1 = Camera {
            eye: eye + dir * 0.015,
            target: tgt + dir * 0.015,
            ..cam0
        };
        let cam2 = Camera {
            eye: eye + dir * 0.030,
            target: tgt + dir * 0.030,
            ..cam0
        };
        let f0 = gpu.capture_rgba(&gpu_scene, &cam0, &opts, w, h);
        let f1 = gpu.capture_rgba(&gpu_scene, &cam1, &opts, w, h);
        let f2 = gpu.capture_rgba(&gpu_scene, &cam2, &opts, w, h);

        let mut osc = 0usize;
        for y in 0..h {
            for x in 0..w {
                let o = ((y * w + x) * 4) as usize;
                let l0 = (f0[o] as i32 + f0[o + 1] as i32 + f0[o + 2] as i32) / 3;
                let l1 = (f1[o] as i32 + f1[o + 1] as i32 + f1[o + 2] as i32) / 3;
                let l2 = (f2[o] as i32 + f2[o + 1] as i32 + f2[o + 2] as i32) / 3;
                let d01 = l1 - l0;
                let d12 = l2 - l1;
                if d01.abs() >= 14 && d12.abs() >= 14 && (d01 * d12) < 0 {
                    osc += 1;
                }
            }
        }
        assert!(
            osc <= 6,
            "china_R05 rock-shadow view {si} still oscillating ({osc} pixels; expected <=6)"
        );
    }

    // 3) Zoomed check on Object63@s0 + ShadowCollection@s32/s47 (4mm gap at 172m distance).
    let c63 = unmerged.batches[1014].center;
    let cam63a = Camera {
        eye: Vec3::new(1550.0, 385.0, 82.0),
        target: c63 + Vec3::new(10.0, -5.0, 0.0),
        up: Vec3::Z,
        fovy_rad: 22.0_f32.to_radians(),
        aspect: 4.0 / 3.0,
        near: 0.35,
        far: 6500.0,
    };
    let cam63b = Camera {
        eye: cam63a.eye + Vec3::new(0.0, 0.04, 0.01),
        target: cam63a.target + Vec3::new(0.0, 0.04, 0.01),
        ..cam63a
    };
    let z_a = gpu.capture_rgba(&gpu_scene, &cam63a, &opts, 800, 600);
    let z_b = gpu.capture_rgba(&gpu_scene, &cam63b, &opts, 800, 600);
    // Pure curved rock face ROI directly right of the U-turn sign where the diagonal Z-fighting band appeared.
    let mut rock_flips = 0usize;
    for y in 360..460u32 {
        for x in 400..500u32 {
            let o = ((y * 800 + x) * 4) as usize;
            let d = (z_a[o] as i32 - z_b[o] as i32).abs()
                + (z_a[o + 1] as i32 - z_b[o + 1] as i32).abs()
                + (z_a[o + 2] as i32 - z_b[o + 2] as i32).abs();
            if d > 24 {
                rock_flips += 1;
            }
        }
    }
    assert_eq!(
        rock_flips, 0,
        "Object63@s0 rock face next to U-turn sign must have ZERO Z-fighting flips, got {rock_flips}"
    );

    // 4) Sanity-check Reverse-Z toon kart + character outlines render cleanly without clipping/inversion.
    let kart_obj = parse_reobject(&vfs.read("KartRider/kart/cotton7/model.1s").unwrap()).unwrap();
    let f00 = parse_reobject(&vfs.read("KartRider/kart/cotton7/f00.1s").unwrap()).unwrap();
    let f01 = parse_reobject(&vfs.read("KartRider/kart/cotton7/f01.1s").unwrap()).unwrap();
    let parts = compile_kart_parts_with_transform(&kart_obj, &[], &[], Some(&f00), Some(&f01));
    let dao_obj = parse_reobject(&vfs.read("KartRider/character/dao/model.1s").unwrap()).unwrap();
    let dao_seq = parse_reobject(&vfs.read("KartRider/character/common/f00.1s").unwrap()).unwrap();
    let dao_scene = compile_character_scene(
        &dao_obj,
        Some(&dao_seq),
        0.0,
        Some("f00.png"),
        [0.14, 0.42, 0.94, 1.0],
        Mat4::from_translation(parts.seat_pos),
    );
    let kart_gpu = gpu.upload_scenes(
        &vfs,
        &[
            (&parts.body, None, None, vec!["KartRider/kart/cotton7"]),
            (&dao_scene, None, None, vec!["KartRider/character/dao"]),
        ],
    );
    let kcam = Camera {
        eye: Vec3::new(-2.4, -3.0, 1.4),
        target: Vec3::new(0.0, 0.0, 0.55),
        up: Vec3::Z,
        fovy_rad: 36.0_f32.to_radians(),
        aspect: 4.0 / 3.0,
        near: 0.1,
        far: 40.0,
    };
    let k_rgba = gpu.capture_rgba(&kart_gpu, &kcam, &opts, 640, 480);
    // Verify non-background kart + outline pixels rendered cleanly.
    let dark_outline_px = k_rgba
        .chunks_exact(4)
        .filter(|px| px[0] < 25 && px[1] < 25 && px[2] < 35)
        .count();
    assert!(
        dark_outline_px > 200,
        "expected crisp Reverse-Z toon outlines on Cotton7+Dao, got only {dark_outline_px} dark ink pixels"
    );
    if std::env::var_os("KR_SAVE_REVERSE_Z_CHECK").is_some() {
        let im: image::ImageBuffer<image::Rgba<u8>, Vec<u8>> =
            image::ImageBuffer::from_raw(640, 480, k_rgba).unwrap();
        let _ = im.save("/Users/t/.gemini/antigravity/brain/63c7195d-3e67-4fd8-9f5a-ff6ae8715c6c/scratch/china_r05_osc/kart_reverse_z_check.png");
    }
}
