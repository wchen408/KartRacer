use std::sync::Arc;

use kr_game::{GameMode, RaceConfig};
use kr_rho::Vfs;
use kr_render::camera::CLASSIC_ASPECT;
use kr_render::renderer::KrGpu;
use kr_ui::menu_ui::MenuScreen;
use kr_ui::stage_flow::KartRiderSession;

fn main() {
    let vfs = Arc::new(Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs"));
    let gpu = KrGpu::new_headless();
    let cfg = RaceConfig {
        track_id: "village_C110".into(),
        mode: GameMode::SpeedIndi,
        speed_type: 3,
        kart_id: 114,
        ai_count: 0,
        skip_countdown: true,
        ..Default::default()
    };
    let mut s = KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
        .expect("boot");
    s.menu.open = true;
    s.menu.screen = MenuScreen::Lobby;
    let nm = std::env::args().nth(1).unwrap_or_else(|| "한글小明テスト".to_string());
    s.menu.rider_name = nm.clone();
    s.menu.login_username = nm;
    s.capture_png(&gpu, 1280, 720, std::path::Path::new("/tmp/nickname_lobby.png"));
    println!("wrote /tmp/nickname_lobby.png");
}
