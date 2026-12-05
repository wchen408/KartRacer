use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use kr_rho::{Vfs, parse_reobject, reobject::ReObjectError};

fn load_class_names() -> HashMap<u32, String> {
    let mut out = HashMap::new();
    let reg_path = Path::new("/Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/1s_class_registry.json");
    if let Ok(txt) = fs::read_to_string(reg_path) {
        let mut last_hash: Option<u32> = None;
        for line in txt.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("\"hash\": ") {
                if let Some(comma) = rest.find(',') {
                    last_hash = rest[..comma].trim().parse::<u32>().ok();
                }
            } else if let Some(rest) = t.strip_prefix("\"name\": \"") {
                if let Some(endq) = rest.find('"') {
                    if let Some(h) = last_hash.take() {
                        out.insert(h, rest[..endq].to_string());
                    }
                }
            }
        }
    }
    out
}

fn dump_hex(bytes: &[u8], off: usize, len: usize) {
    let start = off.min(bytes.len());
    let end = (start + len).min(bytes.len());
    for row in (start..end).step_by(16) {
        print!("  0x{row:06x}: ");
        for j in row..(row + 16).min(end) {
            print!("{:02x} ", bytes[j]);
        }
        println!();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data_dir = Path::new("/Users/t/.gemini/antigravity/scratch/KartRider-Native/data");
    let vfs = Vfs::open_data_dir(data_dir).expect("failed to mount aaa.pk + .rho");
    let names = load_class_names();

    if args.first().map(String::as_str) == Some("--list-all") {
        let filter = args.get(1).map(String::as_str).unwrap_or("");
        for p in vfs.packs() {
            if p.meta.file_name.contains(filter) || p.meta.vfs_prefix.contains(filter) {
                println!("PACK {} prefix={:?} files={}", p.meta.file_name, p.meta.vfs_prefix, p.archive.files().count());
                for e in p.archive.files() {
                    println!("  {} ({}B)", e.rel_path, e.size);
                }
            }
        }
        return;
    }

    if args.first().map(String::as_str) == Some("--list") {
        let filter = args.get(1).map(String::as_str).unwrap_or("");
        for p in vfs.packs() {
            if p.meta.file_name.contains(filter) || p.meta.vfs_prefix.contains(filter) {
                println!("PACK {} prefix={:?} files={}", p.meta.file_name, p.meta.vfs_prefix, p.archive.files().count());
                for e in p.archive.files() {
                    if !e.ext.eq_ignore_ascii_case("1s") {
                        println!("  {} ({}B)", e.rel_path, e.size);
                    }
                }
            }
        }
        return;
    }

    if args.first().map(String::as_str) == Some("--bml") {
        let path = args.get(1).expect("need vfs path");
        let node = vfs.read_bml(path).expect("read_bml");
        fn dump_bml(n: &kr_rho::BinXmlNode, d: usize) {
            println!("{:i$}<{} {:?}>{:?}", "", n.tag, n.attrs, n.text, i = d * 2);
            for c in &n.children {
                dump_bml(c, d + 1);
            }
        }
        dump_bml(&node, 0);
        return;
    }

    if args.first().map(String::as_str) == Some("--export") {
        let vfs_path = args.get(1).expect("need vfs path");
        let out_path = args.get(2).expect("need out path");
        let bytes = vfs.read(vfs_path).expect("read vfs path");
        std::fs::write(out_path, &bytes).expect("write out path");
        println!("exported {vfs_path} ({} bytes) -> {out_path}", bytes.len());
        return;
    }

    if args.first().map(String::as_str) == Some("--hex") {
        let path = args.get(1).expect("need vfs path");
        let n = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(256);
        let bytes = vfs.read(path).expect("read vfs path");
        println!("{path}: len={} (0x{:x})", bytes.len(), bytes.len());
        dump_hex(&bytes, 0, n);
        return;
    }

    if args.first().map(String::as_str) == Some("--cat") {
        let path = args.get(1).expect("need vfs path");
        let bytes = vfs.read(path).expect("read vfs path");
        let text = if bytes.starts_with(&[0xff, 0xfe]) {
            let u16s: Vec<u16> = bytes[2..]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&u16s)
        } else if bytes.starts_with(b"\xef\xbb\xbf") {
            String::from_utf8_lossy(&bytes[3..]).into_owned()
        } else {
            String::from_utf8_lossy(&bytes).into_owned()
        };
        print!("{text}");
        return;
    }

    if args.first().map(String::as_str) == Some("--audit-courses") {
        let mut attr_keys: BTreeMap<String, usize> = BTreeMap::new();
        let mut child_tags: BTreeMap<String, usize> = BTreeMap::new();
        let mut final_tracks: Vec<String> = Vec::new();
        let mut special_tracks: Vec<String> = Vec::new();
        for p in vfs.packs() {
            if !p.meta.file_name.starts_with("track_") || p.meta.file_name.contains("common") {
                continue;
            }
            for e in p.archive.files() {
                if !e.rel_path.ends_with("track.1s") && !e.rel_path.ends_with("track_cn.1s") {
                    continue;
                }
                let Ok(bytes) = p.archive.read_entry(e) else { continue };
                let Ok(root) = parse_reobject(&bytes) else { continue };
                let kr_rho::ReObjectKind::TrackContainer { objects, .. } = &root.kind else { continue };
                let mut road_names: HashMap<String, (u8, Vec<String>)> = HashMap::new();
                for o in objects {
                    if let kr_rho::ReObjectKind::ToRoad { name, flag, sections, .. } = &o.kind {
                        road_names.insert(name.clone(), (*flag, sections.iter().map(|s| s.name.clone()).collect()));
                    }
                }
                for o in objects {
                    if let kr_rho::ReObjectKind::TrackObject { extra_xml: Some(xml), .. } = &o.kind {
                        fn find_c<'a>(n: &'a kr_rho::reobject::ReXmlNode) -> Option<&'a kr_rho::reobject::ReXmlNode> {
                            if n.name.eq_ignore_ascii_case("course") { return Some(n); }
                            for c in &n.children { if let Some(f) = find_c(c) { return Some(f); } }
                            None
                        }
                        if let Some(cnode) = find_c(xml) {
                            let mut has_final = false;
                            let mut notes = Vec::new();
                            for (k, v) in &cnode.attrs {
                                *attr_keys.entry(format!("course.{k}")).or_default() += 1;
                                notes.push(format!("course.{k}={v}"));
                            }
                            for ch in &cnode.children {
                                *child_tags.entry(ch.name.clone()).or_default() += 1;
                                if !ch.name.eq_ignore_ascii_case("road") {
                                    notes.push(format!("<{} {:?}>", ch.name, ch.attrs));
                                }
                                let mut rname = "";
                                let mut s_attr = "";
                                let mut e_attr = "";
                                let mut f_attr = "";
                                for (k, v) in &ch.attrs {
                                    *attr_keys.entry(format!("{}.{k}", ch.name)).or_default() += 1;
                                    match k.as_str() {
                                        "name" => rname = v,
                                        "start" => s_attr = v,
                                        "end" => e_attr = v,
                                        "final" => { f_attr = v; has_final = true; }
                                        "reverse" => {}
                                        _ => notes.push(format!("{}.{k}={v}", ch.name)),
                                    }
                                }
                                if let Some((_flag, secs)) = road_names.get(rname) {
                                    if !e_attr.is_empty() && !secs.iter().any(|s| s.eq_ignore_ascii_case(e_attr)) {
                                        notes.push(format!("MISSING_END({rname}:{e_attr})"));
                                    }
                                    if !s_attr.is_empty() && !secs.iter().any(|s| s.eq_ignore_ascii_case(s_attr)) {
                                        notes.push(format!("MISSING_START({rname}:{s_attr})"));
                                    }
                                    if !f_attr.is_empty() {
                                        let fpos = secs.iter().position(|s| s.eq_ignore_ascii_case(f_attr));
                                        let epos = secs.iter().position(|s| s.eq_ignore_ascii_case(e_attr));
                                        let spos = secs.iter().position(|s| s.eq_ignore_ascii_case(s_attr));
                                        notes.push(format!("FINAL({rname}: s={s_attr}@{spos:?} f={f_attr}@{fpos:?} e={e_attr}@{epos:?} n={})", secs.len()));
                                    }
                                }
                            }
                            if has_final {
                                final_tracks.push(format!("{}/{}: {}", p.meta.file_name, e.rel_path, notes.join("; ")));
                            } else if !notes.is_empty() {
                                special_tracks.push(format!("{}/{}: {}", p.meta.file_name, e.rel_path, notes.join("; ")));
                            }
                        }
                    }
                }
            }
        }
        println!("=== CHILD TAGS: {:?} ===", child_tags);
        println!("=== ATTR KEYS: {:?} ===", attr_keys);
        println!("=== FINAL TRACKS ({}) ===", final_tracks.len());
        for l in &final_tracks { println!("  {l}"); }
        println!("=== SPECIAL / ANOMALY TRACKS ({}) ===", special_tracks.len());
        for l in &special_tracks { println!("  {l}"); }
        return;
    }

    if args.first().map(String::as_str) == Some("--course") {
        let target = args.get(1).expect("need path e.g. track/village_R01/track.1s");
        let bytes = vfs.read(target).expect("read target");
        let root = parse_reobject(&bytes).expect("parse 1s");
        if let kr_rho::ReObjectKind::TrackContainer { name, objects, .. } = &root.kind {
            println!("=== Course objects for {target} name={name:?} count={} ===", objects.len());
            for (i, o) in objects.iter().enumerate() {
                match &o.kind {
                    kr_rho::ReObjectKind::ToRoad { name, flag, sections, .. } => {
                        println!("[{i}] ToRoad {name:?} flag={flag} sections={}", sections.len());
                        for (si, s) in sections.iter().enumerate() {
                            println!("  sec[{si}] name={:?} verts={} tris1={} vecs2={:?}",
                                s.name, s.vertices.len(), s.tris1.len(),
                                s.vecs2.iter().take(2).collect::<Vec<_>>());
                        }
                    }
                    _ => {
                        let s = format!("{:?}", o.kind);
                        println!("[{i}] {}", s.chars().take(1800).collect::<String>());
                    }
                }
            }
        }
        return;
    }

    if args.first().map(String::as_str) == Some("--dump-fx") {
        let target = args.get(1).expect("need vfs path");
        let bytes = vfs.read(target).expect("read target");
        let root = parse_reobject(&bytes).expect("parse 1s");
        println!("=== FX / SEQ FULL DUMP: {target} ===");
        fn show_obj(obj: &kr_rho::ReObject, depth: usize) {
            use kr_rho::reobject::ReObjectKind;
            let ind = "  ".repeat(depth);
            match &obj.kind {
                ReObjectKind::ReKart { node, bbox_min, bbox_max, extra } => {
                    println!("{ind}ReKart {:?} bbox={bbox_min:?}..{bbox_max:?} extra={extra:?} trans={:?} scale={:?}", node.name, node.trans, node.scale);
                    for c in &node.children { show_obj(c, depth + 1); }
                }
                ReObjectKind::Relement(n) | ReObjectKind::ReBillboard(n) | ReObjectKind::ReCharacter(n) => {
                    let tag = match &obj.kind {
                        ReObjectKind::ReBillboard(_) => "ReBillboard",
                        ReObjectKind::ReCharacter(_) => "ReCharacter",
                        _ => "Relement",
                    };
                    println!("{ind}{tag} {:?} t={:?} s={:?} r={:?} vflags={:?}", n.name, n.trans, n.scale, n.rot_3x3, n.visual_flags);
                    for p in n.properties.iter().flatten() { show_obj(p, depth + 1); }
                    for c in &n.children { show_obj(c, depth + 1); }
                }
                ReObjectKind::ReTriList { node, mesh } | ReObjectKind::ReTriStrip { node, mesh } => {
                    println!("{ind}Mesh {:?} strip={} v={} i={} t={:?} s={:?}", node.name, mesh.is_strip, mesh.positions.len(), mesh.indices.len(), node.trans, node.scale);
                    for (vi, p) in mesh.positions.iter().enumerate() {
                        let uv = mesh.uv_sets.first().and_then(|u| u.get(vi)).copied().unwrap_or([0.0, 0.0]);
                        let col = mesh.colors.get(vi).copied().unwrap_or(0xffffffff);
                        println!("{ind}  v[{vi:2}] pos={p:?} uv={uv:?} col=0x{col:08x}");
                    }
                    println!("{ind}  indices={:?}", mesh.indices);
                    for p in node.properties.iter().flatten() { show_obj(p, depth + 1); }
                    for c in &node.children { show_obj(c, depth + 1); }
                }
                ReObjectKind::ReToonSkinned { node, data, .. } => {
                    println!("{ind}ReToonSkinned {:?} v={} aux={} f={} t={:?} s={:?}", node.name, data.vertices.len(), data.aux_vecs.len(), data.edges_or_faces.len(), node.trans, node.scale);
                    for p in node.properties.iter().flatten() { show_obj(p, depth + 1); }
                    let (mut umin, mut vmin, mut umax, mut vmax) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                    let mut u_hi_v_lo = 0usize;
                    for c in &data.aux_vecs {
                        umin = umin.min(c[1]); umax = umax.max(c[1]);
                        vmin = vmin.min(c[2]); vmax = vmax.max(c[2]);
                        if c[1] > 0.65 && c[2] < 0.25 { u_hi_v_lo += 1; }
                    }
                    println!("{ind}  uv range u=[{umin:.3}..{umax:.3}] v=[{vmin:.3}..{vmax:.3}] silver_corner_hits={u_hi_v_lo}");
                    let mut silver_verts = std::collections::BTreeSet::new();
                    let mut all_uv_sample = Vec::new();
                    let f32_at = |b: &[u8], o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
                    for f in &data.edges_or_faces {
                        let vi = [
                            (f[0] as u16 | ((f[1] as u16) << 8)) as usize,
                            (f[2] as u16 | ((f[3] as u16) << 8)) as usize,
                            (f[4] as u16 | ((f[5] as u16) << 8)) as usize,
                        ];
                        let ui = [
                            (f[6] as u16 | ((f[7] as u16) << 8)) as usize,
                            (f[8] as u16 | ((f[9] as u16) << 8)) as usize,
                            (f[10] as u16 | ((f[11] as u16) << 8)) as usize,
                        ];
                        for (&v_idx, &u_idx) in vi.iter().zip(ui.iter()) {
                            if let (Some(sv), Some(av)) = (data.vertices.get(v_idx), data.aux_vecs.get(u_idx)) {
                                if av[1] > 0.65 && av[2] < 0.25 {
                                    silver_verts.insert((v_idx, (av[1] * 1000.0) as i32, (av[2] * 1000.0) as i32));
                                    let pos = [f32_at(sv, 0), f32_at(sv, 4), f32_at(sv, 8)];
                                    let tail_u32 = [
                                        u32::from_le_bytes([sv[12], sv[13], sv[14], sv[15]]),
                                        u32::from_le_bytes([sv[16], sv[17], sv[18], sv[19]]),
                                        u32::from_le_bytes([sv[20], sv[21], sv[22], sv[23]]),
                                        u32::from_le_bytes([sv[24], sv[25], sv[26], sv[27]]),
                                        u32::from_le_bytes([sv[28], sv[29], sv[30], sv[31]]),
                                        u32::from_le_bytes([sv[32], sv[33], sv[34], sv[35]]),
                                    ];
                                    all_uv_sample.push((v_idx, pos, tail_u32, [av[1], av[2]]));
                                }
                            }
                        }
                    }
                    println!("{ind}  silver_verts unique={} samples={}", silver_verts.len(), all_uv_sample.len());
                    for (vi, pos, tail, uv) in all_uv_sample.iter().take(6) {
                        println!("{ind}    silver v[{vi:3}] pos=[{:.3},{:.3},{:.3}] uv=[{:.3},{:.3}] b0={}", pos[0], pos[1], pos[2], uv[0], uv[1], tail[3] & 0xff);
                    }
                    // Also inspect all vertices weighted to bone 5 (head) and their UVs!
                    let mut head_samples = Vec::new();
                    for f in &data.edges_or_faces {
                        let vi = [
                            (f[0] as u16 | ((f[1] as u16) << 8)) as usize,
                            (f[2] as u16 | ((f[3] as u16) << 8)) as usize,
                            (f[4] as u16 | ((f[5] as u16) << 8)) as usize,
                        ];
                        let ui = [
                            (f[6] as u16 | ((f[7] as u16) << 8)) as usize,
                            (f[8] as u16 | ((f[9] as u16) << 8)) as usize,
                            (f[10] as u16 | ((f[11] as u16) << 8)) as usize,
                        ];
                        for (&v_idx, &u_idx) in vi.iter().zip(ui.iter()) {
                            if let (Some(sv), Some(av)) = (data.vertices.get(v_idx), data.aux_vecs.get(u_idx)) {
                                let b0 = sv[24];
                                if b0 == 5 {
                                    let pos = [f32_at(sv, 0), f32_at(sv, 4), f32_at(sv, 8)];
                                    head_samples.push((v_idx, pos, [av[1], av[2]]));
                                }
                            }
                        }
                    }
                    let mut hmin = [f32::MAX; 3]; let mut hmax = [f32::MIN; 3];
                    let (mut hu0, mut hu1, mut hv0, mut hv1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
                    let mut h_non_p = Vec::new();
                    let mut h_ears = Vec::new();
                    for &(vi, pos, uv) in &head_samples {
                        for k in 0..3 { hmin[k] = hmin[k].min(pos[k]); hmax[k] = hmax[k].max(pos[k]); }
                        hu0 = hu0.min(uv[0]); hu1 = hu1.max(uv[0]);
                        hv0 = hv0.min(uv[1]); hv1 = hv1.max(uv[1]);
                        if uv[0] > 0.65 && uv[1] < 0.30 {
                            h_non_p.push((vi, pos, uv));
                        }
                        if pos[2] > 1.45 && pos[0].abs() > 0.40 {
                            h_ears.push((vi, pos, uv));
                        }
                    }
                    println!("{ind}  head(b0=5) samples={} pos=[{:.3}..{:.3}, {:.3}..{:.3}, {:.3}..{:.3}] uv=u[{:.3}..{:.3}] v[{:.3}..{:.3}] head_silver={}",
                        head_samples.len(), hmin[0], hmax[0], hmin[1], hmax[1], hmin[2], hmax[2], hu0, hu1, hv0, hv1, h_non_p.len());
                    for &(vi, pos, uv) in h_non_p.iter().take(12) {
                        println!("{ind}    head_silver v[{vi:3}] pos=[{:.3},{:.3},{:.3}] uv=[{:.3},{:.3}]", pos[0], pos[1], pos[2], uv[0], uv[1]);
                    }
                    println!("{ind}  head_ears(z>1.45, |x|>0.40) count={}:", h_ears.len());
                    for &(vi, pos, uv) in h_ears.iter().take(16) {
                        println!("{ind}    ear v[{vi:3}] pos=[{:.3},{:.3},{:.3}] uv=[{:.3},{:.3}]", pos[0], pos[1], pos[2], uv[0], uv[1]);
                    }
                }
                ReObjectKind::TexProperty(tp) => {
                    println!("{ind}TexProperty tex={:?} wrap=({},{}) f=({},{}) tontrollers={}", tp.texture_name, tp.wrap_u, tp.wrap_v, tp.f1, tp.f2, tp.tontrollers.iter().filter(|x| x.is_some()).count());
                    for (ti, to) in tp.tontrollers.iter().enumerate() {
                        if let Some(obj) = to {
                            println!("{ind}  tontroller[{ti}]:");
                            show_obj(obj, depth + 2);
                        }
                    }
                    if let Some(lc) = &tp.last_controller {
                        println!("{ind}  last_controller:");
                        show_obj(lc, depth + 2);
                    }
                }
                ReObjectKind::AlphaProperty(a) => println!("{ind}{a:?}"),
                ReObjectKind::MtlProperty(m) => {
                    println!("{ind}MtlProperty flags={} f=({},{},{},{}) b1={} f5={}", m.flags, m.f1, m.f2, m.f3, m.f4, m.b1, m.f5);
                    for (ci, co) in m.controllers.iter().enumerate() {
                        if let Some(o) = co {
                            println!("{ind}  mtl_ctrl[{ci}]:");
                            show_obj(o, depth + 2);
                        }
                    }
                }
                ReObjectKind::ToonProperty(t) => println!("{ind}{t:?}"),
                ReObjectKind::KartSequence { params, slots } => {
                    println!("{ind}KartSequence params={params:?} slots={}", slots.len());
                    const NAMES: [&str; 55] = [
                        "mod0","mod1","mod1a","mod1a1","mod1a2","mod1a3","mod1a4","mod1b","mod1b1","mod1b2","mod1b3","mod1b4",
                        "mod1c","mod1c1","mod1c2","mod1d","mod1d1","mod1d2","mod2","mod2a","mod2a1","mod2a2","mod2a3","mod2a4",
                        "mod2b","mod2b1","mod2b2","mod2b3","mod2b4","mod2c","mod2c1","mod2c2","mod2d","mod2d1","mod2d2",
                        "mod3","mod3a","mod3a1","mod3b","mod3b1","mod4","mod4a","mod4a1","mod4b","mod4b1",
                        "mod5","mod5a","mod5a1","mod5b","mod5b1","mod6","mod6a","mod6a1","mod6b","mod6b1",
                    ];
                    for (si, (prs, vis)) in slots.iter().enumerate() {
                        let sname = NAMES.get(si).copied().unwrap_or("?");
                        let mut interesting = false;
                        if let ReObjectKind::PRSTontroller { pos, rot, scale, .. } = &prs.kind {
                            if pos.is_some() || rot.is_some() || scale.is_some() { interesting = true; }
                        }
                        if let ReObjectKind::VisTontroller { keys: Some(k), .. } = &vis.kind {
                            if !k.keys.is_empty() { interesting = true; }
                        }
                        if interesting {
                            println!("{ind}  slot[{si:2} {sname}]: prs={prs:?} | vis={vis:?}");
                        }
                    }
                }
                other => println!("{ind}{other:?}"),
            }
        }
        show_obj(&root, 0);
        return;
    }

    if args.first().map(String::as_str) == Some("--dump-model") {
        let target = args.get(1).expect("need vfs path");
        let bytes = vfs.read(target).expect("read target");
        let root = parse_reobject(&bytes).expect("parse 1s");
        println!("=== Full model dump for {target} ({} bytes) ===", bytes.len());
        fn dump_all(obj: &kr_rho::ReObject, depth: usize) {
            use kr_rho::reobject::ReObjectKind;
            let ind = "  ".repeat(depth);
            let show_node = |n: &kr_rho::ReNode, tag: &str| {
                let mut tex = String::new();
                for (i, p) in n.properties.iter().enumerate() {
                    if let Some(po) = p {
                        if let ReObjectKind::TexProperty(tp) = &po.kind {
                            tex.push_str(&format!(" tex[{i}]={:?}", tp.texture_name));
                        }
                    }
                }
                println!("{ind}{tag} name={:?} trans={:?} scale={:?}{tex}", n.name, n.trans, n.scale);
            };
            match &obj.kind {
                ReObjectKind::ReKart { node, bbox_min, bbox_max, .. } => {
                    show_node(node, &format!("ReKart bbox={bbox_min:?}..{bbox_max:?}"));
                    for c in &node.children { dump_all(c, depth + 1); }
                }
                ReObjectKind::ReCharacter(node) => {
                    show_node(node, "ReCharacter");
                    for c in &node.children { dump_all(c, depth + 1); }
                }
                ReObjectKind::Relement(node) => {
                    show_node(node, "Relement");
                    for c in &node.children { dump_all(c, depth + 1); }
                }
                ReObjectKind::ReToonRigid { node, data } => {
                    let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
                    for v in &data.vertices {
                        for k in 0..3 { mn[k] = mn[k].min(v[k]); mx[k] = mx[k].max(v[k]); }
                    }
                    show_node(node, &format!("ReToonRigid v={} f={} bb=[{:.2},{:.2},{:.2}]..[{:.2},{:.2},{:.2}]",
                        data.vertices.len(), data.edges_or_faces.len(), mn[0], mn[1], mn[2], mx[0], mx[1], mx[2]));
                    for c in &node.children { dump_all(c, depth + 1); }
                }
                ReObjectKind::ReToonSkinned { node, data, extra } => {
                    let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
                    for vb in &data.vertices {
                        let x = f32::from_le_bytes(vb[0..4].try_into().unwrap());
                        let y = f32::from_le_bytes(vb[4..8].try_into().unwrap());
                        let z = f32::from_le_bytes(vb[8..12].try_into().unwrap());
                        mn[0] = mn[0].min(x); mn[1] = mn[1].min(y); mn[2] = mn[2].min(z);
                        mx[0] = mx[0].max(x); mx[1] = mx[1].max(y); mx[2] = mx[2].max(z);
                    }
                    show_node(node, &format!("ReToonSkinned v={} aux={} f={} bones={} extra={} bb=[{:.2},{:.2},{:.2}]..[{:.2},{:.2},{:.2}]",
                        data.vertices.len(), data.aux_vecs.len(), data.edges_or_faces.len(), data.bones.len(), extra.is_some(),
                        mn[0], mn[1], mn[2], mx[0], mx[1], mx[2]));
                    for (bi, bb) in data.bones.iter().enumerate() {
                        let tail_u32: Vec<u32> = bb[64..100].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
                        let tail_f32: Vec<f32> = bb[64..100].chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
                        let t0 = f32::from_le_bytes(bb[12..16].try_into().unwrap());
                        let t1 = f32::from_le_bytes(bb[28..32].try_into().unwrap());
                        let t2 = f32::from_le_bytes(bb[44..48].try_into().unwrap());
                        println!("{ind}  bone[{bi:2}] t=({t0:.3},{t1:.3},{t2:.3}) tail_f32[0..4]={:.3?} tail_u32[6..9]={:?}",
                            &tail_f32[..4], &tail_u32[6..9]);
                    }
                    for c in &node.children { dump_all(c, depth + 1); }
                }
                ReObjectKind::ReTriList { node, mesh } | ReObjectKind::ReTriStrip { node, mesh } => {
                    show_node(node, &format!("Mesh v={} i={}", mesh.positions.len(), mesh.indices.len()));
                    for c in &node.children { dump_all(c, depth + 1); }
                }
                ReObjectKind::CharSequence { params, slots, root, tail } => {
                    println!("{ind}CharSequence params={params:?} slots={} tail_len={}", slots.len(), tail.len());
                    for (si, s) in slots.iter().enumerate() {
                        if let ReObjectKind::PRSTontroller { pos, rot, scale, .. } = &s.kind {
                            let p0 = pos.as_ref().and_then(|k| k.keys.first());
                            let r0 = rot.as_ref().and_then(|k| k.keys.first());
                            let sc0 = scale.as_ref().and_then(|k| k.keys.first());
                            println!("{ind}  slot[{si:2}] pos={p0:?} rot={r0:?} scale={sc0:?}");
                        } else {
                            println!("{ind}  slot[{si:2}] {:?}", format!("{:?}", s.kind).chars().take(60).collect::<String>());
                        }
                    }
                    println!("{ind}  root:");
                    dump_all(root, depth + 2);
                }
                other => {
                    println!("{ind}{}", format!("{other:?}").chars().take(120).collect::<String>());
                }
            }
        }
        dump_all(&root, 0);
        return;
    }

    if args.first().map(String::as_str) == Some("--scene") {
        let target = args.get(1).expect("need path e.g. track/village_R01/track_cn.1s");
        let bytes = vfs.read(target).expect("read target");
        let root = parse_reobject(&bytes).expect("parse 1s");
        println!("=== Scene summary for {target} ({} bytes) ===", bytes.len());
        fn walk_obj(obj: &kr_rho::ReObject, depth: usize, textures: &mut std::collections::BTreeSet<String>, dummies: &mut Vec<(String, [f32; 3], [f32; 9])>) {
            use kr_rho::reobject::ReObjectKind;
            match &obj.kind {
                ReObjectKind::TrackContainer { name, scene, objects } => {
                    println!("TrackContainer name={name:?} objects={}", objects.len());
                    walk_obj(scene, depth + 1, textures, dummies);
                    for o in objects {
                        walk_obj(o, depth + 1, textures, dummies);
                    }
                }
                ReObjectKind::Relement(n)
                | ReObjectKind::ReBillboard(n)
                | ReObjectKind::ReCharacter(n)
                | ReObjectKind::RePet2(n) => {
                    walk_node(n, depth, textures, dummies);
                }
                ReObjectKind::ReTriList { node, mesh } | ReObjectKind::ReTriStrip { node, mesh } => {
                    if depth <= 3 {
                        println!("{:indent$}Mesh {:?} verts={} tris_idx={} uvsets={} scale={:?} trans={:?}", "", node.name, mesh.positions.len(), mesh.indices.len(), mesh.uv_sets.len(), node.scale, node.trans, indent = depth * 2);
                    }
                    walk_node(node, depth, textures, dummies);
                }
                ReObjectKind::ReToonRigid { node, .. } => {
                    if depth <= 3 {
                        println!("{:indent$}ToonRigid {:?} trans={:?}", "", node.name, node.trans, indent = depth * 2);
                    }
                    walk_node(node, depth, textures, dummies);
                }
                ReObjectKind::ReKart { node, bbox_min, bbox_max, .. } => {
                    println!("ReKart {:?} bbox={bbox_min:?}..{bbox_max:?}", node.name);
                    walk_node(node, depth, textures, dummies);
                }
                ReObjectKind::ToDummy { name, trans, rot_3x3, .. } => {
                    dummies.push((name.clone(), *trans, *rot_3x3));
                }
                ReObjectKind::ToMinimap { name, params, .. } => {
                    println!("  ToMinimap {name:?} params={params:?}");
                }
                ReObjectKind::ToRoad { name, flag, sections, .. } => {
                    println!("  ToRoad {name:?} flag={flag} sections={}", sections.len());
                    for s in sections.iter().take(4) {
                        println!("    sec {:?} verts={} tris1={} vecs2={}", s.name, s.vertices.len(), s.tris1.len(), s.vecs2.len());
                    }
                }
                ReObjectKind::ToMovableObject { name, trans, node, .. } => {
                    println!("  ToMovable {name:?} trans={trans:?}");
                    walk_obj(node, depth + 1, textures, dummies);
                }
                ReObjectKind::TexProperty(tp) => {
                    if let Some(tn) = &tp.texture_name {
                        textures.insert(tn.clone());
                    }
                }
                _ => {}
            }
        }
        fn walk_node(n: &kr_rho::ReNode, depth: usize, textures: &mut std::collections::BTreeSet<String>, dummies: &mut Vec<(String, [f32; 3], [f32; 9])>) {
            for p in n.properties.iter().flatten() {
                walk_obj(p, depth + 1, textures, dummies);
            }
            for c in &n.children {
                walk_obj(c, depth + 1, textures, dummies);
            }
        }
        let mut textures = std::collections::BTreeSet::new();
        let mut dummies = Vec::new();
        walk_obj(&root, 0, &mut textures, &mut dummies);
        println!("  Dummies ({}):", dummies.len());
        for (n, t, r) in &dummies {
            println!("    dummy {n:?} trans={t:?} rot={r:?}");
        }
        println!("  Unique textures ({}):", textures.len());
        // Check resolution across VFS!
        let mut by_stem: HashMap<String, Vec<String>> = HashMap::new();
        for p in vfs.packs() {
            for e in p.archive.files() {
                if matches!(e.ext.to_ascii_lowercase().as_str(), "png" | "dds" | "jpg" | "tga") {
                    let stem = e.name.to_ascii_lowercase();
                    let full = format!("{}{}", p.meta.vfs_prefix, e.rel_path);
                    by_stem.entry(stem).or_default().push(full);
                }
            }
        }
        let mut resolved = 0usize;
        for (i, t) in textures.iter().enumerate() {
            let key = t.to_ascii_lowercase();
            let hits = by_stem.get(&key).map(|v| v.as_slice()).unwrap_or(&[]);
            if !hits.is_empty() { resolved += 1; }
            if i < 20 || hits.is_empty() {
                println!("    tex {t:?} -> {} {:?}", hits.len(), &hits[..hits.len().min(3)]);
            }
        }
        println!("  Texture stems resolved somewhere in VFS: {resolved}/{}", textures.len());
        // Also inspect Brutus_Z7 / first ToonRigid sample if no meshes
        fn inspect_toon_rigid(obj: &kr_rho::ReObject, printed: &mut usize) {
            use kr_rho::reobject::ReObjectKind;
            match &obj.kind {
                ReObjectKind::ReKart { node, .. } | ReObjectKind::ReCharacter(node) | ReObjectKind::Relement(node) => {
                    for c in &node.children { inspect_toon_rigid(c, printed); }
                }
                ReObjectKind::ReToonRigid { node, data } => {
                    if *printed < 2 {
                        *printed += 1;
                        let mut props = Vec::new();
                        for (idx, p) in node.properties.iter().enumerate() {
                            if let Some(po) = p {
                                props.push((idx, format!("{:?}", po.kind).chars().take(120).collect::<String>()));
                            }
                        }
                        println!("  Sample ToonRigid {:?}: verts={} aux2={} norms={} elems={} props={props:?}",
                            node.name, data.vertices.len(), data.aux_vecs2.len(), data.normals.len(), data.edges_or_faces.len());
                        for k in 0..data.edges_or_faces.len().min(4) {
                            let e = &data.edges_or_faces[k];
                            let u16s: Vec<u16> = e.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                            let u32s: Vec<u32> = e.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
                            println!("    elem[{k}]: hex={:02x?} u16={u16s:?} u32={u32s:?}", e);
                        }
                    }
                    for c in &node.children { inspect_toon_rigid(c, printed); }
                }
                _ => {}
            }
        }
        let mut printed = 0;
        inspect_toon_rigid(&root, &mut printed);
        return;
    }

    if args.first().map(String::as_str) == Some("--inspect") {
        let target = args.get(1).expect("need substring");
        let hex_start = args.get(2).and_then(|s| usize::from_str_radix(s.trim_start_matches("0x"), 16).ok());
        for pack in vfs.packs() {
            for entry in pack.archive.files() {
                let full = format!("{}/{}", pack.meta.file_name, entry.rel_path);
                if full.contains(target) && entry.ext.eq_ignore_ascii_case("1s") {
                    let bytes = pack.archive.read_entry(entry).unwrap();
                    if let Some(hs) = hex_start {
                        println!("{full} slice @0x{hs:x}:");
                        dump_hex(&bytes, hs, 320);
                        continue;
                    }
                    let res = parse_reobject(&bytes);
                    println!("{full} len=0x{:x} -> {:?}", bytes.len(), res.as_ref().map(|_| "OK"));
                    if let Err(e) = &res {
                        let off = match e {
                            ReObjectError::UnexpectedEof { offset, .. } => *offset,
                            ReObjectError::InvalidTag { offset, .. } => *offset,
                            ReObjectError::MissingObjectRef { offset, .. } => *offset,
                            ReObjectError::MissingAuxRef { offset, .. } => *offset,
                            ReObjectError::UnsupportedClass { offset, .. } => *offset,
                            ReObjectError::UnsupportedAux { offset, .. } => *offset,
                            ReObjectError::InvalidUtf16 { offset } => *offset,
                            ReObjectError::TrailingBytes { consumed, .. } => *consumed,
                        };
                        let ctx_start = off.saturating_sub(32);
                        println!("  err={e}");
                        dump_hex(&bytes, ctx_start, 128);
                        println!("  last 0x47aa tags in file before EOF:");
                        for (toff, tag, h, rid) in kr_rho::reobject::debug_trace_tags(&bytes, 10000) {
                            if h != 0 && names.contains_key(&h) && toff + 32 >= ctx_start.saturating_sub(256) && toff <= off + 16 {
                                println!("    @0x{toff:06x} tag=0x{tag:04x} 0x{h:08x} ({}) rid={rid}", names[&h]);
                            }
                        }
                    }
                }
            }
        }
        return;
    }

    let mut total = 0usize;
    let mut ok = 0usize;
    let mut unknown_classes: BTreeMap<u32, usize> = BTreeMap::new();
    let mut other_errors: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for pack in vfs.packs() {
        let filter_match = if args.is_empty() {
            true
        } else {
            args.iter()
                .any(|a| pack.meta.vfs_prefix.contains(a) || pack.meta.file_name.contains(a))
        };
        if !filter_match {
            continue;
        }
        for entry in pack.archive.files() {
            if !entry.ext.eq_ignore_ascii_case("1s") {
                continue;
            }
            total += 1;
            let bytes = match pack.archive.read_entry(entry) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("RHO READ ERROR {}/{}: {e}", pack.meta.file_name, entry.rel_path);
                    continue;
                }
            };
            match parse_reobject(&bytes) {
                Ok(_) => ok += 1,
                Err(ReObjectError::UnsupportedClass { hash, offset }) => {
                    *unknown_classes.entry(hash).or_insert(0) += 1;
                    let cname = names.get(&hash).map(String::as_str).unwrap_or("UNKNOWN");
                    let key = format!("UnsupportedClass 0x{hash:08x} ({cname})");
                    let list = other_errors.entry(key).or_default();
                    if list.len() < 3 {
                        list.push(format!("{}/{} @0x{offset:x}", pack.meta.file_name, entry.rel_path));
                    }
                }
                Err(e) => {
                    let key = e.to_string();
                    let short = key.split(" at ").next().unwrap_or(&key).to_string();
                    let list = other_errors.entry(short).or_default();
                    if list.len() < 3 {
                        list.push(format!("{}/{} -> {e}", pack.meta.file_name, entry.rel_path));
                    }
                }
            }
        }
    }

    println!("kr-1s-audit: total={total} ok={ok} err={}", total - ok);
    if !unknown_classes.is_empty() {
        println!("Unknown classes (by frequency):");
        let mut sorted: Vec<(u32, usize)> = unknown_classes.into_iter().collect();
        sorted.sort_by(|a, b| b.1.cmp(&a.1));
        for (h, cnt) in sorted.iter().take(25) {
            let cname = names.get(h).map(String::as_str).unwrap_or("UNKNOWN");
            println!("  {cnt:5}x 0x{h:08x} {cname}");
        }
    }
    if !other_errors.is_empty() {
        println!("Sample errors:");
        for (k, exs) in other_errors.iter().take(25) {
            println!("  {k}:");
            for ex in exs {
                println!("    {ex}");
            }
        }
    }
}
