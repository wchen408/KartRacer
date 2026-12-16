use glam::{Mat4, Vec3};
use kr_rho::Vfs;
use kr_render::camera::Camera;
use kr_render::renderer::{KrGpu, RenderOptions};
use kr_render::scene::CompiledScene;
use kr_render::track_anim::compile_animated_scene;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cx: f32 = args.get(1).map(|s| s.parse().unwrap()).unwrap_or(1400.0);
    let cy: f32 = args.get(2).map(|s| s.parse().unwrap()).unwrap_or(790.0);
    let cz: f32 = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(190.0);
    let alt: f32 = args.get(4).map(|s| s.parse().unwrap()).unwrap_or(500.0);
    let out = args.get(5).cloned().unwrap_or("/tmp/aerial.png".into());
    let vfs = Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs");
    let gpu = KrGpu::new_headless();
    let bytes = vfs.read("KartRider/track/northeu_R01/track.1s").unwrap();
    let root = kr_rho::parse_reobject(&bytes).unwrap();
    let mut compiled = compile_animated_scene(&root, Mat4::IDENTITY);
    compiled.static_scene.merge_static_batches();
    let td = vec!["KartRider/theme/northeu/texture"];
    let mut list: Vec<(&CompiledScene, Option<&str>, Option<&str>, Vec<&str>)> = Vec::new();
    list.push((&compiled.static_scene, Some("northeu_R01"), Some("northeu"), td.clone()));
    let anim_base = list.len();
    for sc in &compiled.dynamic_scenes { list.push((sc, Some("northeu_R01"), Some("northeu"), td.clone())); }
    compiled.animator.bind_base_group(anim_base);
    let mut gs = gpu.upload_scenes_with_static_world(&vfs, &list, 1);
    compiled.animator.apply(&gpu.queue, &mut gs, 0.0);
    let (w,h)=(1280u32,720u32);
    let cam = Camera { eye: Vec3::new(cx, cy, cz+alt), target: Vec3::new(cx, cy, cz), aspect: w as f32/h as f32, ..Default::default() };
    let rgba = gpu.capture_rgba(&gs, &cam, &RenderOptions::default(), w, h);
    image::save_buffer(&out, &rgba, w, h, image::ColorType::Rgba8).unwrap();
    println!("wrote {out}");
}
