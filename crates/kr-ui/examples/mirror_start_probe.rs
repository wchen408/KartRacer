use std::sync::Arc;
use kr_game::{GameMode, RaceConfig};
use kr_rho::Vfs;
use kr_render::camera::CLASSIC_ASPECT;
use kr_render::renderer::KrGpu;
use kr_ui::stage_flow::{InputState, KartRiderSession};

fn main() {
    let vfs = Arc::new(Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs"));
    let gpu = KrGpu::new_headless();
    let cfg = RaceConfig {
        track_id: "village_C110".into(),
        mode: GameMode::SpeedIndi,
        speed_type: 3,
        kart_id: 114,
        ai_count: 5,
        skip_countdown: true,
        ..Default::default()
    };
    let mut s = KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false).expect("boot");
    s.menu.open = false;
    for (k, a) in s.world.ai_karts.iter().enumerate() {
        let d = a.pos - s.world.player.pos;
        eprintln!("ai{k}: pos={:?} rel=({:.1},{:.1}) dist={:.1}", a.pos, d.x, d.y, d.truncate().length());
    }
    for i in 0..120 {
        s.step_frame(20, InputState::default(), &gpu);
        if i % 5 == 0 {
            eprintln!("i={i} showing={} left_start={} phase={:?} pos={:?}",
                s.rear_mirror_showing(), s.world.player_progress.has_left_start, s.world.phase, s.world.player.pos);
        }
    }
}
