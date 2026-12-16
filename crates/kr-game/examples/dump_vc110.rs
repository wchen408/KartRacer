use kr_game::{RaceConfig, RaceWorld};
use kr_rho::Vfs;
fn main() {
    let vfs = Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs");
    let w = RaceWorld::from_vfs(&vfs, RaceConfig { track_id: "village_C110".into(), ..Default::default() }).expect("world");
    let c = &w.course;
    println!("sections {} loop_len {:.1} laps {}", c.sections.len(), c.primary_loop_length, c.total_laps);
    for (i,s) in c.sections.iter().enumerate() {
        if s.nexts.len() != 1 || s.finish_targets.len()>0 || s.is_final_portal {
            println!("[{i}] name={:22} road={:22} cum={:7.1} len={:6.1} nexts={:?} finish_targets={:?} final={} portal={:?}",
                s.name, s.road_name, s.cumulative_dist, s.length, s.nexts, s.finish_targets, s.is_final_portal, s.portal_center);
        }
    }
    
    for i in 8..40 {
        let s=&c.sections[i];
        println!("[{i}] name={:18} cum={:7.1} len={:5.1} nexts={:?} portal={:?}", s.name, s.cumulative_dist, s.length, s.nexts, s.portal_center);
    }
    println!("ai_path samples: {}", w.course.ai_path.samples.len());
    println!("ai_path first: {:?}", w.course.ai_path.samples.first());
    println!("ai_path last: {:?}", w.course.ai_path.samples.last());
}
