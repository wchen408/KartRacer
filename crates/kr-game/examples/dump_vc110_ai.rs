use kr_game::{RaceConfig, RaceWorld};
use kr_rho::Vfs;
fn main() {
    let vfs = Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs");
    let w = RaceWorld::from_vfs(&vfs, RaceConfig { track_id: "village_C110".into(), ..Default::default() }).expect("world");
    let ap = &w.course.ai_path;
    let mut ids = Vec::new();
    for s in &ap.samples { ids.push(s.section_id); }
    ids.dedup();
    println!("sections in ai_path: {:?}", ids);
    // print details of branch region samples
    for s in &ap.samples { if (440.0..600.0).contains(&s.cum_s) { println!("cum_s={:.1} sec={} pos={:?} tangent={:?}", s.cum_s, s.section_id, s.pos, s.tangent); } }
}
