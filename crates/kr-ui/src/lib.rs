pub mod bml_hud;
pub mod cjk_font;
pub mod name_font;
pub use kr_game::display_clock;
pub mod hd_hud;
pub mod kart_names;
pub mod menu_ui;
pub mod overlay_builder;
pub mod stage_flow;
pub mod ui_i18n;
#[cfg(not(target_arch = "wasm32"))]
pub mod campaign_api;
pub mod campaign_hd_map;
#[cfg(not(target_arch = "wasm32"))]
pub mod native_online;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod room_runtime;
#[cfg(not(target_arch = "wasm32"))]
pub mod web_server;

pub fn crate_ready() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kr_game::{GameMode, ItemKind, RaceConfig};
    use kr_render::camera::{CLASSIC_ASPECT, RENDER_HEIGHT, RENDER_WIDTH};
    use kr_render::renderer::KrGpu;
    use kr_rho::Vfs;

    use super::bml_hud::ParsedHud;
    use super::stage_flow::{InputState, KartRiderSession};

    #[test]
    fn renders_1080p_playable_hud_village_speed_and_castle_item() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();

        let village_hud = ParsedHud::load_for_mode(&vfs, GameMode::SpeedIndi);
        assert!(village_hud.widget("dashboard").is_some());
        assert!(village_hud.widget("hand").is_some());
        assert!(village_hud.widget("minimap").is_some());
        assert!(village_hud.widget("kmh").is_some());

        let save_dir = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&save_dir);

        // 1.0) Intro Camera Pan (`SurroundCameraman`) + Start Grid behind `village_R01` arch!
        let cfg_intro = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 3,
            ai_difficulty_pt: 150,
            laps_override: None,
            skip_countdown: false,
            ..Default::default()
        };
        let mut session = KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg_intro, CLASSIC_ASPECT, false)
            .expect("boot village_R01 intro");
        assert_eq!(session.ai_groups.len(), 3);
        assert_eq!(session.menu.current_kart_dir(), "cotton7");
        for _ in 0..75 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        let intro_out = save_dir.join("kr_v2_start_intro.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &intro_out);
        assert!(intro_out.exists());

        // 1A) Village Finger (`village_R01`) — Cotton SR-X9 (`cotton7`, spec #114, S2) straightaway
        let cfg_v = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 3,
            ai_difficulty_pt: 150,
            laps_override: None,
            skip_countdown: true,
            ..Default::default()
        };
        session
            .reload_race(&gpu, cfg_v.clone(), CLASSIC_ASPECT)
            .expect("reload village_R01 straight");
        session.world.player.n2o_stock = 2;

        let drive = InputState {
            throttle: true,
            ..Default::default()
        };
        for step in 0..120 {
            let inp = if step >= 4 { drive } else { InputState::default() };
            session.step_frame(20, inp, &gpu);
        }
        eprintln!(
            "[kr-ui verify straight] speed={:.1} km/h fovy={:.2}deg eye={:?} target={:?}",
            session.world.player.speed_kmh,
            session.camera.fovy_rad.to_degrees(),
            session.camera.eye,
            session.camera.target,
        );
        let straight_out = save_dir.join("kr_v2_straight_hud.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &straight_out);
        assert!(straight_out.exists());

        // Rear-3/4 close-up of IDLE Cotton SR-X9 verifying enclosed gray rear deck & twin idle exhausts!
        {
            let saved_cam = session.camera.clone();
            let p = &session.world.player;
            let fwd = p.forward.normalize_or(glam::Vec3::Y);
            let up = p.up.normalize_or(glam::Vec3::Z);
            let right = fwd.cross(up).normalize_or(glam::Vec3::X);
            session.camera.eye = p.pos - fwd * 3.1 + right * 0.85 + up * 1.35;
            session.camera.target = p.pos + up * 0.62;
            session.camera.up = glam::Vec3::Z;
            let rear_idle_out = save_dir.join("kr_v3_cotton7_rear_idle.png");
            session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &rear_idle_out);
            assert!(rear_idle_out.exists());
            session.camera = saved_cam;
        }

        // 1B) Crisp drift -> verify persistent tire skid marks, drift smoke/sparks, live Dao steering anim!
        session
            .reload_race(&gpu, cfg_v.clone(), CLASSIC_ASPECT)
            .expect("reload village_R01 drift test");
        session.world.player.n2o_stock = 2;
        for step in 0..102 {
            let inp = if step >= 62 {
                InputState {
                    throttle: true,
                    right: true,
                    last_steer_dir: 1,
                    drift: true,
                    ..Default::default()
                }
            } else if step >= 4 {
                drive
            } else {
                InputState::default()
            };
            session.step_frame(20, inp, &gpu);
        }
        let roll_deg = session
            .world
            .player
            .up
            .z
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees();
        eprintln!(
            "[kr-ui verify drift] speed={:.1} km/h slip={:.1}deg roll={roll_deg:.1}deg pending_n2o={:.0} sliding={} marks={} steer={:.2}rad",
            session.world.player.speed_kmh,
            session.world.player.drift_slip_angle.to_degrees(),
            session.world.player.drift_gauge_pending,
            session.world.player.is_sliding_visually,
            session.world.player.tire_marks_active,
            session.world.player.visual_steer_rad,
        );
        assert!(session.world.player.speed_kmh > 85.0);
        assert!(
            (session.world.player.half_width - 0.839).abs() < 0.01
                && (session.world.player.half_length - 1.167).abs() < 0.01,
            "expected Cotton SR-X9 static ReKart bbox extents ~(0.839, 1.167), got ({:.4}, {:.4})",
            session.world.player.half_width,
            session.world.player.half_length
        );
        assert!(roll_deg < 20.0, "drift roll should stay crisp and controlled, got {roll_deg:.1}deg");
        assert!(session.world.player.drift_gauge_pending > 100.0, "expected visible pending N2O drift charge");
        let drift_out = save_dir.join("kr_v2_drift_skid_anim.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &drift_out);
        assert!(drift_out.exists());

        // 1C) Reverse Look-Back Verification: hold Down/Brake -> Dao smoothly looks over shoulder!
        session
            .reload_race(&gpu, cfg_v.clone(), CLASSIC_ASPECT)
            .expect("reload village_R01 reverse test");
        for _ in 0..45 {
            session.step_frame(
                20,
                InputState {
                    brake: true,
                    ..Default::default()
                },
                &gpu,
            );
        }
        assert!(session.world.player.is_reversing(1.0));
        let rev_out = save_dir.join("kr_v2_reverse_lookback.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &rev_out);
        assert!(rev_out.exists());

        // 1D) N2O Boost Transformation (`f01.1s` opened rear bay), Native Additive `FirePort0..4` Flames,
        //     and Radial Boost Motion Blur (`0x7e2080` + `blurMask.png`)!
        session
            .reload_race(&gpu, cfg_v, CLASSIC_ASPECT)
            .expect("reload village_R01 boost test");
        session.world.player.n2o_stock = 2;
        for step in 0..135 {
            let inp = if step == 35 {
                InputState {
                    throttle: true,
                    item_or_boost: true,
                    ..Default::default()
                }
            } else {
                drive
            };
            session.step_frame(20, inp, &gpu);
        }
        eprintln!(
            "[kr-ui verify boost] speed={:.1} km/h fovy={:.2}deg blur={:.2} boost_kind={:?} boosting={} n2o_stock={}",
            session.world.player.speed_kmh,
            session.camera.fovy_rad.to_degrees(),
            session.render_opts.boost_blur_strength,
            session.world.player.boost_kind,
            session.world.player.is_boosting(),
            session.world.player.n2o_stock,
        );
        assert!(session.world.player.is_boosting(), "expected active N2O boost");
        assert!(session.render_opts.boost_blur_strength > 0.65, "expected active radial boost blur");
        assert!(session.world.player.speed_kmh > 235.0, "expected >235 km/h under S2 Cotton SR-X9 N2O boost");
        let boost_out = save_dir.join("kr_v2_n2o_transform_blur.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &boost_out);
        assert!(boost_out.exists());

        // Front-3/4 + Rear-3/4 close-up inspection shots of transformed Cotton SR-X9 + 5 native booster flames!
        let saved_cam = session.camera.clone();
        let p = &session.world.player;
        let fwd = p.forward.normalize_or(glam::Vec3::Y);
        let up = p.up.normalize_or(glam::Vec3::Z);
        let right = fwd.cross(up).normalize_or(glam::Vec3::X);
        session.camera.eye = p.pos - fwd * 3.5 + right * 0.95 + up * 1.45;
        session.camera.target = p.pos + up * 0.65;
        session.camera.up = glam::Vec3::Z;
        let rear_boost_out = save_dir.join("kr_v3_cotton7_rear_boost.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &rear_boost_out);
        assert!(rear_boost_out.exists());

        session.camera.eye = p.pos + fwd * 3.1 + right * 2.0 + up * 1.35;
        session.camera.target = p.pos + up * 0.72;
        session.camera.up = glam::Vec3::Z;
        let front_out = save_dir.join("kr_v2_front_34_dao_closeup.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &front_out);
        assert!(front_out.exists());
        session.camera = saved_cam;

        // 2) Castle (`castle_I01`) — Item Solo with Cotton SR-X9, 3 AI opponents & spinning 3D Item Cubes + HUD
        let cfg_c = RaceConfig {
            track_id: "castle_I01".into(),
            mode: GameMode::ItemIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 3,
            ai_difficulty_pt: 150,
            laps_override: None,
            skip_countdown: true,
            ..Default::default()
        };
        session
            .reload_race(&gpu, cfg_c, CLASSIC_ASPECT)
            .expect("reload castle_I01");
        // Put 2 sample items in player slots via `player_inventory` so Item HUD icons are visibly tested too
        assert!(!session.cube_groups.is_empty(), "expected 3D item cubes on castle_I01");
        for step in 0..55 {
            let inp = if step >= 15 { drive } else { InputState::default() };
            session.step_frame(20, inp, &gpu);
        }
        if session.world.player_inventory.slots[0].is_none() {
            session.world.player_inventory.push_item(ItemKind::Rocket);
        }
        if session.world.player_inventory.slots[1].is_none() {
            session.world.player_inventory.push_item(ItemKind::Shield);
        }
        let castle_out = save_dir.join("kr_race_castle_hud_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &castle_out);
        assert!(castle_out.exists());
    }

    #[test]
    fn input_state_overlap_release_matches_0x836c50() {
        // Hold Left -> press Right (`steer = +1`) -> release Right while holding Left => drops to `0.0` (`0x836c9f`)!
        let mut s = InputState::default();
        s.set_left(true);
        assert_eq!(s.to_kart_input().steer, -1.0);
        s.set_right(true);
        assert_eq!(s.to_kart_input().steer, 1.0);
        s.set_right(false);
        assert!(s.left && !s.right);
        assert_eq!(s.to_kart_input().steer, 0.0);

        // Hold Left -> press Right (`steer = +1`) -> release Left while holding Right => stays `+1.0`!
        let mut s2 = InputState::default();
        s2.set_left(true);
        s2.set_right(true);
        s2.set_left(false);
        assert!(!s2.left && s2.right);
        assert_eq!(s2.to_kart_input().steer, 1.0);
        s2.set_right(false);
        assert_eq!(s2.to_kart_input().steer, 0.0);

        // Same-frame `<16 ms` `点拉` / recovery re-tap (`Left UP` -> `Left DOWN` in one frame)
        // must preserve BOTH chronological events and recover steering from `0.0` -> `-1.0`!
        let mut s3 = InputState::default();
        s3.set_left(true);
        s3.set_right(true);
        s3.set_right(false); // 0x836cba neutral drop while Left still held
        s3.clear_events();
        assert_eq!(s3.to_kart_input().steer, 0.0);
        // Quick re-tap Left within one frame:
        s3.set_left(false);
        s3.set_left(true);
        assert_eq!(s3.to_kart_input().steer, -1.0);
        assert_eq!(s3.events().len(), 2);
        assert_eq!(s3.events()[0].key, kr_physics::KartKey::Left);
        assert!(!s3.events()[0].down);
        assert_eq!(s3.events()[1].key, kr_physics::KartKey::Left);
        assert!(s3.events()[1].down);
    }

    #[test]
    fn non_village_maps_and_menu_previews_work_cleanly() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();

        // Launch uppercase `ICE_R01` (previously panicked on Korean UTF-8 `'눈'` tag in `collision.rs`).
        let cfg = RaceConfig {
            track_id: "ICE_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 3,
            skip_countdown: true,
            ..Default::default()
        };
        let mut session = KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
            .expect("boot ICE_R01");

        // Every menu track listed must actually have `.1s` geometry present in VFS.
        assert!(session.menu.track_ids.len() >= 100);
        for tid in &session.menu.track_ids {
            assert!(
                session.catalog.has_track_assets(&vfs, tid),
                "menu contains missing track {tid}"
            );
        }

        // Open menu & cycle tracks -> ensure high-res preview card (`xt_trackCard.png`) loads on demand.
        session.menu.open = true;
        session.ensure_menu_preview(&gpu);
        let ice_card = session
            .ui_tex
            .thumbs
            .get("ice_r01")
            .expect("ICE_R01 preview card loaded");
        assert!(ice_card.width >= 200, "expected crisp xt_trackCard.png (>=200px wide), got {}x{}", ice_card.width, ice_card.height);

        let preview_out = kr_rho::default_test_output_dir().join("kr_menu_ice_preview.png");
        let _ = std::fs::create_dir_all(preview_out.parent().unwrap());
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &preview_out);
        assert!(preview_out.exists());

        // Browsing to another map (`forest_R02`, `desert_R01`) also loads its preview immediately before launch.
        for sample in ["forest_R02", "desert_R01", "tomb_R01"] {
            let pos = session
                .menu
                .track_ids
                .iter()
                .position(|t| t.eq_ignore_ascii_case(sample))
                .unwrap_or_else(|| panic!("missing {sample} in menu"));
            session.menu.track_idx = pos;
            session.ensure_menu_preview(&gpu);
            assert!(
                session.ui_tex.thumbs.contains_key(&sample.to_ascii_lowercase()),
                "missing live preview for {sample}"
            );
        }

        // Reloading onto another non-village map works cleanly as well.
        session
            .reload_race(
                &gpu,
                RaceConfig {
                    track_id: "forest_R02".into(),
                    mode: GameMode::SpeedIndi,
                    speed_type: 3,
                    kart_id: 114,
                    ai_count: 3,
                    skip_countdown: true,
                    ..Default::default()
                },
                CLASSIC_ASPECT,
            )
            .expect("reload forest_S01");
    }

    #[test]
    fn renders_1080p_finish_surround_camera_win_and_lose() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();

        let save_dir = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&save_dir);

        let cfg = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 3,
            ai_difficulty_pt: 150,
            laps_override: None,
            skip_countdown: true,
            ..Default::default()
        };
        let mut session = KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg.clone(), CLASSIC_ASPECT, false)
            .expect("boot village_R01 finish test");

        // Verify WIN and LOSE face rigs were loaded alongside the normal driving face.
        let rig = session.player_rig.as_ref().expect("player rig");
        assert!(rig.char_face_group.is_some(), "missing normal face group");
        assert!(rig.char_face_win_group.is_some(), "missing WIN smiling face group");
        assert!(rig.char_face_lose_group.is_some(), "missing LOSE disappointed face group");

        let drive = InputState {
            throttle: true,
            ..Default::default()
        };
        for _ in 0..35 {
            session.step_frame(20, drive, &gpu);
        }

        // 1) WIN finish (1st of 4): advance ~1960 ms so SurroundCameraman frames the front 3/4
        //    right as Dao throws his left fist high in the air cheering (`f49.1s` + `f01.png`).
        let finish_time_ms = session.world.player_race_time_ms();
        session.world.player_finished = true;
        session.world.player_finish_ms = Some(finish_time_ms);
        session.world.racers_order = vec![0, 1, 2, 3];
        assert!(session.world.player_won_finish(), "1st of 4 must be WIN");

        for _ in 0..98 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        assert_eq!(
            session.world.player_race_time_ms(),
            finish_time_ms,
            "finish HUD TIME must remain frozen"
        );
        let p = &session.world.player;
        let to_eye = session.camera.eye - (p.pos + glam::Vec3::Z);
        let front_dot = to_eye.normalize().dot(p.forward.normalize());
        let eye_dist = to_eye.length();
        eprintln!(
            "[finish WIN] elapsed_ms={:.0} eye_dist={:.2} front_dot={:.3} fovy={:.2}deg",
            session.finish_cam_elapsed_ms,
            eye_dist,
            front_dot,
            session.camera.fovy_rad.to_degrees()
        );
        assert!(front_dot > 0.75, "SurroundCameraman must pan in front of driver, front_dot={front_dot:.3}");
        assert!((eye_dist - 8.0).abs() < 0.15, "SurroundCameraman dist must be 8.0, got {eye_dist:.2}");

        let win_out = save_dir.join("kr_finish_win_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &win_out);
        assert!(win_out.exists());

        // Close-up of Dao's WIN cheering arms + `f01.png` smile!
        {
            let saved = session.camera.clone();
            let p = &session.world.player;
            let fwd = p.forward.normalize_or(glam::Vec3::Y);
            let up = p.up.normalize_or(glam::Vec3::Z);
            let right = fwd.cross(up).normalize_or(glam::Vec3::X);
            session.camera.eye = p.pos + fwd * 2.5 + right * 0.45 + up * 1.45;
            session.camera.target = p.pos + up * 0.95;
            session.camera.up = glam::Vec3::Z;
            let win_face = save_dir.join("kr_finish_win_face_closeup.png");
            session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &win_face);
            assert!(win_face.exists());
            session.camera = saved;
        }

        // 2) LOSE finish (4th of 4): all 3 AI karts finished earlier -> Dao slumps (`f50.1s` + `f03.png`).
        session
            .reload_race(&gpu, cfg, CLASSIC_ASPECT)
            .expect("reload village_R01 lose test");
        for _ in 0..35 {
            session.step_frame(20, drive, &gpu);
        }
        let lose_finish_ms = session.world.player_race_time_ms();
        for (idx, ai) in session.world.ai_karts.iter_mut().enumerate() {
            ai.finished = true;
            ai.finish_time_ms = Some(lose_finish_ms.saturating_sub(3000 - idx as u32 * 500));
        }
        session.world.player_finished = true;
        session.world.player_finish_ms = Some(lose_finish_ms);
        // Advance ~1960 ms (`1960 % 1200 = 760 ms`, peak 40° disappointed head slump in `f50.1s`).
        for _ in 0..98 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        assert!(!session.world.player_won_finish(), "4th of 4 must be LOSE");

        let lose_out = save_dir.join("kr_finish_lose_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &lose_out);
        assert!(lose_out.exists());

        // Close-up of Dao's LOSE slumped pose + `f03.png` disappointed teardrop face!
        {
            let saved = session.camera.clone();
            let p = &session.world.player;
            let fwd = p.forward.normalize_or(glam::Vec3::Y);
            let up = p.up.normalize_or(glam::Vec3::Z);
            let right = fwd.cross(up).normalize_or(glam::Vec3::X);
            session.camera.eye = p.pos + fwd * 2.5 + right * 0.45 + up * 1.45;
            session.camera.target = p.pos + up * 0.95;
            session.camera.up = glam::Vec3::Z;
            let lose_face = save_dir.join("kr_finish_lose_face_closeup.png");
            session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &lose_face);
            assert!(lose_face.exists());
            session.camera = saved;
        }
    }

    #[test]
    fn renders_1080p_native_lobby_room_and_pickers() {
        use super::menu_ui::{MenuScreen, RoomModal};
        use kr_net::room::{RoomListing, RoomMember, RoomPhase as NetRoomPhase, RoomSettings, RoomSnapshot};

        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();
        let save_dir = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&save_dir);

        let cfg = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 0,
            skip_countdown: true,
            ..Default::default()
        };
        let mut session = KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
            .expect("boot UI test");
        assert!(session.ui_tex.room_bg.is_some(), "expected original room_bg");
        assert!(session.ui_tex.rider_card.is_some(), "expected original rider_card");
        assert!(session.ui_tex.track_card.is_some(), "expected original track_card");
        assert!(session.ui_tex.room_ui02.is_some(), "expected original room_ui02");
        assert!(session.ui_tex.char_faces.contains_key("dao"), "expected Dao portrait");
        assert!(session.ui_tex.char_faces.contains_key("bazzi"), "expected Bazzi portrait");

        // 1) Lobby screen with live rooms from server
        session.menu.open = true;
        session.menu.screen = MenuScreen::Lobby;
        session.menu.apply_room_list(
            vec![
                RoomListing {
                    room_code: "KR4F92".into(),
                    room_name: "城镇漂移交流房".into(),
                    has_password: true,
                    owner_name: "DAO_HOST".into(),
                    track_id: "village_R01".into(),
                    mode: "speed".into(),
                    speed_type: 3,
                    player_count: 2,
                    max_players: 8,
                    phase: NetRoomPhase::Lobby,
                },
                RoomListing {
                    room_code: "KR8B10".into(),
                    room_name: String::new(),
                    has_password: false,
                    owner_name: "BAZZI_PRO".into(),
                    track_id: "northeu_R01".into(),
                    mode: "item".into(),
                    speed_type: 2,
                    player_count: 4,
                    max_players: 8,
                    phase: NetRoomPhase::Racing,
                },
            ],
        );
        session.ensure_menu_preview(&gpu);
        let lobby_out = save_dir.join("kr_ui_lobby_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &lobby_out);
        assert!(lobby_out.exists());

        // 1b) Create Room modal & Locked Room Password Entry modal
        session.menu.open_create_room_modal();
        session.menu.room_modal_name = "城镇漂移交流房".into();
        session.menu.room_modal_password = "kart88".into();
        let create_modal_out = save_dir.join("kr_ui_modal_create_room_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &create_modal_out);
        assert!(create_modal_out.exists());

        session.menu.open_enter_password_modal("KR4F92".into());
        session.menu.room_modal_password = "1234".into();
        session.menu.room_modal_error = Some(
            crate::ui_i18n::t(&session.menu.lang, "menu.err_wrong_room_password").into(),
        );
        let pw_modal_out = save_dir.join("kr_ui_modal_enter_pw_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &pw_modal_out);
        assert!(pw_modal_out.exists());
        session.menu.modal = RoomModal::None;

        // 1c) Time Attack (`计时赛`) screen with 10-entry leaderboard (`挑战` + `观看`)
        session.menu.screen = MenuScreen::TimeAttack;
        session.menu.speed_type = 3; // L2
        session.menu.active_leaderboard = Some(kr_store::TrackLeaderboard {
            track_id: "village_R01".into(),
            speed_type: 3,
            top_records: (1..=10u32)
                .map(|rank| kr_store::TrackLeaderboardEntry {
                    rank,
                    run_id: rank as i64 * 10,
                    username: format!("RACER_{rank:02}"),
                    best_time_ms: 124_000 + rank * 1_450,
                    kart_id: 23,
                    kart_folder: if rank == 1 {
                        "cottonE2".into()
                    } else if rank % 2 == 0 {
                        "plasmaPXT".into()
                    } else {
                        "practice0".into()
                    },
                    char_name: "dao".into(),
                    has_ghost: rank != 9,
                    updated_at: 1_765_000_000 + rank as i64 * 86_400,
                })
                .collect(),
            personal_best: Some(kr_store::PlayerTrackBest {
                track_id: "village_R01".into(),
                speed_type: 3,
                best_time_ms: 128_950,
                kart_id: 23,
                kart_folder: "cottonE2".into(),
                char_name: "dao".into(),
                run_id: 40,
                has_ghost: true,
            }),
            recent_runs: Vec::new(),
        });
        session.ensure_menu_preview(&gpu);
        let ta_out = save_dir.join("kr_ui_time_attack_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &ta_out);
        assert!(ta_out.exists());
        session.menu.screen = MenuScreen::Lobby;

        // 2) Waiting Room screen (`stage_gameReady` layout) with host + peer + 1 AI bot
        session.menu.apply_room_snapshot(RoomSnapshot {
            room_code: "KR4F92".into(),
            room_name: "城镇漂移交流房".into(),
            has_password: true,
            you_slot: 0,
            owner_slot: 0,
            phase: NetRoomPhase::Lobby,
            race_id: 0,
            server_now_ms: 0,
            server_race_start_ms: 0,
            server_now_us: 0,
            server_race_start_us: 0,
            finish_countdown_end_us: 0,
            sync_hz: 60,
            winner_slot: None,
            settings: RoomSettings {
                track_id: "village_R01".into(),
                mode: "speed".into(),
                speed_type: 3,
                ai_count: 1,
            },
            members: vec![
                RoomMember {
                    slot: 0,
                    name: "PlayerOne".into(),
                    rp: 0,
                    license_level: 4,
                    team: 0,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                    ready: true,
                    loaded: false,
                    is_owner: true,
                    finished: false,
                    finish_time_ms: None,
                    in_race: false,
                },
                RoomMember {
                    slot: 1,
                    name: "BazziRival".into(),
                    rp: 3_500,
                    license_level: 4,
                    team: 1,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                    ready: true,
                    loaded: false,
                    is_owner: false,
                    finished: false,
                    finish_time_ms: None,
                    in_race: false,
                },
            ],
            notice: None,
        });
        session.ensure_menu_preview(&gpu);
        let room_out = save_dir.join("kr_ui_room_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &room_out);
        assert!(room_out.exists());

        // 2a) Owner Room Settings modal (`EditRoom`) over Waiting Room
        session.menu.open_edit_room_modal();
        let edit_modal_out = save_dir.join("kr_ui_modal_edit_room_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &edit_modal_out);
        assert!(edit_modal_out.exists());
        session.menu.modal = RoomModal::None;

        // 2b) Waiting Room with live speech bubbles + authentic f21.1s hand-wave animation!
        session.menu.chat_focused = true;
        session.menu.chat_input = "Ready to drift?".into();
        session.menu.push_chat_bubble(0, "Hello everyone! Ready to race?".into());
        session.menu.push_chat_bubble(1, "Let's go!! ^^".into());
        for _ in 0..16 {
            session.step_menu_preview_animations(&gpu, 40);
        }
        let room_chat_out = save_dir.join("kr_ui_room_chat_wave_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &room_chat_out);
        assert!(room_chat_out.exists());

        // 2c) Cohesive Start Countdown (`3`, `GO!`), Finish Countdown (`7`), Finish Banner, & MP Esc Menu
        session.menu.open = false;
        session.menu.lucci = 0;
        session.world.config.skip_countdown = false;
        session.world.sync_countdown_to_server_remaining_us(2_880_000);
        session.step_frame(16, InputState::default(), &gpu);
        session.world.sync_countdown_to_server_remaining_us(2_880_000);
        let cd3_out = save_dir.join("kr_countdown_3_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &cd3_out);
        assert!(cd3_out.exists());

        session.world.sync_countdown_to_server_remaining_us(-120_000);
        let go_out = save_dir.join("kr_countdown_go_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &go_out);
        assert!(go_out.exists());

        session.world.now_ms = session.world.now_ms.saturating_add(45_000);
        session.world.server_finish_countdown_ms = Some(6_850);
        let fin_cd_out = save_dir.join("kr_finish_countdown_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &fin_cd_out);
        assert!(fin_cd_out.exists());

        session.world.server_finish_countdown_ms = None;
        session.world.phase = kr_game::RacePhase::FinishHold;
        session.world.player_finished = true;
        session.world.player_finish_ms = Some(84_320);
        let fin_banner_out = save_dir.join("kr_finish_banner_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &fin_banner_out);
        assert!(fin_banner_out.exists());

        session.world.phase = kr_game::RacePhase::Racing;
        session.world.player_finished = false;
        session.menu.race_pause_open = true;
        session.menu.race_pause_is_mp = true;
        let mp_esc_out = save_dir.join("kr_mp_esc_menu_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &mp_esc_out);
        assert!(mp_esc_out.exists());

        session.menu.race_pause_open = false;
        session.menu.race_pause_is_mp = false;
        session.menu.open = true;
        session.menu.chat_bubbles.clear();
        session.menu.chat_focused = false;
        session.menu.chat_input.clear();

        // 3) Track Picker modal (3x3 grid of tracks)
        session.menu.modal = RoomModal::TrackPicker;
        session.ensure_menu_preview(&gpu);
        let track_out = save_dir.join("kr_ui_track_picker_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &track_out);
        assert!(track_out.exists());

        // 4) Kart Picker modal (Garage 3x3 grid)
        session.menu.modal = RoomModal::KartPicker;
        session.ensure_menu_preview(&gpu);
        let kart_out = save_dir.join("kr_ui_kart_picker_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &kart_out);
        assert!(kart_out.exists());

        // 5) Character Picker modal (4x2 character portrait grid)
        session.menu.modal = RoomModal::CharPicker;
        session.ensure_menu_preview(&gpu);
        let char_out = save_dir.join("kr_ui_char_picker_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &char_out);
        assert!(char_out.exists());

        // 6) Speed Channel Picker modal (unlicensed rider -> Rookie active, L2 & L1 locked)
        session.menu.room_snapshot = None;
        session.menu.speed_type = kr_net::room::SPEED_CHANNEL_ROOKIE;
        session.menu.modal = RoomModal::ChannelPicker;
        session.ensure_menu_preview(&gpu);
        let chan_out = save_dir.join("kr_ui_channel_picker_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &chan_out);
        assert!(chan_out.exists());
    }

    #[test]
    fn renders_forest_r02_and_factory_r01_without_stripes_or_missing_road() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();
        let opts = kr_render::renderer::RenderOptions::default();

        // 1. forest_R02 ("森林发夹"): ShadowCollection & F_light must render in the transparent pass
        //    and all rendered framebuffer pixels must remain opaque (alpha=255) without black stripes.
        {
            let tb = vfs.read("KartRider/track/forest_R02/track.1s").unwrap();
            let tobj = kr_rho::parse_reobject(&tb).unwrap();
            let mut compiled = kr_render::scene::compile_scene(&tobj, glam::Mat4::IDENTITY);
            let course = kr_game::course::CourseGraph::from_track(&tobj, 2).unwrap();
            let raw_transparent_batches = compiled
                .batches
                .iter()
                .filter(|b| b.material.alpha_blend)
                .count();
            assert!(
                raw_transparent_batches >= 167,
                "forest_R02 ShadowCollection + F_light batches should stay in transparent pass (got {raw_transparent_batches})"
            );
            let raw_transparent_indices: usize = compiled
                .batches
                .iter()
                .filter(|b| b.material.alpha_blend)
                .map(|b| b.indices.len())
                .sum();
            compiled.merge_static_batches();
            let merged_transparent_indices: usize = compiled
                .batches
                .iter()
                .filter(|b| b.material.alpha_blend)
                .map(|b| b.indices.len())
                .sum();
            assert_eq!(
                merged_transparent_indices, raw_transparent_indices,
                "spatial transparent batch merge must preserve 100% of transparent triangles"
            );
            let gpu_scene = gpu.upload_scenes(&vfs, &[(&compiled, None, None, Vec::new())]);
            assert!(
                !gpu_scene.groups[0].transparent.is_empty()
                    && gpu_scene.groups[0].transparent.len() < raw_transparent_batches,
                "forest_R02 transparent pass should be spatially merged (got {} from {})",
                gpu_scene.groups[0].transparent.len(),
                raw_transparent_batches
            );

            let s0 = &course.sections[course.start_section];
            let s1 = &course.sections[(course.start_section + 1) % course.sections.len()];
            let p0 = s0.portal_tris.first().map(|t| t[0]).unwrap_or(glam::Vec3::ZERO);
            let p1 = s1.portal_tris.first().map(|t| t[0]).unwrap_or(p0 + glam::Vec3::X);
            let fwd = (p1 - p0).with_z(0.0).normalize_or(glam::Vec3::X);
            let cam = kr_render::camera::Camera {
                eye: p0 - fwd * 8.0 + glam::Vec3::Z * 4.5,
                target: p0 + fwd * 25.0 + glam::Vec3::Z * 1.5,
                up: glam::Vec3::Z,
                fovy_rad: 52.0f32.to_radians(),
                aspect: 4.0 / 3.0,
                near: 0.2,
                far: 2000.0,
            };
            let rgba = gpu.capture_rgba(&gpu_scene, &cam, &opts, 640, 480);
            let transparent_hole_px = rgba.chunks_exact(4).filter(|p| p[3] != 255).count();
            let pitch_black_px = rgba.chunks_exact(4).filter(|p| p[0] < 8 && p[1] < 8 && p[2] < 8).count();
            assert_eq!(transparent_hole_px, 0, "forest_R02 framebuffer must stay alpha=255 everywhere");
            assert!(
                pitch_black_px * 100 < rgba.len() / 4,
                "forest_R02 had unexpected black pixels: {pitch_black_px}"
            );
            let out = kr_rho::default_test_output_dir().join("verify_forest_R02.png");
            let _ = std::fs::create_dir_all(out.parent().unwrap());
            gpu.capture_png(&gpu_scene, &cam, &opts, 960, 720, &out);
        }

        // 2. factory_R01 ("未完成第五区"): ToMovableObject("mo_road01") must sit at its world road gap
        //    (x ~ 310..474, y ~ 898..929, z ~ 92..97) rather than double-transforming to (700..870, 1810..1850).
        {
            let tb = vfs.read("KartRider/track/factory_R01/track.1s").unwrap();
            let tobj = kr_rho::parse_reobject(&tb).unwrap();
            let mut compiled = kr_render::scene::compile_scene(&tobj, glam::Mat4::IDENTITY);
            let bridge_deck_in_gap = compiled.batches.iter().any(|b| {
                b.material.texture_name.as_deref() == Some("fac_road07")
                    && b.vertices.iter().any(|v| {
                        v.pos[0] >= 310.0 && v.pos[0] <= 475.0 && v.pos[1] >= 895.0 && v.pos[1] <= 935.0
                            && v.pos[2] >= 90.0 && v.pos[2] <= 98.0
                    })
            });
            assert!(
                bridge_deck_in_gap,
                "factory_R01 mo_road01 fac_road07 deck must sit across the [310..475, 895..935] bridge gap"
            );
            compiled.merge_static_batches();
            let gpu_scene = gpu.upload_scenes(&vfs, &[(&compiled, None, None, Vec::new())]);
            let cam = kr_render::camera::Camera {
                eye: glam::Vec3::new(470.0, 914.0, 99.0),
                target: glam::Vec3::new(310.0, 914.0, 93.0),
                up: glam::Vec3::Z,
                fovy_rad: 52.0f32.to_radians(),
                aspect: 4.0 / 3.0,
                near: 0.2,
                far: 2000.0,
            };
            let rgba = gpu.capture_rgba(&gpu_scene, &cam, &opts, 640, 480);
            assert!(rgba.chunks_exact(4).all(|p| p[3] == 255));
            let out = kr_rho::default_test_output_dir().join("verify_factory_R01.png");
            let _ = std::fs::create_dir_all(out.parent().unwrap());
            gpu.capture_png(&gpu_scene, &cam, &opts, 960, 720, &out);
        }
    }

    #[test]
    fn solo_esc_popup_renders_and_gates_multiplayer() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();
        let cfg = RaceConfig {
            track_id: "china_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 0,
            skip_countdown: true,
            ..Default::default()
        };
        let mut session =
            KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
                .expect("boot china_R01 solo");
        assert!(session.is_single_player_race());

        session.step_frame(16, InputState::default(), &gpu);
        let t_before = session.world.elapsed_race_ms();
        session.menu.race_pause_open = true;
        session.step_frame(40, InputState::default(), &gpu);
        assert_eq!(
            session.world.elapsed_race_ms(), t_before,
            "1P race timer should pause while Esc MENU popup is open"
        );

        let out = kr_rho::default_test_output_dir().join("verify_race_esc_popup.png");
        let _ = std::fs::create_dir_all(out.parent().unwrap());
        session.capture_png(&gpu, 1440, 1080, &out);
        assert!(out.exists());

        // Multiplayer race (remote_racers non-empty) must NOT count as single-player.
        let mut mp_cfg = session.world.config.clone();
        mp_cfg.remote_racers.push(kr_game::RemoteKartConfig {
            slot: 1,
            name: "PEER".into(),
            team: kr_game::TeamId::Blue,
            kart_id: 114,
            kart_folder: "cotton7".into(),
            char_name: "bazzi".into(),
        });
        session
            .reload_race(&gpu, mp_cfg, CLASSIC_ASPECT)
            .expect("reload mp");
        assert!(!session.is_single_player_race());
    }

    #[test]
    fn lobby_room_uses_multi_bgm_while_village_and_other_tracks_use_theme_bgm() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();
        let cfg = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 0,
            skip_countdown: true,
            ..Default::default()
        };
        let mut session =
            KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
                .expect("boot village_R01");
        // Active race on village_R01 uses the dedicated Village theme soundtrack.
        assert_eq!(
            session.active_bgm_path(),
            Some("sound/bgm/village/village_01.ogg")
        );

        // Opening Lobby / Waiting Room switches to classic KartRider lobby BGM (`main/multi.ogg`).
        session.menu.open = true;
        session.sync_bgm_for_stage();
        assert_eq!(
            session.active_bgm_path(),
            Some("sound/bgm/main/multi.ogg")
        );

        // Starting a race on a second Village track (`village_R02`) uses `village_02.ogg`,
        // distinct from the Lobby/Room BGM!
        session.menu.open = false;
        let cfg_v2 = RaceConfig {
            track_id: "village_R02".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 0,
            skip_countdown: true,
            ..Default::default()
        };
        session
            .reload_race(&gpu, cfg_v2, CLASSIC_ASPECT)
            .expect("reload village_R02");
        assert_eq!(
            session.active_bgm_path(),
            Some("sound/bgm/village/village_02.ogg")
        );

        // Returning to Waiting Room switches seamlessly back to Lobby/Room BGM (`main/multi.ogg`).
        session.menu.open = true;
        session.step_frame(16, InputState::default(), &gpu);
        assert_eq!(
            session.active_bgm_path(),
            Some("sound/bgm/main/multi.ogg")
        );
    }

    #[test]
    fn render_hud_n2o_and_latency_bars_all_tiers() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();
        let cfg = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 0,
            skip_countdown: true,
            local_slot: 0,
            player_name: "DaoPro".into(),
            remote_racers: vec![
                kr_game::RemoteKartConfig {
                    slot: 1,
                    name: "Bazzi".into(),
                    team: kr_game::TeamId::Blue,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                },
                kr_game::RemoteKartConfig {
                    slot: 2,
                    name: "Dizni".into(),
                    team: kr_game::TeamId::Red,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dizni".into(),
                },
                kr_game::RemoteKartConfig {
                    slot: 3,
                    name: "Marid".into(),
                    team: kr_game::TeamId::Blue,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "marid".into(),
                },
                kr_game::RemoteKartConfig {
                    slot: 4,
                    name: "Uni".into(),
                    team: kr_game::TeamId::Red,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "uni".into(),
                },
                kr_game::RemoteKartConfig {
                    slot: 5,
                    name: "EthiDrop".into(),
                    team: kr_game::TeamId::Blue,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "ethi".into(),
                },
            ],
            ..Default::default()
        };
        let mut session =
            KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
                .expect("boot village_R01");
        session.menu.open = false;
        session.world.player.n2o_stock = 2;
        session.world.local_ping_ms = 18;
        // Tier showcase across the 5 remote racers: 2 green, 3 yellow, 4 orange, 5 red, disconnected X!
        let specs: [(u8, u16, bool); 5] = [
            (1, 72, false),
            (2, 130, false),
            (0, 195, false),
            (1, 320, false),
            (2, 40, true),
        ];
        for (r, &(n2o, ping, dropped)) in session.world.remote_karts.iter_mut().zip(specs.iter()) {
            r.n2o_charges = n2o;
            r.ping_ms = ping;
            r.disconnected = dropped;
        }
        session.step_frame(16, InputState::default(), &gpu);
        // Re-assert showcase values after step_frame in case untouched remotes had not rx'd yet.
        for (r, &(n2o, ping, dropped)) in session.world.remote_karts.iter_mut().zip(specs.iter()) {
            r.n2o_charges = n2o;
            r.ping_ms = ping;
            r.disconnected = dropped;
        }
        let out = kr_rho::default_test_output_dir().join("kr_hud_n2o_latency_1080p.png");
        let _ = std::fs::create_dir_all(out.parent().unwrap());
        session.capture_png(&gpu, 1440, 1080, &out);
        assert!(out.exists(), "HUD N2O + latency bar verification PNG must be written");
    }

    #[test]
    fn award_podium_renders_authentic_solo_and_team_pedestals_with_winning_karts_and_scoreboard() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("mount data"));
        let gpu = KrGpu::new_headless();
        let scratch = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&scratch);

        // 1) Solo SpeedIndi -> Finish -> 3D Award Pedestal (`award_indi.1s` 1/2/3 + top 3 karts + full scoreboard)
        let solo_cfg = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            kart_folder: Some("cotton7".into()),
            ai_count: 3,
            skip_countdown: true,
            local_slot: 0,
            player_name: "DaoChamp".into(),
            char_name: "dao".into(),
            ..Default::default()
        };
        let mut session =
            KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, solo_cfg, CLASSIC_ASPECT, false)
                .expect("boot solo");
        session.menu.open = false;
        session.world.phase = kr_game::RacePhase::Finished;
        session.world.player_finished = true;
        session.world.player_finish_ms = Some(78_420);
        session.world.ai_karts[0].finished = true;
        session.world.ai_karts[0].finish_time_ms = Some(79_150);
        session.world.ai_karts[1].finished = true;
        session.world.ai_karts[1].finish_time_ms = Some(80_880);
        session.world.ai_karts[2].finished = false;
        session.world.ai_karts[2].finish_time_ms = None;
        session.world.step(16, kr_physics::KartInput::default(), false, false);

        session.enter_award_podium(&gpu, false);
        assert!(session.is_award_podium_open());
        let solo_podium = session.award_podium.as_ref().expect("solo podium");
        assert_eq!(solo_podium.mounted_racers.len(), 3, "Solo podium must mount Top 3 karts");
        assert_eq!(solo_podium.entries.len(), 4, "Scoreboard must list all 4 racers including RETIRE");
        // Verify authentic in-track placement directly on the Start/Finish straightaway (not floating 180m in the sky!)
        assert!(
            solo_podium.origin.distance(session.world.start_pose.pos) < 5.0,
            "Award pedestal must be placed directly on the actual track Start/Finish road (got {:?} vs start {:?})",
            solo_podium.origin,
            session.world.start_pose.pos
        );
        // Capture unobstructed FinalCameraman showcase before the translucent results slide in (`t = 0.56s`)
        for _ in 0..35 {
            session.step_frame(16, InputState::default(), &gpu);
        }
        let solo_showcase_png = scratch.join("kr_award_podium_solo_showcase_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &solo_showcase_png);
        assert!(solo_showcase_png.exists());
        // Advance until FinalCameraman reaches 11m and translucent `aw_05@zz.png` results finish sliding in (`t = 2.08s`)
        for _ in 0..95 {
            session.step_frame(16, InputState::default(), &gpu);
        }
        let solo_png = scratch.join("kr_award_podium_solo_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &solo_png);
        assert!(solo_png.exists());

        // 2) Team SpeedTeam -> In-Race Blue Team N2O HUD + Team Award Pedestal (`award_team.1s` `冠军`)
        let team_cfg = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedTeam,
            speed_type: 3,
            kart_id: 114,
            kart_folder: Some("cotton7".into()),
            player_team: kr_game::TeamId::Red,
            ai_count: 3,
            skip_countdown: true,
            local_slot: 0,
            player_name: "RedLeader".into(),
            char_name: "dao".into(),
            ..Default::default()
        };
        session
            .reload_race(&gpu, team_cfg, CLASSIC_ASPECT)
            .expect("reload team");
        session.menu.open = false;
        session.world.player.push_n2o_bottle(kr_physics::N2oSlotKind::Team);
        session.world.player.push_n2o_bottle(kr_physics::N2oSlotKind::Normal);
        session.world.team_booster_gauge[0] = 0.72;
        session.world.player.drift_gauge = session.world.player.spec.drift_max_gauge * 0.55;
        session.step_frame(16, InputState::default(), &gpu);
        let team_hud_png = scratch.join("kr_speed_team_hud_1080p.png");
        session.capture_png(&gpu, 1440, 1080, &team_hud_png);
        assert!(team_hud_png.exists());

        // Red Team sweeps 1st & 2nd -> Perfect Victory on `award_team.1s` pedestal!
        session.world.phase = kr_game::RacePhase::Finished;
        session.world.player_finished = true;
        session.world.player_finish_ms = Some(76_210);
        let red_ai = session
            .world
            .ai_karts
            .iter()
            .position(|a| a.team == kr_game::TeamId::Red)
            .unwrap();
        session.world.ai_karts[red_ai].finished = true;
        session.world.ai_karts[red_ai].finish_time_ms = Some(77_050);
        let mut t = 78_900u32;
        for ai in &mut session.world.ai_karts {
            if ai.team == kr_game::TeamId::Blue {
                ai.finished = true;
                ai.finish_time_ms = Some(t);
                t += 1_200;
            }
        }
        session.world.step(16, kr_physics::KartInput::default(), false, false);
        session.enter_award_podium(&gpu, false);
        let team_podium = session.award_podium.as_ref().expect("team podium");
        assert!(team_podium.is_team_mode);
        assert!(team_podium.perfect_victory);
        assert_eq!(team_podium.mounted_racers.len(), 2, "Winning Red team has 2 karts on pedestal");
        for _ in 0..130 {
            session.step_frame(16, InputState::default(), &gpu);
        }
        let team_png = scratch.join("kr_award_podium_team_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &team_png);
        assert!(team_png.exists());

        // 2b) Multi-theme in-track pedestal check (`ice_R01` & `desert_R01`) verifying compass heading,
        //     road grounding, sightline guard, and readability over snow & sunlit sand!
        for (track_id, out_name) in [
            ("ice_R01", "kr_award_podium_ice_1080p.png"),
            ("desert_R01", "kr_award_podium_desert_1080p.png"),
        ] {
            let tcfg = RaceConfig {
                track_id: track_id.into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                kart_folder: Some("cotton7".into()),
                ai_count: 7,
                skip_countdown: true,
                local_slot: 0,
                player_name: "DaoChamp".into(),
                char_name: "dao".into(),
                ..Default::default()
            };
            session
                .reload_race(&gpu, tcfg, CLASSIC_ASPECT)
                .expect("reload theme track");
            session.menu.open = false;
            session.world.phase = kr_game::RacePhase::Finished;
            session.world.player_finished = true;
            session.world.player_finish_ms = Some(81_240);
            for (idx, ai) in session.world.ai_karts.iter_mut().enumerate() {
                if idx < 5 {
                    ai.finished = true;
                    ai.finish_time_ms = Some(82_100 + idx as u32 * 940);
                } else {
                    ai.finished = false;
                    ai.finish_time_ms = None;
                }
            }
            session.world.step(16, kr_physics::KartInput::default(), false, false);
            session.enter_award_podium(&gpu, false);
            let p = session.award_podium.as_ref().expect("theme podium");
            assert!(
                p.origin.distance(session.world.start_pose.pos) < 5.0,
                "{track_id}: pedestal must sit on the track road"
            );
            for _ in 0..130 {
                session.step_frame(16, InputState::default(), &gpu);
            }
            let out_png = scratch.join(out_name);
            session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &out_png);
            assert!(out_png.exists());
        }

        // 3) Exit podium cleanly back to Team Room UI!
        session.exit_award_podium_to_room(&gpu);
        assert!(!session.is_award_podium_open());
        assert!(session.menu.open);
        session.menu.set_mode_str("speedteam");
        session.menu.ai_count = 3;
        session.menu.ai_slots = [true, true, true, false, false, false, false];
        let room_png = scratch.join("kr_ui_room_team_1080p.png");
        session.capture_png(&gpu, 1440, 1080, &room_png);
        assert!(room_png.exists());
    }

    #[test]
    fn renders_cradle_kart_heart_spray_booster_1080p() {
        use super::stage_flow::{BoosterStyle, booster_style_for};

        assert_eq!(booster_style_for("lovelove1", &[]), BoosterStyle::HeartSpray);
        assert_eq!(booster_style_for("lovelove10", &[]), BoosterStyle::HeartSpray);
        assert_eq!(booster_style_for("heart", &[]), BoosterStyle::HeartSpray);
        assert_eq!(
            booster_style_for("default", &["lovelove1".to_string()]),
            BoosterStyle::HeartSpray
        );
        assert_eq!(booster_style_for("cotton6", &[]), BoosterStyle::Standard);
        assert_eq!(booster_style_for("zero5", &[]), BoosterStyle::ZeroZ7);

        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();
        let save_dir = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&save_dir);

        // 1) 摇篮车 SR (`couple2`, id=264, `BoosterType="heart"`) spraying glossy 3D pink hearts on N2O!
        let mut cfg = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 2,
            kart_id: 264,
            kart_folder: Some("couple2".into()),
            ai_count: 0,
            skip_countdown: true,
            char_name: "dizni".into(),
            ..Default::default()
        };
        let mut session =
            KartRiderSession::boot(&gpu, vfs.clone(), data_dir.parent(), cfg.clone(), CLASSIC_ASPECT, false)
                .expect("couple2 session");
        session.menu.open = false;
        assert_eq!(session.player_booster_style(), Some(BoosterStyle::HeartSpray));

        let gas = InputState {
            throttle: true,
            ..Default::default()
        };
        for _ in 0..45 {
            session.step_frame(16, gas, &gpu);
        }
        session.world.player.trigger_boost(3000, kr_physics::BoostKind::Normal);
        for _ in 0..32 {
            session.step_frame(16, gas, &gpu);
        }
        assert!(
            session.active_heart_particle_count() >= 12,
            "couple2 N2O should spray a lush heart plume, got {}",
            session.active_heart_particle_count()
        );
        let couple2_png = save_dir.join("kr_couple2_heart_boost_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &couple2_png);
        assert!(couple2_png.exists());

        // 2) 摇篮车 PRO (`couple1`, id=263, `BoosterType="lovelove1"`, `EngineSound="lovelove1"`)!
        cfg.kart_id = 263;
        cfg.kart_folder = Some("couple1".into());
        session.reload_race(&gpu, cfg.clone(), CLASSIC_ASPECT).expect("reload couple1");
        assert_eq!(session.player_booster_style(), Some(BoosterStyle::HeartSpray));
        assert_eq!(session.world.engine_sound_family, "lovelove1");
        for _ in 0..40 {
            session.step_frame(16, gas, &gpu);
        }
        session.world.player.trigger_boost(3000, kr_physics::BoostKind::Normal);
        for _ in 0..32 {
            session.step_frame(16, gas, &gpu);
        }
        assert!(
            session.active_heart_particle_count() >= 12,
            "couple1 N2O should spray hearts, got {}",
            session.active_heart_particle_count()
        );
        let couple1_png = save_dir.join("kr_couple1_heart_boost_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &couple1_png);
        assert!(couple1_png.exists());

        // 3) 摇篮车 Z7 (`loveme_z7`, id=367) on Team Boost (`BoostKind::Team`) spraying blue hearts!
        cfg.kart_id = 367;
        cfg.kart_folder = Some("loveme_z7".into());
        session.reload_race(&gpu, cfg.clone(), CLASSIC_ASPECT).expect("reload loveme_z7");
        assert_eq!(session.player_booster_style(), Some(BoosterStyle::HeartSpray));
        for _ in 0..40 {
            session.step_frame(16, gas, &gpu);
        }
        session.world.player.trigger_boost(3500, kr_physics::BoostKind::Team);
        for _ in 0..32 {
            session.step_frame(16, gas, &gpu);
        }
        assert!(
            session.active_heart_particle_count() >= 12,
            "loveme_z7 Team N2O should spray blue hearts, got {}",
            session.active_heart_particle_count()
        );
        let loveme_png = save_dir.join("kr_loveme_z7_team_heart_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &loveme_png);
        assert!(loveme_png.exists());

        // 4) Standard flame kart (`cotton7`) stays `BoosterStyle::Standard` with zero heart particles!
        cfg.kart_id = 114;
        cfg.kart_folder = Some("cotton7".into());
        session.reload_race(&gpu, cfg, CLASSIC_ASPECT).expect("reload cotton7");
        assert_eq!(session.player_booster_style(), Some(BoosterStyle::Standard));
        for _ in 0..25 {
            session.step_frame(16, gas, &gpu);
        }
        session.world.player.trigger_boost(3000, kr_physics::BoostKind::Normal);
        for _ in 0..25 {
            session.step_frame(16, gas, &gpu);
        }
        assert_eq!(session.active_heart_particle_count(), 0);
    }

    #[test]
    fn renders_all_five_hd_speedometers_and_z7_zero5_booster_1080p() {
        use super::overlay_builder::TachometerKind;
        use super::stage_flow::{BoosterStyle, booster_style_for};

        assert_eq!(TachometerKind::from_bml_name(""), TachometerKind::Classic);
        assert_eq!(TachometerKind::from_bml_name("cotton"), TachometerKind::Cotton);
        assert_eq!(TachometerKind::from_bml_name("bike"), TachometerKind::Bike);
        assert_eq!(TachometerKind::from_bml_name("pylon"), TachometerKind::Pylon);
        assert_eq!(TachometerKind::from_bml_name("angel"), TachometerKind::Angel);
        assert_eq!(booster_style_for("zero5", &[]), BoosterStyle::ZeroZ7);

        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();
        let save_dir = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&save_dir);

        let gas = InputState {
            throttle: true,
            ..Default::default()
        };

        // 1) Classic EN (`cotton7`, `LAPS/TIME/BEST` + `LUCCI` + `km/h`)
        super::ui_i18n::set_hud_lang("en");
        let mut cfg = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 2,
            kart_id: 114,
            kart_folder: Some("cotton7".into()),
            ai_count: 0,
            skip_countdown: true,
            char_name: "dao".into(),
            ..Default::default()
        };
        let mut session =
            KartRiderSession::boot(&gpu, vfs.clone(), data_dir.parent(), cfg.clone(), CLASSIC_ASPECT, false)
                .expect("classic EN session");
        session.menu.open = false;
        session.menu.lucci = 128_500;
        assert_eq!(session.player_tachometer_kind(), TachometerKind::Classic);
        assert_eq!(session.player_booster_style(), Some(BoosterStyle::Standard));
        for _ in 0..75 {
            session.step_frame(16, gas, &gpu);
        }
        let classic_en = save_dir.join("kr_tacho_classic_en_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &classic_en);
        assert!(classic_en.exists());

        // 2) Classic CN (`cotton7`, `圈数/时间/最佳` + `金币` + `km/h`, boosting)
        super::ui_i18n::set_hud_lang("zh-CN");
        session.world.player.trigger_boost(3000, kr_physics::BoostKind::Normal);
        for _ in 0..25 {
            session.step_frame(16, gas, &gpu);
        }
        let classic_cn = save_dir.join("kr_tacho_classic_cn_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &classic_cn);
        assert!(classic_cn.exists());

        // 3) `Cotton` (`cotton6_b` Cotton SR Aurora — emerald cowl + neon green speed + blazing N2O C-arc)
        cfg.kart_folder = Some("cotton6_b".into());
        session.reload_race(&gpu, cfg.clone(), CLASSIC_ASPECT).expect("reload cotton6_b");
        assert_eq!(session.player_tachometer_kind(), TachometerKind::Cotton);
        for _ in 0..55 {
            session.step_frame(16, gas, &gpu);
        }
        session.world.player.trigger_boost(3000, kr_physics::BoostKind::Normal);
        for _ in 0..24 {
            session.step_frame(16, gas, &gpu);
        }
        let cotton_png = save_dir.join("kr_tacho_cotton_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &cotton_png);
        assert!(cotton_png.exists());

        // 4) `Bike` (`bike1` — bolted black motorcycle cluster + electric cyan digits + 65% N2O C-arc)
        super::ui_i18n::set_hud_lang("en");
        cfg.kart_folder = Some("bike1".into());
        session.reload_race(&gpu, cfg.clone(), CLASSIC_ASPECT).expect("reload bike1");
        assert_eq!(session.player_tachometer_kind(), TachometerKind::Bike);
        for _ in 0..70 {
            session.step_frame(16, gas, &gpu);
        }
        session.world.player.drift_gauge = 0.68;
        session.step_frame(16, gas, &gpu);
        let bike_png = save_dir.join("kr_tacho_bike_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &bike_png);
        assert!(bike_png.exists());

        // 5) `Pylon` + Z7 `zero5` Normal N2O (`lodi6_Z7ventus` — chrome flame cluster + Z7 supersonic plasma jets!)
        super::ui_i18n::set_hud_lang("zh-CN");
        cfg.kart_folder = Some("lodi6_Z7ventus".into());
        session.reload_race(&gpu, cfg.clone(), CLASSIC_ASPECT).expect("reload lodi6_Z7ventus");
        assert_eq!(session.player_tachometer_kind(), TachometerKind::Pylon);
        assert_eq!(session.player_booster_style(), Some(BoosterStyle::ZeroZ7));
        for _ in 0..50 {
            session.step_frame(16, gas, &gpu);
        }
        session.world.player.trigger_boost(3000, kr_physics::BoostKind::Normal);
        for _ in 0..22 {
            session.step_frame(16, gas, &gpu);
        }
        let pylon_z7_png = save_dir.join("kr_tacho_pylon_z7_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &pylon_z7_png);
        assert!(pylon_z7_png.exists());

        // 6) `Angel` (`whiteAngel` — rose-gold checkered cluster + hot-pink digits with heart-0 + heart spray!)
        cfg.kart_folder = Some("whiteAngel".into());
        session.reload_race(&gpu, cfg.clone(), CLASSIC_ASPECT).expect("reload whiteAngel");
        assert_eq!(session.player_tachometer_kind(), TachometerKind::Angel);
        assert_eq!(session.player_booster_style(), Some(BoosterStyle::HeartSpray));
        for _ in 0..50 {
            session.step_frame(16, gas, &gpu);
        }
        session.world.player.trigger_boost(3000, kr_physics::BoostKind::Normal);
        for _ in 0..22 {
            session.step_frame(16, gas, &gpu);
        }
        let angel_png = save_dir.join("kr_tacho_angel_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &angel_png);
        assert!(angel_png.exists());

        // 7) Z7 `zero5` Team N2O (`Brutus_Z7` — electric cyan-blue supersonic plasma lances + blue nova ring!)
        cfg.kart_folder = Some("Brutus_Z7".into());
        session.reload_race(&gpu, cfg, CLASSIC_ASPECT).expect("reload Brutus_Z7");
        assert_eq!(session.player_tachometer_kind(), TachometerKind::Classic);
        assert_eq!(session.player_booster_style(), Some(BoosterStyle::ZeroZ7));
        for _ in 0..50 {
            session.step_frame(16, gas, &gpu);
        }
        session.world.player.trigger_boost(3500, kr_physics::BoostKind::Team);
        for _ in 0..22 {
            session.step_frame(16, gas, &gpu);
        }
        let z7_team_png = save_dir.join("kr_z7_zero5_team_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &z7_team_png);
        assert!(z7_team_png.exists());

        // Restore default CN HUD language
        super::ui_i18n::set_hud_lang("zh-CN");
    }

    #[test]
    fn renders_dnf_retire_banner_and_podium_1080p() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("open VFS"));
        let gpu = KrGpu::new_headless();
        let save_dir = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&save_dir);

        let cfg = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            kart_folder: Some("cotton7".into()),
            char_name: "dao".into(),
            player_name: "TestPlayer".into(),
            ai_count: 3,
            laps_override: None,
            skip_countdown: true,
            ..Default::default()
        };
        let mut session =
            KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
                .expect("boot village_R01 DNF retire test");

        let gas = InputState {
            throttle: true,
            ..Default::default()
        };
        for _ in 0..35 {
            session.step_frame(20, gas, &gpu);
        }

        // Simulate 1st-place AI finishing while the local player & 2 other AIs never cross the line,
        // and the 10-second finish countdown expires (`finish_deadline_ms` reached -> `RacePhase::Finished`).
        let ai_fin_ms = session.world.elapsed_race_ms().saturating_sub(10_000);
        session.world.ai_karts[0].finished = true;
        session.world.ai_karts[0].finish_time_ms = Some(ai_fin_ms);
        // Set player as Rank #2 (which previously falsely qualified for `win_slots = 2` -> "PODIUM FINISH!").
        session.world.player_finished = false;
        session.world.player_finish_ms = None;
        session.world.finish_deadline_ms = Some(session.world.now_ms);
        session.step_frame(20, InputState::default(), &gpu);
        // Force order [AI0, Player, AI1, AI2] so player is Rank #2 yet DNF!
        session.world.racers_order = vec![1, 0, 2, 3];

        assert_eq!(session.world.phase, kr_game::RacePhase::Finished);
        assert!(!session.world.player_finished, "player did not cross finish line");
        assert!(
            !session.world.player_won_finish(),
            "retired solo player MUST NOT count as winner even at Rank #2 of 4"
        );
        let frozen_t = session.world.player_race_time_ms();

        // Advance ~1800 ms so SurroundCameraman frames Dao slumping beneath the crimson "RETIRE!" banner!
        for _ in 0..90 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        assert_eq!(
            session.world.player_race_time_ms(),
            frozen_t,
            "HUD TIME must remain frozen at finish deadline on RETIRE"
        );
        let banner_png = save_dir.join("kr_dnf_retire_banner_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &banner_png);
        assert!(banner_png.exists());

        // Enter Award Podium: title must read "RETIRE", scoreboard shows "RETIRE",
        // and ONLY the 1 AI who actually finished is mounted on the solo podium!
        session.enter_award_podium(&gpu, false);
        let podium = session.award_podium.as_ref().expect("dnf award podium");
        assert!(!podium.player_finished);
        assert!(!podium.player_won);
        assert_eq!(
            podium.mounted_racers.len(),
            1,
            "only racers who crossed the finish line should stand on solo victory pedestal"
        );
        assert!(
            podium.mounted_racers.iter().all(|(idx, _, _, _)| *idx != 0),
            "retired player must not be mounted on solo pedestal"
        );
        for _ in 0..45 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        let podium_png = save_dir.join("kr_dnf_retire_podium_1080p.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &podium_png);
        assert!(podium_png.exists());
    }

    #[test]
    fn renders_1080p_license_missile_crosshair_and_lucci_coins() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();
        let catalog = kr_game::LicenseCatalog::load(&vfs);
        let out_dir = std::path::Path::new(
            "/Users/t/.gemini/antigravity/brain/63c7195d-3e67-4fd8-9f5a-ff6ae8715c6c/scratch",
        );
        let _ = std::fs::create_dir_all(out_dir);

        // 1) 0x04 Novice Missile Practice (`village_C005`): hold Ctrl aimed at native `target2.1s`
        //    -> verifies authentic rotating RED `crosshairc.png` + target model + Practice Kart!
        let ex04 = catalog.get("0x04").expect("0x04");
        let m04 = ex04.to_mission_config();
        let cfg04 = RaceConfig {
            track_id: m04.track_id.clone(),
            mode: GameMode::ItemIndi,
            speed_type: m04.speed_type,
            kart_id: 0,
            kart_folder: m04.fixed_kart_folder.clone(),
            laps_override: Some(m04.laps),
            skip_countdown: true,
            mission: Some(m04),
            ..Default::default()
        };
        let mut session =
            KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg04, CLASSIC_ASPECT, false)
                .expect("boot 0x04");
        assert!(session.ui_tex.crosshair_a.is_some());
        assert!(session.ui_tex.crosshair_b.is_some());
        assert!(session.ui_tex.crosshair_c.is_some());
        assert!(session.target_dummy_groups.first().is_some_and(|x| x.is_some()));

        // Point player kart directly at target0 (~32m ahead) using authentic `spawn_at` so `quat` & camera align!
        let tpos = session.world.ai_karts[0].pos;
        let to_t = (tpos - session.world.player.pos).normalize();
        let fwd_t = glam::Vec3::new(to_t.x, to_t.y, 0.0).normalize_or(glam::Vec3::Y);
        let right_t = fwd_t.cross(glam::Vec3::Z).normalize_or(glam::Vec3::X);
        let pose04 = kr_physics::StartPose {
            name: "aim04".into(),
            pos: tpos - fwd_t * 32.0 + glam::Vec3::Z * 0.5,
            rot: glam::Mat3::from_cols(-right_t, -fwd_t, glam::Vec3::Z),
            right: right_t,
            forward: fwd_t,
            up: glam::Vec3::Z,
        };
        session.world.player.spawn_at(&pose04, Some(&session.world.track));
        // Let DriveCameraman settle behind the kart first, then verify crosshair rotates strictly
        // in-place (local pivot == [w*0.5, h*0.5], zero orbiting) and sticks dead-on Lodumani!
        let mut hold_ctrl = InputState::default();
        hold_ctrl.set_item_bit(2, true);
        for _ in 0..80 {
            session.step_frame(20, hold_ctrl, &gpu);
            hold_ctrl.clear_events();
        }
        assert_eq!(
            session.world.player_aim.map(|a| a.lock_state),
            Some(2),
            "expected RED OnTarget crosshair lock in 0x04 render capture"
        );
        let ch_png = out_dir.join("verify_license_04_crosshair_lock.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &ch_png);
        assert!(ch_png.exists());

        let ch_c_id = session.ui_tex.crosshair_c.expect("crosshair_c").id;
        let find_ch = |sess: &KartRiderSession| {
            sess.build_overlay_quads(RENDER_WIDTH as f32, RENDER_HEIGHT as f32)
                .into_iter()
                .find(|q| q.tex == ch_c_id)
                .expect("expected active red crosshair quad")
        };
        let project_target = |sess: &KartRiderSession| -> (f32, f32) {
            let ai = &sess.world.ai_karts[0];
            let lift = sess
                .target_dummy_groups
                .first()
                .and_then(|x| x.map(|(_, l)| l))
                .unwrap_or(0.0);
            let pt = (ai.pos + glam::Vec3::Z * lift)
                + ai.rot.y_axis * 2.0
                + ai.rot.z_axis * 1.5;
            let vp = sess.camera.view_proj(sess.render_opts.left_handed_world);
            let clip = vp * glam::Vec4::new(pt.x, pt.y, pt.z, 1.0);
            let ndc = clip.truncate() / clip.w;
            (
                (ndc.x * 0.5 + 0.5) * RENDER_WIDTH as f32,
                (0.5 - ndc.y * 0.5) * RENDER_HEIGHT as f32,
            )
        };
        let q_t0 = find_ch(&session);
        assert!(
            (q_t0.pivot[0] - q_t0.w * 0.5).abs() < 0.05
                && (q_t0.pivot[1] - q_t0.h * 0.5).abs() < 0.05,
            "crosshair pivot must be local center [w/2, h/2], got {:?} for {}x{}",
            q_t0.pivot,
            q_t0.w,
            q_t0.h
        );
        let c0 = (q_t0.x + q_t0.w * 0.5, q_t0.y + q_t0.h * 0.5);
        let p0 = project_target(&session);
        assert!(
            (c0.0 - p0.0).abs() < 0.5 && (c0.1 - p0.1).abs() < 0.5,
            "t0 crosshair must stick dead-on projected 3D target: ch={c0:?} vs proj={p0:?}"
        );
        // Advance 1800 ms (~90 degrees rotation): crosshair MUST remain glued to projected 3D target!
        for _ in 0..90 {
            session.step_frame(20, hold_ctrl, &gpu);
        }
        let q_t1 = find_ch(&session);
        let c1 = (q_t1.x + q_t1.w * 0.5, q_t1.y + q_t1.h * 0.5);
        let p1 = project_target(&session);
        assert!(
            (c1.0 - p1.0).abs() < 0.5 && (c1.1 - p1.1).abs() < 0.5,
            "t1 crosshair must stick dead-on projected 3D target after 90 deg spin: ch={c1:?} vs proj={p1:?}"
        );
        assert!(
            (q_t1.angle_rad - q_t0.angle_rad).abs() > 0.5,
            "crosshair must spin continuously while aiming"
        );

        // Angle player 8 degrees right so Lodumani sits on the LEFT side of the viewport (still OnTarget d<0.5):
        // red crosshair MUST follow Lodumani left instead of staying frozen at screen center!
        let yaw_off = -8.0f32.to_radians();
        let fwd_off = (glam::Mat3::from_rotation_z(yaw_off) * fwd_t).normalize();
        let right_off = fwd_off.cross(glam::Vec3::Z).normalize_or(glam::Vec3::X);
        let pose_off = kr_physics::StartPose {
            name: "aim04_off".into(),
            pos: tpos - fwd_t * 32.0 + glam::Vec3::Z * 0.5,
            rot: glam::Mat3::from_cols(-right_off, -fwd_off, glam::Vec3::Z),
            right: right_off,
            forward: fwd_off,
            up: glam::Vec3::Z,
        };
        session.world.player.spawn_at(&pose_off, Some(&session.world.track));
        for _ in 0..80 {
            session.step_frame(20, hold_ctrl, &gpu);
        }
        assert_eq!(session.world.player_aim.map(|a| a.lock_state), Some(2));
        let q_off = find_ch(&session);
        let c_off = (q_off.x + q_off.w * 0.5, q_off.y + q_off.h * 0.5);
        let p_off = project_target(&session);
        assert!(
            (c_off.0 - p_off.0).abs() < 0.5 && (c_off.1 - p_off.1).abs() < 0.5,
            "off-center crosshair must stick dead-on projected target: ch={c_off:?} vs proj={p_off:?}"
        );
        assert!(
            c_off.0 < (RENDER_WIDTH as f32) * 0.45,
            "red crosshair must track off-center target to the left of screen center, got x={:.1}",
            c_off.0
        );
        let off_png = out_dir.join("verify_license_04_crosshair_offcenter.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &off_png);

        // Re-center and release Ctrl -> verify corkscrewing 3D missile flight & native 3D explosion!
        session.world.player.spawn_at(&pose04, Some(&session.world.track));
        for _ in 0..80 {
            session.step_frame(20, hold_ctrl, &gpu);
        }
        let mut rel_ctrl = InputState::default();
        rel_ctrl.set_item_bit(2, false);
        session.step_frame(20, rel_ctrl, &gpu);
        rel_ctrl.clear_events();
        assert_eq!(session.world.active_missiles.len(), 1);
        for _ in 0..34 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        let fly_png = out_dir.join("verify_license_04_missile_flight.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &fly_png);
        assert!(fly_png.exists());
        // Advance past impact (1500 ms total flight): capture at ~140 ms (flash + ring + comic BOOM!)
        // AND at ~380 ms (expanding `ro-boom-1` fireball) while camera stays facing the explosion!
        for _ in 0..46 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        assert!(
            session.world.ai_karts[0].target_hit_done,
            "target0 should be knocked out by rocket impact"
        );
        let boom_png = out_dir.join("verify_license_04_missile_explosion.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &boom_png);
        assert!(boom_png.exists());
        for _ in 0..16 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        let boom2_png = out_dir.join("verify_license_04_missile_explosion_fireball.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &boom2_png);
        assert!(boom2_png.exists());

        // 2) 0x05 Novice Final Loop (`village_C101`): verifies 50 spinning golden 3D `ToLucci`
        //    coins (`item/lucci/item00.1s`) lined up along the loop + `COINS` HUD counter!
        let ex05 = catalog.get("0x05").expect("0x05");
        let m05 = ex05.to_mission_config();
        let cfg05 = RaceConfig {
            track_id: m05.track_id.clone(),
            mode: GameMode::TimeAttack,
            speed_type: m05.speed_type,
            kart_id: 0,
            kart_folder: m05.fixed_kart_folder.clone(),
            laps_override: Some(m05.laps),
            skip_countdown: true,
            mission: Some(m05),
            ..Default::default()
        };
        session
            .reload_race(&gpu, cfg05, CLASSIC_ASPECT)
            .expect("reload 0x05 village_C101");
        assert_eq!(session.world.luccis.len(), 50);
        assert_eq!(session.lucci_groups.len(), 50);
        let mut drive = InputState::default();
        drive.set_throttle_bit(1, true);
        for _ in 0..45 {
            session.step_frame(20, drive, &gpu);
            drive.clear_events();
        }
        let coins_png = out_dir.join("verify_license_05_lucci_coins.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &coins_png);
        assert!(coins_png.exists());
    }

    #[test]
    fn renders_kart_picker_owned_and_locked_pages_cleanly() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();
        let cfg = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 0,
            skip_countdown: true,
            ..Default::default()
        };
        let mut session =
            KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
                .expect("boot");
        session.menu.open = true;
        session.menu.screen = crate::menu_ui::MenuScreen::Room;
        let prof = kr_store::PlayerProfile {
            id: 42,
            username: "PopKartPro".into(),
            has_password: false,
            lucci: 5500, // Enough to afford mid-tier karts (gold BUY) while higher-tier show muted BUY
            rp: 1200,
            license_level: 4,
            license_exams_cleared: 0,
            story_steps_cleared: 0,
            equipped_kart_id: 114,
            equipped_kart_folder: "cotton7".into(),
            equipped_char: "dao".into(),
            owned_karts: vec![114, 150, 293, 353], // 4 owned -> slots 0..3 bright, slots 4..8 locked!
            owned_chars: vec!["dao".into()],
            unlock_all: false,
            records: Vec::new(),
        };
        session.menu.apply_profile(prof);
        session.menu.modal = crate::menu_ui::RoomModal::KartPicker;
        session.menu.kart_page = 0;
        session.ensure_menu_preview(&gpu);

        let out_dir = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&out_dir);
        let p1 = out_dir.join("kr_kart_picker_p1_owned.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &p1);
        assert!(p1.exists());

        // Page 2: unowned locked karts sorted by engine generation (C1 -> E2 -> G3 -> ...)
        session.menu.kart_page = 1;
        session.menu.status_error = Some("未拥有 · 点击购买解锁".into());
        session.ensure_menu_preview(&gpu);
        let p2 = out_dir.join("kr_kart_picker_p2_locked.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &p2);
        assert!(p2.exists());

        // Z7 Engine Generation filter tab (owned Z7 first in color, unowned Z7 in grayscale)
        session.menu.kart_gen_filter = Some(7);
        session.menu.kart_page = 0;
        session.menu.status_error = None;
        session.ensure_menu_preview(&gpu);
        let p3 = out_dir.join("kr_kart_picker_z7_tab.png");
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &p3);
        assert!(p3.exists());
    }

    #[test]
    #[ignore]
    fn verify_license_0x11_waterbomb_3stage_animations_1080p() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let catalog = kr_game::LicenseCatalog::load(&vfs);
        let ex11 = catalog.get("0x11").expect("0x11");
        let m11 = ex11.to_mission_config();
        let cfg11 = RaceConfig {
            track_id: m11.track_id.clone(),
            mode: GameMode::ItemIndi,
            speed_type: m11.speed_type,
            kart_id: 0,
            kart_folder: m11.fixed_kart_folder.clone(),
            laps_override: Some(m11.laps),
            skip_countdown: true,
            mission: Some(m11),
            ..Default::default()
        };
        let gpu = KrGpu::new_headless();
        let mut session =
            KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg11, CLASSIC_ASPECT, false)
                .expect("boot 0x11");
        let out_dir = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&out_dir);

        let target_pos = session.world.ai_karts[0].pos;
        let mut drive = InputState::default();
        drive.set_throttle_bit(1, true);
        let step_centered = |sess: &mut KartRiderSession, drv: &mut InputState, g: &KrGpu| {
            let lat_err = target_pos.y - sess.world.player.pos.y;
            let cmd = lat_err * 0.08 - sess.world.player.forward.y * 2.5;
            drv.set_right_bit(1, cmd > 0.04);
            drv.set_left_bit(1, cmd < -0.04);
            sess.step_frame(20, *drv, g);
            drv.clear_events();
        };
        let mut cast_done = false;
        for _ in 0..260 {
            let dist = (target_pos - session.world.player.pos).dot(session.world.player.forward);
            if !cast_done && dist <= 203.0 {
                drive.set_item_bit(2, true);
                step_centered(&mut session, &mut drive, &gpu);
                drive.set_item_bit(2, false);
                cast_done = true;
                break;
            }
            step_centered(&mut session, &mut drive, &gpu);
        }
        assert!(cast_done, "must reach CTRL zone on village_C108");
        assert_eq!(session.world.hazards.len(), 1);

        // 1) Stage 1a — Launch (+120 ms): blue water orb launching straight up off player hood!
        for _ in 0..6 {
            step_centered(&mut session, &mut drive, &gpu);
        }
        let p_launch = out_dir.join("verify_license_11_wb_01_launch.png");
        session.capture_png(&gpu, 1920, 1080, &p_launch);

        // 2) Stage 1b — Skyfall (+880 ms): falling water orb & ground shadow over Captain Lodumani!
        for _ in 0..38 {
            step_centered(&mut session, &mut drive, &gpu);
        }
        let p_fall = out_dir.join("verify_license_11_wb_02_skyfall.png");
        session.capture_png(&gpu, 1920, 1080, &p_fall);

        // 3) Stage 2 + 3 — Water Dome + 5x Floating Water Balloon around Captain Lodumani (+1560 ms)!
        //    Matches official guide slide `assets/campaign_hd/challenge_img/11/02.jpg`!
        for _ in 0..34 {
            step_centered(&mut session, &mut drive, &gpu);
        }
        assert!(session.world.ai_karts[0].target_hit_done);
        let p_dome = out_dir.join("verify_license_11_wb_03_dome_and_balloon.png");
        session.capture_png(&gpu, 1920, 1080, &p_dome);

        // 4) Coast/brake briefly to frame the 5x floating balloon + pop droplets right in front of camera!
        drive.set_throttle_bit(1, false);
        drive.set_brake_bit(1, true);
        for _ in 0..40 {
            step_centered(&mut session, &mut drive, &gpu);
        }
        let p_close = out_dir.join("verify_license_11_wb_04_balloon_closeup.png");
        session.capture_png(&gpu, 1920, 1080, &p_close);

        // 5) Balloon pop droplets (+2880 ms = 1880 ms into Affect)!
        for _ in 0..26 {
            step_centered(&mut session, &mut drive, &gpu);
        }
        let p_pop = out_dir.join("verify_license_11_wb_05_balloon_pop.png");
        session.capture_png(&gpu, 1920, 1080, &p_pop);
    }

    #[test]
    fn renders_1080p_item_mode_3d_fx_and_hud_audit() {
        use kr_game::{ItemKind, TeamId};

        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        // Verify 100% CJK glyph atlas coverage for every Item Mode HUD string!
        let hud_zh_strings = [
            "CTRL 使用 · ALT 换位",
            "方向键驾驶 | SHIFT 漂移 | CTRL/SPACE 道具 | ALT/TAB 换位 | R 复位 | ESC 菜单",
            "快速按 ← → 挣脱！",
            "自爆水炸弹 2.5s",
            "大魔王来袭！",
            "大魔王 · 方向反转 4.2s",
            "飞碟来袭！",
            "飞碟减速 3.1s",
            "天使护体 3.8s",
            "护盾防御 1.8s",
            "磁铁加速 2.4s",
        ];
        for s in hud_zh_strings {
            for ch in s.chars() {
                if ch as u32 > 127 {
                    assert!(
                        crate::cjk_font::cjk_slot(ch).is_some(),
                        "Missing CJK glyph '{ch}' (U+{:04X}) in Item Mode HUD string {s:?}",
                        ch as u32
                    );
                }
            }
        }

        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();
        let out_dir = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&out_dir);

        // Boot ItemTeam on `castle_I01` (classic castle themed ItemCubes + 2v2 grid!)
        let cfg = RaceConfig {
            track_id: "castle_I01".into(),
            mode: GameMode::ItemTeam,
            speed_type: 2,
            kart_id: 114,
            player_team: TeamId::Red,
            ai_count: 3,
            skip_countdown: true,
            laps_override: Some(2),
            ..Default::default()
        };
        let mut session =
            KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
                .expect("boot castle_I01 ItemTeam");
        let mut drv = InputState::default();
        drv.set_throttle_bit(1, true);
        for _ in 0..35 {
            session.step_frame(20, drv, &gpu);
        }

        // Shot 1: Themed castle ItemCubes + Item Slots (`Rocket`, `Shield`) + Team Scoreboard + Teammate item icons!
        session.world.player_inventory.slots = [Some(ItemKind::Rocket), Some(ItemKind::Shield)];
        if let Some(mate) = session.world.ai_karts.iter_mut().find(|a| a.team == TeamId::Red) {
            mate.inventory.slots = [Some(ItemKind::Emp), Some(ItemKind::Angel)];
        }
        // Position player right before the first ItemCube row so cubes shine brightly ahead!
        if let Some(cube) = session.world.cubes.first().cloned() {
            let fwd = session.world.player.forward.normalize_or(glam::Vec3::Y);
            session.world.player.pos = cube.pos - fwd * 12.0;
        }
        session.step_frame(16, drv, &gpu);
        let p1 = out_dir.join("kr_item_audit_01_cubes_and_hud.png");
        session.capture_png(&gpu, 1920, 1080, &p1);
        assert!(p1.exists());

        // Shot 2: Active UFO hover + Devil overhead + Shield dome + Magnet beam + Status Pills!
        let now = session.world.now_ms;
        session.world.player_status.apply_ufo(now.saturating_sub(1700), 1500, 4500);
        session.world.player_status.apply_devil(now.saturating_sub(1300), 1000, 5000);
        session.world.player_status.apply_shield(now, 2500);
        // Place AI 0 right ahead and attach Magnet beam + WaterFly in flight!
        let fwd = session.world.player.forward.normalize_or(glam::Vec3::Y);
        let right = fwd.cross(glam::Vec3::Z).normalize_or(glam::Vec3::X);
        session.world.ai_karts[0].pos = session.world.player.pos + fwd * 14.0 + right * 1.5;
        session.world.launch_magnet_pull(0, 1);
        session.world.launch_homing_missile(ItemKind::WaterFly, 0, 1, 2000);
        for _ in 0..18 {
            session.step_frame(20, drv, &gpu);
        }
        let p2 = out_dir.join("kr_item_audit_02_ufo_devil_shield_magnet_wf.png");
        session.capture_png(&gpu, 1920, 1080, &p2);
        assert!(p2.exists());

        // Shot 3: Trapped player in WaterBomb bubble + pulsing `← →` Escape Prompt + TimeBomb ticking fuse + Cloud + Banana!
        let now3 = session.world.now_ms;
        session.world.player_status = Default::default();
        session.world.player_status.apply_trapped(
            now3,
            3000,
            kr_game::TrappedKind::WaterBomb,
        );
        session.world.activate_item(0, ItemKind::TimeBomb);
        session.world.activate_item(0, ItemKind::Cloud);
        session.world.activate_item(0, ItemKind::Banana);
        // Put Cloud & Banana slightly ahead so we can see them cleanly too
        let p_pos = session.world.player.pos;
        let p_fwd = session.world.player.forward.normalize_or(glam::Vec3::Y);
        let p_right = p_fwd.cross(glam::Vec3::Z).normalize_or(glam::Vec3::X);
        for h in &mut session.world.hazards {
            match h.kind {
                kr_game::HazardKind::Cloud => h.pos = p_pos + p_fwd * 18.0,
                kr_game::HazardKind::Banana => h.pos = p_pos + p_fwd * 9.0 + p_right * 2.4,
                _ => {}
            }
        }
        for _ in 0..12 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        let p3 = out_dir.join("kr_item_audit_03_trapped_breakout_cloud_tb_banana.png");
        session.capture_png(&gpu, 1920, 1080, &p3);
        assert!(p3.exists());

        // Shot 4: Angel wings + EMP lightning zap + Angel/Shield buff pills!
        let now4 = session.world.now_ms;
        session.world.player_status = Default::default();
        session.world.player_status.apply_angel(now4.saturating_sub(600), 500, 4000);
        session.world.player_status.apply_ufo(now4.saturating_sub(2000), 1500, 4500);
        session.world.player_status.clear_ufo_by_emp(now4);
        for _ in 0..8 {
            session.step_frame(20, drv, &gpu);
        }
        let p4 = out_dir.join("kr_item_audit_04_angel_and_emp_zap.png");
        session.capture_png(&gpu, 1920, 1080, &p4);
        assert!(p4.exists());
    }

    #[cfg(feature = "dev_debug_hooks")]
    #[test]
    fn renders_1080p_ice_r01_ski_lift_cutscene_and_village_r12_nanshan_tunnel() {
        use glam::{Vec2, Vec3};
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();
        let out_dir = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&out_dir);

        // ── PART A: `ice_R01` (冰山滑雪场) Ski-Lift Cutscene & `liftup` Respawn ──
        let ice_cfg = RaceConfig {
            track_id: "ice_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 1,
            skip_countdown: true,
            laps_override: Some(2),
            ..Default::default()
        };
        let mut ice =
            KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, ice_cfg, CLASSIC_ASPECT, false)
                .expect("boot ice_R01");
        assert!(ice.world.debug_teleport_before_warp(22.0, 160.0));
        ice.world.player_progress.lap = 1;
        ice.world.player_progress.lap_sector_mask = 0b111;

        let mut drv = InputState::default();
        drv.set_throttle_bit(1, true);
        let mut entered_warp = false;
        for _ in 0..120 {
            ice.step_frame(20, drv, &gpu);
            if ice.world.player_warp.is_active() {
                entered_warp = true;
                break;
            }
        }
        assert!(entered_warp, "ice_R01 must enter ski-lift warpnext");

        // Shot 1: Entering ski-lift (`t ~ 260 ms`, fade-out + letterbox + HUD hidden)
        while ice.world.player_warp.elapsed_ms < 260 {
            ice.step_frame(20, drv, &gpu);
        }
        let p_ice_1 = out_dir.join("kr_warp_01_ice_r01_fade_out_letterbox.png");
        ice.capture_png(&gpu, 1920, 1080, &p_ice_1);
        assert!(p_ice_1.exists());

        // Shot 2: Mid scenic `warpnextcamera_cam` ski-lift overlook (`t ~ 1500 ms`, full letterbox, HUD hidden)
        while ice.world.player_warp.elapsed_ms < 1500 {
            ice.step_frame(20, drv, &gpu);
        }
        assert!(ice.world.player_warp.use_cutscene_camera());
        let p_ice_2 = out_dir.join("kr_warp_02_ice_r01_cutscene_cam.png");
        ice.capture_png(&gpu, 1920, 1080, &p_ice_2);
        assert!(p_ice_2.exists());

        // Shot 3: Post-teleport on top of the mountain (`liftup`, `t >= 4500 ms`, chase cam snapped, HUD restored)
        for _ in 0..165 {
            ice.step_frame(20, drv, &gpu);
        }
        assert!(!ice.world.player_warp.is_active());
        assert_eq!(ice.world.respawn_count, 0);
        let p_ice_3 = out_dir.join("kr_warp_03_ice_r01_liftup_respawn.png");
        ice.capture_png(&gpu, 1920, 1080, &p_ice_3);
        assert!(p_ice_3.exists());

        // ── PART B: `village_R12` (城镇 南山) N2O Tunnel Shortcut ──
        if !kr_game::TrackCatalog::load(&vfs).has_track_assets(&vfs, "village_R12") {
            return;
        }
        let nanshan_cfg = RaceConfig {
            track_id: "village_R12".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 0,
            skip_countdown: true,
            laps_override: Some(2),
            ..Default::default()
        };
        let mut ns = KartRiderSession::boot(
            &gpu,
            Arc::clone(&vfs),
            None,
            nanshan_cfg,
            CLASSIC_ASPECT,
            false,
        )
        .expect("boot village_R12");
        let start_pos = Vec3::new(1015.0, 625.0, 73.2);
        let landing_deck = Vec3::new(888.0, 615.0, 71.3);
        let init_dir = (landing_deck - start_pos).normalize();
        ns.world.debug_teleport_player(start_pos, init_dir, 195.0, 2);
        ns.world.player_progress.section_id = 45;
        ns.world.player_progress.lap = 1;
        ns.world.player_progress.lap_sector_mask = 0b011;

        let waypoints = [
            Vec3::new(888.0, 615.0, 71.3),
            Vec3::new(848.0, 610.0, 72.4),
            Vec3::new(825.0, 606.0, 72.7),
            Vec3::new(785.0, 600.0, 73.3),
            Vec3::new(745.0, 595.0, 73.4),
            Vec3::new(700.0, 589.0, 73.2),
            Vec3::new(660.0, 580.0, 72.4),
            Vec3::new(620.0, 553.0, 66.6),
            Vec3::new(580.0, 526.0, 59.6),
            Vec3::new(540.0, 485.0, 51.4),
            Vec3::new(500.0, 466.0, 45.0),
            Vec3::new(460.0, 438.0, 42.0),
            Vec3::new(420.0, 422.0, 42.0),
            Vec3::new(375.0, 405.0, 41.0),
        ];
        let mut wp_idx = 0usize;
        let mut shot_approach = false;
        let mut shot_tunnel = false;
        let mut shot_descent = false;

        for step_i in 0..800 {
            let reach_r = if wp_idx >= 5 { 34.0 } else { 18.0 };
            while wp_idx + 1 < waypoints.len()
                && (ns.world.player.pos.truncate() - waypoints[wp_idx].truncate()).length() < reach_r
            {
                wp_idx += 1;
            }
            let target = waypoints[wp_idx];
            let to_t = (target.truncate() - ns.world.player.pos.truncate()).normalize_or_zero();
            let fwd2 = ns.world.player.forward.truncate().normalize_or_zero();
            let right2 = Vec2::new(fwd2.y, -fwd2.x);
            let steer = (to_t.dot(right2) * 3.0).clamp(-1.0, 1.0);
            let mut inp = InputState::default();
            let coast = wp_idx >= 6 && steer.abs() > 0.55 && ns.world.player.speed_kmh > 140.0;
            inp.set_throttle_bit(1, !coast);
            inp.set_left_bit(1, steer < -0.08);
            inp.set_right_bit(1, steer > 0.08);
            if step_i == 1 {
                inp.item_or_boost = true;
            }
            ns.step_frame(20, inp, &gpu);
            assert_eq!(
                ns.world.respawn_count, 0,
                "village_R12 N2O tunnel shortcut must NEVER false-respawn!"
            );

            if !shot_approach && ns.world.player.pos.x < 945.0 {
                shot_approach = true;
                let p = out_dir.join("kr_nanshan_01_n2o_tunnel_approach.png");
                ns.capture_png(&gpu, 1920, 1080, &p);
                assert!(p.exists());
            }
            if !shot_tunnel && ns.world.player.pos.x < 795.0 {
                shot_tunnel = true;
                let p = out_dir.join("kr_nanshan_02_inside_tunnel.png");
                ns.capture_png(&gpu, 1920, 1080, &p);
                assert!(p.exists());
            }
            if !shot_descent && ns.world.player.pos.x < 575.0 {
                shot_descent = true;
                let p = out_dir.join("kr_nanshan_03_shortcut_descent.png");
                ns.capture_png(&gpu, 1920, 1080, &p);
                assert!(p.exists());
            }
            if ns.world.player_progress.section_id >= 55 {
                let p = out_dir.join("kr_nanshan_04_rejoined_main_road.png");
                ns.capture_png(&gpu, 1920, 1080, &p);
                assert!(p.exists());
                break;
            }
        }
        assert!(shot_approach && shot_tunnel && shot_descent);
        assert!(
            ns.world.player_progress.section_id >= 55,
            "village_R12 shortcut must rejoin main road at sec >= 55 (got sec={} pos={:?})",
            ns.world.player_progress.section_id,
            ns.world.player.pos
        );
    }

    #[test]
    #[ignore]
    fn verify_obf53_random_team_n2o_and_bell_tower_1080p() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
        let gpu = KrGpu::new_headless();
        let out_dir = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&out_dir);

        // 0) Guardrail solidity regression audit across 6 iconic tracks (proves single-sided `<road>`
        //    normals after BackFace(3) flip keep real left & right guardrails 100% solid!).
        for tid in [
            "village_R01",
            "village_I01",
            "castle_I01",
            "ice_R01",
            "desert_R01",
            "china_R01",
        ] {
            let mut w = kr_game::RaceWorld::from_vfs(
                &vfs,
                RaceConfig {
                    track_id: tid.into(),
                    mode: GameMode::SpeedIndi,
                    speed_type: 2,
                    kart_id: 114,
                    ai_count: 0,
                    skip_countdown: true,
                    ..Default::default()
                },
            )
            .unwrap_or_else(|e| panic!("load {tid}: {e}"));
            for side in [-1.0f32, 1.0f32] {
                // Drive diagonally (`45°`) into the side guardrail at 120 km/h using exact `spawn_at` basis.
                let dir = (w.start_pose.forward + w.start_pose.right * side).normalize();
                let r = dir.cross(glam::Vec3::Z).normalize();
                let diag_pose = kr_physics::StartPose {
                    name: "diag".into(),
                    pos: w.start_pose.pos,
                    rot: glam::Mat3::from_cols(r, dir, glam::Vec3::Z),
                    right: r,
                    forward: dir,
                    up: glam::Vec3::Z,
                };
                w.player.spawn_at(&diag_pose, Some(&w.track));
                w.player.vel = dir * 34.0;
                let mut hit_wall = false;
                let gas = kr_physics::KartInput {
                    throttle: 1.0,
                    ..Default::default()
                };
                for _ in 0..120 {
                    w.step(20, gas, false, false);
                    if w.player.wall_impact_speed > 2.0 {
                        hit_wall = true;
                        break;
                    }
                }
                assert!(
                    hit_wall,
                    "guardrail on {tid} (side={side}) MUST remain solid after single-sided <road> fix! ended pos={:?}",
                    w.player.pos
                );
            }
        }

        // 1) Track Picker with Random Map (`随机赛道` / `ALL RANDOM` original card at Slot 0)
        //    + Waiting Room with `随机赛道` selected and strictly 4 modes (no 计时赛).
        let mut session = KartRiderSession::boot(
            &gpu,
            Arc::clone(&vfs),
            None,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::SpeedTeam,
                speed_type: 2,
                kart_id: 114,
                ai_count: 3,
                skip_countdown: true,
                ..Default::default()
            },
            CLASSIC_ASPECT,
            false,
        )
        .expect("boot SpeedTeam session");
        session.menu.open = true;
        session.menu.screen = crate::menu_ui::MenuScreen::Room;
        session.menu.set_mode_str("speedteam");
        session.menu.select_track_id(crate::menu_ui::RANDOM_TRACK_ID);
        session.menu.modal = crate::menu_ui::RoomModal::TrackPicker;
        session.ensure_menu_preview(&gpu);
        let p_picker = out_dir.join("verify_obf53_01_track_picker_random.png");
        session.capture_png(&gpu, 1920, 1080, &p_picker);
        assert!(p_picker.exists());

        session.menu.modal = crate::menu_ui::RoomModal::None;
        session.ensure_menu_preview(&gpu);
        let p_room = out_dir.join("verify_obf53_02_room_random_4modes.png");
        session.capture_png(&gpu, 1920, 1080, &p_room);
        assert!(p_room.exists());

        // 2) SpeedTeam HUD holding 1 Normal Red N2O + 1 Upgraded Blue Team N2O (`item14.png`):
        //    standard slot box (NO blue container coating!) + authentic blue N2O icon + blue team gauge!
        session.menu.open = false;
        session.world.player.n2o_stock = 2;
        session.world.player.n2o_slots = [
            kr_physics::N2oSlotKind::Team,
            kr_physics::N2oSlotKind::Normal,
            kr_physics::N2oSlotKind::Empty,
        ];
        session.world.player.drift_gauge = session.world.player.spec.drift_max_gauge * 0.65;
        let ti = session.world.config.player_team.index();
        session.world.team_booster_gauge[ti] = 0.72;
        let mut drive = InputState::default();
        drive.set_throttle_bit(1, true);
        for _ in 0..8 {
            session.step_frame(20, drive, &gpu);
        }
        let p_team_n2o = out_dir.join("verify_obf53_03_team_n2o_blue_icon.png");
        session.capture_png(&gpu, 1920, 1080, &p_team_n2o);
        assert!(p_team_n2o.exists());

        // 3) 城镇钟楼 (`village_I01`) 1st floor of the bell tower — enter & drive straight through!
        let mut bell = KartRiderSession::boot(
            &gpu,
            Arc::clone(&vfs),
            None,
            RaceConfig {
                track_id: "village_I01".into(),
                mode: GameMode::ItemIndi,
                speed_type: 0,
                kart_id: 114,
                ai_count: 0,
                skip_countdown: true,
                ..Default::default()
            },
            CLASSIC_ASPECT,
            false,
        )
        .expect("boot village_I01");
        let fwd = glam::Vec3::new(0.0, -1.0, 0.0);
        let right = fwd.cross(glam::Vec3::Z).normalize();
        let pose = kr_physics::StartPose {
            name: "bell_1f".into(),
            pos: glam::Vec3::new(285.5, 505.0, 14.32),
            rot: glam::Mat3::from_cols(right, fwd, glam::Vec3::Z),
            right,
            forward: fwd,
            up: glam::Vec3::Z,
        };
        bell.world.player.spawn_at(&pose, Some(&bell.world.track));
        bell.world.player.vel = fwd * 38.0;
        bell.world.camera_snap_requested = true;
        bell.step_frame(20, drive, &gpu);
        let p_bell_entry = out_dir.join("verify_obf53_04_bell_tower_1f_entry.png");
        bell.capture_png(&gpu, 1920, 1080, &p_bell_entry);
        assert!(p_bell_entry.exists());

        let mut shot_inside = false;
        let mut max_imp = 0.0f32;
        for _ in 0..80 {
            bell.step_frame(20, drive, &gpu);
            max_imp = max_imp.max(bell.world.player.wall_impact_speed);
            if !shot_inside && bell.world.player.pos.y < 489.0 {
                shot_inside = true;
                let p_bell_in = out_dir.join("verify_obf53_05_bell_tower_1f_inside.png");
                bell.capture_png(&gpu, 1920, 1080, &p_bell_in);
                assert!(p_bell_in.exists());
            }
            if bell.world.player.pos.y < 465.0 {
                break;
            }
        }
        assert!(shot_inside, "must pass inside 城镇钟楼 1F bell tower");
        assert!(
            bell.world.player.pos.y < 468.0 && max_imp < 1.0,
            "must exit 城镇钟楼 1F cleanly (pos={:?}, max_imp={:.2})",
            bell.world.player.pos,
            max_imp
        );
    }

    #[test]
    #[ignore]
    fn verify_native_login_screen_1080p() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(kr_rho::Vfs::open_data_dir(&data_dir).expect("open_data_dir"));
        let gpu = KrGpu::new_headless();
        let cfg = RaceConfig {
            track_id: "village_R01".to_string(),
            mode: GameMode::SpeedIndi,
            ai_count: 0,
            ..Default::default()
        };
        let mut session =
            KartRiderSession::boot(&gpu, vfs, data_dir.parent(), cfg, CLASSIC_ASPECT, false)
                .expect("boot");
        session.menu.open = true;
        session.menu.lang = "zh-CN".to_string();
        session.menu.screen = crate::menu_ui::MenuScreen::Login;
        session.menu.login_server_label = "play.popkart.top".to_string();
        session.menu.login_username = "皮蛋车手".to_string();
        session.menu.login_password = "secret".to_string();
        let out_dir = kr_rho::default_test_output_dir();
        let out_path = out_dir.join("verify_native_login_1080p.png");
        session.capture_png(&gpu, 1920, 1080, &out_path);
        assert!(out_path.exists());
    }

    #[test]
    fn renders_motorcycle_ghost_pb_and_wr_1080p() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(kr_rho::Vfs::open_data_dir(&data_dir).expect("open_data_dir"));
        let gpu = KrGpu::new_headless();
        let out_dir = kr_rho::default_test_output_dir();

        // Boot Time Attack on `village_R01` first to read exact track start pose & orientation.
        let mut session = KartRiderSession::boot(
            &gpu,
            Arc::clone(&vfs),
            data_dir.parent(),
            RaceConfig {
                track_id: "village_R01".to_string(),
                mode: GameMode::TimeAttack,
                speed_type: 2,
                kart_id: 114,
                kart_folder: Some("cotton7".to_string()),
                ai_count: 0,
                skip_countdown: true,
                ..Default::default()
            },
            CLASSIC_ASPECT,
            false,
        )
        .expect("boot time attack");

        let p0 = session.world.player.pos;
        let fwd0 = session.world.player.forward;
        let right0 = session.world.player.rot.x_axis;
        let rot0 = glam::Quat::from_mat3(&session.world.player.rot);

        // Place each motorcycle ghost ~5.0m ahead and ~1.9m to the right (completely unobstructed
        // by the player kart!) while boosting, across both PB (cyan, tint.a=0.48 < alpha_ref 127/255)
        // and WR (gold, tint.a=0.50) modes!
        let cases: [(&str, bool, &str); 3] = [
            ("bike3", false, "verify_ghost_pb_bike3_1080p.png"),
            ("bike24", false, "verify_ghost_pb_bike24_1080p.png"),
            ("bike25", true, "verify_ghost_wr_bike25_1080p.png"),
        ];
        for (bike_folder, is_wr, fname) in cases {
            let mut samples = Vec::new();
            for step in 0..=20u32 {
                let t_ms = step * 50;
                let pos = p0 + fwd0 * (4.8 + step as f32 * 0.08) + right0 * 1.9;
                samples.push(kr_store::GhostSample {
                    t_ms,
                    pos: pos.to_array(),
                    quat: rot0.to_array(),
                    speed_kmh: 210.0,
                    steer: 0.0,
                    flags: kr_store::GHOST_FLAG_BOOSTING
                        | kr_store::GHOST_FLAG_TRANSFORMED
                        | kr_store::GHOST_FLAG_GROUNDED,
                    lap: 1,
                    ..Default::default()
                });
            }
            let gt = kr_store::GhostTrack {
                track_id: "village_R01".to_string(),
                speed_type: 2,
                kart_id: 0,
                kart_folder: bike_folder.to_string(),
                char_name: "dao".to_string(),
                rider_name: format!("GHOST_{bike_folder}"),
                finish_time_ms: 95_000,
                samples,
            };
            session
                .reload_race(
                    &gpu,
                    RaceConfig {
                        track_id: "village_R01".to_string(),
                        mode: GameMode::TimeAttack,
                        speed_type: 2,
                        kart_id: 114,
                        kart_folder: Some("cotton7".to_string()),
                        ai_count: 0,
                        skip_countdown: true,
                        ghost_track: Some(gt),
                        ghost_is_server_record: is_wr,
                        ..Default::default()
                    },
                    CLASSIC_ASPECT,
                )
                .expect("reload with motorcycle ghost");
            assert!(session.ghost_rig.is_some(), "{bike_folder}: ghost_rig must be built");
            for _ in 0..8 {
                session.step_frame(20, InputState::default(), &gpu);
            }
            let path = out_dir.join(fname);
            session.capture_png(&gpu, 1440, 1080, &path);
            assert!(path.exists(), "missing rendered ghost screenshot {fname}");
        }
    }

    #[test]
    fn renders_exact_original_minimap_1080p() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(kr_rho::Vfs::open_data_dir(&data_dir).expect("open_data_dir"));
        let gpu = KrGpu::new_headless();
        let out_dir = kr_rho::default_test_output_dir();

        // 1) `village_R01` at start grid (exact scene as live `PopKart Client` reference!):
        //    3D tilted follow minimap (`FOV=90°`, `camDist=96`, `tilt=1.0`, `192×192` square).
        let mut session = KartRiderSession::boot(
            &gpu,
            Arc::clone(&vfs),
            data_dir.parent(),
            RaceConfig {
                track_id: "village_R01".to_string(),
                mode: GameMode::TimeAttack,
                speed_type: 2,
                kart_id: 114,
                kart_folder: Some("cotton7".to_string()),
                ai_count: 0,
                skip_countdown: true,
                ..Default::default()
            },
            CLASSIC_ASPECT,
            false,
        )
        .expect("boot village_R01");

        for _ in 0..4 {
            session.step_frame(16, InputState::default(), &gpu);
        }

        // Verify exact minimap geometry in emitted overlay quads (`1440x1080` = `1.8x` 800x600):
        // Expected `stage_window.bml` rect `[576, 209, 768, 401]` -> `[1036.8, 376.2, 345.6, 345.6]`.
        let quads = session.build_overlay_quads(1440.0, 1080.0);
        let mm_tex_id = session.ui_tex.minimap.expect("village_R01 minimap tex").id;
        let mm_quads: Vec<_> = quads.iter().filter(|q| q.tex == mm_tex_id).collect();
        assert!(
            !mm_quads.is_empty() && mm_quads.len() <= 4,
            "3D minimap track plane should clip to 1..4 perspective quads, got {}",
            mm_quads.len()
        );
        // Check every vertex of clipped minimap plane stays strictly within `[1036.8..1382.4, 376.2..721.8]`.
        for mq in &mm_quads {
            let (pts, _) = mq.custom_quad.expect("minimap must use custom_quad");
            let ws = mq.custom_w.expect("minimap must use hardware perspective clip.w");
            for (k, [sx, sy]) in pts.iter().enumerate() {
                assert!(ws[k] >= 1.0 && ws[k] <= 800.1, "clip w out of [near, far]: {}", ws[k]);
                assert!(
                    *sx >= 1035.5 && *sx <= 1383.5 && *sy >= 375.0 && *sy <= 723.0,
                    "minimap vertex ({sx:.1}, {sy:.1}) escaped exact 192x192 square"
                );
            }
        }

        // Check `"me"` blue triangle bbox at `1440x1080` (`1.8x`):
        // Live original `PopKart Client` at `2x` (`1600x1200`) measured `74x52` -> at `1.8x` = `~67x47`,
        // centered around `(1209.6, 549.0)`!
        let me_quad = quads
            .iter()
            .find(|q| {
                q.tex == session.ui_tex.white.id
                    && q.custom_quad.is_some()
                    && (q.color[0] - 0.075).abs() < 0.02
                    && (q.color[2] - 0.859).abs() < 0.02
            })
            .expect("player blue 'me' triangle quad");
        let (me_pts, _) = me_quad.custom_quad.unwrap();
        let min_x = me_pts.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
        let max_x = me_pts.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
        let min_y = me_pts.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        let max_y = me_pts.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
        let me_w = max_x - min_x;
        let me_h = max_y - min_y;
        assert!(
            (me_w - 68.0).abs() < 4.0 && (me_h - 47.0).abs() < 4.0,
            "'me' triangle size ({me_w:.1}x{me_h:.1}) should match original 68x47 at 1440x1080"
        );
        let me_cx = 0.5 * (min_x + max_x);
        let me_cy = 0.5 * (min_y + max_y);
        assert!(
            (me_cx - 1209.6).abs() < 4.0 && (me_cy - 549.0).abs() < 4.0,
            "'me' triangle center ({me_cx:.1},{me_cy:.1}) should sit at minimap center (1209.6,549.0)"
        );

        let p_3d = out_dir.join("verify_minimap_village_r01_3d_1080p.png");
        session.capture_png(&gpu, 1440, 1080, &p_3d);
        assert!(p_3d.exists());

        // 2) `C` key toggle -> Top-Down Whole-Track mode (`0x74b940`):
        session.toggle_minimap_mode();
        assert!(session.minimap_whole_map());
        let p_whole = out_dir.join("verify_minimap_village_r01_whole_1080p.png");
        session.capture_png(&gpu, 1440, 1080, &p_whole);
        assert!(p_whole.exists());
        session.toggle_minimap_mode();
        assert!(!session.minimap_whole_map());

        // 3) SpeedTeam with 8 racers driven forward so Red & Blue `"other"` dots + `"me"` triangle appear!
        session
            .reload_race(
                &gpu,
                RaceConfig {
                    track_id: "village_R01".to_string(),
                    mode: GameMode::SpeedTeam,
                    speed_type: 2,
                    kart_id: 114,
                    kart_folder: Some("cotton7".to_string()),
                    ai_count: 7,
                    skip_countdown: true,
                    ..Default::default()
                },
                CLASSIC_ASPECT,
            )
            .expect("reload speedTeam");
        let mut inp = InputState::default();
        inp.set_throttle_bit(1, true);
        for _ in 0..90 {
            session.step_frame(16, inp, &gpu);
        }
        let p_team = out_dir.join("verify_minimap_speedteam_1080p.png");
        session.capture_png(&gpu, 1440, 1080, &p_team);
        assert!(p_team.exists());

        // 4) Second track (`ice_R01`, different `ToMinimap` scale `0.1603`) to verify multi-track parity!
        session
            .reload_race(
                &gpu,
                RaceConfig {
                    track_id: "ice_R01".to_string(),
                    mode: GameMode::SpeedIndi,
                    speed_type: 2,
                    kart_id: 114,
                    kart_folder: Some("cotton7".to_string()),
                    ai_count: 3,
                    skip_countdown: true,
                    ..Default::default()
                },
                CLASSIC_ASPECT,
            )
            .expect("reload ice_R01");
        for _ in 0..60 {
            session.step_frame(16, inp, &gpu);
        }
        let p_ice = out_dir.join("verify_minimap_ice_r01_1080p.png");
        session.capture_png(&gpu, 1440, 1080, &p_ice);
        assert!(p_ice.exists());
    }

    /// Original KartRider rear-view mirror: opens only while another racer is close behind the
    /// player (3 kart lengths behind, 1.5 kart widths wide) and closes again once they are not.
    #[cfg(feature = "dev_debug_hooks")]
    #[test]
    fn rear_view_mirror_opens_with_a_kart_close_behind_and_closes_again() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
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
        let mut session =
            KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
                .expect("boot village_C110");
        session.menu.open = false;
        for _ in 0..40 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        assert!(!session.rear_mirror_showing(), "mirror must be hidden with nobody behind");

        // Put the player 8 m ahead of the AI kart, same heading & speed: the AI is now "behind".
        let ai = session.world.ai_karts[0].clone();
        let f = glam::Vec3::new(ai.forward.x, ai.forward.y, 0.0).normalize_or(glam::Vec3::Y);
        session
            .world
            .debug_teleport_player(ai.pos + f * 8.0, f, ai.speed * 3.6, 0);
        for _ in 0..3 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        assert!(session.rear_mirror_showing(), "mirror must open with a kart 8 m behind");

        // Move the player far ahead (next sections): the AI is no longer close behind.
        let sec = session.world.ai_karts[0].progress.section_id;
        assert!(session.world.debug_teleport_to_section(sec + 3, 0.0, 180.0, 0));
        for _ in 0..3 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        // Short hold after leaving the window so the mirror doesn't blink.
        assert!(session.rear_mirror_showing(), "mirror holds briefly after the rider leaves");
        for _ in 0..60 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        assert!(!session.rear_mirror_showing(), "mirror must close once the kart is far behind");
    }

    /// The mirror must not pop at the starting grid (all karts squeezed together, has_left_start
    /// still false) — the original only opens it once racing has actually begun.
    #[cfg(feature = "dev_debug_hooks")]
    #[test]
    fn rear_view_mirror_stays_off_on_the_starting_grid() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("vfs"));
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
        let mut session =
            KartRiderSession::boot(&gpu, Arc::clone(&vfs), None, cfg, CLASSIC_ASPECT, false)
                .expect("boot village_C110");
        session.menu.open = false;
        for _ in 0..30 {
            session.step_frame(20, InputState::default(), &gpu);
        }
        assert!(!session.world.player_progress.has_left_start);
        assert!(
            !session.rear_mirror_showing(),
            "mirror must stay off on the starting grid"
        );
    }
}
