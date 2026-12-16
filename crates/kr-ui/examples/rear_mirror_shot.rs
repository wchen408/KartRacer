use std::sync::Arc;

use kr_game::{GameMode, RaceConfig};
use kr_rho::Vfs;
use kr_render::camera::CLASSIC_ASPECT;
use kr_render::renderer::KrGpu;
use kr_ui::stage_flow::{InputState, KartRiderSession};

/// Captures the race HUD with a rival kart ~8 m behind the player, to verify the rear-view mirror.
fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "/tmp/rear_mirror_on.png".into());
    let vfs = Arc::new(Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs"));
    let gpu = KrGpu::new_headless();
    let cfg = RaceConfig {
        track_id: "village_C110".into(),
        mode: GameMode::SpeedIndi,
        speed_type: 3,
        kart_id: 114,
        ai_count: 1,
        skip_countdown: true,
        ..Default::default()
    };
    let mut session = KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
        .expect("boot village_C110");
    session.menu.open = false;
    for _ in 0..40 {
        session.step_frame(20, InputState::default(), &gpu);
    }
    session.capture_png(&gpu, 1920, 1080, std::path::Path::new("/tmp/rear_mirror_off.png"));
    eprintln!("phase={:?} mirror={} ai={} player={:?} ai_pos={:?}",
        session.world.phase, session.rear_mirror_showing(), session.world.ai_karts.len(),
        session.world.player.pos, session.world.ai_karts.get(0).map(|a| a.pos));
    // Put the player 8 m ahead of the AI kart, driving the same direction at the same speed.
    if let Some(ai) = session.world.ai_karts.first() {
        let f = ai.forward;
        let f = glam::Vec3::new(f.x, f.y, 0.0).normalize_or(glam::Vec3::Y);
        let target = ai.pos + f * 8.0;
        session.world.debug_teleport_player(target, f, ai.speed * 3.6, 0);
    }
    for _ in 0..22 {
        session.step_frame(20, InputState::default(), &gpu);
    }
    eprintln!("after teleport: mirror={} player={:?}", session.rear_mirror_showing(), session.world.player.pos);
    session.capture_png(&gpu, 1920, 1080, std::path::Path::new(&out));
    let mcam = session.rear_mirror_camera_public();
    eprintln!("mirror cam eye={:?} target={:?} fovy={}", mcam.eye, mcam.target, mcam.fovy_rad);
    eprintln!("opts clear={:?} lh={}", session.render_opts.clear_color, session.render_opts.left_handed_world);
    gpu.capture_png_with_overlay(&session.gpu_scene, &mcam, &session.render_opts, 960, 360, None, std::path::Path::new("/tmp/rear_mirror_cam.png"));
    gpu.capture_png_with_overlay(&session.gpu_scene, &session.camera, &session.render_opts, 960, 360, None, std::path::Path::new("/tmp/main_cam_check.png"));
    let mut wide = mcam;
    wide.fovy_rad = 0.8;
    wide.aspect = 1.5;
    gpu.capture_png_with_overlay(&session.gpu_scene, &wide, &session.render_opts, 720, 480, None, std::path::Path::new("/tmp/rear_wide.png"));

    println!("wrote {out}");
}
