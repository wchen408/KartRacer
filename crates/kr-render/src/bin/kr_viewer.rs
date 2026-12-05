//! KartRider 1080p track + kart renderer CLI (offscreen capture & interactive Metal viewer).

use std::path::{Path, PathBuf};

use glam::Mat4;
use kr_render::camera::{Camera, RENDER_HEIGHT, RENDER_WIDTH};
use kr_render::renderer::{KrGpu, RenderOptions};
use kr_render::scene::{CompiledScene, compile_scene, local_matrix};
use kr_render::viewer::ViewerApp;
use kr_rho::{Vfs, parse_reobject};

fn load_track_bundle(
    vfs: &Vfs,
    track_id: &str,
    _theme: &str,
    kart_id: &str,
) -> (CompiledScene, Option<CompiledScene>, CompiledScene, Camera) {
    let track_vfs = if vfs.read(&format!("KartRider/track/{track_id}/track_cn.1s")).is_ok() {
        format!("KartRider/track/{track_id}/track_cn.1s")
    } else {
        format!("KartRider/track/{track_id}/track.1s")
    };
    let track_obj = parse_reobject(&vfs.read(&track_vfs).expect("read track")).expect("parse track");
    let track_scene = compile_scene(&track_obj, Mat4::IDENTITY);

    let sky_scene = ["skydome.1s", "skydome_cn.1s"]
        .iter()
        .find_map(|f| vfs.read(&format!("KartRider/track/{track_id}/{f}")).ok())
        .and_then(|bytes| parse_reobject(&bytes).ok())
        .map(|obj| compile_scene(&obj, Mat4::IDENTITY));

    let start_dummy = track_scene
        .dummies
        .iter()
        .find(|d| d.name.eq_ignore_ascii_case("start"))
        .cloned()
        .unwrap_or(kr_render::scene::DummyMarker {
            name: "default".to_string(),
            pos: [0.0, 0.0, 0.0],
            rot_3x3: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        });

    let kart_obj =
        parse_reobject(&vfs.read(&format!("KartRider/kart/{kart_id}/model.1s")).expect("read kart"))
            .expect("parse kart");
    // `ToDummy "start"` points track-forward along local `-Y`, while `ReKart` faces local `+Y`.
    let r = start_dummy.rot_3x3;
    let kart_rot = [-r[0], -r[1], r[2], -r[3], -r[4], r[5], r[6], r[7], r[8]];
    let kart_xf = local_matrix(kart_rot, start_dummy.pos, [1.0, 1.0, 1.0]);
    let kart_scene = compile_scene(&kart_obj, kart_xf);
    let cam = Camera::behind_kart(
        start_dummy.pos,
        kart_rot,
        RENDER_WIDTH as f32 / RENDER_HEIGHT as f32,
    );
    (track_scene, sky_scene, kart_scene, cam)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data_dir = Path::new("/Users/t/.gemini/antigravity/scratch/KartRider-Native/data");
    let vfs = Vfs::open_data_dir(data_dir).expect("mount data dir");

    if args.first().map(String::as_str) == Some("--diag") {
        use kr_rho::reobject::ReObjectKind;
        let sky_b = vfs.read("KartRider/track/village_R01/skydome.1s").expect("sky");
        let sky_s = compile_scene(&parse_reobject(&sky_b).unwrap(), Mat4::IDENTITY);
        println!("village skydome bounds: {:?}..{:?}, batches={}", sky_s.bounds_min, sky_s.bounds_max, sky_s.batches.len());
        for b in &sky_s.batches {
            println!("  sky batch {:?} verts={} idx={} tex={:?} mat={:?}", b.name, b.vertices.len(), b.indices.len(), b.material.texture_name, b.material);
        }

        let tr_b = vfs.read("KartRider/track/village_R01/track_cn.1s").expect("tr");
        let tr_obj = parse_reobject(&tr_b).unwrap();
        let tr_s = compile_scene(&tr_obj, Mat4::IDENTITY);
        println!("village track bounds: {:?}..{:?}, fog={:?}", tr_s.bounds_min, tr_s.bounds_max, tr_s.fog);
        if let Some(st) = tr_s.dummies.iter().find(|d| d.name == "start") {
            println!("village start dummy: pos={:?} rot={:?}", st.pos, st.rot_3x3);
        }
        if let ReObjectKind::TrackContainer { objects, .. } = &tr_obj.kind {
            for o in objects {
                if let ReObjectKind::ToRoad { name, sections, .. } = &o.kind {
                    if let (Some(s0), Some(s1)) = (sections.first(), sections.get(1)) {
                        println!("road {:?} (secs={}): s0.v0={:?} s1.v0={:?}", name, sections.len(), s0.vertices.first(), s1.vertices.first());
                    }
                }
            }
        }
        let mut resolver = kr_render::tex::TextureResolver::new(&vfs);
        for b in tr_s.batches.iter().filter(|b| b.name.to_ascii_lowercase().contains("start") || b.name.contains("arch") || b.material.texture_name.as_deref().map_or(false, |t| t.contains("start"))) {
            let resolved = b.material.texture_name.as_deref().and_then(|t| resolver.load(t, Some("village_R01"), Some("village"), &[]));
            let mut min_c = [1.0f32; 4];
            let mut max_c = [0.0f32; 4];
            for v in &b.vertices {
                for ch in 0..4 {
                    min_c[ch] = min_c[ch].min(v.color[ch]);
                    max_c[ch] = max_c[ch].max(v.color[ch]);
                }
            }
            println!(
                "  track start-related mesh {:?} is_toon={} tex={:?} resolved={:?} v0_col={:?} ({:08x}) vcol={min_c:?}..{max_c:?} cull={}",
                b.name,
                b.is_toon,
                b.material.texture_name,
                resolved.as_ref().map(|d| (&d.source_path, d.width, d.height, &d.rgba8[..8])),
                b.vertices.first().map(|v| v.color),
                b.vertices.first().map_or(0, |v| v.color[0].to_bits()),
                b.material.cull_mode,
            );
        }
        // Check a few RoadObj01 sections in order 0..16 to verify curve direction at first corner!
        if let ReObjectKind::TrackContainer { objects, .. } = &tr_obj.kind {
            for o in objects {
                if let ReObjectKind::ToRoad { name, sections, .. } = &o.kind {
                    if name == "RoadObj01" {
                        for si in 0..16.min(sections.len()) {
                            println!("  village RoadObj01[{si}] v0={:?}", sections[si].vertices.first());
                        }
                    }
                }
            }
        }

        // Check Brutus_Z7 nodes, visual_flags, properties, UVs, and textures!
        let k_b = vfs.read("KartRider/kart/Brutus_Z7/model.1s").expect("kart");
        let k_obj = parse_reobject(&k_b).unwrap();
        fn dump_k(o: &kr_rho::ReObject, depth: usize) {
            match &o.kind {
                ReObjectKind::ReKart { node, .. } | ReObjectKind::Relement(node) => {
                    println!("{:i$}Node {:?} vf={:?} props={}", "", node.name, node.visual_flags, node.properties.iter().filter(|p| p.is_some()).count(), i=depth*2);
                    for p in node.properties.iter().flatten() {
                        println!("{:i$}  prop {:?}", "", format!("{:?}", p.kind).chars().take(90).collect::<String>(), i=depth*2);
                    }
                    for c in &node.children { dump_k(c, depth+1); }
                }
                ReObjectKind::ReToonRigid { node, data } => {
                    let min_z = data.vertices.iter().map(|v| v[2]).fold(f32::INFINITY, f32::min);
                    let max_y = data.vertices.iter().map(|v| v[1]).fold(f32::NEG_INFINITY, f32::max);
                    let min_y = data.vertices.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);
                    let uvs: Vec<[f32;2]> = data.normals.iter().take(3).map(|c| [c[1], c[2]]).collect();
                    println!("{:i$}ToonRigid {:?} vf={:?} v={} f={} y=[{:.2},{:.2}] min_z={:.2} uvs={:?}", "", node.name, node.visual_flags, data.vertices.len(), data.edges_or_faces.len(), min_y, max_y, min_z, uvs, i=depth*2);
                    for p in node.properties.iter().flatten() {
                        println!("{:i$}  prop {:?}", "", format!("{:?}", p.kind).chars().take(120).collect::<String>(), i=depth*2);
                    }
                    for c in &node.children { dump_k(c, depth+1); }
                }
                ReObjectKind::KartSequence { params, slots } => {
                    println!("{:i$}KartSequence params={params:?} slots={}", "", slots.len(), i=depth*2);
                    for (idx, (a, b)) in slots.iter().enumerate().take(4) {
                        println!("{:i$}  slot[{idx}]: a={:?}", "", format!("{:?}", a.kind).chars().take(60).collect::<String>(), i=depth*2);
                        dump_k(b, depth+2);
                    }
                }
                _ => {
                    println!("{:i$}Other {:?}", "", format!("{:?}", o.kind).chars().take(80).collect::<String>(), i=depth*2);
                }
            }
        }
        dump_k(&k_obj, 0);

        // Check castle_S01 start dummy, road, and skydome too!
        let c_b = vfs.read("KartRider/track/castle_S01/track.1s").expect("castle");
        let c_obj = parse_reobject(&c_b).unwrap();
        let c_s = compile_scene(&c_obj, Mat4::IDENTITY);
        println!("castle dummies: {:?}", c_s.dummies.iter().map(|d| (&d.name, d.pos, d.rot_3x3)).collect::<Vec<_>>());
        if let ReObjectKind::TrackContainer { objects, .. } = &c_obj.kind {
            for o in objects {
                if let ReObjectKind::ToRoad { name, sections, .. } = &o.kind {
                    if let (Some(s0), Some(s1)) = (sections.first(), sections.get(1)) {
                        println!("castle road {:?} (secs={}): s0.v0={:?} s1.v0={:?}", name, sections.len(), s0.vertices.first(), s1.vertices.first());
                    }
                }
            }
        }
        if let Ok(cs_b) = vfs.read("KartRider/track/castle_S01/skydome.1s") {
            let cs_s = compile_scene(&parse_reobject(&cs_b).unwrap(), Mat4::IDENTITY);
            println!("castle skydome bounds: {:?}..{:?}, batches={}", cs_s.bounds_min, cs_s.bounds_max, cs_s.batches.len());
        }

        // Check skydome triangle normal direction (inward vs outward) relative to origin!
        for b in &sky_s.batches {
            if b.indices.len() >= 3 {
                let p0 = glam::Vec3::from_array(b.vertices[b.indices[0] as usize].pos);
                let p1 = glam::Vec3::from_array(b.vertices[b.indices[1] as usize].pos);
                let p2 = glam::Vec3::from_array(b.vertices[b.indices[2] as usize].pos);
                let cross_ccw = (p1 - p0).cross(p2 - p0);
                println!("sky batch {:?} tri0 p0={p0:?} dot(p0, (p1-p0)x(p2-p0))={}", b.name, p0.dot(cross_ccw));
            }
        }
        // Check a road mesh in village_R01 triangle winding vs +Z up!
        for b in tr_s.batches.iter().filter(|b| b.name.contains("RoadObj01@s7")) {
            let p0 = glam::Vec3::from_array(b.vertices[b.indices[0] as usize].pos);
            let p1 = glam::Vec3::from_array(b.vertices[b.indices[1] as usize].pos);
            let p2 = glam::Vec3::from_array(b.vertices[b.indices[2] as usize].pos);
            let cross_ccw = (p1 - p0).cross(p2 - p0);
            println!("road tri0 p0={p0:?} (p1-p0)x(p2-p0)={cross_ccw:?} mat={:?}", b.material);
        }

        // Check EVERY batch of Brutus_Z7 compiled scene: name, bounds, center, UV sample from 1.png!
        let k_compiled = compile_scene(&k_obj, Mat4::IDENTITY);
        let img1 = kr_render::tex::decode_image_bytes(&vfs.read("KartRider/kart/Brutus_Z7/1.png").unwrap(), "1.png").unwrap();
        for (bi, b) in k_compiled.batches.iter().enumerate() {
            let mut min_p = glam::Vec3::splat(f32::INFINITY);
            let mut max_p = glam::Vec3::splat(f32::NEG_INFINITY);
            for v in &b.vertices {
                min_p = min_p.min(glam::Vec3::from_array(v.pos));
                max_p = max_p.max(glam::Vec3::from_array(v.pos));
            }
            let uv0 = b.vertices.first().map_or([0.0, 0.0], |v| v.uv);
            let px = ((uv0[0].rem_euclid(1.0)) * (img1.width as f32)) as u32 % img1.width;
            let py = ((uv0[1].rem_euclid(1.0)) * (img1.height as f32)) as u32 % img1.height;
            let po = ((py * img1.width + px) * 4) as usize;
            let rgba = &img1.rgba8[po..po+4];
            println!("Brutus batch[{bi}] {:?} tris={} range={min_p:?}..{max_p:?} uv0={uv0:?} sample1={rgba:?} cull={}", b.name, b.indices.len()/3, b.material.cull_mode);
        }
        // Check castle_S01 start dummy, road, and skydome too!
        if let ReObjectKind::TrackContainer { objects, .. } = &tr_obj.kind {
            for o in objects {
                if let ReObjectKind::ToRoad { name, sections, .. } = &o.kind {
                    if name == "RoadObj01" {
                        for (si, s) in sections.iter().enumerate() {
                            if let Some(p) = s.vertices.first() {
                                if (p[0] - 143.3).abs() < 60.0 && (p[1] - 508.3).abs() < 120.0 {
                                    println!("  village RoadObj01 sec[{si}] v0={p:?} vecs2[0]={:?}", s.vecs2.first());
                                }
                            }
                        }
                    }
                }
            }
        }
        if let ReObjectKind::TrackContainer { objects, .. } = &c_obj.kind {
            for o in objects {
                if let ReObjectKind::ToRoad { name, sections, .. } = &o.kind {
                    if name == "RoadObj01" {
                        for (si, s) in sections.iter().enumerate() {
                            if let Some(p) = s.vertices.first() {
                                if (p[0] - 666.0).abs() < 120.0 && (p[1] - 569.1).abs() < 60.0 {
                                    println!("  castle RoadObj01 sec[{si}] v0={p:?} vecs2[0]={:?}", s.vecs2.first());
                                }
                            }
                        }
                    }
                }
            }
        }
        // Check geometric winding vs stored vertex normal on skydome, houses (cull=3), and Brutus!
        let mut sky_aligned = 0i32;
        for b in &sky_s.batches {
            for t in b.indices.chunks_exact(3) {
                let p0 = glam::Vec3::from_array(b.vertices[t[0] as usize].pos);
                let p1 = glam::Vec3::from_array(b.vertices[t[1] as usize].pos);
                let p2 = glam::Vec3::from_array(b.vertices[t[2] as usize].pos);
                let n = glam::Vec3::from_array(b.vertices[t[0] as usize].normal);
                let c = (p1 - p0).cross(p2 - p0);
                if c.dot(n) >= 0.0 { sky_aligned += 1; } else { sky_aligned -= 1; }
            }
        }
        let mut cull3_aligned = 0i32;
        for b in tr_s.batches.iter().filter(|b| b.material.cull_mode == 3) {
            for t in b.indices.chunks_exact(3) {
                let p0 = glam::Vec3::from_array(b.vertices[t[0] as usize].pos);
                let p1 = glam::Vec3::from_array(b.vertices[t[1] as usize].pos);
                let p2 = glam::Vec3::from_array(b.vertices[t[2] as usize].pos);
                let n = glam::Vec3::from_array(b.vertices[t[0] as usize].normal);
                let c = (p1 - p0).cross(p2 - p0);
                if c.dot(n) >= 0.0 { cull3_aligned += 1; } else { cull3_aligned -= 1; }
            }
        }
        let mut kart_aligned = 0i32;
        for t in k_compiled.batches[0].indices.chunks_exact(3) {
            let p0 = glam::Vec3::from_array(k_compiled.batches[0].vertices[t[0] as usize].pos);
            let p1 = glam::Vec3::from_array(k_compiled.batches[0].vertices[t[1] as usize].pos);
            let p2 = glam::Vec3::from_array(k_compiled.batches[0].vertices[t[2] as usize].pos);
            let n = glam::Vec3::from_array(k_compiled.batches[0].vertices[t[0] as usize].normal);
            let c = (p1 - p0).cross(p2 - p0);
            if c.dot(n) >= 0.0 { kart_aligned += 1; } else { kart_aligned -= 1; }
        }
        println!("WINDING vs NORMAL: sky={sky_aligned} cull3={cull3_aligned} kart={kart_aligned}");
        return;
    }

    if args.first().map(String::as_str) == Some("--capture-1080p") {
        let out_dir = PathBuf::from(
            args.get(1)
                .map(String::as_str)
                .unwrap_or("/Users/t/.gemini/antigravity/brain/63c7195d-3e67-4fd8-9f5a-ff6ae8715c6c"),
        );
        let gpu = KrGpu::new_headless();
        let mut opts = RenderOptions::default();

        for (track_id, theme, out_name) in [
            ("village_R01", "village", "kr_render_village_1080p.png"),
            ("castle_S01", "castle", "kr_render_castle_1080p.png"),
        ] {
            let (track_s, sky_s, kart_s, cam) =
                load_track_bundle(&vfs, track_id, theme, "Brutus_Z7");
            let kart_dir = "KartRider/kart/Brutus_Z7";
            let mut list: Vec<(&CompiledScene, Option<&str>, Option<&str>, Vec<&str>)> = Vec::new();
            if let Some(ref sky) = sky_s {
                list.push((sky, Some(track_id), Some(theme), vec![]));
            }
            list.push((&track_s, Some(track_id), Some(theme), vec![]));
            list.push((&kart_s, Some(track_id), Some(theme), vec![kart_dir]));

            if theme == "castle" {
                opts.clear_color = [0.14, 0.16, 0.25, 1.0];
            } else {
                opts.clear_color = [0.46, 0.74, 0.96, 1.0];
            }
            let gpu_scene = gpu.upload_scenes(&vfs, &list);
            let out_path = out_dir.join(out_name);
            gpu.capture_1080p(&gpu_scene, &cam, &opts, &out_path);
            println!(
                "Captured 1920x1080 {} (track batches={}, sky={}, kart batches={}, outlines={}) -> {}",
                track_id,
                track_s.batches.len(),
                sky_s.as_ref().map_or(0, |s| s.batches.len()),
                kart_s.batches.len(),
                kart_s.toon_outlines.len(),
                out_path.display()
            );
        }
        return; // done capture
    }

    let track_id = args.first().map(String::as_str).unwrap_or("village_R01");
    let theme = args.get(1).map(String::as_str).unwrap_or("village");
    let kart_id = args.get(2).map(String::as_str).unwrap_or("Brutus_Z7");
    let (track_s, sky_s, kart_s, cam) = load_track_bundle(&vfs, track_id, theme, kart_id);
    ViewerApp::run(format!("KartRider-RS 1080p - {track_id} ({kart_id})"), move |gpu| {
        let kart_dir = format!("KartRider/kart/{kart_id}");
        let mut list: Vec<(&CompiledScene, Option<&str>, Option<&str>, Vec<&str>)> = Vec::new();
        if let Some(ref sky) = sky_s {
            list.push((sky, Some(track_id), Some(theme), vec![]));
        }
        list.push((&track_s, Some(track_id), Some(theme), vec![]));
        list.push((&kart_s, Some(track_id), Some(theme), vec![&kart_dir]));
        let gpu_scene = gpu.upload_scenes(&vfs, &list);
        (gpu_scene, cam, RenderOptions::default())
    });
}
