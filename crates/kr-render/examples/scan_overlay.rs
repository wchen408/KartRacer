use glam::Mat4;
use kr_rho::Vfs;
use kr_render::track_anim::compile_animated_scene;
fn main(){
    let vfs=Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs");
    let mut files: Vec<String> = Vec::new();
    for p in vfs.packs(){
        let n = &p.meta.file_name;
        if !n.starts_with("track_") { continue; }
        let id = n.trim_start_matches("track_").trim_end_matches(".rho").trim_end_matches(".krp");
        let path = format!("KartRider/track/{}/track.1s", id);
        if vfs.contains(&path) { files.push(path); }
    }
    println!("track files {}", files.len());
    let mut seen=std::collections::BTreeMap::<String,(usize,usize)>::new();
    let mut n=0;
    for f in &files {
        let Ok(bytes)=vfs.read(f) else { continue };
        let Ok(root)=kr_rho::parse_reobject(&bytes) else { continue };
        let comp=compile_animated_scene(&root,Mat4::IDENTITY);
        for b in comp.static_scene.batches.iter().chain(comp.dynamic_scenes.iter().flat_map(|d| d.batches.iter())) {
            if kr_render::scene::is_translucent_surface_overlay(b) {
                let t=b.material.texture_name.clone().unwrap_or_default();
                { let e=seen.entry(t).or_insert((0,0)); if kr_render::scene::is_floor_batch(&b.vertices,&b.indices) { e.0+=1 } else { e.1+=1 } } n+=1;
            }
        }
    }
    println!("overlay batches {}, textures:", n);
    for (k,(fl,nf)) in &seen { println!("  floor={fl:4} nonfloor={nf:4} {k}"); }
}
