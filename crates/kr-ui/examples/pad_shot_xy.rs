use std::sync::Arc;

use kr_game::{GameMode, RaceConfig};
use kr_rho::Vfs;
use kr_render::camera::CLASSIC_ASPECT;
use kr_render::renderer::KrGpu;
use kr_ui::stage_flow::{InputState, KartRiderSession};

/// Usage: pad_shot_xy <x> <y> <z> <fx> <fy> <out.png> [frames]
/// Uses the dev-only `debug_teleport_player` hook to position the rider, then captures.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = |i: usize, d: f32| a.get(i).and_then(|s| s.parse::<f32>().ok()).unwrap_or(d);
    let (x, y, z) = (f(1, 1439.86), f(2, 820.0), f(3, 187.3));
    let (fx, fy) = (f(4, 0.0), f(5, 1.0));
    let out = a.get(6).cloned().unwrap_or_else(|| "/tmp/pad_xy.png".into());
    let frames: u32 = a.get(7).and_then(|s| s.parse().ok()).unwrap_or(4);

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
    let mut session = KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
        .expect("boot northeu_R01");
    session.menu.open = false;

    session.world.debug_teleport_player(
        glam::Vec3::new(x, y, z),
        glam::Vec3::new(fx, fy, 0.0),
        0.0,
        0,
    );
    eprintln!("teleported to {:?} fwd=({fx},{fy})", session.world.player.pos);
    for _ in 0..frames {
        session.step_frame(20, InputState::default(), &gpu);
    }
    eprintln!("player {:?} speed {:.1} cam eye {:?} target {:?} fovy_rad {}", session.world.player.pos, session.world.player.speed_kmh, session.camera.eye, session.camera.target, session.camera.fovy_rad);
    session.capture_png(&gpu, 1920, 1080, std::path::Path::new(&out));
    println!("wrote {out}");
}
