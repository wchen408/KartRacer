use std::sync::Arc;

use kr_game::{GameMode, RaceConfig};
use kr_rho::Vfs;
use kr_render::camera::CLASSIC_ASPECT;
use kr_render::renderer::KrGpu;
use kr_ui::stage_flow::{InputState, KartRiderSession};

/// Usage: pad_shot <section_idx> <offset_m> <out.png> [speed_kmh] [frames]
/// Boots northeu_R01 and uses the dev-only debug teleport hook to put the rider
/// just before a boost pad, then captures the in-game chase-camera view.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let sec: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(41);
    let off: f32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30.0);
    let out = args.get(3).cloned().unwrap_or_else(|| "/tmp/pad_shot.png".into());
    let speed: f32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let frames: u32 = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(6);

    let vfs = Arc::new(Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs"));
    let gpu = KrGpu::new_headless();
    let cfg = RaceConfig {
        track_id: "northeu_R01".into(),
        mode: GameMode::SpeedIndi,
        speed_type: 3,
        kart_id: 114,
        ai_count: 0,
        skip_countdown: true,
        ..Default::default()
    };
    let mut session =
        KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
            .expect("boot northeu_R01");
    session.menu.open = false;

    let ok = session.world.debug_teleport_to_section(sec, off, speed, 0);
    eprintln!("debug_teleport_to_section({sec}, {off}) -> {ok}");
    eprintln!(
        "player pos={:?} sec={} s={:.1}",
        session.world.player.pos,
        session.world.player_progress.section_id,
        session.world.player_progress.section_progress
    );

    for _ in 0..frames {
        session.step_frame(20, InputState::default(), &gpu);
    }
    eprintln!(
        "camera eye={:?} target={:?} speed={:.1}",
        session.camera.eye, session.camera.target, session.world.player.speed_kmh
    );
    session.capture_png(&gpu, 1920, 1080, std::path::Path::new(&out));
    println!("wrote {out}");
}
