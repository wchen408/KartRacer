use kr_game::{GameMode, LicenseCatalog, RaceConfig, RaceWorld};
use kr_physics::KartInput;
use kr_rho::Vfs;

fn main() {
    let vfs = Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs");
    let cat = LicenseCatalog::load(&vfs);
    let ex = cat.get("0x33").expect("0x33");
    let mc = ex.to_mission_config();
    let cfg = RaceConfig {
        track_id: mc.track_id.clone(),
        mode: GameMode::ItemIndi,
        speed_type: mc.speed_type,
        kart_id: 0,
        kart_folder: mc.fixed_kart_folder.clone(),
        laps_override: Some(mc.laps),
        skip_countdown: true,
        mission: Some(mc),
        ..Default::default()
    };
    let mut w = RaceWorld::from_vfs(&vfs, cfg).expect("world");
    println!("ai_karts={} laps={} track={}", w.ai_karts.len(), w.config.laps_override.unwrap_or(0), w.config.track_id);
    for (i, a) in w.ai_karts.iter().enumerate() {
        println!("ai[{i}] name={} pos={:?} speed={:.1} target={:.1} char={} team={:?}", a.name, a.pos, a.speed, a.target_speed, a.char_name, a.team);
    }
    println!("player pos {:?}", w.player.pos);
    let mut t = 0u32;
    let mut last_log = 0u32;
    while t < 120_000 {
        w.step(20, KartInput::default(), false, false);
        t += 20;
        let a = &w.ai_karts[0];
        if t - last_log >= 1000 {
            last_log = t;
            println!("t={:5}ms pos=({:7.1},{:7.1},{:6.1}) spd={:5.1} tgt={:5.1} sec={:2} prog={:6.1} lap={} fin={} finms={:?} drift={}",
                t, a.pos.x, a.pos.y, a.pos.z, a.speed, a.target_speed, a.progress.section_id, a.progress.section_progress, a.progress.lap,
                a.finished, a.finish_time_ms, a.is_drifting);
        }
        if a.finished { println!("AI finished at t={}ms finms={:?}", t, a.finish_time_ms); break; }
    }
}
