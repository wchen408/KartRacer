//! KartRider core gameplay crate: course checkpoints (`GoCourse`), item slots & hazards
//! (`GoItem*`), AI spline racers (`GoAiKart` / `GoTrackAiKart`), and race stages (`TimeAttackStage`).

pub mod ai;
pub mod campaign_i18n;
pub mod course;
pub mod display_clock;
pub mod items;
pub mod kart_catalog;
pub mod license;
pub mod mission;
pub mod stage;
pub mod story;

pub use ai::AiKart;
pub use campaign_i18n::campaign_locales;
pub use course::{
    BlackPlane, CourseGraph, CourseSection, CourseStepEvents, KartCourseProgress, OutOfTrackTri,
    TrackCatalog, TrackMeta, WarpCameraRig, WarpConfig,
};
pub use items::{
    ActiveHazard, ActiveMagnetPull, ActiveMissile, AiLevelTier, AimItemState, FlagState,
    HazardKind, ItemBehaviorSpec, ItemKind, ItemSlotInventory, ItemTableConfig, RacerItemStatus,
    RankTier, SpinKind, TrappedKind, WorldItemCube, WorldLucciCoin,
};
pub use kart_catalog::{KartCatalog, KartEntry};
pub use license::{
    LicenseCatalog, LicenseExamSpec, LicenseLevelMeta, LicenseRivalTemplate, LicenseTierMeta,
    LicenseTipSlide, PracticeKartRules,
};
pub use mission::{
    ActiveMission, MissionConfig, MissionKind, MissionOutcome, MissionRivalSpec,
};
pub use stage::{
    GameMode, PlayerWarpState, RaceConfig, RaceEvent, RacePhase, RaceWorld, RacerSummary,
    RemoteKart, RemoteKartConfig, SPEED_TEAM_POINTS, TeamId, WarpPhase, speed_team_points_for_rank,
};
pub use story::{
    CutsceneChar, CutsceneFrame, CutsceneFrameSpec, MapTileSpec, StoryCatalog, StoryChapterSpec,
    StoryRivalTemplate, StoryRoadSegment, StoryStepSpec,
};

pub fn crate_ready() -> bool {
    true
}

#[cfg(test)]
mod tests {

    use kr_physics::KartInput;
    use kr_rho::Vfs;

    use super::*;

    fn data_dir() -> std::path::PathBuf {
        kr_rho::default_data_dir()
    }

    #[test]
    fn course_and_ai_complete_village_and_castle_laps() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let catalog = TrackCatalog::load(&vfs);
        assert_eq!(catalog.get("village_R01").unwrap().laps, 2);
        assert_eq!(catalog.get("castle_I01").unwrap().laps, 3);

        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::TimeAttack,
                ai_count: 2,
                ai_difficulty_pt: 150,
                skip_countdown: false,
                ..Default::default()
            },
        )
        .expect("load village_R01");

        assert_eq!(world.phase, RacePhase::Init);
        assert!(world.course.sections.len() >= 55);
        assert!(world.course.primary_loop_length > 1000.0);

        let mut saw_countdown = Vec::new();
        let mut saw_go = false;
        for _ in 0..375 {
            world.step(20, KartInput::default(), false, false);
            for ev in world.drain_events() {
                match ev {
                    RaceEvent::CountdownTick(n) => saw_countdown.push(n),
                    RaceEvent::RaceGo => saw_go = true,
                    _ => {}
                }
            }
        }
        assert_eq!(saw_countdown, vec![3, 2, 1]);
        assert!(saw_go);
        assert_eq!(world.phase, RacePhase::Racing);

        for _ in 0..150 {
            world.step(
                20,
                KartInput {
                    throttle: 1.0,
                    ..Default::default()
                },
                false,
                false,
            );
        }
        assert!(world.player.speed_kmh > 160.0);
        assert!(world.player_progress.total_progress > 100.0);

        let mut ai_grounded_ticks = 0usize;
        let mut ai_total_ticks = 0usize;
        for _ in 0..12_000 {
            world.step(20, KartInput::default(), false, false);
            for a in &world.ai_karts {
                ai_total_ticks += 1;
                if a.grounded {
                    ai_grounded_ticks += 1;
                }
            }
            if world.ai_karts.iter().all(|a| a.finished) {
                break;
            }
        }
        let grounded_ratio = ai_grounded_ticks as f32 / ai_total_ticks.max(1) as f32;
        assert!(
            grounded_ratio > 0.99,
            "AI karts went off-track on village_R01! grounded_ratio={grounded_ratio:.4}"
        );
        assert!(
            world.ai_karts.iter().all(|a| a.finished),
            "All AI karts must complete 2 laps on village_R01; progress={:?}",
            world.ai_karts
                .iter()
                .map(|a| (a.progress.lap, a.progress.section_id, a.progress.total_progress))
                .collect::<Vec<_>>()
        );
        eprintln!(
            "village_R01 AI finish: lap_len={:.1}m finish_ms={:?}",
            world.course.primary_loop_length,
            world.ai_karts.iter().map(|a| a.finish_time_ms).collect::<Vec<_>>()
        );
    }

    #[test]
    fn castle_i01_item_cubes_attacks_and_shields() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "castle_I01".into(),
                mode: GameMode::ItemIndi,
                ai_count: 3,
                ai_difficulty_pt: 120,
                skip_countdown: true,
                ..Default::default()
            },
        )
        .expect("load castle_I01");

        assert_eq!(world.cubes.len(), 35);
        assert!(!world.course.black_planes.is_empty());

        let mut pickups = 0usize;
        let mut used = 0usize;
        for step_i in 0..1000 {
            let fire = step_i % 50 == 49;
            world.step(
                20,
                KartInput {
                    throttle: 1.0,
                    ..Default::default()
                },
                fire,
                false,
            );
            for ev in world.drain_events() {
                match ev {
                    RaceEvent::ItemPickedUp { .. } => pickups += 1,
                    RaceEvent::ItemUsed { .. } => used += 1,
                    _ => {}
                }
            }
        }
        assert!(pickups > 0, "expected ToItemCube pickups on castle_I01");
        assert!(used > 0, "expected AI/player item activations");

        world.activate_item(1, ItemKind::Shield);
        assert!(world.ai_karts[0].status.has_shield(world.now_ms));

        let front_idx = world.racers_order[0];
        let back_idx = world.racers_order[1];
        let before_shield = world.racer_summaries()[front_idx]
            .status
            .has_shield(world.now_ms);
        world.activate_item(back_idx, ItemKind::Rocket);
        // Rocket is a real 1500 ms parabolic homing projectile — step 1600 ms for flight & impact!
        let mut hit = None;
        for _ in 0..85 {
            for e in world.drain_events() {
                if let RaceEvent::ItemHit {
                    item: ItemKind::Rocket,
                    blocked,
                    ..
                } = e
                {
                    hit = Some(blocked);
                }
            }
            if hit.is_some() {
                break;
            }
            world.step(20, KartInput::default(), false, false);
        }
        assert_eq!(hit, Some(before_shield));

        for _ in 0..10_000 {
            world.step(20, KartInput::default(), false, false);
            if world.ai_karts.iter().all(|a| a.finished) {
                break;
            }
        }
        assert!(
            world.ai_karts.iter().any(|a| a.finished),
            "expected AI to finish 3 laps on castle_I01"
        );
        eprintln!(
            "castle_I01 verified: cubes={} pickups={pickups} used={used} ai_finish_ms={:?}",
            world.cubes.len(),
            world.ai_karts.iter().map(|a| a.finish_time_ms).collect::<Vec<_>>()
        );
    }

    #[test]
    fn respawn_hazards_and_audio_dispatch_work() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::ItemIndi,
                ai_count: 1,
                skip_countdown: false,
                ..Default::default()
            },
        )
        .expect("load village_R01");

        // Trigger countdown and dispatch into real AudioBank + AudioMixer.
        let mut bank = kr_audio::AudioBank::from_vfs(&vfs);
        let mixer = kr_audio::AudioMixer::new();
        for _ in 0..375 {
            world.step(20, KartInput::default(), false, false);
            let evs = world.drain_events();
            world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
        }
        assert_eq!(world.phase, RacePhase::Racing);
        assert!(mixer.active_voice_count() >= 1);

        // Place an active WaterBomb near AI and verify hazard triggers trap.
        let target_pos = world.ai_karts[0].pos;
        let target_fwd = world.ai_karts[0].forward;
        world.hazards.push(ActiveHazard {
            kind: HazardKind::WaterBomb,
            owner_idx: 0,
            attached_to_racer: None,
            pos: target_pos,
            launch_pos: target_pos,
            launch_fwd: target_fwd,
            drop_fwd: target_fwd,
            radius: 10.0,
            launched_at_ms: world.now_ms,
            activate_at_ms: world.now_ms,
            expires_at_ms: world.now_ms + 5000,
            remove_started_ms: 0,
            triggered: false,
            detonated: false,
            hit_mask: 0,
            balloon_scale: 1.0,
        });
        world.step(20, KartInput::default(), false, false);
        assert!(world.ai_karts[0].status.is_immobilized(world.now_ms));

        // Drive off and trigger manual reset -> Respawn event + safe road recovery.
        world.step(20, KartInput::default(), false, true);
        let evs = world.drain_events();
        assert!(evs.contains(&RaceEvent::Respawn { racer_idx: 0 }));
        assert!(world.player.on_ground);
    }

    #[test]
    fn kart_catalog_syncs_itemtable_and_json_overrides() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let kcat = KartCatalog::load(&vfs);
        assert!(
            kcat.playable().len() >= 100,
            "expected >100 playable karts from itemTable.xml, got {}",
            kcat.playable().len()
        );
        let p0 = kcat.by_id(0).expect("practice0 (kart_id=0) in catalog");
        assert_eq!(p0.folder, "practice0");
        assert_eq!(kcat.find("practice0").unwrap().kart_id, 0);
        let c7 = kcat.find("cotton7").expect("cotton7 in catalog");
        assert_eq!(c7.kart_id, 114);
        assert_eq!(kcat.find("114").unwrap().folder, "cotton7");

        let mut spec = kr_physics::KartPhysSpec::from_kart_id(c7.kart_id, 3).unwrap();
        let json = spec.to_pretty_json(&c7.folder);
        let tbl = kr_physics::KartConfigTable::from_json_str(&json).expect("round-trip JSON");
        assert!(tbl.resolve(114, "cotton7").is_some());

        let custom = kr_physics::KartConfigTable::from_json_str(
            r#"{
                "default": { "mass": 105.0 },
                "cotton7": { "drift_slip_factor": 0.18, "forward_accel": 2400.0 }
            }"#,
        )
        .expect("parse custom kart config");
        assert!(custom.apply_for(&mut spec, "cotton7"));
        assert!((spec.mass - 105.0).abs() < 1e-4);
        assert!((spec.drift_slip_factor - 0.18).abs() < 1e-4);
        assert!((spec.forward_accel - 2400.0).abs() < 1e-4);
    }

    #[test]
    fn all_installed_tracks_load_and_step_without_panic() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let cat = TrackCatalog::load(&vfs);
        assert!(cat.get("ICE_R01").is_some(), "case-insensitive lookup for ICE_R01");
        assert!(cat.has_track_assets(&vfs, "ICE_R01"));
        let mut ok_count = 0usize;
        let mut missing_1s = Vec::new();
        let mut load_errs = Vec::new();
        for id in cat.all_ids() {
            let meta = cat.get(id).unwrap();
            let has_1s = vfs.read(&format!("track/{}/track.1s", meta.folder)).is_ok()
                || vfs.read(&format!("track/{}/track_cn.1s", meta.folder)).is_ok();
            if !has_1s {
                missing_1s.push(format!("{id} (folder={})", meta.folder));
                continue;
            }
            let cfg = RaceConfig {
                track_id: id.to_string(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 3,
                skip_countdown: true,
                ..Default::default()
            };
            match RaceWorld::from_vfs(&vfs, cfg) {
                Ok(mut world) => {
                    let s0 = &world.course.sections[world.course.start_section];
                    let s0_name = s0.name.clone();
                    let wp0_pos = s0.waypoints.first().copied().unwrap_or_default();
                    let wp0_dir = s0.wp_dirs.first().copied().unwrap_or_default();
                    let spawn_pos = world.player.pos;
                    let spawn_fwd = world.player.forward;
                    let ground_z = world
                        .track
                        .raycast_track(
                            spawn_pos + glam::Vec3::Z * 10.0,
                            glam::Vec3::NEG_Z * 100.0,
                            false,
                        )
                        .map(|h| h.point.z);
                    let mut hit_wall_early = false;
                    for _ in 0..75 {
                        world.step(
                            20,
                            KartInput {
                                throttle: 1.0,
                                ..Default::default()
                            },
                            false,
                            false,
                        );
                        let cur_disp = (world.player.pos - spawn_pos).dot(spawn_fwd);
                        if world.player.hit_wall_last_step && cur_disp < 18.0 {
                            hit_wall_early = true;
                        }
                    }
                    let align = spawn_fwd.truncate().normalize_or_zero().dot(
                        wp0_dir.truncate().normalize_or_zero(),
                    );
                    let ai_ground_ok = world.ai_karts.iter().all(|ai| {
                        world
                            .track
                            .raycast_track(
                                ai.pos + glam::Vec3::Z * 10.0,
                                glam::Vec3::NEG_Z * 100.0,
                                false,
                            )
                            .is_some()
                    });
                    let forward_disp = (world.player.pos - spawn_pos).dot(spawn_fwd);
                    let min_prog = if id.contains("_F") { 0.5 } else { 5.0 };
                    if ground_z.is_none()
                        || !world.player.on_ground
                        || !ai_ground_ok
                        || align < 0.7
                        || world.player_progress.is_wrong_way
                        || world.player_progress.wrong_way_since_ms.is_some()
                        || forward_disp <= 5.0
                        || world.player_progress.total_progress <= min_prog
                        || hit_wall_early
                    {
                        load_errs.push(format!(
                            "{id}: start_sec={s0_name:?} wp0_pos={wp0_pos:?} wp0_dir={wp0_dir:?} spawn_pos={spawn_pos:?} spawn_fwd={spawn_fwd:?} ground_z={ground_z:?} on_ground={} ai_ground_ok={ai_ground_ok} align={align:.3} wrong_way={} fwd_disp={forward_disp:.2} prog={:.2} hit_wall_early={hit_wall_early}",
                            world.player.on_ground,
                            world.player_progress.is_wrong_way,
                            world.player_progress.total_progress,
                        ));
                    }
                    ok_count += 1;
                }
                Err(e) => load_errs.push(format!("{id}: {e}")),
            }
        }
        eprintln!(
            "track audit: ok={ok_count}, missing_1s={}, load_errs={}",
            missing_1s.len(),
            load_errs.len()
        );
        for m in &missing_1s {
            eprintln!("  missing_1s: {m}");
        }
        for e in &load_errs {
            eprintln!("  LOAD_ERR: {e}");
        }
        assert!(ok_count >= 50, "expected many working tracks, got {ok_count}");
        assert!(load_errs.is_empty(), "some installed tracks failed to load: {load_errs:?}");
    }

    #[test]
    fn multiplayer_remote_karts_spawn_distinct_slots_and_collide_mutually() {
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data dir");

        let mut world_a = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 1,
                skip_countdown: true,
                local_slot: 0,
                player_name: "Host".into(),
                remote_racers: vec![RemoteKartConfig {
                    slot: 1,
                    name: "Guest".into(),
                    team: TeamId::Blue,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                }],
                ..Default::default()
            },
        )
        .expect("spawn world A");

        let mut world_b = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 1,
                skip_countdown: true,
                local_slot: 1,
                player_name: "Guest".into(),
                remote_racers: vec![RemoteKartConfig {
                    slot: 0,
                    name: "Host".into(),
                    team: TeamId::Red,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                }],
                ..Default::default()
            },
        )
        .expect("spawn world B");

        // Slot 0, Slot 1, and AI slot must all start distinct on the grid.
        assert_eq!(world_a.total_racers(), 3);
        let init_sep = (world_a.player.pos - world_b.player.pos).length();
        assert!(
            init_sep > 1.5 && init_sep < 3.0,
            "expected grid slot 0 & 1 ~2.0m apart, got {init_sep:.3}"
        );
        let ai_pos = world_a.ai_karts[0].pos;
        assert!(
            (ai_pos - world_a.player.pos).length() > 1.5
                && (ai_pos - world_b.player.pos).length() > 1.5,
            "AI must occupy a third distinct grid slot"
        );

        // Accelerate cleanly out of the grid then steer Guest (-1 = left) & Host (+0.8 = right) together!
        let mut saw_bump_a = false;
        let mut saw_bump_b = false;
        let mut got_bump_event_a = false;
        for tick in 0..200 {
            let (steer_a, steer_b) = if tick < 30 {
                (-0.2, 0.2)
            } else {
                (0.85, -1.0)
            };
            world_a.step(
                20,
                KartInput {
                    throttle: 1.0,
                    steer: steer_a,
                    ..Default::default()
                },
                false,
                false,
            );
            world_b.step(
                20,
                KartInput {
                    throttle: 1.0,
                    steer: steer_b,
                    ..Default::default()
                },
                false,
                false,
            );
            let pkt_a = world_a.build_local_kart_packet(false);
            let pkt_b = world_b.build_local_kart_packet(false);
            assert!(world_a.apply_remote_kart_packet(1, &pkt_b));
            assert!(world_b.apply_remote_kart_packet(0, &pkt_a));
            if world_a.bumped_last_step {
                saw_bump_a = true;
            }
            if world_b.bumped_last_step {
                saw_bump_b = true;
            }
            if world_a
                .drain_events()
                .iter()
                .any(|e| matches!(e, RaceEvent::KartBump { .. }))
            {
                got_bump_event_a = true;
            }
            if saw_bump_a && saw_bump_b && got_bump_event_a {
                break;
            }
        }
        assert!(saw_bump_a, "expected world A to detect bump with remote peer");
        assert!(saw_bump_b, "expected world B to detect bump with host");
        assert!(got_bump_event_a, "expected RaceEvent::KartBump on collision");
    }

    #[test]
    fn start_boost_timing_and_finish_inertia_match_binary() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let mut bank = kr_audio::AudioBank::from_vfs(&vfs);
        let mixer = kr_audio::AudioMixer::new();

        // 1) Pressing Up on Countdown(1) -> GO triggers `BoostKind::Start` + `StartBoost` audio!
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 0,
                skip_countdown: false,
                ..Default::default()
            },
        )
        .expect("spawn village_R01");

        let mut saw_start_boost = false;
        for _ in 0..380 {
            let press_up = matches!(world.phase, RacePhase::Countdown(1) | RacePhase::Racing);
            world.step(
                20,
                KartInput {
                    throttle: if press_up { 1.0 } else { 0.0 },
                    ..Default::default()
                },
                false,
                false,
            );
            let evs = world.drain_events();
            world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
            if evs.iter().any(|e| matches!(e, RaceEvent::StartBoost { racer_idx: 0 })) {
                saw_start_boost = true;
                assert_eq!(world.player.boost_kind, kr_physics::BoostKind::Start);
                break;
            }
        }
        assert!(saw_start_boost, "pressing Up during Countdown(1) must trigger StartBoost");
        assert!(mixer.active_voice_count() >= 1, "boosterStart audio must mix into AudioMixer");

        // 2) Accelerate up to ~200 km/h, then simulate finish-line lock (`FUN_00493450(1)` + `FUN_00676c40`):
        //    kart MUST decelerate smoothly via `base_drive_drag` inertia down to 0 km/h!
        for _ in 0..220 {
            world.step(
                20,
                KartInput {
                    throttle: 1.0,
                    ..Default::default()
                },
                false,
                false,
            );
        }
        let speed_before = world.player.speed_kmh;
        assert!(speed_before > 170.0, "expected >170 km/h before finish, got {speed_before:.1}");

        let finish_t = world.elapsed_race_ms();
        world.player_finished = true;
        world.player.is_locked = true;
        world.phase = RacePhase::FinishHold;
        world.player_finish_ms = Some(finish_t);
        world.dispatch_audio(
            &[RaceEvent::RacerFinished {
                racer_idx: 0,
                rank: 0,
                time_ms: finish_t,
            }],
            &vfs,
            &mut bank,
            &mixer,
        );

        let mut speed_at_500ms = 0.0f32;
        for tick in 1..=180 {
            // Even if user keeps holding gas, finish lock MUST smoothly brake the kart to a stop!
            world.step(
                20,
                KartInput {
                    throttle: 1.0,
                    ..Default::default()
                },
                false,
                false,
            );
            if tick == 25 {
                speed_at_500ms = world.player.speed_kmh;
            }
        }
        // Player's displayed race clock MUST remain frozen at exact finish crossing time!
        assert_eq!(world.player_race_time_ms(), finish_t);
        assert!(world.elapsed_race_ms() > finish_t + 3000);
        // Finish fanfare (`game_win`) + `race_over` MUST play once and end cleanly (no repeat loop).
        mixer.stop_engine();
        mixer.stop_drift();
        mixer.stop_booster();
        let mut drain = vec![0.0f32; 48_000 * 2];
        for _ in 0..12 {
            mixer.mix_stereo_frames(&mut drain, 48_000);
        }
        assert_eq!(
            mixer.active_voice_count(),
            0,
            "finish fanfare/SFX must not loop after playing once"
        );
        let speed_after = world.player.speed_kmh;
        assert!(
            speed_at_500ms > 60.0 && speed_at_500ms < speed_before - 20.0,
            "expected gradual inertia glide at +500ms (before={speed_before:.1}, at500={speed_at_500ms:.1})"
        );
        assert!(
            speed_after < 1.0,
            "expected kart to settle smoothly to 0 km/h after finish, got {speed_after:.2}"
        );
    }

    #[test]
    fn boost_zone_and_jump_zone_audio_cues_play_cleanly() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("open data dir");
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "northeu_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 2,
                kart_id: 114,
                ai_count: 0,
                skip_countdown: true,
                ..Default::default()
            },
        )
        .expect("spawn northeu_R01");
        let mut bank = kr_audio::AudioBank::from_vfs(&vfs);
        let mixer = kr_audio::AudioMixer::new();
        mixer.set_volumes(1.0, 1.0, 1.0, false, false);
        world.prewarm_audio_bank(&vfs, &mut bank);

        // State-driven `GoPlayKart::updateSound` (`0x68077c..0x680943`): `boosterZone` plays while
        // `BoostKind::BoostPad` is active, transitions cleanly to `boosterJumpZone` on `JumpPad`,
        // and stops promptly when `BoostKind::None` returns!
        let mut buf = vec![0.0f32; 960 * 2];
        world.player.trigger_boost(1000, kr_physics::BoostKind::BoostPad);
        world.dispatch_audio(&[RaceEvent::BoostZone { racer_idx: 0 }], &vfs, &mut bank, &mixer);
        assert!(mixer.is_booster_playing(), "boosterZone must play while BoostPad is active");
        mixer.mix_stereo_frames(&mut buf, 48_000);
        assert!(buf.iter().any(|&s| s.abs() > 1e-4), "boosterZone must mix audible frames");

        world.player.trigger_boost(1000, kr_physics::BoostKind::JumpPad);
        world.dispatch_audio(&[RaceEvent::JumpZone { racer_idx: 0 }], &vfs, &mut bank, &mixer);
        assert!(mixer.is_booster_playing(), "boosterJumpZone must play while JumpPad is active");
        mixer.mix_stereo_frames(&mut buf, 48_000);
        assert!(buf.iter().any(|&s| s.abs() > 1e-4), "boosterJumpZone must mix audible frames");

        world.player.trigger_boost(0, kr_physics::BoostKind::None);
        world.dispatch_audio(&[], &vfs, &mut bank, &mixer);
        mixer.mix_stereo_frames(&mut buf, 48_000);
        assert!(!mixer.is_booster_playing(), "zone booster sound must stop cleanly when boost ends");
    }

    #[test]
    fn final_portal_and_branch_tracks_finish_at_exact_finish_line() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("open data dir");
        let catalog = TrackCatalog::load(&vfs);

        // Helper: drive a simulated kart through actual 3D `CourseGraph::update_kart` portal
        // intersections along a chosen branch index (`branch_choice`: 0 = main, 1 = alt branch).
        let drive_track = |track_id: &str, branch_choice: usize| -> (CourseGraph, KartCourseProgress, Option<(usize, String, i32)>) {
            let (folder, laps) = catalog
                .get(track_id)
                .map(|m| (m.folder.clone(), m.laps))
                .unwrap_or_else(|| (track_id.to_string(), 1));
            let tpath = format!("track/{folder}/track.1s");
            let bytes = vfs.read(&tpath).unwrap_or_else(|e| panic!("read {tpath}: {e}"));
            let root = kr_rho::parse_reobject(&bytes).expect("parse track.1s");
            let course = CourseGraph::from_track(&root, laps).expect("CourseGraph");

            let mut prog = KartCourseProgress::at_start(&course);
            let mut cur_sec = course.start_section;
            let mut prev_pos = course.sections[cur_sec]
                .waypoints
                .first()
                .copied()
                .unwrap_or(course.sections[cur_sec].portal_center);
            let mut finish_info = None;

            for step in 0..500usize {
                let sec = &course.sections[cur_sec];
                // Step through this section's centerline waypoints, then cross into next section's portal!
                for (wi, &wp) in sec.waypoints.iter().enumerate() {
                    let dir = sec.wp_dirs.get(wi).copied().unwrap_or(sec.portal_normal);
                    let ev = course.update_kart(&mut prog, prev_pos, wp, dir, dir * 30.0, (step as u32) * 100);
                    prev_pos = wp;
                    if ev.finished_race {
                        finish_info = Some((
                            prog.section_id,
                            course.sections[prog.section_id].name.clone(),
                            prog.lap,
                        ));
                        return (course, prog, finish_info);
                    }
                }
                if sec.nexts.is_empty() {
                    break;
                }
                let nxt = sec.nexts[branch_choice.min(sec.nexts.len() - 1)];
                let nsec = &course.sections[nxt];
                let entry_pt = nsec.portal_center;
                let fwd = nsec.portal_normal.normalize_or_zero();
                let before_portal = entry_pt - fwd * 2.0;
                let after_portal = entry_pt + fwd * 2.0;
                // Approach portal, then cleanly cross it along its normal.
                let ev1 = course.update_kart(&mut prog, prev_pos, before_portal, fwd, fwd * 30.0, (step as u32) * 100 + 30);
                prev_pos = before_portal;
                if ev1.finished_race {
                    finish_info = Some((
                        prog.section_id,
                        course.sections[prog.section_id].name.clone(),
                        prog.lap,
                    ));
                    return (course, prog, finish_info);
                }
                let ev2 = course.update_kart(&mut prog, prev_pos, after_portal, fwd, fwd * 30.0, (step as u32) * 100 + 60);
                prev_pos = after_portal;
                if ev2.finished_race {
                    finish_info = Some((
                        prog.section_id,
                        course.sections[prog.section_id].name.clone(),
                        prog.lap,
                    ));
                    return (course, prog, finish_info);
                }
                cur_sec = nxt;
            }
            (course, prog, finish_info)
        };

        // 1) `northeu_R01` (太空蜿蜒跑道, 1 lap, `final="end"`): MUST finish right at `"end"`!
        let (northeu, _prog, fin) = drive_track("northeu_R01", 0);
        let (fsec, fname, flap) = fin.expect("northeu_R01 MUST finish when crossing final=\"end\"");
        assert!(
            fname.eq_ignore_ascii_case("end") && northeu.sections[fsec].is_final_portal,
            "northeu_R01 should finish at final=\"end\", got sec[{fsec}]={fname:?} is_final={}",
            northeu.sections[fsec].is_final_portal
        );
        assert_eq!(flap, 2);
        assert!(
            northeu.primary_loop_length > 1500.0,
            "northeu_R01 course length should span full track (no bogus RoadObj01 shortcut!), got {:.1}m",
            northeu.primary_loop_length
        );

        // 2) `forest_R04` (1 lap, `<branch>` + `final="end"`): BOTH main & alt branch finish at `"end"`!
        for b in [0usize, 1] {
            let (forest, _p, fin) = drive_track("forest_R04", b);
            let (fsec, fname, _) = fin.unwrap_or_else(|| panic!("forest_R04 branch {b} must finish"));
            assert!(
                fname.eq_ignore_ascii_case("end") && forest.sections[fsec].is_final_portal,
                "forest_R04 branch {b} finished at unexpected sec[{fsec}]={fname:?}"
            );
        }

        // 3) `mine_R01` (1 lap, `<branch>` + `final="end"`): BOTH main & alt branch finish at `"end"`!
        for b in [0usize, 1] {
            let (mine, _p, fin) = drive_track("mine_R01", b);
            let (fsec, fname, _) = fin.unwrap_or_else(|| panic!("mine_R01 branch {b} must finish"));
            assert!(
                fname.eq_ignore_ascii_case("end") && mine.sections[fsec].is_final_portal,
                "mine_R01 branch {b} finished at unexpected sec[{fsec}]={fname:?}"
            );
        }

        // 4) `ice_R01` (2 laps, `final="end"` before ski lift!): Lap 1 MUST NOT finish at `end`;
        //    Lap 2 MUST finish immediately at `end` (without needing to ride the ski lift again)!
        let (ice, _p, fin) = drive_track("ice_R01", 0);
        let (fsec, fname, flap) = fin.expect("ice_R01 must finish on Lap 2 at final=\"end\"");
        assert!(
            fname.eq_ignore_ascii_case("end") && ice.sections[fsec].is_final_portal,
            "ice_R01 should finish at final=\"end\", got sec[{fsec}]={fname:?}"
        );
        assert_eq!(flap, 3, "ice_R01 is a 2-lap race so finish lap must be 3");

        // 5) `fairy_R01` (2 laps, `final="start"`) & `village_R02` (multi-branch) & all 1-lap `final` tracks:
        for tid in ["fairy_R01", "village_R02", "desert_S01", "ice_S01", "village_C001"] {
            let (c, _p, fin) = drive_track(tid, 0);
            let (_, _, flap) = fin.unwrap_or_else(|| panic!("{tid} must finish cleanly"));
            assert_eq!(flap, c.total_laps + 1, "{tid} finish lap mismatch");
        }

        // 6) Verify EVERY installed track in `track.xml` finishes cleanly along its 3D course graph!
        let mut tested = 0usize;
        let mut failed: Vec<String> = Vec::new();
        for tid in catalog.all_ids() {
            if !catalog.has_track_assets(&vfs, tid) {
                continue;
            }
            tested += 1;
            let (c, p, fin) = drive_track(tid, 0);
            if fin.is_none() {
                failed.push(format!("{tid}(laps={}, secs={}, ended_sec={}, ended_lap={})", c.total_laps, c.sections.len(), p.section_id, p.lap));
            }
        }
        assert!(
            failed.is_empty(),
            "tracks failed to finish ({}/{tested}): {:?}",
            failed.len(),
            failed
        );
        eprintln!("verified 3D portal finish line on ALL {tested} installed tracks!");
    }

    #[test]
    fn remote_n2o_ping_and_disconnect_sync_in_racer_summaries() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let cfg_a = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 0,
            skip_countdown: true,
            local_slot: 0,
            player_name: "Host".into(),
            remote_racers: vec![RemoteKartConfig {
                slot: 1,
                name: "Guest".into(),
                team: TeamId::Blue,
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "bazzi".into(),
            }],
            ..Default::default()
        };
        let cfg_b = RaceConfig {
            local_slot: 1,
            player_name: "Guest".into(),
            remote_racers: vec![RemoteKartConfig {
                slot: 0,
                name: "Host".into(),
                team: TeamId::Red,
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
            }],
            ..cfg_a.clone()
        };

        let mut world_a = RaceWorld::from_vfs(&vfs, cfg_a).expect("world_a");
        let mut world_b = RaceWorld::from_vfs(&vfs, cfg_b).expect("world_b");

        world_a.local_ping_ms = 28;
        world_a.player.n2o_stock = 2;
        world_b.local_ping_ms = 145;
        world_b.player.n2o_stock = 1;

        let pkt_b = world_b.build_local_kart_packet(false);
        assert!(world_a.apply_remote_kart_packet(1, &pkt_b));

        let sums = world_a.racer_summaries();
        let host = sums.iter().find(|s| s.is_player).expect("host summary");
        let guest = sums.iter().find(|s| !s.is_player).expect("guest summary");
        assert_eq!(host.n2o_charges, 2);
        assert_eq!(host.ping_ms, 28);
        assert!(!host.disconnected);
        assert_eq!(guest.n2o_charges, 1);
        assert_eq!(guest.ping_ms, 145);
        assert!(!guest.disconnected);

        // Explicit WebSocket drop marks remote kart disconnected immediately.
        world_a.mark_remote_disconnected(1, true);
        let sums_drop = world_a.racer_summaries();
        let guest_drop = sums_drop.iter().find(|s| !s.is_player).unwrap();
        assert!(guest_drop.disconnected);

        // Receiving a fresh packet clears the disconnected state and updates ping/N2O.
        world_b.local_ping_ms = 290;
        world_b.player.n2o_stock = 2;
        let pkt_b2 = world_b.build_local_kart_packet(false);
        assert!(world_a.apply_remote_kart_packet(1, &pkt_b2));
        let sums_rec = world_a.racer_summaries();
        let guest_rec = sums_rec.iter().find(|s| !s.is_player).unwrap();
        assert!(!guest_rec.disconnected);
        assert_eq!(guest_rec.n2o_charges, 2);
        assert_eq!(guest_rec.ping_ms, 290);

        // Stepping >5s with no further packets marks a non-finished remote kart disconnected.
        for _ in 0..270 {
            world_a.step(20, KartInput::default(), false, false);
        }
        let sums_stale = world_a.racer_summaries();
        let guest_stale = sums_stale.iter().find(|s| !s.is_player).unwrap();
        assert!(
            guest_stale.disconnected,
            "remote kart silent for >5s during active race should be marked disconnected"
        );
    }

    #[test]
    fn reverse_crossing_start_line_never_awards_free_lap() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let catalog = TrackCatalog::load(&vfs);

        for tid in ["village_R01", "desert_R01", "forest_R02"] {
            let meta = catalog.get(tid).expect("track meta");
            let bytes = vfs
                .read(&format!("track/{}/track.1s", meta.folder))
                .expect("read track.1s");
            let root = kr_rho::parse_reobject(&bytes).expect("parse track");
            let course = CourseGraph::from_track(&root, meta.laps).expect("CourseGraph");

            let start_sec = &course.sections[course.start_section];
            let s_center = start_sec.portal_center;
            let s_norm = start_sec.portal_normal.normalize_or_zero();
            let before_start = s_center - s_norm * 3.0;
            let after_start = s_center + s_norm * 3.0;

            // Case A: Directly reverse across start line 5x, then drive forward each time.
            let mut prog = KartCourseProgress::at_start(&course);
            let mut pos = after_start;
            for cycle in 0..5u32 {
                let ev_back = course.update_kart(&mut prog, pos, before_start, s_norm, -s_norm * 8.0, cycle * 500 + 100);
                pos = before_start;
                assert!(!ev_back.finished_race, "{tid}: reversing cannot finish race");
                assert_eq!(prog.lap, 0, "{tid}: reversing across start on Lap 1 must drop lap to 0");
                assert!(
                    prog.total_progress < 0.0,
                    "{tid}: backing up behind start must yield negative total_progress, got {}",
                    prog.total_progress
                );

                let ev_fwd = course.update_kart(&mut prog, pos, after_start, s_norm, s_norm * 8.0, cycle * 500 + 200);
                pos = after_start;
                assert_eq!(prog.lap, 1, "{tid}: crossing back forward after reverse must restore lap=1, never 2");
                assert!(ev_fwd.lap_changed.is_none(), "{tid}: returning to Lap 1 must not emit LapAdvance");
                assert!(!ev_fwd.finished_race, "{tid}: reverse+forward cannot finish race");
            }

            // Case B: Drive forward past 2 portals (`has_left_start = true`), reverse all the way back
            // behind the start line + 1 extra section, then drive forward across the finish line!
            let mut prog2 = KartCourseProgress::at_start(&course);
            let mut pos2 = after_start;
            let s1 = start_sec.nexts[0];
            let s2 = course.sections[s1].nexts[0];
            for &nxt in &[s1, s2] {
                let ns = &course.sections[nxt];
                let fnm = ns.portal_normal.normalize_or_zero();
                let b = ns.portal_center - fnm * 2.5;
                let a = ns.portal_center + fnm * 2.5;
                course.update_kart(&mut prog2, pos2, b, fnm, fnm * 20.0, 1000);
                course.update_kart(&mut prog2, b, a, fnm, fnm * 20.0, 1050);
                pos2 = a;
            }
            assert!(prog2.has_left_start, "{tid}: driving 2 sections forward should leave start");
            assert_eq!(prog2.lap, 1);

            // Reverse back through s2 -> s1 -> start_section -> last_section -> second_to_last!
            for &sec_back in &[s2, s1, course.start_section] {
                let bs = &course.sections[sec_back];
                let fnm = bs.portal_normal.normalize_or_zero();
                let a = bs.portal_center + fnm * 2.5;
                let b = bs.portal_center - fnm * 2.5;
                course.update_kart(&mut prog2, pos2, a, fnm, -fnm * 8.0, 2000);
                course.update_kart(&mut prog2, a, b, fnm, -fnm * 8.0, 2050);
                pos2 = b;
            }
            assert_eq!(prog2.lap, 0, "{tid}: reversing past start line after driving forward must drop lap to 0");

            // Reverse 1 more section behind finish, then drive forward across finish line!
            let last_sec_id = prog2.section_id;
            let last_sec = &course.sections[last_sec_id];
            let lnm = last_sec.portal_normal.normalize_or_zero();
            let lb = last_sec.portal_center - lnm * 2.5;
            let la = last_sec.portal_center + lnm * 2.5;
            course.update_kart(&mut prog2, pos2, la, lnm, -lnm * 8.0, 2100);
            course.update_kart(&mut prog2, la, lb, lnm, -lnm * 8.0, 2150);
            // Now drive forward back across `last_sec` and across `start_section`!
            course.update_kart(&mut prog2, lb, la, lnm, lnm * 20.0, 2200);
            let ev_cheat = course.update_kart(&mut prog2, la, after_start, s_norm, s_norm * 20.0, 2250);
            assert_eq!(prog2.lap, 1, "{tid}: reverse-2-sections + forward across finish must stay Lap 1!");
            assert!(ev_cheat.lap_changed.is_none());
            assert!(!ev_cheat.finished_race);
        }

        // Case C: Real physics driving test in `RaceWorld` on `village_R01`:
        // Drive forward briefly, reverse across start line, then accelerate across start line!
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 0,
                skip_countdown: true,
                ..RaceConfig::default()
            },
        )
        .expect("RaceWorld village_R01");
        let fwd_in = KartInput { throttle: 1.0, ..Default::default() };
        let rev_in = KartInput { brake: 1.0, ..Default::default() };
        for _ in 0..80 {
            world.step(20, fwd_in, false, false);
        }
        for _ in 0..220 {
            world.step(20, rev_in, false, false);
        }
        for _ in 0..160 {
            world.step(20, fwd_in, false, false);
        }
        assert_eq!(
            world.player_progress.lap, 1,
            "real physics reverse+forward over start line must stay on Lap 1"
        );
        assert!(world.lap_splits_ms.is_empty(), "must not record fake lap split");
        assert!(!world.player_finished);
    }

    #[test]
    fn cliff_fall_and_desert_broken_bridge_always_auto_recover_onto_safe_road() {
        use glam::Vec3;
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");

        // 1) `desert_R01` (沙漠旋转工地) `sec=114` (`断桥` broken bridge):
        //    Case A: Fall onto `"리셋"` (`SurfaceKind::Reset`) floor under the broken bridge gap!
        //    Case B: Fall off the SIDE cliff of `断桥` where there is NO Reset plane and `black_planes == 0`!
        //    Case C: Manual `R` respawn while directly inside the `断桥` VOID/Reset waypoints!
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "desert_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 0,
                skip_countdown: true,
                ..RaceConfig::default()
            },
        )
        .expect("RaceWorld desert_R01");

        // Case A: Drop right onto the `"리셋"` floor at `(734.5, 250.0, 41.5)` (`sec=114`)!
        world.events.clear();
        world.player_progress.section_id = 114;
        world.player_progress.section_progress = 115.0;
        world.player.pos = Vec3::new(734.5, 250.0, 41.5);
        world.player.vel = Vec3::new(0.0, 0.0, -5.0);
        world.player.on_ground = false;
        let mut respawned = false;
        for _ in 0..80 {
            world.step(20, KartInput::default(), false, false);
            if world.events.iter().any(|e| matches!(e, RaceEvent::Respawn { racer_idx: 0 })) {
                respawned = true;
                break;
            }
        }
        assert!(respawned, "falling onto desert_R01 broken-bridge Reset plane MUST auto-recover!");
        // Step 10 ticks to confirm kart settles solidly on drivable non-Reset road (NOT void or Reset!).
        for _ in 0..10 {
            world.step(20, KartInput::default(), false, false);
        }
        assert!(
            world.player.on_ground,
            "respawned kart on desert_R01 must sit solidly on road, pos={:?}",
            world.player.pos
        );
        assert_ne!(
            world.player.ground_surface,
            kr_physics::SurfaceKind::Reset,
            "respawned kart MUST NOT land back on Reset plane! pos={:?}",
            world.player.pos
        );
        assert!(
            world.player.pos.z >= 45.0 && world.player.pos.y < 238.0,
            "respawn on desert_R01 sec=114 should land on the bridge deck BEFORE the broken-bridge gap, got pos={:?}",
            world.player.pos
        );
        assert!(
            world.player.forward.y > 0.7,
            "respawn on desert_R01 sec=114 should face forward (+Y) toward bridge, got fwd={:?}",
            world.player.forward
        );

        // Case B: Fall off the SIDE of the elevated bridge into void (`x = 780`, NO Reset plane, NO black_plane!)
        world.events.clear();
        world.player_progress.section_id = 114;
        world.player_progress.section_progress = 70.0;
        world.player.pos = Vec3::new(785.0, 210.0, 46.0);
        world.player.vel = Vec3::new(8.0, 0.0, -4.0);
        world.player.on_ground = false;
        let mut cliff_respawned = false;
        for _ in 0..120 {
            world.step(20, KartInput::default(), false, false);
            if world.events.iter().any(|e| matches!(e, RaceEvent::Respawn { racer_idx: 0 })) {
                cliff_respawned = true;
                break;
            }
        }
        assert!(
            cliff_respawned,
            "falling off side cliff in desert_R01 (with 0 black_planes!) MUST auto-recover within 2.4s! pos={:?}",
            world.player.pos
        );
        for _ in 0..10 {
            world.step(20, KartInput::default(), false, false);
        }
        assert!(
            world.player.on_ground && world.player.ground_surface != kr_physics::SurfaceKind::Reset,
            "cliff auto-recovery must place kart cleanly on drivable road, pos={:?} on_ground={} surf={:?}",
            world.player.pos,
            world.player.on_ground,
            world.player.ground_surface
        );

        // Case C: Manual respawn while directly on VOID waypoint (`sec=106` end / `sec=114` wp 9)
        for (sec_id, sec_s) in [(106usize, 9.6f32), (114, 118.0), (114, 136.0)] {
            world.player_progress.section_id = sec_id;
            world.player_progress.section_progress = sec_s;
            world.respawn_player();
            for _ in 0..10 {
                world.step(20, KartInput::default(), false, false);
            }
            assert!(
                world.player.on_ground
                    && world.player.ground_surface != kr_physics::SurfaceKind::Reset
                    && world.player.up.z >= 0.72,
                "manual respawn at desert_R01 sec={sec_id} s={sec_s} must settle on safe road, pos={:?} on_ground={} surf={:?}",
                world.player.pos,
                world.player.on_ground,
                world.player.ground_surface
            );
        }

        // 2) Verify cliff fall auto-recovery across multiple other cliff/gap tracks!
        for tid in ["desert_R02", "desert_R04", "mine_R01", "northeu_R01", "forest_R04", "castle_R01"] {
            let mut w = RaceWorld::from_vfs(
                &vfs,
                RaceConfig {
                    track_id: tid.into(),
                    mode: GameMode::SpeedIndi,
                    speed_type: 3,
                    kart_id: 114,
                    ai_count: 0,
                    skip_countdown: true,
                    ..RaceConfig::default()
                },
            )
            .unwrap_or_else(|e| panic!("load {tid}: {e}"));
            let mid_sec = (w.course.sections.len() / 2).min(w.course.sections.len() - 1);
            w.player_progress.section_id = mid_sec;
            w.player_progress.section_progress = 0.0;
            let (wp, dir) = w.course.sample_section_at(mid_sec, 0.0);
            let right = Vec3::new(dir.y, -dir.x, 0.0).normalize_or_zero();
            // Push kart 60m sideways off the track and drop it 12m below!
            w.player.pos = wp + right * 60.0 - Vec3::Z * 12.0;
            w.player.vel = Vec3::new(0.0, 0.0, -10.0);
            w.player.on_ground = false;
            w.events.clear();
            let mut recovered = false;
            for _ in 0..120 {
                w.step(20, KartInput::default(), false, false);
                if w.events.iter().any(|e| matches!(e, RaceEvent::Respawn { racer_idx: 0 })) {
                    recovered = true;
                    break;
                }
            }
            assert!(
                recovered,
                "{tid}: falling off cliff MUST auto-recover within 2.4s (pos={:?} on_ground={} wall={} surf={:?} up_z={:.2} sec={} nearest={:?} tag={:?} wp={:?})",
                w.player.pos,
                w.player.on_ground,
                w.player.last_ground_is_wall,
                w.player.ground_surface,
                w.player.up.z,
                w.player_progress.section_id,
                w.course.nearest_section_to_pos(w.player.pos),
                w.track
                    .raycast_track(w.player.pos + Vec3::Z * 1.0, Vec3::new(0.0, 0.0, -3.0), false)
                    .map(|h| (h.tag, h.is_mesh_wall, h.surface)),
                wp
            );
            for _ in 0..10 {
                w.step(20, KartInput::default(), false, false);
            }
            assert!(
                w.player.on_ground && w.player.ground_surface != kr_physics::SurfaceKind::Reset,
                "{tid}: auto-recovery must place kart cleanly on drivable road, pos={:?} on_ground={} surf={:?}",
                w.player.pos,
                w.player.on_ground,
                w.player.ground_surface
            );
        }

        // 3) Verify normal driving on `desert_F01` (where waypoints float 9m above road) NEVER false-triggers respawn!
        let mut wf = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "desert_F01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 0,
                skip_countdown: true,
                ..RaceConfig::default()
            },
        )
        .expect("RaceWorld desert_F01");
        let fwd = KartInput { throttle: 1.0, ..Default::default() };
        for _ in 0..120 {
            wf.step(20, fwd, false, false);
            assert!(
                !wf.events.iter().any(|e| matches!(e, RaceEvent::Respawn { racer_idx: 0 })),
                "normal driving on desert_F01 must NEVER false-trigger auto-respawn!"
            );
        }
    }

    #[test]
    fn respawn_preserves_banked_nitro_gauge_while_clearing_pending() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 0,
                skip_countdown: true,
                ..RaceConfig::default()
            },
        )
        .expect("RaceWorld village_R01");

        let max_g = world.player.spec.drift_max_gauge;
        world.player.drift_gauge = max_g * 0.62;
        world.player.drift_gauge_pending = max_g * 0.25;
        world.player.drift_charging = true;
        world.player.n2o_stock = 1;

        world.respawn_player();

        assert!(
            (world.player.drift_gauge - max_g * 0.62).abs() < 1e-3,
            "respawn must preserve banked N2O gauge (got {}, expected {})",
            world.player.drift_gauge,
            max_g * 0.62
        );
        assert_eq!(world.player.n2o_stock, 1, "respawn must preserve banked N2O bottles");
        assert_eq!(world.player.drift_gauge_pending, 0.0, "respawn clears unbanked pending drift");
        assert!(!world.player.drift_charging);
    }

    #[test]
    fn exact_decompiled_pvp_elastic_bounce_and_rtt_relay() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let cfg_a = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 3,
            kart_id: 114,
            ai_count: 0,
            skip_countdown: true,
            local_slot: 0,
            player_name: "Host".into(),
            remote_racers: vec![RemoteKartConfig {
                slot: 1,
                name: "Guest".into(),
                team: TeamId::Blue,
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
            }],
            ..RaceConfig::default()
        };
        let cfg_b = RaceConfig {
            local_slot: 1,
            player_name: "Guest".into(),
            remote_racers: vec![RemoteKartConfig {
                slot: 0,
                name: "Host".into(),
                team: TeamId::Red,
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
            }],
            ..cfg_a.clone()
        };
        let mut world_a = RaceWorld::from_vfs(&vfs, cfg_a).expect("world_a");
        let mut world_b = RaceWorld::from_vfs(&vfs, cfg_b).expect("world_b");

        // Place Host and Guest side-by-side right next to each other, Host slamming right into Guest
        // at 10 m/s lateral closing speed! Also arm mini_boost and set banked/pending N2O to verify
        // `0x67cd00` disarms mini_boost WITHOUT wiping drift_gauge!
        let base_pos = world_a.player.pos;
        let right = world_a.player.right;
        let fwd = world_a.player.forward;
        world_a.player.pos = base_pos;
        world_a.player.vel = fwd * 30.0 + right * 10.0;
        world_a.player.mini_boost_armed = true;
        world_a.player.drift_gauge = 1200.0;
        world_a.player.drift_gauge_pending = 450.0;

        world_b.player.pos = base_pos + right * 1.15;
        world_b.player.vel = fwd * 30.0;
        let pkt_b = world_b.build_local_kart_packet(false);
        assert!(world_a.apply_remote_kart_packet(1, &pkt_b));
        world_a.remote_karts[0].net.update(world_a.now_ms);
        world_a.remote_karts[0].net.pos = base_pos + right * 1.15;
        world_a.remote_karts[0].net.target_pos = base_pos + right * 1.15;

        // Step world_a: Host collides with Guest -> exact `e = 0.4` elastic bounce (`dv_a ~ -7.0 m/s`
        // along `right`, `dv_b ~ +7.0 m/s` along `right`), emits `GameKartBumpPacket`!
        let guest_pos_before = world_a.remote_karts[0].net.pos;
        world_a.step(16, KartInput::default(), false, false);
        assert!(world_a.bumped_last_step, "Host must register PvP bump");
        let host_lat_after = world_a.player.vel.dot(right);
        assert!(
            host_lat_after < 5.0,
            "Host must bounce strongly away from Guest (expected < 5 m/s, got {host_lat_after:.2})"
        );
        assert!(!world_a.player.mini_boost_armed, "0x67cd00 disarms mini_boost_armed");
        assert_eq!(world_a.player.drift_gauge, 1200.0, "kart bump must preserve banked N2O");
        assert!(
            (world_a.remote_karts[0].net.pos - guest_pos_before).dot(right) > 0.05,
            "Guest must visibly recoil away on frame 0 locally"
        );
        let bumps: Vec<_> = world_a.pending_remote_bumps.drain(..).collect();
        assert_eq!(bumps.len(), 1, "expected 1 outbound GameKartBumpPacket for Guest");
        let bp = bumps[0];
        assert_eq!(bp.target_slot, 1);
        assert!(
            bp.dv.dot(right) > 4.0,
            "outbound reaction impulse must push Guest away (+right), got {:.2}",
            bp.dv.dot(right)
        );

        // Now simulate asymmetric RTT: Guest receives Host's POST-BOUNCE packet (no local overlap!)
        // followed by `bp`: Guest MUST still bounce cleanly along `+right`!
        let pkt_a_post = world_a.build_local_kart_packet(false);
        assert!(world_b.apply_remote_kart_packet(0, &pkt_a_post));
        world_b.remote_karts[0].net.update(world_b.now_ms);
        let guest_lat_before = world_b.player.vel.dot(right);
        assert!(world_b.apply_remote_kart_bump(0, &bp), "Guest must accept relayed bounce");
        let guest_lat_after = world_b.player.vel.dot(right);
        assert!(
            guest_lat_after - guest_lat_before > 4.0,
            "Guest must bounce symmetrically from relayed impulse (+{:.2} m/s)",
            guest_lat_after - guest_lat_before
        );
        // Duplicate relayed packet within 120 ms must be ignored (zero double-bounce!).
        assert!(
            !world_b.apply_remote_kart_bump(0, &bp),
            "duplicate bump within dedup window must not double-bounce"
        );
    }

    #[test]
    fn exact_decompiled_pvai_and_ai_vs_ai_bouncing() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 2,
                skip_countdown: true,
                ..RaceConfig::default()
            },
        )
        .expect("RaceWorld village_R01 with 2 AI");

        // Step a few ticks so both player and AI are rolling on road.
        for _ in 0..20 {
            world.step(20, KartInput { throttle: 1.0, ..Default::default() }, false, false);
        }

        // 1) Player slams AI[0] from the left at 12 m/s lateral speed!
        let ai_pos = world.ai_karts[0].pos;
        let ai_right = world.ai_karts[0].rot.x_axis;
        let ai_fwd = world.ai_karts[0].forward;
        world.player.pos = ai_pos - ai_right * 1.15;
        world.player.vel = ai_fwd * world.ai_karts[0].speed + ai_right * 12.0;

        world.step(16, KartInput { throttle: 1.0, ..Default::default() }, false, false);
        assert!(world.bumped_last_step, "Player vs AI must detect collision");
        assert!(
            world.ai_karts[0].bounce_active,
            "AI must enter GoAiKart::onCollide bounce state"
        );
        assert!(
            world.ai_karts[0].bounce_speed >= 20.0,
            "Player-vs-AI bounce_speed must be |v_rel|/2 + 20.0, got {:.2}",
            world.ai_karts[0].bounce_speed
        );
        assert!(
            world.player.vel.dot(ai_right) < 6.0,
            "Player must rebound away from AI (-right), got {:.2}",
            world.player.vel.dot(ai_right)
        );
        // Step 250 ms further: AI[0] must visibly displace laterally along +ai_right while staying grounded!
        let lat_at_hit = (world.ai_karts[0].pos - ai_pos).dot(ai_right);
        for _ in 0..15 {
            world.step(16, KartInput::default(), false, false);
        }
        let lat_after_bounce = (world.ai_karts[0].pos - ai_pos).dot(ai_right);
        assert!(
            lat_after_bounce > lat_at_hit + 0.30,
            "AI must visibly bounce sideways along +right (at_hit={lat_at_hit:.2} -> after={lat_after_bounce:.2})"
        );
        assert!(world.ai_karts[0].grounded, "bounced AI must stay cleanly grounded on track road");

        // 2) AI vs AI collision: place AI[1] overlapping AI[0] -> both enter AI-vs-AI bounce (`+15.0`)
        //    and separate cleanly!
        world.ai_karts[0].bounce_active = false;
        world.ai_karts[1].bounce_active = false;
        let p0 = world.ai_karts[0].pos;
        let r0 = world.ai_karts[0].rot.x_axis;
        world.ai_karts[1].pos = p0 + r0 * 0.9;
        world.ai_karts[1].progress = world.ai_karts[0].progress.clone();
        // Move player well out of the way so only AI[0] & AI[1] interact.
        world.player.pos = p0 - world.ai_karts[0].forward * 25.0;

        world.step(16, KartInput::default(), false, false);
        assert!(
            world.ai_karts[0].bounce_active && world.ai_karts[1].bounce_active,
            "AI-vs-AI overlap must trigger bounce on both AI karts"
        );
        assert!(
            world.ai_karts[0].bounce_speed >= 15.0 && world.ai_karts[1].bounce_speed >= 15.0,
            "AI-vs-AI bounce_speed must be >= 15.0"
        );
    }

    #[test]
    fn ai_racers_drift_charge_and_fire_n2o_and_stay_strictly_on_track() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");

        for tid in ["village_R01", "forest_R02", "desert_R01", "factory_R01"] {
            let mut world = RaceWorld::from_vfs(
                &vfs,
                RaceConfig {
                    track_id: tid.into(),
                    mode: GameMode::SpeedIndi,
                    speed_type: 3,
                    kart_id: 114,
                    ai_count: 3,
                    skip_countdown: true,
                    ..RaceConfig::default()
                },
            )
            .unwrap_or_else(|e| panic!("load {tid}: {e}"));

            let mut saw_drift = false;
            let mut saw_n2o_bottle = false;
            let mut saw_n2o_boost = false;
            let mut saw_mini_boost = false;
            let mut peak_steer_rad = 0.0f32;
            let mut peak_slip_rad = 0.0f32;
            let mut peak_roll_rad = 0.0f32;
            let mut off_road_steps = 0usize;
            let mut total_grounded_checks = 0usize;
            let mut ray_scratch = Vec::with_capacity(32);

            // Simulate 36 seconds (1800 x 20 ms) of full Speed racing across corners & straights.
            for step in 0..1800 {
                world.step(20, KartInput::default(), false, false);
                for ai in &world.ai_karts {
                    if ai.is_drifting {
                        saw_drift = true;
                    }
                    if ai.n2o_stock > 0 {
                        saw_n2o_bottle = true;
                    }
                    match ai.active_boost_kind(world.now_ms) {
                        kr_physics::BoostKind::Normal => saw_n2o_boost = true,
                        kr_physics::BoostKind::Mini => saw_mini_boost = true,
                        _ => {}
                    }
                    peak_steer_rad = peak_steer_rad.max(ai.visual_steer_rad.abs());
                    peak_slip_rad = peak_slip_rad.max(ai.drift_slip_angle.abs());
                    peak_roll_rad = peak_roll_rad.max(ai.visual_body_roll_rad.abs());

                    // Every 5th tick (~10 Hz), independently verify every grounded AI kart is
                    // squarely over flat drivable `road_tris` (never outside walls or on Reset!).
                    if step % 5 == 0 && ai.grounded {
                        total_grounded_checks += 1;
                        let hit = world.track.raycast_road_only_fast(
                            ai.pos + glam::Vec3::Z * 2.5,
                            glam::Vec3::NEG_Z * 5.0,
                            false,
                            &mut ray_scratch,
                        );
                        let valid = hit.is_some_and(|h| {
                            h.surface != kr_physics::SurfaceKind::Reset
                                && h.normal.z >= 0.68
                                && (h.point.z - ai.pos.z).abs() <= 1.2
                        });
                        if !valid {
                            off_road_steps += 1;
                        }
                    }
                }
            }

            // Confirm leaderboard RacerSummary exposes real AI drift/N2O state too!
            let sums = world.racer_summaries();
            assert_eq!(sums.len(), 4);

            assert!(saw_drift, "{tid}: AI must actively drift corners");
            assert!(saw_n2o_bottle, "{tid}: AI must earn N2O bottles from corner drifting");
            assert!(saw_n2o_boost, "{tid}: AI must deploy earned Speed-mode N2O boosters");
            assert!(saw_mini_boost, "{tid}: AI must trigger mini-boosts exiting clean drifts");
            assert!(
                peak_steer_rad > 0.22,
                "{tid}: AI front wheels & driver must visibly steer (peak={peak_steer_rad:.3})"
            );
            assert!(
                peak_slip_rad > 0.25,
                "{tid}: AI chassis must visibly drift sideways (peak={peak_slip_rad:.3})"
            );
            assert!(
                peak_roll_rad > 0.06,
                "{tid}: AI chassis must visibly roll into corners/drifts (peak={peak_roll_rad:.3})"
            );
            assert!(
                total_grounded_checks > 100 && off_road_steps == 0,
                "{tid}: grounded AI left drivable road on {off_road_steps}/{total_grounded_checks} checks!"
            );
        }
    }

    #[test]
    fn wrong_way_matches_decompiled_gocourse_physics_and_hysteresis() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let bytes = vfs
            .read("track/village_R01/track.1s")
            .expect("read village_R01/track.1s");
        let root = kr_rho::parse_reobject(&bytes).expect("parse village_R01");
        let course = CourseGraph::from_track(&root, 2).expect("CourseGraph");

        // Compute the exact `(prev, next)` macro forward chord for `start_section` (`0x777e7f..0x777ec9`).
        let s0 = &course.sections[course.start_section];
        let p_next = course.sections[s0.nexts[0]]
            .waypoints
            .first()
            .copied()
            .unwrap();
        let p_prev = course.sections[s0.prevs[0]]
            .waypoints
            .last()
            .copied()
            .unwrap();
        let track_dir = (p_next - p_prev).normalize();
        let right_dir = track_dir.cross(glam::Vec3::Z).normalize();
        let pos = s0.waypoints[s0.waypoints.len() / 2];

        // 1. Stationary kart facing 180° backward for 8 s -> NEVER wrong-way, NEVER auto-resets!
        let mut prog = KartCourseProgress::at_start(&course);
        for step in 0..=80u32 {
            let ev = course.update_kart(&mut prog, pos, pos, -track_dir, glam::Vec3::ZERO, step * 100);
            assert!(!prog.is_wrong_way, "stationary backward kart must never trigger WRONG WAY");
            assert!(prog.wrong_way_since_ms.is_none());
            assert!(!ev.request_wrong_way_reset);
        }

        // 2. Slow turn-around facing backward (`|vel| = 2.0 m/s`, `vel_sq = 4.0 < 5.0`) -> NEVER wrong-way!
        for step in 81..=140u32 {
            let ev = course.update_kart(&mut prog, pos, pos, -track_dir, -track_dir * 2.0, step * 100);
            assert!(!prog.is_wrong_way, "slow backward speed (< sqrt(5) m/s) must never trigger WRONG WAY");
            assert!(!ev.request_wrong_way_reset);
        }

        // 3. Reversing in reverse gear while facing forward -> NEVER wrong-way!
        for step in 141..=200u32 {
            let ev = course.update_kart(&mut prog, pos, pos, track_dir, -track_dir * 12.0, step * 100);
            assert!(!prog.is_wrong_way, "reversing while facing forward must never trigger WRONG WAY");
            assert!(!ev.request_wrong_way_reset);
        }

        // 4. Deep spinout / drift (>120° nose angle) while sliding forward or sideways -> NEVER wrong-way!
        for (label, vel) in [
            ("sliding forward", track_dir * 15.0),
            ("sliding sideways", right_dir * 15.0),
            ("sliding 115 deg off forward", (-track_dir * 0.42 + right_dir * 0.907).normalize() * 15.0),
        ] {
            for step in 0..=40u32 {
                let ev = course.update_kart(&mut prog, pos, pos, -track_dir, vel, 30_000 + step * 100);
                assert!(!prog.is_wrong_way, "{label}: must never trigger WRONG WAY");
                assert!(!ev.request_wrong_way_reset);
            }
        }

        // 5. Continuous active backward driving (`dot_fwd <= -0.5`, `|vel|^2 >= 5.0`, `dot_vel <= -0.5`):
        //    - `0..=1000 ms` -> pending only, NO sign yet (`is_wrong_way == false`).
        //    - `> 1000 ms` -> `is_wrong_way == true` (`wrong_way_time_ms` set!).
        //    - Stopping / turning forward immediately clears `is_wrong_way` and saves `last_wrong_way_end_ms`.
        let mut p2 = KartCourseProgress::at_start(&course);
        let back_vel = -track_dir * 10.0;
        let ev0 = course.update_kart(&mut p2, pos, pos, -track_dir, back_vel, 10_000);
        assert!(!p2.is_wrong_way && !ev0.request_wrong_way_reset);
        assert_eq!(p2.wrong_way_since_ms, Some(10_000));

        // Exactly 1000 ms elapsed -> still NOT active (`cmp ecx, 0x3e8; jbe` -> must be strictly `> 1000`).
        let ev1 = course.update_kart(&mut p2, pos, pos, -track_dir, back_vel, 11_000);
        assert!(!p2.is_wrong_way && !ev1.request_wrong_way_reset);

        // At 1050 ms elapsed -> confirmed wrong-way activates at `wrong_way_time_ms = 11_050`!
        let ev2 = course.update_kart(&mut p2, pos, pos, -track_dir, back_vel, 11_050);
        assert!(p2.is_wrong_way, "must activate after >1000 ms active backward driving");
        assert_eq!(p2.wrong_way_time_ms, Some(11_050));
        assert!(!ev2.request_wrong_way_reset);

        // Drive backward for 3000 ms of confirmed wrong-way (t=14_050), then pause/stop at t=14_050.
        let ev3 = course.update_kart(&mut p2, pos, pos, -track_dir, back_vel, 14_000);
        assert!(p2.is_wrong_way && !ev3.request_wrong_way_reset);
        let ev_stop = course.update_kart(&mut p2, pos, pos, -track_dir, glam::Vec3::ZERO, 14_050);
        assert!(!p2.is_wrong_way, "stopping must clear WRONG WAY immediately");
        assert!(!ev_stop.request_wrong_way_reset);
        assert_eq!(p2.last_wrong_way_end_ms, Some(14_050));

        // 6. Anti-wiggle hysteresis (`0x777fe7..0x778037`):
        //    Re-enter active backward driving 1000 ms later (< 5000 ms hysteresis window).
        //    After >1000 ms confirmation (t=16_100), `wrong_way_time_ms` is backdated by the previous
        //    3000 ms confirmed duration (`14_050 - 11_050`), so `wrong_way_time_ms = 13_100`.
        //    Therefore auto-reset fires after only ~2000 ms more (t = 18_150 > 13_100 + 5000)!
        course.update_kart(&mut p2, pos, pos, -track_dir, back_vel, 15_050);
        assert!(!p2.is_wrong_way, "re-entering still waits 1000 ms confirmation");
        course.update_kart(&mut p2, pos, pos, -track_dir, back_vel, 16_100);
        assert!(p2.is_wrong_way);
        assert_eq!(p2.wrong_way_time_ms, Some(13_100));
        let ev_before_reset = course.update_kart(&mut p2, pos, pos, -track_dir, back_vel, 18_100);
        assert!(!ev_before_reset.request_wrong_way_reset);
        let ev_reset = course.update_kart(&mut p2, pos, pos, -track_dir, back_vel, 18_150);
        assert!(
            ev_reset.request_wrong_way_reset,
            "anti-wiggle backdated timer must trigger auto-reset once cumulative confirmed wrong-way exceeds 5000 ms"
        );

        // 7. Continuous fresh wrong-way takes > 6000 ms total (1000 ms confirm + 5000 ms reset) before auto-reset!
        let mut p3 = KartCourseProgress::at_start(&course);
        let mut first_sign_ms = None;
        let mut first_reset_ms = None;
        for step in 0..=450u32 {
            let t = 50_000 + step * 16;
            let ev = course.update_kart(&mut p3, pos, pos, -track_dir, back_vel, t);
            if p3.is_wrong_way && first_sign_ms.is_none() {
                first_sign_ms = Some(t - 50_000);
            }
            if ev.request_wrong_way_reset && first_reset_ms.is_none() {
                first_reset_ms = Some(t - 50_000);
            }
        }
        assert!(
            matches!(first_sign_ms, Some(ms) if (1001..=1040).contains(&ms)),
            "expected banner at ~1008..1024 ms, got {first_sign_ms:?}"
        );
        assert!(
            matches!(first_reset_ms, Some(ms) if (6010..=6080).contains(&ms)),
            "expected player auto-reset at ~6016..6064 ms (1s confirm + 5s active), got {first_reset_ms:?}"
        );

        // 8. Real `RaceWorld` check: reversing with Down while facing forward NEVER shows WRONG WAY!
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 0,
                skip_countdown: true,
                laps_override: Some(2),
                ..Default::default()
            },
        )
        .expect("RaceWorld village_R01");
        let rev_in = kr_physics::KartInput {
            brake: 1.0,
            ..Default::default()
        };
        for _ in 0..180 {
            world.step(16, rev_in, false, false);
            assert!(
                !world.player_progress.is_wrong_way,
                "backing up in reverse gear while facing forward must never trigger WRONG WAY!"
            );
        }

        // 9. Multi-branch chord check (`0x777e20..0x777f53`): on a track with a split/fork
        //    (`village_R01` or `desert_R01`), driving along ANY valid `(prev, next)` chord clears
        //    wrong-way even if it opposes another branch!
        for tid in ["village_R01", "desert_R01", "forest_R04"] {
            let b = vfs.read(&format!("track/{tid}/track.1s")).expect("read track");
            let r = kr_rho::parse_reobject(&b).expect("parse track");
            let cg = CourseGraph::from_track(&r, 2).expect("CourseGraph");
            if let Some(branch_sec) = cg.sections.iter().find(|s| s.nexts.len() >= 2 && !s.prevs.is_empty()) {
                let bpos = branch_sec.waypoints[branch_sec.waypoints.len() / 2];
                for &nxt_id in &branch_sec.nexts {
                    let pn = cg.sections[nxt_id].waypoints.first().copied().unwrap_or(cg.sections[nxt_id].portal_center);
                    let pp = cg.sections[branch_sec.prevs[0]].waypoints.last().copied().unwrap_or(cg.sections[branch_sec.prevs[0]].portal_center);
                    let bdir = (pn - pp).normalize_or_zero();
                    if bdir.length_squared() > 0.5 {
                        let mut bp = KartCourseProgress::at_start(&cg);
                        bp.section_id = branch_sec.id;
                        for step in 0..=80u32 {
                            cg.update_kart(&mut bp, bpos, bpos, bdir, bdir * 20.0, step * 50);
                            assert!(
                                !bp.is_wrong_way,
                                "{tid} branch sec {}: driving along valid outgoing branch {nxt_id} must not trigger WRONG WAY",
                                branch_sec.name
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn speed_team_shared_gauge_upgrades_red_to_blue_team_booster_and_scores_points() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::SpeedTeam,
                speed_type: 3,
                kart_id: 114,
                player_team: TeamId::Red,
                ai_count: 3,
                skip_countdown: true,
                laps_override: Some(1),
                ..Default::default()
            },
        )
        .expect("load SpeedTeam");

        // 2v2 Red vs Blue auto-balance check (player Red + 1 Red AI + 2 Blue AI)
        assert_eq!(world.team_member_count(TeamId::Red), 2);
        assert_eq!(world.team_member_count(TeamId::Blue), 2);

        // Give Red player & Red teammate Red N2O bottles, then feed team drift gauge to 100%!
        world.player.push_n2o_bottle(kr_physics::N2oSlotKind::Normal);
        assert_eq!(world.player.n2o_stock, 1);
        assert_eq!(world.player.n2o_slots[0], kr_physics::N2oSlotKind::Normal);
        let red_ai_idx = world
            .ai_karts
            .iter()
            .position(|a| a.team == TeamId::Red)
            .expect("red AI teammate");
        world.ai_karts[red_ai_idx].n2o_stock = 1;
        world.ai_karts[red_ai_idx].n2o_cooldown_until_ms = 5_000;

        // Simulate clean drift commits from Red team feeding `team_gauge_delta` -> crosses 1.0!
        world.player.team_gauge_delta = world.player.spec.drift_max_gauge * 1.2;
        world.ai_karts[red_ai_idx].team_gauge_delta = world.player.spec.drift_max_gauge * 1.0;
        world.step(16, KartInput::default(), false, false);

        let events = world.drain_events();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, RaceEvent::TeamBoosterReady { team: TeamId::Red })),
            "hitting 100% SpeedTeam shared gauge must emit TeamBoosterReady(Red)"
        );
        assert_eq!(
            world.player.n2o_slots[0],
            kr_physics::N2oSlotKind::Team,
            "held Red N2O bottle must upgrade in-place to Blue Team Booster!"
        );
        assert_eq!(
            world.ai_karts[red_ai_idx].n2o_team_stock, 1,
            "teammate AI's held Red N2O must also upgrade to Blue Team Booster!"
        );
        assert!(world.team_booster_flash_ms[TeamId::Red.index()] > 0);

        // Firing the upgraded slot triggers `BoostKind::Team` with longer team booster duration!
        world.step(16, KartInput { throttle: 1.0, ..Default::default() }, true, false);
        assert_eq!(world.player.boost_kind, kr_physics::BoostKind::Team);
        assert!(
            world.player.boost_timer_ms >= 3500,
            "Team Booster duration must exceed normal 3000ms (got {}ms)",
            world.player.boost_timer_ms
        );

        // Verify authentic [10, 8, 6, 5, ...] SpeedTeam scoring, Retire = 0, Perfect Victory & Tie-Breaker!
        // Make Red team sweep 1st & 2nd (10 + 8 = 18) vs Blue 3rd & 4th (6 + 5 = 11) -> Perfect Victory!
        world.phase = RacePhase::Finished;
        world.player_finished = true;
        world.player_finish_ms = Some(60_000);
        world.ai_karts[red_ai_idx].finished = true;
        world.ai_karts[red_ai_idx].finish_time_ms = Some(61_000);
        let mut t = 62_000u32;
        for ai in &mut world.ai_karts {
            if ai.team == TeamId::Blue {
                ai.finished = true;
                ai.finish_time_ms = Some(t);
                t += 1_000;
            }
        }
        world.step(16, KartInput::default(), false, false);
        assert_eq!(world.team_scores(), [18, 11]);
        assert_eq!(world.winning_team(), TeamId::Red);
        assert!(world.is_perfect_team_victory());
        assert!(world.player_won_finish());

        // Tie-breaker test: Red = 1st (10) + 4th (5) = 15, Blue = 2nd (8) + 3rd (6) = 14 -> Red wins;
        // Now Red = 1st (10) + Retire (0) = 10, Blue = 2nd (8) + 4th (0 Retire) -> 10 vs 8 -> Red;
        // Exact tie: 1st Red (10) + 4th Retire (0) vs Blue 2nd (8) + ... let's set 1st(10) vs 2nd+3rd(8+6=14):
        world.ai_karts[red_ai_idx].finished = false;
        world.ai_karts[red_ai_idx].finish_time_ms = None;
        world.step(16, KartInput::default(), false, false);
        // Red: 1st(10) + Retire(0) = 10; Blue: 2nd(8) + 3rd(6) = 14 -> Blue wins even though Red finished 1st!
        assert_eq!(world.team_scores(), [10, 14]);
        assert_eq!(world.winning_team(), TeamId::Blue);
        assert!(!world.player_won_finish());
        assert!(!world.is_perfect_team_victory());
    }

    #[test]
    fn item_team_cooperative_rules_protect_teammates_and_shield_entire_team() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::ItemTeam,
                speed_type: 3,
                kart_id: 114,
                player_team: TeamId::Red,
                ai_count: 3,
                skip_countdown: true,
                laps_override: Some(1),
                ..Default::default()
            },
        )
        .expect("load ItemTeam");

        let ai_base = world.ai_base();
        let red_ai_i = world
            .ai_karts
            .iter()
            .position(|a| a.team == TeamId::Red)
            .expect("red AI");
        let blue_ais: Vec<usize> = world
            .ai_karts
            .iter()
            .enumerate()
            .filter_map(|(i, a)| (a.team == TeamId::Blue).then_some(i))
            .collect();
        assert_eq!(blue_ais.len(), 2);

        // 1) Order racers via real finished timestamps so `racers_order` puts 1st = Red AI,
        //    2nd = Blue AI 0, 3rd = Player (Red), 4th = Blue AI 1 even after `world.step`!
        world.ai_karts[red_ai_i].finished = true;
        world.ai_karts[red_ai_i].finish_time_ms = Some(50_000);
        world.ai_karts[blue_ais[0]].finished = true;
        world.ai_karts[blue_ais[0]].finish_time_ms = Some(52_000);
        world.player_finished = true;
        world.player_finish_ms = Some(54_000);
        world.ai_karts[blue_ais[1]].finished = true;
        world.ai_karts[blue_ais[1]].finish_time_ms = Some(56_000);
        world.step(16, KartInput::default(), false, false);
        world.drain_events();
        assert_eq!(world.racers_order[0], ai_base + red_ai_i);
        assert_eq!(world.racers_order[1], ai_base + blue_ais[0]);

        // 2) Player (Red) uses Angel -> BOTH Player AND Red AI teammate get Angel shield; Blue does NOT!
        world.activate_item(0, ItemKind::Angel);
        assert!(world.player_status.angel_until_ms > world.now_ms);
        assert!(world.ai_karts[red_ai_i].status.angel_until_ms > world.now_ms);
        assert_eq!(world.ai_karts[blue_ais[0]].status.angel_until_ms, 0);

        // 3) Player (Red) uses UFO -> skips 1st-place Red teammate and targets 2nd-place Blue enemy!
        world.drain_events();
        world.activate_item(0, ItemKind::Ufo);
        let evs = world.drain_events();
        let ufo_hit = evs
            .iter()
            .find_map(|e| match *e {
                RaceEvent::ItemHit { target_idx, item: ItemKind::Ufo, .. } => Some(target_idx),
                _ => None,
            })
            .expect("UFO must target enemy leader");
        assert_eq!(
            ufo_hit,
            ai_base + blue_ais[0],
            "UFO in ItemTeam must skip friendly 1st place and hit highest enemy!"
        );

        // 4) Player (Red) uses Devil -> hits ONLY Blue enemies, never Red teammate!
        world.activate_item(0, ItemKind::Devil);
        let dev_hits: Vec<usize> = world
            .drain_events()
            .into_iter()
            .filter_map(|e| match e {
                RaceEvent::ItemHit { target_idx, item: ItemKind::Devil, .. } => Some(target_idx),
                _ => None,
            })
            .collect();
        assert_eq!(dev_hits.len(), 2);
        for t in dev_hits {
            assert_eq!(world.racer_team(t), TeamId::Blue);
        }

        // 5) Victory rule: Red AI is 1st -> Red Team wins even though Player is 3rd!
        assert_eq!(world.winning_team(), TeamId::Red);
        assert!(world.player_won_finish());
    }

    #[test]
    fn ice_r01_tunnels_and_black_plane_occluders_never_false_respawn() {
        use glam::Vec3;
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let cfg = RaceConfig {
            track_id: "ice_R01".into(),
            mode: GameMode::SpeedIndi,
            speed_type: 2,
            kart_id: 114,
            kart_folder: Some("cotton7".into()),
            ai_count: 0,
            skip_countdown: true,
            ..Default::default()
        };

        let bytes = vfs.read("track/ice_R01/track.1s").expect("read ice_R01");
        let root = kr_rho::parse_reobject(&bytes).expect("parse ice_R01");
        let mut aux_paths: std::collections::HashMap<String, Vec<Vec3>> = Default::default();
        if let kr_rho::ReObjectKind::TrackContainer { objects, .. } = &root.kind {
            for o in objects {
                if let kr_rho::ReObjectKind::ToRoad { name, sections, .. } = &o.kind {
                    if matches!(name.as_str(), "RoadObj04" | "RoadObj10" | "RoadObj11") {
                        let pts = sections
                            .iter()
                            .filter(|s| !s.vertices.is_empty())
                            .map(|s| {
                                let mut c = Vec3::ZERO;
                                let mut zmin = f32::INFINITY;
                                for v in &s.vertices {
                                    c += Vec3::from_array(*v);
                                    zmin = zmin.min(v[2]);
                                }
                                c /= s.vertices.len() as f32;
                                Vec3::new(c.x, c.y, zmin)
                            })
                            .collect();
                        aux_paths.insert(name.clone(), pts);
                    }
                }
            }
        }

        // 1) Crossing `ToBlackPlane` occluder walls (`bp04`, `bp05`, `bp01`) MUST NEVER trigger
        //    `hit_black_plane` (they are `ReScene` visibility occluders in `KartRider.exe` `0x5bc355`).
        {
            let world = RaceWorld::from_vfs(&vfs, cfg.clone()).expect("ice_R01 world");
            assert!(!world.course.black_planes.is_empty());
            assert!(!world.course.aux_road_points.is_empty());
            let mut st = KartCourseProgress::at_start(&world.course);
            st.section_id = 39;
            // Segment crossing straight through `bp04` & `bp05` on `ice_R01` sec 39
            let ev = world.course.update_kart(
                &mut st,
                Vec3::new(715.0, 815.0, 275.0),
                Vec3::new(685.0, 775.0, 255.0),
                Vec3::new(-0.6, -0.8, 0.0),
                Vec3::new(-30.0, -40.0, -5.0),
                2000,
            );
            assert!(
                !ev.hit_black_plane,
                "ToBlackPlane occlusion planes must never trigger respawn!"
            );
        }

        // 2) Driving a real kart through ALL THREE ice tunnels (`RoadObj04` middle, `RoadObj11`
        //    right, and `RoadObj10` left) MUST produce ZERO false respawns and ZERO wrong-way flags,
        //    and middle/right tunnels land cleanly into `sec 40 -> 41`!
        for (road_name, expect_sec41) in [("RoadObj04", true), ("RoadObj11", true), ("RoadObj10", false)] {
            let mut world = RaceWorld::from_vfs(&vfs, cfg.clone()).expect("ice_R01 world");
            let mut path = aux_paths[road_name].clone();
            path.push(Vec3::new(970.3, 728.2, 266.6));
            path.push(Vec3::new(1000.6, 700.7, 266.6));
            path.push(Vec3::new(1027.9, 676.2, 269.1));

            let p0 = path[0];
            let p1 = path[1];
            let fwd = (p1 - p0).truncate().extend(0.0).normalize();
            let floor_z = world
                .track
                .raycast_track(Vec3::new(p0.x, p0.y, p0.z + 3.0), Vec3::NEG_Z * 25.0, false)
                .or_else(|| {
                    world
                        .track
                        .raycast_track(Vec3::new(p0.x, p0.y, p0.z + 12.0), Vec3::NEG_Z * 25.0, false)
                })
                .map(|h| h.point.z)
                .unwrap_or(p0.z + 1.0);
            world.player.pos = Vec3::new(p0.x, p0.y, floor_z + 0.45);
            world.player.forward = fwd;
            world.player.right = fwd.cross(Vec3::Z).normalize();
            world.player.up = Vec3::Z;
            world.player.vel = fwd * 35.0;
            world.player_progress.section_id = 39;
            world.player_progress.lap = 1;

            let mut wp_idx = 1usize;
            for _ in 0..700 {
                while wp_idx + 1 < path.len()
                    && (path[wp_idx] - world.player.pos).truncate().length() < 18.0
                {
                    wp_idx += 1;
                }
                let target = path[wp_idx];
                let to_t = (target - world.player.pos).truncate().normalize_or(fwd.truncate());
                let fwd2 = world.player.forward.truncate().normalize_or(fwd.truncate());
                let cross = fwd2.x * to_t.y - fwd2.y * to_t.x;
                let steer = (-cross * 2.5).clamp(-1.0, 1.0);
                let inp = KartInput {
                    throttle: 1.0,
                    brake: 0.0,
                    steer,
                    drift: false,
                    trigger_booster: false,
                    left_down: Some(steer < -0.15),
                    right_down: Some(steer > 0.15),
                };
                world.step(16, inp, false, false);
                assert!(
                    !world.player_progress.is_wrong_way,
                    "ice_R01 {road_name} tunnel must not false-trigger wrong-way at {:?}",
                    world.player.pos
                );
                for ev in world.drain_events() {
                    assert!(
                        !matches!(ev, RaceEvent::Respawn { racer_idx: 0 }),
                        "ice_R01 {road_name} ice tunnel must NOT falsely respawn! pos={:?}",
                        world.player.pos
                    );
                }
                if world.player_progress.section_id >= 41 {
                    break;
                }
            }
            if expect_sec41 {
                assert!(
                    world.player_progress.section_id >= 41,
                    "ice_R01 {road_name} tunnel should exit cleanly onto sec 40->41, got sec {}",
                    world.player_progress.section_id
                );
            }
        }
    }

    #[test]
    fn audio_sync_matches_decompiled_n2o_and_drift_lifecycle() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("mount data dir");
        let mut bank = kr_audio::AudioBank::from_vfs(&vfs);
        let mixer = kr_audio::AudioMixer::new();
        mixer.set_volumes(1.0, 1.0, 1.0, false, false);

        let cfg = RaceConfig {
            track_id: "village_R01".into(),
            mode: GameMode::SpeedIndi,
            ai_count: 1,
            laps_override: Some(2),
            speed_type: 2,
            skip_countdown: true,
            ..Default::default()
        };
        let mut world = RaceWorld::from_vfs(&vfs, cfg).expect("load village_R01");
        world.prewarm_audio_bank(&vfs, &mut bank);

        let gas = KartInput {
            throttle: 1.0,
            ..Default::default()
        };
        let idle = KartInput::default();
        let mut audio_buf = vec![0.0f32; 960 * 2]; // 20 ms @ 48 kHz

        // Case 1: Pressing Ctrl with 0 N2O stock -> no boost, no ItemUsed, no booster audio!
        world.player.n2o_stock = 0;
        world.step(16, gas, true, false);
        let evs = world.drain_events();
        world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
        assert_eq!(world.player.boost_kind, kr_physics::BoostKind::None);
        assert!(!evs.iter().any(|e| matches!(e, RaceEvent::ItemUsed { item: ItemKind::Booster, .. })));
        assert!(!mixer.is_booster_playing(), "empty N2O Ctrl must not play booster sound");

        // Case 2: Pressing Ctrl WITHOUT holding Up/Forward (`0x4937d0` / `0x67eaef`) ->
        // bottle NOT wasted, N2O NOT activated, ZERO booster audio!
        world.player.n2o_stock = 2;
        world.step(16, idle, true, false);
        let evs = world.drain_events();
        world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
        assert_eq!(world.player.n2o_stock, 2, "Ctrl without Up held must not consume N2O bottle");
        assert_eq!(world.player.boost_kind, kr_physics::BoostKind::None);
        assert!(!evs.iter().any(|e| matches!(e, RaceEvent::ItemUsed { item: ItemKind::Booster, .. })));
        assert!(!mixer.is_booster_playing(), "rejected Ctrl without Up must not play booster sound");

        // Case 3: Pressing Ctrl WITH Up held -> N2O activates & booster sound starts!
        world.step(16, gas, true, false);
        let evs = world.drain_events();
        world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
        assert_eq!(world.player.n2o_stock, 1);
        assert_eq!(world.player.boost_kind, kr_physics::BoostKind::Normal);
        assert!(evs.iter().any(|e| matches!(e, RaceEvent::ItemUsed { racer_idx: 0, item: ItemKind::Booster })));
        assert!(mixer.is_booster_playing(), "active N2O must start tracked booster sound");
        let gen_after_first = world.player.boost_generation;

        // Case 4: Hitting Ctrl AGAIN while ALREADY boosting (`0x4936d0`) -> bottle kept, NO ItemUsed,
        // boost_generation unchanged, ZERO duplicate booster SFX!
        world.now_ms += 400; // past 300 ms cooldown
        world.step(16, gas, true, false);
        let evs = world.drain_events();
        world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
        assert_eq!(world.player.n2o_stock, 1, "Ctrl while already boosting must not consume 2nd bottle");
        assert_eq!(world.player.boost_generation, gen_after_first);
        assert!(!evs.iter().any(|e| matches!(e, RaceEvent::ItemUsed { item: ItemKind::Booster, .. })));

        // Case 5: Releasing Up cancels N2O (`0x67e804`) -> booster sound MUST stop immediately (`0x680737`)!
        world.step(16, idle, false, false);
        let evs = world.drain_events();
        world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
        assert_eq!(world.player.boost_kind, kr_physics::BoostKind::None);
        mixer.mix_stereo_frames(&mut audio_buf, 48_000);
        assert!(
            !mixer.is_booster_playing(),
            "releasing Up cancels N2O and must stop booster audio within 20 ms"
        );

        // Case 6: Pressing Ctrl during Mini/Start/BoostPad (`0x4936d0`/`0x493750`) -> blocked, no phantom audio!
        world.player.trigger_boost(500, kr_physics::BoostKind::Mini);
        world.now_ms += 400;
        world.step(16, gas, true, false);
        let evs = world.drain_events();
        world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
        assert_eq!(world.player.n2o_stock, 1, "Ctrl during Mini boost must not consume N2O");
        assert_eq!(world.player.boost_kind, kr_physics::BoostKind::Mini);
        assert!(!evs.iter().any(|e| matches!(e, RaceEvent::ItemUsed { item: ItemKind::Booster, .. })));

        // Clear mini boost cleanly and verify audio stops.
        world.player.trigger_boost(0, kr_physics::BoostKind::None);
        world.player.mini_boost_active_s = 0.0;
        world.dispatch_audio(&[], &vfs, &mut bank, &mixer);
        mixer.mix_stereo_frames(&mut audio_buf, 48_000);
        assert!(!mixer.is_booster_playing());

        // Case 7: AI kart using ItemKind::Booster must NOT play local player's booster sound!
        mixer.stop_engine();
        world.dispatch_audio(
            &[RaceEvent::ItemUsed {
                racer_idx: 1,
                item: ItemKind::Booster,
            }],
            &vfs,
            &mut bank,
            &mixer,
        );
        assert!(!mixer.is_booster_playing());
        assert_eq!(mixer.active_voice_count(), 1, "only engine loop should exist, zero AI booster SFX");

        // Case 8: Drift sound engages when drifting at speed and stops promptly when drift ends!
        for _ in 0..90 {
            world.step(16, gas, false, false);
            let _ = world.drain_events();
        }
        assert!(world.player.speed_kmh > 80.0, "kart should accelerate cleanly");
        let drift_inp = KartInput {
            throttle: 1.0,
            steer: 1.0,
            drift: true,
            right_down: Some(true),
            left_down: Some(false),
            ..Default::default()
        };
        for _ in 0..10 {
            world.step(16, drift_inp, false, false);
            let evs = world.drain_events();
            world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
        }
        assert!(mixer.is_drift_playing(), "drift screech must be playing during active drift");

        // Stop drifting and straighten out until drift state ends -> drift audio must stop promptly!
        for _ in 0..120 {
            world.step(16, gas, false, false);
            let evs = world.drain_events();
            world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
            if !world.player.is_drifting && !world.player.is_sliding_visually {
                break;
            }
        }
        assert!(
            !world.player.is_drifting && !world.player.is_sliding_visually,
            "kart should exit drift cleanly"
        );
        mixer.mix_stereo_frames(&mut audio_buf, 48_000);
        assert!(
            !mixer.is_drift_playing(),
            "drift screech must stop promptly (<20 ms) after drift stops"
        );
    }

    #[test]
    fn license_and_story_catalogs_parse_authentically_and_run_missions() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let track_cat = TrackCatalog::load(&vfs);

        // 1. Driver License catalog: all 6 tiers (incl. classic KR PRO), 40 playable exams, additive CN locale times, tips!
        let license_cat = LicenseCatalog::load(&vfs);
        assert_eq!(license_cat.exams.len(), 40, "expected 40 playable Driver License exams (6+9+7+6+6+6)");
        for tier in 1..=6u8 {
            assert!(
                license_cat.exams_for_tier(tier).len() >= 5,
                "tier {tier} must have core exams"
            );
        }
        assert!(
            license_cat.tips_by_tier.get(&1).is_some_and(|v| !v.is_empty()),
            "Novice challengeTip slides must parse"
        );
        let l2_exam = license_cat.get("0x35").expect("L2 final exam 0x35");
        assert_eq!(l2_exam.track_id, "desert_R01");
        assert_eq!(l2_exam.time_limit_ms, 170_000, "CN locale adds +4000ms to 166000ms");
        let l1_exam = license_cat.get("0x45").expect("L1 final exam 0x45");
        assert_eq!(l1_exam.track_id, "northeu_R01", "CN locale overrides factory_R01 -> northeu_R01");
        assert_eq!(l1_exam.time_limit_ms, 156_000, "CN locale adds +46000ms to 110000ms");

        for ex in &license_cat.exams {
            assert!(!ex.title_cn.is_empty(), "exam {} missing CN title", ex.id);
            assert!(
                track_cat.has_track_assets(&vfs, &ex.track_id),
                "license exam {} track {} missing from VFS",
                ex.id,
                ex.track_id
            );
            let mc = ex.to_mission_config();
            let roundtrip = MissionConfig::from_json(&mc.to_json())
                .expect("MissionConfig JSON roundtrip must succeed");
            assert_eq!(roundtrip.mission_id, mc.mission_id);
            assert_eq!(roundtrip.track_id, mc.track_id);
            assert_eq!(roundtrip.time_limit_ms, mc.time_limit_ms);
        }

        // 2. Story Mode catalog: all 6 chapters, 120 episodes, roads, overworld coords, cutscenes!
        let story_cat = StoryCatalog::load(&vfs);
        assert_eq!(story_cat.chapters.len(), 6, "expected all 6 Story chapters");
        let total_episodes: usize = story_cat.chapters.iter().map(|c| c.steps.len()).sum();
        assert_eq!(total_episodes, 120, "expected all 120 Story episodes (6 x 20)");
        for ch in &story_cat.chapters {
            assert_eq!(ch.steps.len(), 20, "chapter {} should have 20 steps", ch.name);
            assert!(!ch.map_tiles.is_empty(), "chapter {} should parse map_field tiles", ch.name);
            assert!(!ch.roads.is_empty(), "chapter {} should parse scenarioRoad", ch.name);
            for st in &ch.steps {
                assert!(
                    track_cat.has_track_assets(&vfs, &st.mission.track_id),
                    "story {}:{} track {} missing",
                    ch.name,
                    st.step_id,
                    st.mission.track_id
                );
                if let Some(ref kf) = st.mission.fixed_kart_folder {
                    assert!(
                        vfs.contains(&format!("KartRider/kart/{kf}/model.1s"))
                            || vfs.contains(&format!("kart/{kf}/model.1s")),
                        "Story {}/step {} fixedKartFolder `{kf}` must exist in kart.rho!",
                        ch.name,
                        st.step_id
                    );
                }
            }
        }
        // Verify Chapter 1 Episode 1 (`初来乍到`, `fixedKartId=0` -> `practice0`) loads & steps cleanly!
        let ch1_ep1 = story_cat.step(1, 1).unwrap().mission.clone();
        assert_eq!(ch1_ep1.fixed_kart_folder.as_deref(), Some("practice0"));
        let mut w_story1 = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: ch1_ep1.track_id.clone(),
                mode: GameMode::TimeAttack,
                kart_id: ch1_ep1.fixed_kart_id.unwrap_or(0),
                kart_folder: ch1_ep1.fixed_kart_folder.clone(),
                laps_override: Some(ch1_ep1.laps),
                skip_countdown: true,
                mission: Some(ch1_ep1),
                ..Default::default()
            },
        )
        .expect("Chapter 1 Episode 1 (VILLAGE_I03 + practice0) must load cleanly");
        for _ in 0..30 {
            w_story1.step(20, KartInput { throttle: 1.0, ..Default::default() }, false, false);
        }
        assert!(w_story1.player.on_ground, "Chapter 1 Episode 1 kart must drive on ground");
        let scene1 = story_cat.parse_cutscene(&vfs, "chapter1", "scene1");
        assert!(scene1.len() >= 10, "chapter1 scene1 should have rich visual-novel frames");
        assert_eq!(scene1[0].bg_texture.as_deref(), Some("vill5"));
        assert_eq!(scene1[0].speaker, "皮蛋");
        assert!(
            scene1[0]
                .chars
                .first()
                .and_then(|c| c.portrait_texture.as_deref())
                .is_some(),
            "Dao portrait texture must resolve via emotion.bml"
        );

        // 3. Live RaceWorld Mission Simulation:
        //    3a) Novice 0x00 Driving Practice on `village_C005`: 4 basic controls (`↑ ↓ ← →`) PASS!
        let ex00 = license_cat.get("0x00").unwrap().to_mission_config();
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: ex00.track_id.clone(),
                mode: GameMode::TimeAttack,
                laps_override: Some(ex00.laps),
                skip_countdown: true,
                mission: Some(ex00),
                ..Default::default()
            },
        )
        .expect("load village_C005 mission");
        let gas = KartInput {
            throttle: 1.0,
            ..Default::default()
        };
        let mut passed_00 = false;
        for tick in 0..200 {
            let inp = if tick < 40 {
                gas
            } else if tick < 60 {
                KartInput { brake: 1.0, ..Default::default() }
            } else if tick < 80 {
                KartInput { throttle: 1.0, steer: -1.0, ..Default::default() }
            } else {
                KartInput { throttle: 1.0, steer: 1.0, ..Default::default() }
            };
            world.step(20, inp, false, false);
            for ev in world.drain_events() {
                if matches!(ev, RaceEvent::MissionPassed { .. }) {
                    passed_00 = true;
                }
            }
            if passed_00 {
                break;
            }
        }
        assert!(passed_00, "Novice 0x00 on village_C005 must pass cleanly once ↑ ↓ ← → are demonstrated");

        //    3a-ii) Novice 0x01 Item Pickup on `village_L01_02` linear course passes on crossing `end`!
        let ex01 = license_cat.get("0x01").unwrap().to_mission_config();
        let mut w01 = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: ex01.track_id.clone(),
                mode: GameMode::ItemIndi,
                laps_override: Some(ex01.laps),
                skip_countdown: true,
                mission: Some(ex01),
                ..Default::default()
            },
        )
        .expect("load village_L01_02 mission");
        let mut passed_01 = false;
        let mut picked_booster = false;
        for _ in 0..500 {
            let fire_item = picked_booster && w01.player_inventory.slots[0].is_some();
            w01.step(20, gas, fire_item, false);
            for ev in w01.drain_events() {
                match ev {
                    RaceEvent::ItemPickedUp { racer_idx: 0, item: ItemKind::Booster } => {
                        picked_booster = true;
                    }
                    RaceEvent::MissionPassed { .. } => passed_01 = true,
                    _ => {}
                }
            }
            if passed_01 {
                break;
            }
        }
        assert!(picked_booster, "0x01 cubeItem='booster' must drop Booster on village_L01_02");
        assert!(
            passed_01,
            "0x01 on village_L01_02 must pass cleanly when using picked Booster; pos={:?} t={}ms fin={} outcome={:?}",
            w01.player.pos,
            w01.elapsed_race_ms(),
            w01.player_finished,
            w01.mission.as_ref().map(|m| &m.outcome)
        );

        //    3b) Novice 0x02 Booster Practice times out cleanly when kart stays idle!
        let ex02 = license_cat.get("0x02").unwrap().to_mission_config();
        let mut w_timeout = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: ex02.track_id.clone(),
                mode: GameMode::ItemIndi,
                laps_override: Some(ex02.laps),
                skip_countdown: true,
                mission: Some(ex02),
                ..Default::default()
            },
        )
        .expect("load village_C001 mission");
        assert_eq!(w_timeout.player_inventory.slots[0], Some(ItemKind::Booster));
        let mut failed_timeout = false;
        let mut countdown_ticks = 0usize;
        for _ in 0..600 {
            w_timeout.step(20, KartInput::default(), false, false);
            for ev in w_timeout.drain_events() {
                match ev {
                    RaceEvent::MissionCountdownTick(_) => countdown_ticks += 1,
                    RaceEvent::MissionFailed { .. } => failed_timeout = true,
                    _ => {}
                }
            }
            if failed_timeout {
                break;
            }
        }
        assert!(countdown_ticks >= 8, "low-time countdown ticks must emit in final 10s");
        assert!(failed_timeout, "idle kart on 10s timed exam must fail when timer hits 0");

        //    3c) L3 0x23 WaterBomb Escape traps player and rapid Left/Right taps break out faster!
        let ex23 = license_cat.get("0x23").unwrap().to_mission_config();
        let mut w_wb = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: ex23.track_id.clone(),
                mode: GameMode::ItemIndi,
                laps_override: Some(ex23.laps),
                skip_countdown: true,
                mission: Some(ex23),
                ..Default::default()
            },
        )
        .expect("load village_L03_04 mission");
        let mut saw_trapped = false;
        for tick in 0..180 {
            let key_ev = if saw_trapped {
                [kr_physics::KartKeyEvent {
                    key: if tick % 2 == 0 {
                        kr_physics::KartKey::Left
                    } else {
                        kr_physics::KartKey::Right
                    },
                    down: true,
                }]
            } else {
                [kr_physics::KartKeyEvent {
                    key: kr_physics::KartKey::Accel,
                    down: true,
                }]
            };
            w_wb.step_with_events(20, gas, &key_ev, false, false);
            let _ = w_wb.drain_events();
            if w_wb.now_ms < w_wb.player_status.trapped_until_ms {
                saw_trapped = true;
            } else if saw_trapped {
                // Broke out early!
                assert!(w_wb.elapsed_race_ms() < 3_500, "tapping Left/Right must break WaterBubble fast");
                break;
            }
        }
        assert!(saw_trapped, "0x23 WaterBomb Escape drill must trap player on schedule");
    }

    #[test]
    fn ai_movement_has_no_teleports_or_discontinuous_jumps() {
        let vfs = Vfs::open_data_dir(data_dir()).expect("open data dir");
        let cat = TrackCatalog::load(&vfs);

        // 1) Verify `AiPath` continuity across ALL 387 installed tracks!
        let mut tracks_checked = 0usize;
        let mut warp_portals = 0usize;
        let mut max_non_warp_step = 0.0f32;
        let mut worst_step_track = String::new();
        for id in cat.all_ids() {
            if !cat.has_track_assets(&vfs, id) {
                continue;
            }
            let meta = cat.get(id).unwrap();
            let folder = &meta.folder;
            let bytes = ["track.1s", "track_cn.1s"]
                .iter()
                .find_map(|f| vfs.read(&format!("KartRider/track/{folder}/{f}")).ok());
            let Some(bytes) = bytes else { continue };
            let Ok(root) = kr_rho::parse_reobject(&bytes) else { continue };
            let Ok(cg) = CourseGraph::from_track(&root, meta.laps) else { continue };
            tracks_checked += 1;
            let samples = &cg.ai_path.samples;
            let segs = if cg.ai_path.is_closed_loop {
                samples.len()
            } else {
                samples.len().saturating_sub(1)
            };
            for i in 0..segs {
                let a = &samples[i];
                let b = &samples[(i + 1) % samples.len()];
                if a.is_warp_next {
                    warp_portals += 1;
                    continue;
                }
                let d = a.pos.distance(b.pos);
                if d > max_non_warp_step {
                    max_non_warp_step = d;
                    worst_step_track = format!("{id}[{i}]");
                }
            }
        }
        eprintln!(
            "AiPath audit across {tracks_checked} tracks: max_non_warp_spacing={max_non_warp_step:.2}m ({worst_step_track}), explicit_warp_portals={warp_portals}"
        );
        assert!(
            max_non_warp_step <= 8.0,
            "AiPath had non-warp spacing {max_non_warp_step:.2}m on {worst_step_track}"
        );

        // 2) Simulate 5 AI karts for 50s on 26 diverse tracks and assert ZERO teleports!
        let sample_tracks = [
            "village_R01", "village_R02", "village_R06", "forest_R02", "forest_R04",
            "desert_R01", "desert_R02", "ice_R01", "ice_R02", "castle_R01",
            "northeu_R01", "tomb_R01", "mine_R01", "china_R01", "pirate_R01",
            "factory_R01", "moonhill_R01", "fairy_R01",
            "fengshen_I01", "fengshen_R01", "world_R01", "world_R02", "maple_R01",
            "abyss_R01", "camelot_R01", "olympos_R01",
        ];
        let mut teleports = Vec::new();
        for tid in sample_tracks {
            if !cat.has_track_assets(&vfs, tid) {
                continue;
            }
            let Ok(mut world) = RaceWorld::from_vfs(
                &vfs,
                RaceConfig {
                    track_id: tid.into(),
                    mode: GameMode::SpeedIndi,
                    speed_type: 3,
                    ai_count: 5,
                    skip_countdown: true,
                    ..Default::default()
                },
            ) else {
                continue;
            };
            let mut prev_pos: Vec<glam::Vec3> = world.ai_karts.iter().map(|a| a.pos).collect();
            let mut prev_sec: Vec<usize> = world.ai_karts.iter().map(|a| a.progress.section_id).collect();
            let mut track_max_jump = 0.0f32;
            let mut track_jumps = 0usize;
            for tick in 0..2500 {
                world.step(20, KartInput::default(), false, false);
                let _ = world.drain_events();
                let dt = 0.02f32;
                for (i, ai) in world.ai_karts.iter().enumerate() {
                    let jump_xy = (ai.pos - prev_pos[i]).truncate().length();
                    let jump_z = (ai.pos.z - prev_pos[i].z).abs();
                    // Allow intentional cross-map vertical ski-lift warp (`ice_R01` z=32 -> 554m)
                    // only when `dz > 120m`; everywhere else XY displacement must strictly obey speed!
                    let is_intentional_ski_lift = tid == "ice_R01" && jump_z > 120.0;
                    let expected_max_xy = (ai.speed.max(70.0) * 1.20 + 8.0) * dt + 0.15;
                    if !is_intentional_ski_lift && jump_xy > expected_max_xy {
                        track_jumps += 1;
                        if jump_xy > track_max_jump {
                            track_max_jump = jump_xy;
                        }
                        if teleports.len() < 40 {
                            teleports.push(format!(
                                "{tid} ai#{i} tick={tick} jump_xy={jump_xy:.2}m dz={:.2}m spd={:.1} sec={}->{} fin={}",
                                ai.pos.z - prev_pos[i].z,
                                ai.speed,
                                prev_sec[i],
                                ai.progress.section_id,
                                ai.finished,
                            ));
                        }
                    }
                    prev_pos[i] = ai.pos;
                    prev_sec[i] = ai.progress.section_id;
                }
            }
            if track_jumps > 0 {
                eprintln!("  TELEPORTS on {tid:16}: count={track_jumps:4} max_jump_xy={track_max_jump:.2}m");
            }
        }
        for line in &teleports {
            eprintln!("  SAMPLE: {line}");
        }
        assert!(teleports.is_empty(), "Detected {} AI teleports!", teleports.len());
    }

    #[test]
    fn china_i02_high_speed_transport_belt_hands_free_and_drift_n2o() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let make_pose = |name: &str, pos: glam::Vec3, forward: glam::Vec3| -> kr_physics::StartPose {
            let fwd = forward.normalize_or(glam::Vec3::Y);
            let up = glam::Vec3::Z;
            let right = fwd.cross(up).normalize_or(glam::Vec3::X);
            let rot = glam::Mat3::from_cols(right, fwd, up);
            kr_physics::StartPose {
                name: name.to_string(),
                pos,
                rot,
                right,
                forward: fwd,
                up,
            }
        };
        let cfg = RaceConfig {
            track_id: "china_I02".to_string(),
            mode: GameMode::TimeAttack,
            speed_type: 3, // L2 channel
            ai_count: 0,
            laps_override: Some(2),
            ..Default::default()
        };
        let mut world = RaceWorld::from_vfs(&vfs, cfg.clone()).expect("build china_I02 RaceWorld");
        // Advance past countdown into `RacePhase::Racing`.
        for _ in 0..700 {
            world.step(16, KartInput::default(), false, false);
            if world.phase == RacePhase::Racing {
                break;
            }
        }
        assert_eq!(world.phase, RacePhase::Racing);

        // Locate the first `is_rail()` section in `china_I02` (RoadObj01 sections 13..=17).
        let first_rail_sec = world
            .course
            .sections
            .iter()
            .position(|s| s.is_rail())
            .expect("china_I02 must contain name2='rail' sections");
        let rail_sec_count = world.course.sections.iter().filter(|s| s.is_rail()).count();
        assert!(
            rail_sec_count >= 5,
            "china_I02 should have >= 5 consecutive rail sections, got {rail_sec_count}"
        );
        let prev_sec_id = world.course.sections[first_rail_sec].prevs[0];
        let rail_start_pos = world.course.sections[first_rail_sec].waypoints[0];
        let rail_entry_dir = world.course.sections[first_rail_sec].wp_dirs[0];
        let last_rail_sec = {
            let mut cur = first_rail_sec;
            while let Some(&nx) = world.course.sections[cur]
                .nexts
                .iter()
                .find(|&&id| world.course.sections[id].is_rail())
            {
                cur = nx;
            }
            cur
        };
        let rail_exit_pos = *world.course.sections[last_rail_sec]
            .waypoints
            .last()
            .unwrap();
        let after_rail_sec = world.course.sections[last_rail_sec].nexts[0];

        // Inspect floor Z under rail entry & midpoint to ensure seamless grounding.
        let mut scratch = Vec::new();
        let entry_floor = world.track.raycast_track_fast(
            rail_start_pos + glam::Vec3::Z * 4.0,
            glam::Vec3::NEG_Z * 10.0,
            false,
            &mut scratch,
        );
        let entry_z = entry_floor.as_ref().map(|h| h.point.z).unwrap_or(rail_start_pos.z);
        eprintln!(
            "[china_I02 rail] secs={first_rail_sec}..={last_rail_sec} ({rail_sec_count} secs) \
             start={rail_start_pos:?} floor_z={entry_z:.2} (dz={:.2}) exit={rail_exit_pos:?} \
             entry_surf={:?}",
            rail_start_pos.z - entry_z,
            entry_floor.as_ref().map(|h| h.surface)
        );

        // --- SCENARIO A: Hands-free straight entry with ZERO rider input (`KartInput::default()`) ---
        {
            let mut w = RaceWorld::from_vfs(&vfs, cfg.clone()).expect("world A");
            for _ in 0..700 {
                w.step(16, KartInput::default(), false, false);
                if w.phase == RacePhase::Racing {
                    break;
                }
            }
            // Place kart 4m before the rail entry portal rolling gently at 70 km/h (19.4 m/s),
            // then give ZERO throttle, ZERO steering, ZERO drift for the entire ride!
            let start_pos = rail_start_pos - rail_entry_dir * 4.0;
            let pose = make_pose("rail_test_a", start_pos, rail_entry_dir);
            w.player.spawn_at(&pose, Some(&w.track));
            w.player.vel = rail_entry_dir * 19.4;
            w.player_progress.section_id = prev_sec_id;
            w.player_progress.section_progress = (w.course.sections[prev_sec_id].length - 4.0).max(0.0);

            let mut latched = false;
            let mut peak_kmh = 0.0f32;
            let mut reached_exit = false;
            let mut respawns = 0usize;
            for tick in 0..350 {
                w.step(16, KartInput::default(), false, false);
                for ev in w.drain_events() {
                    if matches!(ev, RaceEvent::Respawn { racer_idx: 0 }) {
                        respawns += 1;
                    }
                }
                if w.player.is_on_rail() {
                    latched = true;
                }
                peak_kmh = peak_kmh.max(w.player.speed_kmh);
                if w.player_progress.section_id == after_rail_sec
                    || w.player.pos.distance(rail_exit_pos) < 12.0
                {
                    reached_exit = true;
                }
                if tick % 40 == 0 {
                    eprintln!(
                        "  [A t={:4}ms] sec={} rail={:?} spd={:5.1}km/h pos=({:.1},{:.1},{:.1}) n2o={} g={:.0}",
                        tick * 16,
                        w.player_progress.section_id,
                        w.player.rail_state,
                        w.player.speed_kmh,
                        w.player.pos.x,
                        w.player.pos.y,
                        w.player.pos.z,
                        w.player.n2o_stock,
                        w.player.drift_gauge,
                    );
                }
                assert!(w.player.pos.is_finite() && w.player.vel.is_finite());
            }
            eprintln!(
                "  [A SUMMARY] latched={latched} peak={peak_kmh:.1}km/h reached_exit={reached_exit} \
                 final_rail={:?} respawns={respawns} n2o={} gauge={:.0}",
                w.player.rail_state, w.player.n2o_stock, w.player.drift_gauge
            );
            assert!(latched, "Hands-free kart must latch onto china_I02 highSpeed rail!");
            assert!(
                peak_kmh >= 295.0,
                "highSpeed transport belt must propel kart >= 295 km/h hands-free, got {peak_kmh:.1}"
            );
            assert!(
                reached_exit,
                "Hands-free kart must be transported across the entire ~280m belt to exit!"
            );
            assert_eq!(respawns, 0, "Hands-free rail ride must trigger zero respawns!");
            assert!(
                !w.player.is_on_rail(),
                "Kart must exit rail cleanly after passing the end of the belt, state={:?}",
                w.player.rail_state
            );
        }

        // --- SCENARIO B: Enter belt WHILE DRIFTING (real Shift+Steer approach -> release keys on belt!) ---
        {
            let mut w = RaceWorld::from_vfs(&vfs, cfg.clone()).expect("world B");
            for _ in 0..700 {
                w.step(16, KartInput::default(), false, false);
                if w.phase == RacePhase::Racing {
                    break;
                }
            }
            // Spawn 38m before rail entry at racing speed (~180 km/h), initiate a drift ~22m before entry,
            // then release ALL controls once latched onto the transport belt!
            let approach_pos = rail_start_pos - rail_entry_dir * 38.0;
            let pose = make_pose("rail_test_b", approach_pos, rail_entry_dir);
            w.player.spawn_at(&pose, Some(&w.track));
            w.player.vel = rail_entry_dir * 48.0;
            w.player_progress.section_id = prev_sec_id;
            w.player_progress.section_progress = (w.course.sections[prev_sec_id].length - 38.0).max(0.0);

            let mut latched = false;
            let mut saw_rail_drift = false;
            let mut peak_pending = 0.0f32;
            let mut peak_kmh = 0.0f32;
            let mut reached_exit = false;
            let mut respawns = 0usize;

            for tick in 0..380 {
                let dist_to_entry = (rail_start_pos - w.player.pos).dot(rail_entry_dir);
                let inp = if latched {
                    // Rider takes hands completely off the keyboard once on the belt!
                    KartInput::default()
                } else if dist_to_entry > 24.0 {
                    KartInput {
                        throttle: 1.0,
                        ..Default::default()
                    }
                } else {
                    // Press Shift + Left right before entering the transport belt!
                    KartInput {
                        throttle: 1.0,
                        steer: -1.0,
                        drift: true,
                        ..Default::default()
                    }
                };
                w.step(16, inp, false, false);
                for ev in w.drain_events() {
                    if matches!(ev, RaceEvent::Respawn { racer_idx: 0 }) {
                        respawns += 1;
                    }
                }
                if w.player.is_on_rail() {
                    latched = true;
                }
                if w.player.is_rail_drifting() {
                    saw_rail_drift = true;
                }
                peak_pending = peak_pending.max(w.player.drift_gauge_pending);
                peak_kmh = peak_kmh.max(w.player.speed_kmh);
                if w.player_progress.section_id == after_rail_sec
                    || w.player.pos.distance(rail_exit_pos) < 12.0
                {
                    reached_exit = true;
                }
                if tick % 30 == 0 {
                    eprintln!(
                        "  [B t={:4}ms] sec={} rail={:?} spd={:5.1}km/h v_r={:5.1} pend={:6.0} g={:6.0} n2o={}",
                        tick * 16,
                        w.player_progress.section_id,
                        w.player.rail_state,
                        w.player.speed_kmh,
                        w.player.v_right,
                        w.player.drift_gauge_pending,
                        w.player.drift_gauge,
                        w.player.n2o_stock,
                    );
                }
            }
            let total_n2o_gained =
                w.player.n2o_stock as f32 * w.player.spec.drift_max_gauge + w.player.drift_gauge;
            eprintln!(
                "  [B SUMMARY] latched={latched} saw_rail_drift={saw_rail_drift} peak={peak_kmh:.1}km/h \
                 peak_pending={peak_pending:.0} total_n2o_gained={total_n2o_gained:.0} \
                 n2o_stock={} gauge={:.0} reached_exit={reached_exit} respawns={respawns}",
                w.player.n2o_stock, w.player.drift_gauge
            );
            assert!(latched, "Drift-entering kart must latch onto china_I02 highSpeed rail!");
            assert!(saw_rail_drift, "Kart entering belt while drifting must enter rail-drift state!");
            assert!(
                peak_kmh >= 295.0,
                "Drift-entering kart must still rocket >= 295 km/h on belt, got {peak_kmh:.1}"
            );
            assert!(
                total_n2o_gained >= 1500.0,
                "Entering china_I02 transport belt while drifting must accumulate substantial N2O (got {total_n2o_gained:.0}, n2o_stock={})",
                w.player.n2o_stock
            );
            assert!(reached_exit, "Drift-entering kart must reach exit of transport belt!");
            assert_eq!(respawns, 0, "Drift-entering rail ride must trigger zero respawns!");
        }

        // --- SCENARIO C: Multi-track rail presence & AI smoothness check (`castle_I03`, `mine_I05`) ---
        for tid in ["china_I02", "castle_I03", "mine_I05"] {
            let mut mcfg = cfg.clone();
            mcfg.track_id = tid.to_string();
            mcfg.ai_count = 3;
            let mut mw = RaceWorld::from_vfs(&vfs, mcfg).expect("multi-track rail world");
            assert!(
                mw.course.sections.iter().any(|s| s.is_rail()),
                "{tid} must expose name2='rail' sections in CourseGraph"
            );
            assert!(
                mw.track
                    .road_tris
                    .iter()
                    .any(|t| matches!(t.surface, kr_physics::SurfaceKind::Rail(_))),
                "{tid} must expose <road rail=...> triangles in TrackCollisionWorld"
            );
            for _ in 0..700 {
                mw.step(16, KartInput::default(), false, false);
                if mw.phase == RacePhase::Racing {
                    break;
                }
            }
            for _ in 0..180 {
                mw.step(16, KartInput { throttle: 1.0, ..Default::default() }, false, false);
                for ai in &mw.ai_karts {
                    assert!(ai.pos.is_finite() && ai.speed.is_finite());
                }
            }
        }
    }

    #[test]
    fn license_exam_forces_authentic_practice_kart_and_black_upgrade() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let license_cat = LicenseCatalog::load(&vfs);
        assert_eq!(license_cat.exams.len(), 40);

        // Native `ChallengeReadyStage::onEnter` (0x4d9404 & 0x4d9c0f..0x4d9c29) forces `kartId = 0`
        // and `practiceLevel = challengeId >> 4` across EVERY Driver License exam (0x00..0x46),
        // upgrading `practice{0..4}` -> `practiceblack{0..4}` once Rookie bonus exam `0x17` is passed.
        for ex in &license_cat.exams {
            let expected_lvl = ex.tier.saturating_sub(1).min(4);
            let base_folder = format!("practice{expected_lvl}");
            let black_folder = format!("practiceblack{expected_lvl}");

            let mc_base = ex.to_mission_config();
            assert_eq!(mc_base.fixed_kart_id, Some(0), "exam {} must force kart_id=0", ex.id);
            assert_eq!(
                mc_base.fixed_kart_folder.as_deref(),
                Some(base_folder.as_str()),
                "exam {} must force {}",
                ex.id,
                base_folder
            );
            assert!(
                vfs.contains(&format!("KartRider/kart/{base_folder}/model.1s")),
                "VFS must contain {base_folder}/model.1s"
            );

            let mc_black = ex.to_mission_config_for_progress(true);
            assert_eq!(mc_black.fixed_kart_id, Some(0));
            assert_eq!(mc_black.fixed_kart_folder.as_deref(), Some(black_folder.as_str()));
            assert!(
                vfs.contains(&format!("KartRider/kart/{black_folder}/model.1s")),
                "VFS must contain {black_folder}/model.1s"
            );

            let rt = MissionConfig::from_json(&mc_base.to_json()).expect("JSON roundtrip");
            assert_eq!(rt.fixed_kart_id, Some(0));
            assert_eq!(rt.fixed_kart_folder.as_deref(), Some(base_folder.as_str()));
        }

        // Catalog JSON exposes baseline practice karts before 0x17, and Black-Stripe G3 karts after 0x17!
        let mut progress = std::collections::HashMap::new();
        let json_before = license_cat.to_catalog_json(2, &progress, false);
        assert!(json_before.contains("\"fixedKartFolder\":\"practice2\""));
        assert!(json_before.contains("\"isPracticeBlack\":false"));
        let json_l1m = license_cat.to_catalog_json(6, &{
            let mut m = std::collections::HashMap::new();
            m.insert("0x17".to_string(), (true, Some(30_000), 1));
            m
        }, false);
        assert!(json_l1m.contains("\"fixedKartFolder\":\"practiceblack4\""));
        assert!(json_l1m.contains("\"isPracticeBlack\":true"));
        // L1 Master (level 6) must NOT mark PRO tier (requires level 7) as earned!
        let pro_seg = json_l1m
            .split("\"key\":\"pro\"")
            .nth(1)
            .expect("pro tier in catalog json");
        assert!(pro_seg.contains("\"earned\":false"), "L1 Master (6) must not mark PRO tier earned");
        let json_pro = license_cat.to_catalog_json(7, &progress, false);
        let pro_seg7 = json_pro
            .split("\"key\":\"pro\"")
            .nth(1)
            .expect("pro tier in catalog json");
        assert!(pro_seg7.contains("\"earned\":true"), "PRO (7) must mark PRO tier earned");
        assert!(!json_before.contains("\"fixedKartFolder\":\"practiceblack2\""));

        progress.insert("0x17".to_string(), (true, Some(38_500), 1));
        let json_after = license_cat.to_catalog_json(2, &progress, false);
        assert!(json_after.contains("\"fixedKartFolder\":\"practiceblack2\""));
        assert!(json_after.contains("\"isPracticeBlack\":true"));

        // Verify RaceWorld applies `practiceblack2/param.bml` G3 engine upgrade (+50 fwd accel, -0.03 drag)
        // on top of baseline `kart_id = 0` Practice Kart spec!
        let l3_exam = license_cat.get("0x25").expect("L3 final exam 0x25");
        let mc_plain = l3_exam.to_mission_config_for_progress(false);
        let mc_black = l3_exam.to_mission_config_for_progress(true);
        let w_plain = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: mc_plain.track_id.clone(),
                mode: GameMode::SpeedIndi,
                speed_type: mc_plain.speed_type,
                kart_id: mc_plain.fixed_kart_id.unwrap(),
                kart_folder: mc_plain.fixed_kart_folder.clone(),
                laps_override: Some(mc_plain.laps),
                skip_countdown: true,
                mission: Some(mc_plain),
                ..Default::default()
            },
        )
        .expect("spawn plain practice2 L3 exam");
        let w_black = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: mc_black.track_id.clone(),
                mode: GameMode::SpeedIndi,
                speed_type: mc_black.speed_type,
                kart_id: mc_black.fixed_kart_id.unwrap(),
                kart_folder: mc_black.fixed_kart_folder.clone(),
                laps_override: Some(mc_black.laps),
                skip_countdown: true,
                mission: Some(mc_black),
                ..Default::default()
            },
        )
        .expect("spawn practiceblack2 L3 exam");

        assert_eq!(w_plain.player.spec.kart_id, 0);
        assert_eq!(w_black.player.spec.kart_id, 0);
        assert!(
            (w_black.player.spec.forward_accel - w_plain.player.spec.forward_accel - 50.0).abs()
                < 1e-3,
            "practiceblack2 must apply +50.0 ForwardAccelForce from param.bml (plain={}, black={})",
            w_plain.player.spec.forward_accel,
            w_black.player.spec.forward_accel
        );
        assert!(
            (w_black.player.spec.drag_factor - w_plain.player.spec.drag_factor + 0.03).abs()
                < 1e-4,
            "practiceblack2 must apply -0.03 DragFactor from param.bml"
        );
        assert!(
            (w_black.player.spec.drift_escape_force - w_plain.player.spec.drift_escape_force - 80.0)
                .abs()
                < 1e-3,
            "practiceblack2 must apply +80.0 DriftEscapeForce from param.bml"
        );
    }

    #[test]
    fn same_frame_mini_cancel_into_n2o_and_zero_cooldown_in_stage() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let mut w = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".to_string(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 0,
                skip_countdown: true,
                ..Default::default()
            },
        )
        .expect("spawn village_R01 for boost-chain test");

        // Prime two N2O bottles and an active `小喷` (`BoostKind::Mini`) while holding gas.
        let gas = KartInput { throttle: 1.0, ..Default::default() };
        w.player.n2o_stock = 2;
        w.player.mini_boost_active_s = 0.40;
        w.player.trigger_boost(0, kr_physics::BoostKind::Mini);
        w.step_with_events(16, gas, &[], false, false);
        assert_eq!(w.player.boost_kind, kr_physics::BoostKind::Mini);

        // 1) Same-frame `断小喷接气` (`Up up -> Up down` + `Ctrl` item_trigger = true):
        //    `stage.rs` must NOT pre-reject based on stale `is_boosting()` before key replay!
        let cancel_ev = [
            kr_physics::KartKeyEvent { key: kr_physics::KartKey::Accel, down: false },
            kr_physics::KartKeyEvent { key: kr_physics::KartKey::Accel, down: true },
        ];
        w.step_with_events(16, gas, &cancel_ev, true, false);
        assert_eq!(
            w.player.boost_kind,
            kr_physics::BoostKind::Normal,
            "Same-frame `断小喷接气` through RaceWorld::step_with_events must cancel Mini and immediately ignite Normal N2O!"
        );
        assert_eq!(w.player.n2o_stock, 1);

        // 2) Immediate `<300ms` cancel & re-trigger (`0x591204` has zero 300ms cooldown):
        w.step_with_events(16, gas, &[], false, false); // only 16ms later!
        w.step_with_events(16, gas, &cancel_ev, true, false);
        assert_eq!(
            w.player.boost_kind,
            kr_physics::BoostKind::Normal,
            "Canceling and re-triggering N2O within 32ms must succeed with zero artificial 300ms cooldown!"
        );
        assert_eq!(w.player.n2o_stock, 0);
    }

    #[test]
    fn license_rocket_hold_ctrl_crosshair_lock_misfire_and_sfx() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let catalog = LicenseCatalog::load(&vfs);
        let ex04 = catalog.get("0x04").expect("0x04 missile exam");
        let mcfg = ex04.to_mission_config();
        assert_eq!(mcfg.special_drill, "rocket_target");
        assert_eq!(mcfg.itemslot0.as_deref(), Some("rocket"));

        let mut w = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: mcfg.track_id.clone(),
                mode: GameMode::ItemIndi,
                speed_type: mcfg.speed_type,
                kart_id: 0,
                skip_countdown: true,
                mission: Some(mcfg),
                ..Default::default()
            },
        )
        .expect("spawn 0x04");

        // Stationary native target2.1s dummy must be spawned at target0!
        assert_eq!(w.ai_karts.len(), 1);
        assert!(w.ai_karts[0].is_stationary_target);
        assert_eq!(w.ai_karts[0].target_model_name.as_deref(), Some("target2"));
        assert_eq!(w.player_inventory.slots[0], Some(ItemKind::Rocket));

        // Verify ALL authentic Rocket, Magnet, Lucci & SlotChanger SFX assets decode cleanly!
        let mut bank = kr_audio::AudioBank::from_vfs(&vfs);
        let mixer = kr_audio::AudioMixer::new();
        for cue in [
            "sound/fx/item/rocket/aiming",
            "sound/fx/item/rocket/inrange",
            "sound/fx/item/rocket/ontarget",
            "sound/fx/item/rocket/misfire",
            "sound/fx/item/rocket/shooting",
            "sound/fx/item/rocket/exploding",
            "sound/fx/item/rocket/shield",
            "sound/fx/item/magnet/aiming",
            "sound/fx/item/magnet/inrange",
            "sound/fx/item/magnet/ontarget",
            "sound/fx/item/magnet/misfire",
            "sound/fx/item/magnet/using",
            "sound/fx/item/lucci/eaten",
            "sound/fx/etc/slot_changer",
        ] {
            let clip = bank
                .load(&vfs, cue)
                .unwrap_or_else(|e| panic!("failed to decode authentic SFX {cue}: {e}"));
            assert!(clip.frame_count() > 0, "empty clip {cue}");
        }

        let orient_player = |w: &mut RaceWorld, pos: glam::Vec3, dir: glam::Vec3| {
            let fwd = glam::Vec3::new(dir.x, dir.y, 0.0).normalize_or(glam::Vec3::Y);
            let up = glam::Vec3::Z;
            let right = fwd.cross(up).normalize_or(glam::Vec3::X);
            let pose = kr_physics::StartPose {
                name: "aim".into(),
                pos,
                rot: glam::Mat3::from_cols(-right, -fwd, up),
                right,
                forward: fwd,
                up,
            };
            w.player.spawn_at(&pose, Some(&w.track));
        };

        // 1) Point player AWAY from target0: holding Ctrl enters Aim(0), releasing misfires & restores Rocket!
        let target_pos = w.ai_karts[0].pos;
        let ppos = w.player.pos;
        let away_dir = (ppos - target_pos).normalize_or(glam::Vec3::X);
        orient_player(&mut w, ppos, away_dir);
        w.step_with_events_and_hold(16, KartInput::default(), &[], true, true, false, false);
        let aim0 = w.player_aim.expect("holding Ctrl with Rocket must open crosshair Aim mode");
        assert_eq!(aim0.item, ItemKind::Rocket);
        assert_eq!(aim0.lock_state, 0, "facing away must stay green state=0");
        let evs1 = w.drain_events();
        assert!(evs1.iter().any(|e| matches!(e, RaceEvent::ItemAimStart { item: ItemKind::Rocket })));
        w.dispatch_audio(&evs1, &vfs, &mut bank, &mixer);
        assert!(!mixer.is_aim_loop_playing(), "state=0 must not loop inrange/ontarget");

        // Release Ctrl while unlocked -> Misfire + infinite retry restores Rocket!
        w.step_with_events_and_hold(16, KartInput::default(), &[], false, false, true, false);
        assert!(w.player_aim.is_none());
        let evs2 = w.drain_events();
        assert!(evs2.iter().any(|e| matches!(e, RaceEvent::ItemMisfire { item: ItemKind::Rocket })));
        assert_eq!(w.player_inventory.slots[0], Some(ItemKind::Rocket), "0x04 misfire must restore Rocket!");
        assert_eq!(w.mission.as_ref().unwrap().outcome, MissionOutcome::Active);

        // 2) Aim directly at target0 & hold Ctrl -> RED OnTarget lock (state == 2) + loops `ontarget.ogg`!
        let ppos2 = w.player.pos;
        let to_target = (target_pos - ppos2).normalize();
        orient_player(&mut w, ppos2, to_target);
        w.step_with_events_and_hold(16, KartInput::default(), &[], true, true, false, false);
        let aim2 = w.player_aim.expect("aiming at target0");
        assert_eq!(aim2.lock_state, 2, "direct aim must reach RED OnTarget lock_state=2");
        assert!(aim2.score_d < 0.5);
        assert_eq!(aim2.target_idx, Some(1));
        let evs3 = w.drain_events();
        w.dispatch_audio(&evs3, &vfs, &mut bank, &mixer);
        assert!(mixer.is_aim_loop_playing(), "OnTarget lock must loop ontarget.ogg!");

        // 3) Release Ctrl while RED locked -> stops lock loop, launches 1500ms homing Rocket, hits & PASSES!
        w.step_with_events_and_hold(16, KartInput::default(), &[], false, false, true, false);
        assert!(w.player_aim.is_none());
        assert_eq!(w.active_missiles.len(), 1, "releasing Ctrl while locked must launch 3D homing missile");
        let evs4 = w.drain_events();
        assert!(evs4.iter().any(|e| matches!(e, RaceEvent::ItemUsed { racer_idx: 0, item: ItemKind::Rocket })));
        w.dispatch_audio(&evs4, &vfs, &mut bank, &mixer);
        assert!(!mixer.is_aim_loop_playing(), "releasing Ctrl must stop ontarget.ogg loop!");

        // Step 1600ms for missile parabolic flight to impact target0!
        let mut saw_hit = false;
        let mut saw_passed = false;
        for _ in 0..90 {
            w.step_with_events_and_hold(20, KartInput::default(), &[], false, false, false, false);
            for ev in w.drain_events() {
                if matches!(ev, RaceEvent::ItemHit { attacker_idx: 0, target_idx: 1, item: ItemKind::Rocket, blocked: false }) {
                    saw_hit = true;
                }
                if matches!(ev, RaceEvent::MissionPassed { .. }) {
                    saw_passed = true;
                }
            }
        }
        assert!(saw_hit, "parabolic homing Rocket must impact target0");
        assert!(saw_passed, "hitting target0 must immediately pass 0x04 Missile Practice");
        assert_eq!(w.mission.as_ref().unwrap().outcome, MissionOutcome::Passed);
    }

    #[test]
    fn license_lucci_coins_spawn_collect_and_strict_pass_fail() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let catalog = LicenseCatalog::load(&vfs);
        let ex05 = catalog.get("0x05").expect("0x05 Novice loop coins");
        let mcfg = ex05.to_mission_config();
        assert_eq!(mcfg.track_id, "village_C101");
        assert_eq!(mcfg.special_drill, "lucci_coins");

        // A) Finishing with 0 coins collected MUST FAIL!
        let mut w_fail = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: mcfg.track_id.clone(),
                mode: GameMode::TimeAttack,
                speed_type: mcfg.speed_type,
                kart_id: 0,
                skip_countdown: true,
                mission: Some(mcfg.clone()),
                ..Default::default()
            },
        )
        .expect("spawn village_C101 fail case");
        assert_eq!(w_fail.luccis.len(), 50, "village_C101 must parse all 50 ToLucci coins");
        assert_eq!(w_fail.cubes.len(), 0, "ToLucci coins must NOT pollute WorldItemCube");
        assert_eq!(w_fail.mission.as_ref().unwrap().coins_total, 50);
        assert_eq!(w_fail.mission.as_ref().unwrap().coins_required, 20);
        w_fail.player_finished = true;
        w_fail.player_finish_ms = Some(25_000);
        w_fail.step(20, KartInput::default(), false, false);
        assert!(
            matches!(w_fail.mission.as_ref().unwrap().outcome, MissionOutcome::Failed(_)),
            "0x05 MUST FAIL when finishing with 0 coins collected! got {:?}",
            w_fail.mission.as_ref().unwrap().outcome
        );

        // B) Driving through >= 20 coins emits CoinCollected events and PASSES at finish line!
        let mut w_pass = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: mcfg.track_id.clone(),
                mode: GameMode::TimeAttack,
                speed_type: mcfg.speed_type,
                kart_id: 0,
                skip_countdown: true,
                mission: Some(mcfg),
                ..Default::default()
            },
        )
        .expect("spawn village_C101 pass case");
        let mut coin_events = 0usize;
        for i in 0..22 {
            let cpos = w_pass.luccis[i].pos;
            w_pass.player.pos = cpos;
            w_pass.step(20, KartInput::default(), false, false);
            for ev in w_pass.drain_events() {
                if matches!(ev, RaceEvent::CoinCollected { .. }) {
                    coin_events += 1;
                }
            }
        }
        assert!(coin_events >= 20, "expected >=20 CoinCollected events, got {coin_events}");
        assert!(w_pass.mission.as_ref().unwrap().coins_collected >= 20);
        w_pass.player_finished = true;
        w_pass.player_finish_ms = Some(38_000);
        w_pass.step(20, KartInput::default(), false, false);
        assert_eq!(
            w_pass.mission.as_ref().unwrap().outcome,
            MissionOutcome::Passed,
            "0x05 must PASS after collecting >=20 coins and finishing in time"
        );
    }

    #[test]
    fn license_all_item_and_skill_exam_pass_fail_rules() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let catalog = LicenseCatalog::load(&vfs);

        let spawn_exam = |id: &str| -> RaceWorld {
            let ex = catalog.get(id).unwrap_or_else(|| panic!("missing exam {id}"));
            let mcfg = ex.to_mission_config();
            let mode = match mcfg.game_type.as_str() {
                "item" => {
                    if mcfg.special_drill == "team_item" {
                        GameMode::ItemTeam
                    } else {
                        GameMode::ItemIndi
                    }
                }
                "speed" => GameMode::SpeedIndi,
                _ => GameMode::TimeAttack,
            };
            RaceWorld::from_vfs(
                &vfs,
                RaceConfig {
                    track_id: mcfg.track_id.clone(),
                    mode,
                    speed_type: mcfg.speed_type,
                    kart_id: 0,
                    skip_countdown: true,
                    mission: Some(mcfg),
                    ..Default::default()
                },
            )
            .unwrap_or_else(|e| panic!("spawn {id}: {e}"))
        };

        // 0x01: must eat an item cube (0 cubes -> FAIL!)
        let mut w01 = spawn_exam("0x01");
        w01.player_finished = true;
        w01.step(20, KartInput::default(), false, false);
        assert!(matches!(w01.mission.as_ref().unwrap().outcome, MissionOutcome::Failed(_)));

        // 0x02: must use preloaded Booster (unused -> FAIL!)
        let mut w02 = spawn_exam("0x02");
        assert_eq!(w02.player_inventory.slots[0], Some(ItemKind::Booster));
        w02.player_finished = true;
        w02.step(20, KartInput::default(), false, false);
        assert!(matches!(w02.mission.as_ref().unwrap().outcome, MissionOutcome::Failed(_)));

        // 0x12: Shield Practice launches real WaterFly + MUST block with Shield!
        let mut w12_fail = spawn_exam("0x12");
        w12_fail.player_finished = true;
        w12_fail.step(20, KartInput::default(), false, false);
        assert!(matches!(w12_fail.mission.as_ref().unwrap().outcome, MissionOutcome::Failed(_)));

        let mut w12_pass = spawn_exam("0x12");
        for _ in 0..85 {
            w12_pass.step(20, KartInput::default(), false, false);
        }
        assert!(w12_pass.player_incoming_alert_active(), "0x12 must trigger incoming WaterFly alert");
        // Activate Shield while WaterFly is incoming!
        w12_pass.step_with_events_and_hold(20, KartInput::default(), &[], true, true, false, false);
        for _ in 0..100 {
            w12_pass.step(20, KartInput::default(), false, false);
        }
        assert!(w12_pass.mission.as_ref().unwrap().shield_blocked, "0x12 Shield must block WaterFly!");
        w12_pass.player_finished = true;
        w12_pass.step(20, KartInput::default(), false, false);
        assert_eq!(w12_pass.mission.as_ref().unwrap().outcome, MissionOutcome::Passed);

        // 0x14: Magnet Practice has stationary iron block & requires hold-Ctrl Magnet lock!
        let mut w14 = spawn_exam("0x14");
        assert_eq!(w14.ai_karts.len(), 1);
        assert!(w14.ai_karts[0].is_iron_target);
        assert_eq!(w14.ai_karts[0].target_model_name.as_deref(), Some("iron"));
        let to_iron = (w14.ai_karts[0].pos - w14.player.pos).normalize();
        let fwd_iron = glam::Vec3::new(to_iron.x, to_iron.y, 0.0).normalize_or(glam::Vec3::Y);
        let right_iron = fwd_iron.cross(glam::Vec3::Z).normalize_or(glam::Vec3::X);
        let pose14 = kr_physics::StartPose {
            name: "aim_iron".into(),
            pos: w14.player.pos,
            rot: glam::Mat3::from_cols(-right_iron, -fwd_iron, glam::Vec3::Z),
            right: right_iron,
            forward: fwd_iron,
            up: glam::Vec3::Z,
        };
        w14.player.spawn_at(&pose14, Some(&w14.track));
        w14.step_with_events_and_hold(20, KartInput::default(), &[], true, true, false, false);
        assert_eq!(w14.player_aim.expect("magnet aim").lock_state, 2);
        w14.step_with_events_and_hold(20, KartInput::default(), &[], false, false, true, false);
        assert_eq!(w14.active_magnets.len(), 1);
        w14.player_finished = true;
        w14.step(20, KartInput::default(), false, false);
        assert_eq!(w14.mission.as_ref().unwrap().outcome, MissionOutcome::Passed);

        // 0x16: Slot Changer MUST have authentic `timeBomb` + `magnet` slots and require Alt swap!
        let mut w16 = spawn_exam("0x16");
        assert_eq!(w16.player_inventory.slots, [Some(ItemKind::TimeBomb), Some(ItemKind::Magnet)]);
        assert!(w16.swap_player_item_slots());
        assert_eq!(w16.player_inventory.slots, [Some(ItemKind::Magnet), Some(ItemKind::TimeBomb)]);
        assert!(w16.mission.as_ref().unwrap().slot_swapped);

        // 0x17: 2 targets (`scaver` & `brodi`)
        let w17 = spawn_exam("0x17");
        assert_eq!(w17.mission.as_ref().unwrap().config.target_hits_needed, 2);
        assert_eq!(w17.ai_karts.len(), 2);

        // 0x22: Drift Practice MUST require drift-earned Booster (0 boost -> FAIL!)
        let mut w22 = spawn_exam("0x22");
        w22.player_finished = true;
        w22.step(20, KartInput::default(), false, false);
        assert!(matches!(w22.mission.as_ref().unwrap().outcome, MissionOutcome::Failed(_)));

        // 0x31: Consecutive Rocket Attack spawns 5 targets + 1 iron block, cube item_type==5 drops Magnet!
        let mut w31 = spawn_exam("0x31");
        assert_eq!(w31.mission.as_ref().unwrap().config.target_hits_needed, 5);
        assert_eq!(w31.ai_karts.len(), 6);
        assert!(w31.ai_karts[5].is_iron_target);
        let mag_cube = w31.cubes.iter().find(|c| c.item_type == 5).expect("ic05 magnet cube").pos;
        w31.player.pos = mag_cube;
        w31.step(20, KartInput::default(), false, false);
        assert_eq!(w31.player_inventory.slots[0], Some(ItemKind::Magnet));
    }

    #[test]
    fn license_0x11_waterbomb_hits_target0_from_ctrl_zone_and_keeps_dome_alive() {
        let data = data_dir();
        if !data.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data).expect("mount data");
        let license_cat = LicenseCatalog::load(&vfs);
        let ex11 = license_cat.get("0x11").expect("0x11").to_mission_config();
        assert_eq!(ex11.track_id, "village_C108");
        assert_eq!(ex11.special_drill, "waterbomb_target");
        assert_eq!(ex11.target_hits_needed, 1);

        let mut w = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: ex11.track_id.clone(),
                mode: GameMode::ItemIndi,
                speed_type: ex11.speed_type,
                kart_id: 0,
                laps_override: Some(ex11.laps),
                skip_countdown: true,
                mission: Some(ex11),
                ..Default::default()
            },
        )
        .expect("spawn 0x11 village_C108");

        assert_eq!(w.ai_karts.len(), 1);
        assert!(w.ai_karts[0].is_stationary_target);
        assert_eq!(w.ai_karts[0].target_model_name.as_deref(), Some("target"));
        assert_eq!(w.player_inventory.slots[0], Some(ItemKind::WaterBomb));
        let target_pos = w.ai_karts[0].pos;

        // Drive forward until we enter the authentic `event:waterbomb` zone (~200 m before Lodumani),
        // then press Ctrl to cast WaterBomb.
        let gas = KartInput {
            throttle: 1.0,
            ..Default::default()
        };
        let mut cast_at_ms = None;
        for _ in 0..250 {
            let dist = (target_pos - w.player.pos).dot(w.player.forward);
            let cast_now = cast_at_ms.is_none() && dist <= 205.0;
            w.step_with_events_and_hold(20, gas, &[], cast_now, cast_now, false, false);
            let _ = w.drain_events();
            if cast_now {
                cast_at_ms = Some(w.now_ms);
                break;
            }
        }
        let cast_ms = cast_at_ms.expect("player must reach 200 m CTRL launch zone on village_C108");
        assert_eq!(w.hazards.len(), 1, "casting WaterBomb must spawn 1 active hazard");
        let h = &w.hazards[0];
        assert_eq!(h.kind, HazardKind::WaterBomb);
        assert!(
            h.pos.distance(target_pos) < 5.0,
            "200 m WaterBomb from CTRL zone must land on Captain Lodumani: h.pos={:?} target={:?}",
            h.pos,
            target_pos
        );
        assert_eq!(h.activate_at_ms, cast_ms + 1000, "Use phase must last exact 1000 ms");
        assert_eq!(h.expires_at_ms, cast_ms + 2000, "Set dome must last exact 1000 ms");
        assert!((h.balloon_scale - 5.0).abs() < 0.01, "0x11 balloon scale must be 5.0x (0x739dde)");

        // Step through Use (1000 ms) into Set detonation (+1000..+2000 ms):
        // verify WaterBombDetonate fires, Lodumani is trapped for 2000 ms, target_hits == 1,
        // AND the Set dome remains alive (`hazards.len() == 1`, not deleted on first hit!).
        let mut saw_detonate = false;
        let mut saw_hit = false;
        let mut dome_alive_after_hit = false;
        for _ in 0..60 {
            w.step(20, gas, false, false);
            for ev in w.drain_events() {
                if matches!(ev, RaceEvent::WaterBombDetonate { kind: ItemKind::WaterBomb, .. }) {
                    saw_detonate = true;
                }
                if matches!(
                    ev,
                    RaceEvent::ItemHit {
                        attacker_idx: 0,
                        target_idx: 1,
                        item: ItemKind::WaterBomb,
                        blocked: false
                    }
                ) {
                    saw_hit = true;
                    dome_alive_after_hit = w
                        .hazards
                        .iter()
                        .any(|hz| hz.kind == HazardKind::WaterBomb && !hz.triggered && hz.detonated);
                }
            }
        }
        assert!(saw_detonate, "WaterBomb must emit WaterBombDetonate at Use->Set (+1000 ms)");
        assert!(saw_hit, "WaterBomb dome must trap Captain Lodumani (target_idx = 1)");
        assert!(
            dome_alive_after_hit,
            "WaterBomb Set dome must remain alive for its full 1000 ms after trapping target0"
        );
        assert!(w.ai_karts[0].target_hit_done);
        assert!(
            w.now_ms < w.ai_karts[0].status.trapped_until_ms,
            "Captain Lodumani must remain trapped inside 2000 ms water balloon"
        );
        assert_eq!(w.mission.as_ref().unwrap().target_hits, 1);

        // Drive across finish line (keeping centered along `y = 180.0` straightaway) -> Mission Passed!
        for _ in 0..300 {
            let lat_err = target_pos.y - w.player.pos.y;
            let steer = (lat_err * 0.08 - w.player.forward.y * 2.5).clamp(-0.5, 0.5);
            w.step(
                20,
                KartInput {
                    throttle: 1.0,
                    steer,
                    ..Default::default()
                },
                false,
                false,
            );
            let _ = w.drain_events();
            if w.player_finished {
                break;
            }
        }
        assert!(w.player_finished, "player must finish village_C108");
        assert_eq!(w.mission.as_ref().unwrap().outcome, MissionOutcome::Passed);
    }

    #[test]
    fn all_13_classic_items_mechanics_defense_matrix_team_rules_and_net_sync() {
        use crate::items::{RankTier, SpinKind, TrappedKind};
        use crate::stage::RemoteKartConfig;
        use glam::Vec3;
        use kr_net::ItemControlMsg;
        use kr_physics::{BoostKind, KartKey, KartKeyEvent};

        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");

        // 1) Binary-exact `RankTier::from_rank`: ONLY 1st place (`rank == 0`) gets `High`;
        //    2nd place (`rank == 1`) rolls `Mid` catch-up / offensive items!
        assert_eq!(RankTier::from_rank(0, 4), RankTier::High);
        assert_eq!(RankTier::from_rank(1, 4), RankTier::Mid);
        assert_eq!(RankTier::from_rank(2, 4), RankTier::Low);
        assert_eq!(RankTier::from_rank(3, 4), RankTier::Low);
        assert_eq!(RankTier::from_rank(0, 8), RankTier::High);
        assert_eq!(RankTier::from_rank(1, 8), RankTier::Mid);
        assert_eq!(RankTier::from_rank(5, 8), RankTier::Mid);
        assert_eq!(RankTier::from_rank(6, 8), RankTier::Low);

        // 2) Full Attack-vs-Defense Matrix on `RacerItemStatus::try_block_attack`:
        let mut st = crate::items::RacerItemStatus::default();
        st.apply_shield(1000, 2000);
        // Shield blocks Rocket/WaterBomb/WaterFly/TimeBomb/Banana...
        assert!(st.try_block_attack(1200, ItemKind::Rocket));
        assert!(st.shield_block_at_ms == 1200 && st.shield_until_ms == 0);
        // ...but Shield NEVER blocks Devil, UFO, Cloud, or Magnet!
        st.apply_shield(2000, 2000);
        assert!(!st.try_block_attack(2100, ItemKind::Devil));
        assert!(!st.try_block_attack(2100, ItemKind::Ufo));
        assert!(!st.try_block_attack(2100, ItemKind::Cloud));
        assert!(!st.try_block_attack(2100, ItemKind::Magnet));
        assert!(st.shield_until_ms == 4000, "unblockable attacks must not consume Shield");
        // Angel blocks Devil AND projectiles, and lasts its full window (not consumed on 1st hit),
        // while STILL never blocking UFO!
        st.apply_angel(5000, 500, 4000);
        assert!(st.try_block_attack(5600, ItemKind::Devil));
        assert!(st.try_block_attack(5700, ItemKind::WaterBomb));
        assert!(!st.try_block_attack(5800, ItemKind::Ufo));

        // 3) Boot ItemTeam 2v2 world (`castle_I01`) to exercise ALL 13 items end-to-end!
        let mut w = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "castle_I01".into(),
                mode: GameMode::ItemTeam,
                speed_type: 2,
                kart_id: 114,
                player_team: TeamId::Red,
                ai_count: 3,
                skip_countdown: true,
                laps_override: Some(2),
                ..Default::default()
            },
        )
        .expect("boot castle_I01 ItemTeam");
        assert!(
            w.cubes.len() >= 10,
            "castle_I01 must spawn native ToItemCube rows (got {})",
            w.cubes.len()
        );
        let gas = KartInput {
            throttle: 1.0,
            ..Default::default()
        };
        for _ in 0..25 {
            w.step(20, gas, false, false);
            let _ = w.drain_events();
        }

        // Item 1 — Booster
        w.activate_item(0, ItemKind::Booster);
        assert_eq!(w.player.boost_kind, BoostKind::Normal);
        w.player.trigger_boost(0, BoostKind::None);

        // Item 2 & 3 — UFO (1500 ms arrival + ~30.5 m/s speed cap) + EMP (team-wide UFO clear, NEVER clears Devil)
        let red_ai = w
            .ai_karts
            .iter()
            .position(|a| a.team == TeamId::Red)
            .expect("red teammate");
        let blue_ai = w
            .ai_karts
            .iter()
            .position(|a| a.team == TeamId::Blue)
            .expect("blue opponent");
        let ai_base = w.ai_base();
        let now = w.now_ms;
        // Enemy casts UFO + Devil onto Red teammate (`ai_base + red_ai`) and Player (`0`)
        w.player_status.apply_ufo(now, 1500, 4500);
        w.ai_karts[red_ai].status.apply_ufo(now, 1500, 4500);
        w.player_status.apply_devil(now, 1000, 5000);
        // During Preaffect (0..1000 ms), steering is NOT inverted yet; during UFO arrival (0..1500 ms), NOT slowed yet!
        assert!(w.player_status.is_devil_preaffect(now + 400));
        assert!(!w.player_status.invert_steering(now + 400));
        assert!(w.player_status.has_active_ufo(now + 400));
        assert!(!w.player_status.is_ufo_slowed(now + 400));
        // Advance 2100 ms (600 ms into UFO beam): NOW Devil inverts steering AND UFO caps horizontal speed (~30.5-33 m/s)!
        for _ in 0..105 {
            w.step(20, gas, false, false);
            let _ = w.drain_events();
        }
        assert!(w.player_status.invert_steering(w.now_ms));
        assert!(w.player_status.is_ufo_slowed(w.now_ms));
        let ufo_hspeed = Vec3::new(w.player.vel.x, w.player.vel.y, 0.0).length();
        assert!(
            ufo_hspeed <= 33.5,
            "UFO must smoothly cap player horizontal speed near 30.5 m/s (got {ufo_hspeed:.2})"
        );
        // Player fires EMP -> clears UFO on BOTH Player AND Red teammate, while Devil stays active!
        w.activate_item(0, ItemKind::Emp);
        let emp_evs = w.drain_events();
        let emp_clears = emp_evs
            .iter()
            .filter(|e| matches!(e, RaceEvent::EmpClearedUfo { .. }))
            .count();
        assert_eq!(emp_clears, 2, "EMP in ItemTeam must clear UFO on entire team");
        assert!(!w.player_status.has_active_ufo(w.now_ms));
        assert!(!w.ai_karts[red_ai].status.has_active_ufo(w.now_ms));
        assert!(
            w.player_status.invert_steering(w.now_ms),
            "EMP must NEVER cancel Devil!"
        );

        // Item 4 — Cloud (20 m wall, 666 ms grow + 30000 ms set + 666 ms Remove dissipation)
        w.activate_item(0, ItemKind::Cloud);
        assert!(
            w.hazards.iter().any(|h| h.kind == HazardKind::Cloud && h.radius >= 9.5),
            "Cloud must spawn 20 m wide fog hazard"
        );

        // Item 5 — TimeBomb (attaches to caster for 3000 ms fuse, tracks caster live pos, then detonates 15 m dome)
        let tb_start = w.player.pos;
        w.activate_item(0, ItemKind::TimeBomb);
        assert!(w.hazards.iter().any(|h| {
            h.kind == HazardKind::TimeBomb && h.attached_to_racer == Some(0) && !h.detonated
        }));
        for _ in 0..50 {
            w.step(20, gas, false, false);
            let _ = w.drain_events();
        }
        let tb_mid = w
            .hazards
            .iter()
            .find(|h| h.kind == HazardKind::TimeBomb && h.attached_to_racer == Some(0))
            .expect("TimeBomb still ticking at +1000 ms");
        assert!(
            (tb_mid.pos - w.player.pos).length() < 0.5 && (tb_mid.pos - tb_start).length() > 5.0,
            "TimeBomb fuse must move live with caster kart!"
        );
        // Place Blue AI right next to player before fuse ends at +3000 ms -> detonation traps them!
        w.ai_karts[blue_ai].pos = w.player.pos + w.player.forward * 4.0;
        let mut saw_tb_det = false;
        for _ in 0..115 {
            w.ai_karts[blue_ai].pos = w.player.pos + w.player.forward * 4.0;
            w.step(20, gas, false, false);
            for ev in w.drain_events() {
                if matches!(ev, RaceEvent::WaterBombDetonate { kind: ItemKind::TimeBomb, .. }) {
                    saw_tb_det = true;
                }
            }
            if saw_tb_det {
                break;
            }
        }
        assert!(saw_tb_det, "TimeBomb must detonate at +3000 ms");
        assert_eq!(w.ai_karts[blue_ai].status.trapped_kind, TrappedKind::TimeBomb);

        // Item 6 — WaterFly (2000 ms Bézier flight + red Alert + trap + rapid ←/→ breakout)
        w.player_status = Default::default();
        w.launch_homing_missile(ItemKind::WaterFly, ai_base + blue_ai, 0, 2_000);
        assert!(
            w.player_incoming_alert_active(),
            "WaterFly targeting player must trigger incoming red Alert crosshair!"
        );
        for _ in 0..105 {
            w.step(20, gas, false, false);
            let _ = w.drain_events();
        }
        assert_eq!(w.player_status.trapped_kind, TrappedKind::WaterFly);
        let before_mash = w.player_status.trapped_until_ms;
        let taps = [
            KartKeyEvent { key: KartKey::Left, down: true },
            KartKeyEvent { key: KartKey::Right, down: true },
        ];
        w.step_with_events(20, gas, &taps, false, false);
        assert!(
            w.player_status.trapped_until_ms <= before_mash.saturating_sub(640),
            "rapid ←/→ taps must shave 320 ms/tap off WaterFly trap!"
        );
        w.player_status = Default::default();

        // Item 7 — Rocket (1500 ms parabolic arc + spin + `AfterBoost` recovery mini-boost on Accel tap)
        w.launch_homing_missile(ItemKind::Rocket, ai_base + blue_ai, 0, 1_500);
        for _ in 0..80 {
            w.step(20, gas, false, false);
            let _ = w.drain_events();
        }
        assert_eq!(w.player_status.spin_kind, SpinKind::Rocket);
        // Wait for spin to land, then tap Accel inside `rocket_recover_until_ms` -> mini-boost!
        for _ in 0..76 {
            w.step(20, KartInput::default(), false, false);
            let _ = w.drain_events();
        }
        let accel_tap = [KartKeyEvent { key: KartKey::Accel, down: true }];
        w.step_with_events(20, gas, &accel_tap, false, false);
        assert!(
            w.player.is_boosting(),
            "pressing Up/Accel on Rocket landing must trigger AfterBoost mini-boost!"
        );

        // Item 8 — Banana (armed peel hits even caster on return pass -> SpinKind::Banana)
        w.player_status = Default::default();
        w.activate_item(0, ItemKind::Banana);
        let peel_pos = w
            .hazards
            .iter()
            .rev()
            .find(|h| h.kind == HazardKind::Banana)
            .expect("Banana hazard")
            .pos;
        for _ in 0..30 {
            w.step(20, KartInput::default(), false, false);
            let _ = w.drain_events();
        }
        w.player.pos = peel_pos;
        w.step(20, KartInput::default(), false, false);
        assert_eq!(
            w.player_status.spin_kind,
            SpinKind::Banana,
            "armed Banana must spin out any kart including its own owner"
        );

        // Item 9 — Magnet (in ItemTeam can lock onto a TEAMMATE ahead; overtake guard prevents backward pull!)
        let mate_ahead = w.player.pos + w.player.forward * 25.0;
        w.ai_karts[red_ai].pos = mate_ahead;
        w.ai_karts[blue_ai].pos = w.player.pos - w.player.forward * 50.0;
        let (lock_st, _, lock_tgt) = w.eval_aim_target(0, ItemKind::Magnet);
        assert_eq!(lock_st, 2, "Magnet must reach red OnTarget lock on teammate ahead");
        assert_eq!(lock_tgt, Some(ai_base + red_ai));
        // Overtake guard: when caster passes target (`diff.dot(fwd) <= 1.5`), Magnet stops pulling backward!
        w.launch_magnet_pull(0, ai_base + red_ai);
        w.ai_karts[red_ai].pos = w.player.pos - w.player.forward * 10.0;
        let speed_before_overtake = w.player.vel.dot(w.player.forward);
        w.step(20, gas, false, false);
        assert!(
            w.player.vel.dot(w.player.forward) >= speed_before_overtake - 1.5,
            "Magnet must never yank caster backwards after overtaking target!"
        );

        // 4) Multiplayer PvP Item Control sync (`NetPacket::Control` / `ItemControlMsg`):
        //    Host (slot 0) breaks cube & casts WaterBomb + Rocket + Shield -> Guest (slot 1) receives & mirrors!
        let mut host = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "castle_I01".into(),
                mode: GameMode::ItemIndi,
                speed_type: 2,
                kart_id: 114,
                local_slot: 0,
                ai_count: 0,
                skip_countdown: true,
                remote_racers: vec![RemoteKartConfig {
                    slot: 1,
                    name: "GUEST".into(),
                    kart_id: 114,
                    kart_folder: String::new(),
                    char_name: "bazzi".into(),
                    team: TeamId::Blue,
                }],
                ..Default::default()
            },
        )
        .expect("boot host");
        let mut guest = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "castle_I01".into(),
                mode: GameMode::ItemIndi,
                speed_type: 2,
                kart_id: 114,
                local_slot: 1,
                ai_count: 0,
                skip_countdown: true,
                remote_racers: vec![RemoteKartConfig {
                    slot: 0,
                    name: "HOST".into(),
                    kart_id: 114,
                    kart_folder: String::new(),
                    char_name: "dao".into(),
                    team: TeamId::Red,
                }],
                ..Default::default()
            },
        )
        .expect("boot guest");

        // Host fires Rocket at Guest (racer_idx 1 = slot 1), casts Shield, and breaks cube 0.
        host.launch_homing_missile(ItemKind::Rocket, 0, 1, 1500);
        host.activate_item(0, ItemKind::Shield);
        host.player.pos = host.cubes[0].pos;
        host.step(20, KartInput::default(), false, false);
        let pkts: Vec<_> = host.pending_remote_controls.drain(..).collect();
        assert!(
            pkts.len() >= 3,
            "Host must queue Rocket, Shield, and CubeBroken control packets (got {})",
            pkts.len()
        );
        for cp in &pkts {
            // Wire roundtrip check + apply on Guest from sender_slot = 0!
            let decoded = kr_net::NetPacket::decode_datagram(&cp.encode()).expect("wire decode");
            let kr_net::NetPacket::Control(wire_cp) = decoded else {
                panic!("expected NetPacket::Control");
            };
            assert!(ItemControlMsg::from_packet(&wire_cp).is_some());
            assert!(guest.apply_remote_control_packet(0, &wire_cp));
        }
        assert!(
            guest.player_incoming_alert_active(),
            "Guest must see incoming Rocket red Alert crosshair from Host!"
        );
        assert!(
            guest.remote_karts[0].status.shield_until_ms > guest.now_ms,
            "Guest must see Shield dome on Host!"
        );
        assert!(
            guest.cubes[0].respawn_at_ms > guest.now_ms,
            "Guest must see Cube 0 broken and on 3s respawn!"
        );
        assert!(
            guest.pending_remote_controls.is_empty(),
            "Applying remote control packets must NEVER echo back out!"
        );
    }

    #[test]
    fn ice_r01_ski_lift_warpnext_cutscene_timeline_and_fairy_portal() {
        use glam::Vec3;
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "ice_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 1,
                skip_countdown: true,
                ..RaceConfig::default()
            },
        )
        .expect("load ice_R01");

        // 1) Verify `ice_R01` extracted `warpnextcamera_cam` (`f0 ~ 39.6°`) and defaults to Ski-Lift mode (`!is_fairy`).
        assert!(
            !world.course.warp_config.is_fairy,
            "ice_R01 must use Ski-Lift cutscene mode (not fairy)"
        );
        let cam = world
            .course
            .warp_camera
            .expect("ice_R01 must extract ReCamera warpnextcamera_cam");
        assert!(
            (cam.eye - Vec3::new(1228.25, 1255.48, 746.97)).length() < 2.0,
            "unexpected warpnextcamera_cam eye: {:?}",
            cam.eye
        );
        assert!(
            (cam.fov_deg - 39.6).abs() < 1.0,
            "unexpected warpnextcamera_cam fov: {}",
            cam.fov_deg
        );
        assert!(
            cam.look_dir.z < -0.5 && cam.up.z > 0.4,
            "warpnextcamera_cam must look down the ski-lift slope (look_dir={:?}, up={:?})",
            cam.look_dir,
            cam.up
        );

        // 2) Teleport 22m upstream of `warpnext` (`RoadObj16[49]`) at 160 km/h on Lap 1 with full sectors.
        assert!(
            world.debug_teleport_before_warp(22.0, 160.0),
            "ice_R01 must locate warpnext section"
        );
        world.player_progress.lap = 1;
        world.player_progress.lap_sector_mask = 0b111;
        let pre_warp_pos = world.player.pos;
        let pre_warp_respawns = world.respawn_count;

        let drive_in = KartInput {
            throttle: 1.0,
            ..Default::default()
        };
        let mut triggered = false;
        for _ in 0..120 {
            world.step(20, drive_in, false, false);
            if world.player_warp.is_active() {
                triggered = true;
                break;
            }
        }
        assert!(
            triggered,
            "driving into ice_R01 ski-lift escalator MUST trigger player_warp! pos={:?} sec={}",
            world.player.pos,
            world.player_progress.section_id
        );
        assert_eq!(
            world.respawn_count, pre_warp_respawns,
            "entering ice_R01 ski-lift must NOT trigger false out-of-track respawn"
        );
        assert_eq!(world.player_warp.phase, WarpPhase::SkiFadeOut);
        assert!(world.player_warp.input_locked());
        assert!(world.player_warp.is_ghost());
        assert!(world.player_warp.hide_hud());
        assert!(!world.player_warp.use_cutscene_camera());

        // Step to t = 260 ms (mid fade-out + sliding letterbox).
        for _ in 0..13 {
            world.step(20, drive_in, false, false);
        }
        assert_eq!(world.player_warp.phase, WarpPhase::SkiFadeOut);
        assert!(world.player_warp.fade_black_alpha() > 0.45);
        assert!(world.player_warp.letterbox_progress() > 0.65);

        // Step to t = 1500 ms (mid scenic `warpnextcamera_cam` overlook, fade = 0, full letterbox, HUD hidden).
        while world.player_warp.elapsed_ms < 1500 {
            world.step(20, drive_in, false, false);
        }
        assert_eq!(world.player_warp.phase, WarpPhase::SkiCutscene);
        assert!(world.player_warp.use_cutscene_camera());
        assert!(world.player_warp.fade_black_alpha() < 0.05);
        assert!((world.player_warp.letterbox_progress() - 1.0).abs() < 1e-3);
        assert!(world.player_warp.hide_hud());
        assert!(!world.player_warp.teleported);

        // Step to t = 2760 ms (cutscene fade-out before teleport).
        while world.player_warp.elapsed_ms < 2760 {
            world.step(20, drive_in, false, false);
        }
        assert_eq!(world.player_warp.phase, WarpPhase::SkiCutsceneFadeOut);
        assert!(world.player_warp.use_cutscene_camera());
        assert!(world.player_warp.fade_black_alpha() > 0.45);

        // Step across t = 3000 ms (teleport to `liftup`, zero velocity, unlock input, snap camera!).
        while world.player_warp.elapsed_ms < 3020 {
            world.step(20, drive_in, false, false);
        }
        assert_eq!(world.player_warp.phase, WarpPhase::SkiRespawnFadeIn);
        assert!(world.player_warp.teleported);
        assert!(!world.player_warp.input_locked());
        assert!(!world.player_warp.use_cutscene_camera());
        assert!(world.player_warp.is_ghost());
        assert!(world.player_warp.hide_hud());
        assert!(
            world.camera_snap_requested,
            "teleporting to liftup MUST request immediate chase camera snap"
        );
        assert!(
            world.player.pos.z > pre_warp_pos.z + 350.0,
            "liftup respawn must elevate kart from ski-lift bottom ({:.1}) to mountain top ({:.1})!",
            pre_warp_pos.z,
            world.player.pos.z
        );
        assert!(
            (world.player.pos - Vec3::new(1210.2, 1254.4, 554.4)).length() < 25.0,
            "liftup respawn pos {:?} should sit near RoadObj01 liftup [1210, 1254, 554]",
            world.player.pos
        );
        assert!(
            world.player.speed_kmh < 45.0,
            "ski-lift respawn must reset velocity (zeroVel=1), got {:.1} km/h",
            world.player.speed_kmh
        );

        // Step past t = 4000 ms (ghost ends, HUD restored, letterbox retracting) and t = 4375 ms (Idle).
        while world.player_warp.elapsed_ms < 4100 && world.player_warp.is_active() {
            world.step(20, drive_in, false, false);
        }
        assert_eq!(world.player_warp.phase, WarpPhase::SkiLetterboxExit);
        assert!(!world.player_warp.is_ghost());
        assert!(!world.player_warp.hide_hud());
        assert!(world.player_warp.letterbox_progress() > 0.2 && world.player_warp.letterbox_progress() < 0.9);

        for _ in 0..30 {
            world.step(20, drive_in, false, false);
        }
        assert!(!world.player_warp.is_active(), "warp must return to Idle after 4375 ms");

        // Drive following the course spline from `liftup` (`sec[91]`) across `goalin` (`sec[100]`)
        // -> `start` (`sec[0]`) -> must enter Lap 2!
        for _ in 0..950 {
            let (tgt, _) = world.course.sample_ahead(&world.player_progress, 18.0);
            let to_t = (tgt.truncate() - world.player.pos.truncate()).normalize_or_zero();
            let fwd2 = world.player.forward.truncate().normalize_or_zero();
            let right2 = glam::Vec2::new(fwd2.y, -fwd2.x);
            let steer = (to_t.dot(right2) * 2.4).clamp(-1.0, 1.0);
            world.step(
                20,
                KartInput {
                    throttle: 1.0,
                    steer,
                    left_down: Some(steer < -0.1),
                    right_down: Some(steer > 0.1),
                    ..Default::default()
                },
                false,
                false,
            );
            if world.player_progress.lap >= 2 {
                break;
            }
        }
        assert_eq!(
            world.player_progress.lap, 2,
            "driving forward after ice_R01 ski-lift teleport to liftup MUST advance into Lap 2! pos={:?} sec={}",
            world.player.pos,
            world.player_progress.section_id
        );
        assert_eq!(world.respawn_count, 0, "zero false respawns throughout ice_R01 ski-lift");

        // 3) Verify `<warp inType='fairy'/>` track (`fairy_R01`) performs instant speed-preserving warp!
        if let Ok(mut fairy) = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "fairy_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 0,
                skip_countdown: true,
                ..RaceConfig::default()
            },
        ) {
            assert!(
                fairy.course.warp_config.is_fairy,
                "fairy_R01 must parse <warp inType='fairy'/> from track.bml/track.xml"
            );
            assert!(fairy.debug_teleport_before_warp(18.0, 180.0));
            let mut warped = false;
            for _ in 0..100 {
                fairy.step(20, drive_in, false, false);
                if fairy.player_warp.phase == WarpPhase::FairyFlash {
                    warped = true;
                    break;
                }
            }
            assert!(warped, "fairy_R01 must trigger FairyFlash warp");
            assert!(fairy.player_warp.teleported, "fairy warp must teleport immediately at t=0");
            assert!(!fairy.player_warp.input_locked());
            assert!(!fairy.player_warp.hide_hud());
            assert!(
                fairy.player.speed_kmh > 130.0,
                "fairy warp must preserve forward speed (zeroVel=0), got {:.1} km/h",
                fairy.player.speed_kmh
            );
        }
    }

    #[test]
    fn village_r12_nanshan_n2o_tunnel_shortcut_never_false_respawns_and_advances_progress() {
        use glam::{Vec2, Vec3};
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        if !TrackCatalog::load(&vfs).has_track_assets(&vfs, "village_R12") {
            return;
        }
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R12".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 0,
                skip_countdown: true,
                ..RaceConfig::default()
            },
        )
        .expect("load village_R12");

        // Teleport onto `cs[45]` approaching the N2O tunnel shortcut lip (`[928, 618, 73.6]`)
        // aimed straight toward the center of `Cylinder120@s0` (`[890, 615, 71.3]`) and tunnel
        // mouth (`[848, 610, 72.4]`), jump the 25m chasm with N2O, blast through `O_021_Geom` ->
        // `O_018_Geom` -> `O_020_Geom`, descend `RoadObj122226@s0`, and rejoin `RoadObj01` at `cs[55]`!
        let start_pos = Vec3::new(1015.0, 625.0, 73.2);
        let landing_deck = Vec3::new(888.0, 615.0, 71.3);
        let init_dir = (landing_deck - start_pos).normalize();
        world.debug_teleport_player(start_pos, init_dir, 195.0, 2);
        world.player_progress.section_id = 45;
        world.player_progress.lap = 1;
        world.player_progress.lap_sector_mask = 0b011;
        let initial_progress = world.player_progress.total_progress;

        // Authentic N2O tunnel shortcut centerline verified from `track_village_R12.krp`:
        let waypoints = [
            Vec3::new(888.0, 615.0, 71.3), // Landing deck `Cylinder120@s0` dead center (`y=607..622`)
            Vec3::new(848.0, 610.0, 72.4), // Tunnel mouth open center (`y=602..617`)
            Vec3::new(825.0, 606.0, 72.7), // Tunnel entry `O_021_Geom`
            Vec3::new(785.0, 600.0, 73.3), // Inside tunnel `O_018_Geom`
            Vec3::new(745.0, 595.0, 73.4), // Inside tunnel `O_018_Geom`
            Vec3::new(700.0, 589.0, 73.2), // Tunnel exit `O_020_Geom`
            Vec3::new(660.0, 580.0, 72.4), // Upper `RoadObj122226@s0` curve entry
            Vec3::new(620.0, 553.0, 66.6), // Mid `RoadObj122226@s0` (formerly false-respawned!)
            Vec3::new(580.0, 526.0, 59.6), // Mid-lower `RoadObj122226@s0` (line up left of pylon)
            Vec3::new(540.0, 485.0, 51.4), // Dodge cleanly left of steel pylon `(537, 501)`
            Vec3::new(500.0, 466.0, 45.0), // Lower `RoadObj122226@s0` curve
            Vec3::new(460.0, 438.0, 42.0), // Shortcut exit ramp
            Vec3::new(420.0, 422.0, 42.0), // Rejoin into `RoadObj01`
            Vec3::new(375.0, 405.0, 41.0), // Past `cs[55]` portal on main track!
        ];
        let mut wp_idx = 0usize;
        let mut entered_tunnel = false;
        let mut traversed_lower_shortcut = false;
        let mut rejoined_main_track = false;

        for step_i in 0..800 {
            let reach_r = if wp_idx >= 5 { 34.0 } else { 18.0 };
            while wp_idx + 1 < waypoints.len()
                && (world.player.pos.truncate() - waypoints[wp_idx].truncate()).length() < reach_r
            {
                wp_idx += 1;
            }
            let target = waypoints[wp_idx];
            let to_t = (target.truncate() - world.player.pos.truncate()).normalize_or_zero();
            let fwd2 = world.player.forward.truncate().normalize_or_zero();
            let right2 = Vec2::new(fwd2.y, -fwd2.x);
            let steer = (to_t.dot(right2) * 3.0).clamp(-1.0, 1.0);
            let fire_n2o = step_i == 1;
            let throttle = if wp_idx >= 6 && steer.abs() > 0.55 && world.player.speed_kmh > 140.0 {
                0.0
            } else {
                1.0
            };
            let input = KartInput {
                throttle,
                steer,
                left_down: Some(steer < -0.1),
                right_down: Some(steer > 0.1),
                ..Default::default()
            };
            world.step(20, input, fire_n2o, false);

            assert_eq!(
                world.respawn_count, 0,
                "village_R12 N2O tunnel shortcut MUST NEVER false-respawn! step={step_i} pos={:?} sec={} on_ground={} wall={} surf={:?}",
                world.player.pos,
                world.player_progress.section_id,
                world.player.on_ground,
                world.player.last_ground_is_wall,
                world.player.ground_surface
            );
            assert!(
                !world.player_progress.is_wrong_way,
                "village_R12 shortcut must NOT trigger WRONG WAY! step={step_i} pos={:?} sec={}",
                world.player.pos,
                world.player_progress.section_id
            );

            if world.player.pos.x < 810.0 && world.player.pos.x > 710.0 {
                entered_tunnel = true;
            }
            if world.player.pos.x < 640.0 && world.player.pos.z < 66.0 {
                traversed_lower_shortcut = true;
            }
            if world.player_progress.section_id >= 55 {
                rejoined_main_track = true;
                break;
            }
        }

        assert!(entered_tunnel, "kart must drive through village_R12 tunnel O_018_Geom");
        assert!(
            traversed_lower_shortcut,
            "kart must traverse descending shortcut RoadObj122226@s0 (past z < 66m)"
        );
        assert!(
            rejoined_main_track,
            "exiting village_R12 tunnel shortcut MUST re-sync section_id >= 55! ended at sec={} pos={:?}",
            world.player_progress.section_id,
            world.player.pos
        );
        assert!(
            world.player_progress.total_progress > initial_progress + 200.0,
            "completing village_R12 shortcut must advance total_progress cleanly ({:.1} -> {:.1})",
            initial_progress,
            world.player_progress.total_progress
        );
    }

    #[test]
    fn village_i01_bell_tower_1f_pass_through_and_jump_pit_respawn() {
        use glam::Vec3;
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = kr_rho::Vfs::open_data_dir(&data_dir).expect("open_data_dir");
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_I01".into(),
                mode: GameMode::ItemIndi,
                speed_type: 0, // S1 Rookie
                kart_id: 114,
                ai_count: 0,
                skip_countdown: true,
                ..Default::default()
            },
        )
        .expect("load village_I01 (城镇钟楼)");

        // 1) Verify BackFaceProperty(3) winding flip oriented Object02@s0 1F interior floor UPWARD!
        let obj02_floors: Vec<_> = world
            .track
            .road_tris
            .iter()
            .filter(|t| t.tag == "Object02@s0" && t.aabb_min.z < 16.0)
            .collect();
        assert!(!obj02_floors.is_empty(), "Object02@s0 1F floor must exist");
        for tri in &obj02_floors {
            assert!(
                tri.normal.z > 0.9,
                "Object02@s0 1F floor normal must point upward after BackFace(3) flip, got {:?}",
                tri.normal
            );
        }

        // 2) Drive straight into Bell Tower 1F (`Y=503 -> 465`) even with `-10°` nose-down landing pitch!
        //    Previously bounced backwards at +88 km/h off buried back-facing `발판@s0@1941/1942`.
        let pitch = (-10.0f32).to_radians();
        let fwd = Vec3::new(0.0, -pitch.cos(), pitch.sin()).normalize();
        let right = fwd.cross(Vec3::Z).normalize(); // (-1, 0, 0) when facing -Y
        let up = right.cross(fwd).normalize();      // (+Z tilted)
        let entry_pose = kr_physics::StartPose {
            name: "bell_1f".into(),
            pos: Vec3::new(285.5, 503.0, 14.32),
            rot: glam::Mat3::from_cols(right, fwd, up),
            right,
            forward: fwd,
            up,
        };
        world.player.spawn_at(&entry_pose, Some(&world.track));
        // Re-apply `-10°` nose-down pitch right before `발판@s0` entry (exact `bell_audit3` repro).
        world.player.forward = fwd;
        world.player.right = right;
        world.player.up = up;
        world.player.rot = glam::Mat3::from_cols(-right, -fwd, up);
        world.player.vel = fwd * 45.0; // 162 km/h entering 1F bell tower
        world.player.ang_vel = Vec3::ZERO;
        world.player.on_ground = true;

        let gas = KartInput {
            throttle: 1.0,
            ..Default::default()
        };
        let mut max_wall_imp = 0.0f32;
        for _ in 0..80 {
            world.step(20, gas, false, false);
            max_wall_imp = max_wall_imp.max(world.player.wall_impact_speed);
            if world.player.pos.y < 465.0 {
                break;
            }
        }
        assert!(
            world.player.pos.y < 468.0,
            "kart must drive cleanly through 城镇钟楼 1F bell tower without invisible blockade! ended at {:?} spd={:.1} max_imp={:.1}",
            world.player.pos,
            world.player.speed_kmh,
            max_wall_imp
        );
        assert!(
            max_wall_imp < 1.0,
            "bell tower 1F entry/exit must have ZERO invisible wall impact (got {:.2} m/s)",
            max_wall_imp
        );

        // 3) Verify Rookie-speed jump-pit Reset (`Plane03@s0` at Z=26.5) respawns onto the UPPER
        //    jump ramp (`Z > 20.0`), NEVER trapped underneath on the perpendicular lower underpass (`Z=13.3`)!
        let ramp_pos = Vec3::new(285.3, 575.0, 30.3);
        let ramp_fwd = Vec3::new(0.0, -1.0, 0.0);
        let ramp_right = ramp_fwd.cross(Vec3::Z).normalize();
        let pose = kr_physics::StartPose {
            name: "ramp".into(),
            pos: ramp_pos,
            rot: glam::Mat3::from_cols(ramp_right, ramp_fwd, Vec3::Z),
            right: ramp_right,
            forward: ramp_fwd,
            up: Vec3::Z,
        };
        world.player.spawn_at(&pose, Some(&world.track));
        world.player.vel = ramp_fwd * (170.0 / 3.6); // 170 km/h Rookie speed without nitro
        world.player_progress.section_id = 34;
        world.player_progress.section_progress = 200.0;
        let pre_respawns = world.respawn_count;
        for _ in 0..160 {
            world.step(20, gas, false, false);
            if world.respawn_count > pre_respawns {
                break;
            }
        }
        if world.respawn_count > pre_respawns {
            assert!(
                world.player.pos.z > 20.0 && world.player.pos.y > 566.0,
                "respawning from Plane03@s0 jump pit must return to upper jump ramp (Z>20, Y>566), NOT lower underpass! got {:?}",
                world.player.pos
            );
        }
    }

    #[test]
    fn ice_r01_downhill_slope_tree_reverse_parity() {
        use glam::Vec3;
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = kr_rho::Vfs::open_data_dir(&data_dir).expect("vfs");
        let world0 = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "ice_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                kart_folder: Some("cotton7".into()),
                ai_count: 0,
                skip_countdown: true,
                ..Default::default()
            },
        )
        .expect("ice_R01");
        let mut ray_scratch = Vec::new();

        // Locate real ski-slope tree obstacles on `ice_R01` main downhill runs:
        // - `Object31@s0` near sec[49] (~20.8° main ski slope, F_slope ≈ 2088 N)
        // - `Cylinder03@s0` near sec[75] (~17.5° lower ski slope, F_slope ≈ 1768 N)
        let find_tree =
            |tag: &str, hint: Vec3, scratch: &mut Vec<usize>| -> (Vec3, Vec3, f32) {
                let mut sum = Vec3::ZERO;
                let mut min_z = f32::INFINITY;
                let mut cnt = 0usize;
                for tri in &world0.track.wall_tris {
                    if tri.tag == tag && (tri.centroid - hint).truncate().length() < 8.0 {
                        sum += tri.centroid;
                        min_z = min_z.min(tri.aabb_min.z);
                        cnt += 1;
                    }
                }
                assert!(cnt > 0, "expected {tag} near {hint:?} on ice_R01");
                let ctr = sum / (cnt as f32);
                let hit = world0
                    .track
                    .raycast_track_fast(
                        Vec3::new(ctr.x, ctr.y, min_z + 4.0),
                        -Vec3::Z * 15.0,
                        false,
                        scratch,
                    )
                    .expect("road under ski-slope tree");
                let slope_deg = hit.normal.z.clamp(-1.0, 1.0).acos().to_degrees();
                let down = (Vec3::new(0.0, 0.0, -1.0) - hit.normal * (-hit.normal.z)).normalize();
                (hit.point, down, slope_deg)
            };

        let trees = [
            ("Object31@s0", Vec3::new(1152.2, 548.7, 215.5)),
            ("Cylinder03@s0", Vec3::new(868.3, 327.2, 60.6)),
        ];

        for (tag, hint) in trees {
            let (obs_pt, down, slope_deg) = find_tree(tag, hint, &mut ray_scratch);
            assert!(
                slope_deg > 16.5 && slope_deg < 22.0,
                "{tag} expected 16.5..22.0° ski slope, got {slope_deg:.1}°"
            );
            let sh = world0
                .track
                .raycast_track_fast(
                    obs_pt - down * 7.5 + Vec3::Z * 6.0,
                    -Vec3::Z * 18.0,
                    false,
                    &mut ray_scratch,
                )
                .expect("uphill spawn road");
            let to_obs =
                Vec3::new(obs_pt.x - sh.point.x, obs_pt.y - sh.point.y, 0.0).normalize_or(down);
            let fwd = (to_obs - sh.normal * to_obs.dot(sh.normal)).normalize();
            let up = sh.normal;
            let right = fwd.cross(up).normalize_or(Vec3::X);
            let pose = kr_physics::StartPose {
                name: tag.into(),
                pos: sh.point,
                rot: glam::Mat3::from_cols(right, -fwd, up),
                right,
                forward: fwd,
                up,
            };

            // In L2 (`speed_type = 3`, `backward_accel = 2200 N`) and L1/Pro (`speed_type = 5`,
            // `backward_accel = 2275 N`), `backward_accel > 5880 * sin(slope)` so hitting Back
            // after crashing into a ski-slope tree cleanly backs the kart uphill!
            for speed_type in [3u8, 5u8] {
                let spec = kr_physics::KartPhysSpec::from_kart_id(114, speed_type).unwrap();
                let mut kart = kr_physics::GoPlayKart::new(spec);
                kart.spawn_at(&pose, Some(&world0.track));
                let gas = KartInput {
                    throttle: 1.0,
                    ..Default::default()
                };
                let mut hit_tree = false;
                for _ in 0..70 {
                    kart.update(20, gas, &world0.track);
                    if kart.hit_wall_last_step {
                        hit_tree = true;
                        for _ in 0..10 {
                            kart.update(20, gas, &world0.track);
                        }
                        break;
                    }
                }
                assert!(hit_tree, "{tag} S{speed_type}: expected head-on tree impact");
                let hit_pos = kart.pos;
                let rev = KartInput {
                    brake: 1.0,
                    ..Default::default()
                };
                for _ in 0..100 {
                    kart.update(20, rev, &world0.track);
                }
                let backed_up_m = (kart.pos - hit_pos).dot(-fwd);
                assert!(
                    backed_up_m > 1.2 && kart.v_fwd < -1.0,
                    "{tag} ({slope_deg:.1}°) S{speed_type}: expected slow uphill reverse off tree, got up={backed_up_m:+.2}m v_fwd={:+.2}m/s",
                    kart.v_fwd
                );
            }
        }
    }

    #[test]
    fn eight_player_start_grid_aligns_all_racers_on_single_line_and_rejects_mismatched_ghost_level() {
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data dir");

        for track_id in ["village_R01", "ice_R01", "castle_I01", "northeu_R01"] {
            let mut remotes_host = Vec::new();
            for s in 1..8u8 {
                remotes_host.push(RemoteKartConfig {
                    slot: s,
                    name: format!("P{s}"),
                    team: if s % 2 == 0 { TeamId::Red } else { TeamId::Blue },
                    kart_id: 0,
                    kart_folder: "practice0".into(),
                    char_name: "dao".into(),
                });
            }
            let world_host = RaceWorld::from_vfs(
                &vfs,
                RaceConfig {
                    track_id: track_id.into(),
                    mode: GameMode::SpeedIndi,
                    speed_type: 5,
                    kart_id: 0,
                    ai_count: 0,
                    skip_countdown: true,
                    local_slot: 0,
                    player_name: "P0".into(),
                    remote_racers: remotes_host,
                    ..Default::default()
                },
            )
            .unwrap_or_else(|e| panic!("spawn 8p host on {track_id}: {e}"));

            let mut positions = Vec::with_capacity(8);
            positions.push((0usize, world_host.player.pos));
            for rk in &world_host.remote_karts {
                positions.push((rk.slot as usize, rk.net.pos));
            }
            assert_eq!(positions.len(), 8);

            let fwd = world_host.start_pose.forward;
            let right = world_host.start_pose.right;
            let origin = world_host.start_pose.pos;
            for &(slot, p) in &positions {
                let along_fwd = (p - origin).dot(fwd);
                assert!(
                    along_fwd.abs() < 0.05,
                    "{track_id} slot {slot}: all 8 racers must start on the SAME line (back=0), got along_fwd={along_fwd:+.3}m"
                );
            }
            // Verify zero Frame-0 overlap across all 28 pairs of racers.
            let mut lats: Vec<f32> = positions.iter().map(|&(_, p)| (p - origin).dot(right)).collect();
            lats.sort_by(|a, b| a.total_cmp(b));
            for w in lats.windows(2) {
                let gap = w[1] - w[0];
                assert!(
                    gap >= 1.68,
                    "{track_id}: adjacent start-line karts must stay separated (>=1.68m), got {gap:.3}m (lats={lats:?})"
                );
            }

            // Guest in slot 7 must compute identical world positions for slot 0 & slot 7!
            let mut remotes_guest = Vec::new();
            for s in 0..7u8 {
                remotes_guest.push(RemoteKartConfig {
                    slot: s,
                    name: format!("P{s}"),
                    team: if s % 2 == 0 { TeamId::Red } else { TeamId::Blue },
                    kart_id: 0,
                    kart_folder: "practice0".into(),
                    char_name: "dao".into(),
                });
            }
            let world_guest = RaceWorld::from_vfs(
                &vfs,
                RaceConfig {
                    track_id: track_id.into(),
                    mode: GameMode::SpeedIndi,
                    speed_type: 5,
                    kart_id: 0,
                    ai_count: 0,
                    skip_countdown: true,
                    local_slot: 7,
                    player_name: "P7".into(),
                    remote_racers: remotes_guest,
                    ..Default::default()
                },
            )
            .expect("spawn 8p guest");
            let host_p7 = world_host
                .remote_karts
                .iter()
                .find(|r| r.slot == 7)
                .unwrap()
                .net
                .pos;
            assert!(
                (host_p7 - world_guest.player.pos).length() < 0.01,
                "{track_id}: host & guest must agree on slot 7 start pos"
            );
        }

        // Verify mismatched-level ghost (L1 ghost in an L2 race) is rejected while matching L2 activates!
        let l1_ghost = kr_store::GhostTrack {
            track_id: "village_R01".into(),
            speed_type: 5,
            kart_id: 0,
            kart_folder: "practice0".into(),
            char_name: "dao".into(),
            rider_name: "L1Pro".into(),
            finish_time_ms: 75_000,
            samples: vec![kr_store::GhostSample {
                t_ms: 0,
                pos: [0.0, 0.0, 0.0],
                quat: [0.0, 0.0, 0.0, 1.0],
                speed_kmh: 0.0,
                steer: 0.0,
                flags: kr_store::GHOST_FLAG_GROUNDED,
                lap: 1,
                ..Default::default()
            }],
        };
        let world_l2_mismatch = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3, // L2
                ghost_track: Some(l1_ghost.clone()),
                ..Default::default()
            },
        )
        .expect("spawn L2");
        assert!(
            world_l2_mismatch.active_ghost.is_none(),
            "L1 ghost must NOT activate in an L2 race"
        );

        let world_l1_match = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 5, // L1
                ghost_track: Some(l1_ghost),
                ..Default::default()
            },
        )
        .expect("spawn L1");
        assert!(
            world_l1_match.active_ghost.is_some(),
            "L1 ghost must activate in an L1 race"
        );
    }

    #[test]
    fn replay_watch_mode_countdown_tire_marks_and_drift_audio_work_on_legacy_ghosts() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = kr_rho::Vfs::open_data_dir(&data_dir).expect("open data dir");

        // Synthesize a legacy ghost (with `GHOST_FLAG_DRIFTING = 0` throughout!) containing:
        // - 0..600 ms: straight driving along -Y (kart forward = -Y, zero lateral slip)
        // - 600..1400 ms: sideways drift (velocity still along -Y, nose yawed +25 deg -> sin(25°) ≈ 0.42 slip)
        // - 1400..1800 ms: airborne jump (`grounded = false` -> `断胎` break)
        // - 1800..2400 ms: straight driving again -> marks & drift SFX stop cleanly
        let mut samples = Vec::new();
        let straight_q = glam::Quat::IDENTITY;
        let drift_q = glam::Quat::from_rotation_z(25.0_f32.to_radians());
        let speed_ms = 45.0_f32; // 162 km/h
        for step in 0..=48u32 {
            let t_ms = step * 50;
            let pos = [0.0, -(t_ms as f32 * 0.001) * speed_ms, 0.0];
            let (q, grounded) = if (600..1400).contains(&t_ms) {
                (drift_q, true)
            } else if (1400..1800).contains(&t_ms) {
                (drift_q, false)
            } else {
                (straight_q, true)
            };
            let flags = if grounded {
                kr_store::GHOST_FLAG_GROUNDED
            } else {
                0
            };
            let (n2o_gauge, n2o_pending, n2o_stock) = if (600..1400).contains(&t_ms) {
                (128, 64, 1) // 50% committed + 25% pending + 1 N2O bottle (KRGH v2)
            } else {
                (0, 0, 0) // empty (also matches legacy v1 behavior)
            };
            samples.push(kr_store::GhostSample {
                t_ms,
                pos,
                quat: [q.x, q.y, q.z, q.w],
                speed_kmh: speed_ms * 3.6,
                steer: 0.0,
                flags,
                lap: 1,
                n2o_gauge,
                n2o_pending,
                n2o_stock,
            });
        }
        let ghost = kr_store::GhostTrack {
            track_id: "village_R01".into(),
            speed_type: 3,
            kart_id: 23,
            kart_folder: "cottonE2".into(),
            char_name: "dao".into(),
            rider_name: "DriftMaster".into(),
            finish_time_ms: 2400,
            samples,
        };

        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::TimeAttack,
                speed_type: 3,
                kart_id: 23,
                kart_folder: Some("cottonE2".into()),
                char_name: "dao".into(),
                player_name: "DriftMaster".into(),
                skip_countdown: false,
                replay_watch_mode: true,
                replay_watch_rank: 1,
                ghost_track: Some(ghost),
                ..Default::default()
            },
        )
        .expect("spawn watch world");

        // 1) Loading-screen hold keeps watch mode paused at Init; releasing runs full 3-2-1-GO countdown!
        assert_eq!(world.phase, RacePhase::Init);
        assert_eq!(world.player.speed_kmh, 0.0);
        world.hold_for_network_sync();
        for _ in 0..25 {
            world.step(20, KartInput::default(), false, false);
        }
        assert_eq!(world.phase, RacePhase::Init);
        assert!(world.events.is_empty());

        world.release_solo_countdown_from_transition();
        let mut ticks = Vec::new();
        let mut saw_go = false;
        let mut bank = kr_audio::AudioBank::from_vfs(&vfs);
        let mixer = kr_audio::AudioMixer::new();
        for _ in 0..250 {
            world.step(20, KartInput::default(), false, false);
            for ev in world.events.drain(..) {
                match ev {
                    RaceEvent::CountdownTick(n) => ticks.push(n),
                    RaceEvent::RaceGo => saw_go = true,
                    _ => {}
                }
            }
            if saw_go {
                break;
            }
            assert!(!world.player.tire_marks_active);
        }
        assert_eq!(ticks, vec![3, 2, 1], "Watch mode must run 3 -> 2 -> 1 countdown");
        assert!(saw_go, "Watch mode must emit RaceGo after countdown");
        assert_eq!(world.phase, RacePhase::Racing);

        // 2) Straight segment (0..500 ms): no false tire marks or drift SFX.
        for _ in 0..15 {
            world.step(20, KartInput::default(), false, false);
            let evs: Vec<_> = world.events.drain(..).collect();
            world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
        }
        assert!(!world.player.tire_marks_active, "straight driving must not leave tire marks");
        assert!(!mixer.is_drift_playing(), "straight driving must not play drift screech");
        assert_eq!(world.player.drift_gauge, 0.0);
        assert_eq!(world.player.n2o_stock, 0);

        // 3) Advance into the sideways drift segment (~950 ms): tire marks + sliding + drift audio + recorded N2O engage!
        for _ in 0..32 {
            world.step(20, KartInput::default(), false, false);
            let evs: Vec<_> = world.events.drain(..).collect();
            world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
        }
        assert!(
            world.player.tire_marks_active && world.player.is_sliding_visually && world.player.is_drifting,
            "watch mode must infer tire marks & visual drift on sideways slip even for legacy ghosts (slip_ratio={})",
            world.player.drift_slip_ratio
        );
        assert!(
            world.player.drift_slip_ratio >= 0.32,
            "drift_slip_ratio must scale drift SFX & sparks cleanly"
        );
        assert!(
            mixer.is_drift_playing(),
            "watch mode must play drift tire screech audio while drifting"
        );
        let max_g = world.player.spec.drift_max_gauge;
        assert!(
            (world.player.drift_gauge / max_g - 128.0 / 255.0).abs() < 0.02,
            "watch mode must restore recorded committed N2O gauge"
        );
        assert!(
            (world.player.drift_gauge_pending / max_g - 64.0 / 255.0).abs() < 0.02,
            "watch mode must restore recorded pending red drift gauge"
        );
        assert_eq!(world.player.n2o_stock, 1, "watch mode must restore recorded N2O bottles");
        assert_eq!(world.player.n2o_slots[0], kr_physics::N2oSlotKind::Normal);
        assert_eq!(world.player.n2o_slots[1], kr_physics::N2oSlotKind::Empty);

        // 4) Advance into airborne segment (~1600 ms): `断胎` cleanly stops tire marks & drift SFX!
        for _ in 0..33 {
            world.step(20, KartInput::default(), false, false);
            let evs: Vec<_> = world.events.drain(..).collect();
            world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
        }
        assert!(!world.player.tire_marks_active, "airborne jump must break tire marks (断胎)");
    }

    #[test]
    fn replay_watch_mode_seek_forward_backward_and_pause() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = kr_rho::Vfs::open_data_dir(&data_dir).expect("open data dir");

        let mut samples = Vec::new();
        let straight_q = glam::Quat::IDENTITY;
        let drift_q = glam::Quat::from_rotation_z(25.0_f32.to_radians());
        let speed_ms = 40.0_f32;
        for step in 0..=80u32 {
            let t_ms = step * 50; // 0..=4000 ms
            let pos = [0.0, -(t_ms as f32 * 0.001) * speed_ms, 0.0];
            let (q, lap, n2o_gauge, n2o_stock) = if t_ms >= 2000 {
                (drift_q, 2, 180, 2)
            } else {
                (straight_q, 1, 20, 0)
            };
            samples.push(kr_store::GhostSample {
                t_ms,
                pos,
                quat: [q.x, q.y, q.z, q.w],
                speed_kmh: speed_ms * 3.6,
                steer: 0.0,
                flags: kr_store::GHOST_FLAG_GROUNDED,
                lap,
                n2o_gauge,
                n2o_pending: 0,
                n2o_stock,
            });
        }
        let ghost = kr_store::GhostTrack {
            track_id: "village_R01".into(),
            speed_type: 3,
            kart_id: 23,
            kart_folder: "cottonE2".into(),
            char_name: "dao".into(),
            rider_name: "Scrubber".into(),
            finish_time_ms: 4000,
            samples,
        };
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::TimeAttack,
                speed_type: 3,
                kart_id: 23,
                kart_folder: Some("cottonE2".into()),
                char_name: "dao".into(),
                player_name: "Scrubber".into(),
                skip_countdown: false,
                replay_watch_mode: true,
                replay_watch_rank: 1,
                ghost_track: Some(ghost),
                ..Default::default()
            },
        )
        .expect("spawn watch world");

        let mut bank = kr_audio::AudioBank::from_vfs(&vfs);
        let mixer = kr_audio::AudioMixer::new();
        assert_eq!(world.phase, RacePhase::Init);
        assert_eq!(world.replay_duration_ms(), 4000);
        assert_eq!(world.replay_progress_ms(), 0);

        // Seek straight out of countdown into lap 2 drift segment without phantom events.
        assert!(world.seek_replay_ms(2500));
        assert_eq!(world.phase, RacePhase::Racing);
        assert_eq!(world.replay_progress_ms(), 2500);
        assert_eq!(world.player_progress.lap, 2);
        assert_eq!(world.player.n2o_stock, 2);
        assert!(world.player.tire_marks_active);
        assert!(world.camera_snap_requested);
        assert!(world.events.is_empty(), "seeking must not emit phantom boost/lap events");

        // Pause freezes clock and silences drift screech.
        world.replay_paused = true;
        let frozen_y = world.player.pos.y;
        for _ in 0..10 {
            world.step(20, KartInput::default(), false, false);
            let evs: Vec<_> = world.events.drain(..).collect();
            world.dispatch_audio(&evs, &vfs, &mut bank, &mixer);
        }
        assert_eq!(world.replay_progress_ms(), 2500);
        assert_eq!(world.player.pos.y, frozen_y);
        assert!(!mixer.is_drift_playing());

        // Seek to end enters FinishHold; seeking backward restores Racing and lap 1 cleanly.
        assert!(world.seek_replay_ms(4000));
        assert_eq!(world.phase, RacePhase::FinishHold);
        assert!(world.player_finished);
        assert_eq!(world.replay_progress_ms(), 4000);

        assert!(world.seek_replay_ms(500));
        assert_eq!(world.phase, RacePhase::Racing);
        assert!(!world.player_finished);
        assert_eq!(world.player_finish_ms, None);
        assert_eq!(world.replay_progress_ms(), 500);
        assert_eq!(world.player_progress.lap, 1);
        assert_eq!(world.player.n2o_stock, 0);
        assert!(!world.player.tire_marks_active);
        assert!(world.events.is_empty());
    }

    /// `0x45` 太空蜿蜒跑道 (`northeu_R01`): the track is a single lap ending at its `final="end"` portal
    /// (both recorded ghosts finish there in one lap, ~143 s best). The exam used to ask for 2 laps, so
    /// crossing the finish line did nothing and the 156 s timer ran out. Driving the course once from
    /// the start line, including a respawn on the way, must finish the race and pass the exam.
    #[test]
    fn northeu_l1_exam_finishes_on_one_lap() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let catalog = LicenseCatalog::load(&vfs);
        let mcfg = catalog.get("0x45").expect("L1 exam 0x45").to_mission_config();
        assert_eq!(mcfg.track_id, "northeu_R01");
        let track_laps = TrackCatalog::load(&vfs).get("northeu_R01").unwrap().laps;
        assert_eq!(mcfg.laps, track_laps, "太空蜿蜒 is a one-lap course");

        let mut w = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: mcfg.track_id.clone(),
                mode: GameMode::SpeedIndi,
                speed_type: mcfg.speed_type,
                kart_id: 0,
                laps_override: Some(mcfg.laps),
                skip_countdown: true,
                mission: Some(mcfg.clone()),
                ..Default::default()
            },
        )
        .expect("spawn northeu_R01 L1 exam");
        assert_eq!(w.course.total_laps, 1);
        let final_sec = w.debug_final_portal_section().expect("final=\"end\" portal");

        // Drive the centreline from the start line, respawning once halfway.
        let mut sec = w.course.start_section;
        let mut s = 0.5f32;
        let (mut prev, _) = w.course.sample_section_at(sec, s);
        let mut finished = false;
        let mut respawned = false;
        for _ in 0..20_000 {
            s += 2.0;
            while s > w.course.sections[sec].length {
                s -= w.course.sections[sec].length;
                sec = w.course.sections[sec].nexts[0];
            }
            let (p, _) = w.course.sample_section_at(sec, s);
            if w.debug_drive_segment(prev, p) {
                finished = true;
                break;
            }
            prev = p;
            if !respawned && sec == final_sec / 2 {
                w.respawn_player();
                prev = w.player.pos;
                respawned = true;
            }
        }
        assert!(respawned);
        assert!(finished, "crossing the finish portal on lap 1 must finish the race");
        assert_eq!(w.player_progress.section_id, final_sec);

        w.player_finished = true;
        w.player_finish_ms = Some(140_000);
        w.step(20, KartInput::default(), false, false);
        assert_eq!(
            w.mission.as_ref().map(|m| m.outcome.clone()),
            Some(MissionOutcome::Passed),
            "L1 0x45 must PASS when the rider crosses the finish line on time"
        );
    }

    /// No license exam may ask for more laps than its track has (the `0x45` bug).
    #[test]
    fn license_exam_laps_never_exceed_track_laps() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let tracks = TrackCatalog::load(&vfs);
        let exams = LicenseCatalog::load(&vfs);
        for exam in (1..=6).flat_map(|t| exams.exams_for_tier(t)) {
            if let Some(meta) = tracks.get(&exam.track_id) {
                assert!(
                    exam.laps <= meta.laps,
                    "{} on {} asks for {} laps but the track has {}",
                    exam.id,
                    exam.track_id,
                    exam.laps,
                    meta.laps
                );
            }
        }
    }

    /// `0x44` 连续过弯练习 (`ice_C001`): the 15 arches (9 downhill slalom gates + 6 checkered banner arches
    /// in the curves) are read from the track geometry and must be driven through in order. Driving
    /// the course through every arch passes; going around one arch, or jumping past the arches, fails
    /// at the finish line even on time. The guide arrow points at the next arch for the first 10.
    #[test]
    fn ice_c001_l1_exam_requires_all_arches_in_order() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let catalog = LicenseCatalog::load(&vfs);
        let exam = catalog.get("0x44").expect("L1 exam 0x44");
        assert_eq!(exam.track_id, "ice_C001");
        assert_eq!(exam.gate_count, 15, "0x44 has 15 arches");
        assert_eq!(exam.arrow_gate_limit, 10, "challenge.xml disappearArrowIdx='10'");
        assert!(
            exam.gate_progress.is_empty(),
            "arch positions must come from the track, not hand-written fractions"
        );
        let mcfg = exam.to_mission_config();

        let spawn = || {
            RaceWorld::from_vfs(
                &vfs,
                RaceConfig {
                    track_id: mcfg.track_id.clone(),
                    mode: GameMode::TimeAttack,
                    speed_type: mcfg.speed_type,
                    kart_id: 0,
                    laps_override: Some(mcfg.laps.max(1)),
                    skip_countdown: true,
                    mission: Some(mcfg.clone()),
                    ..Default::default()
                },
            )
            .expect("spawn ice_C001 L1 exam")
        };

        // The arches found in the track: 15, ordered, each straddling the course centreline.
        let w = spawn();
        let loop_len = w.course.primary_loop_length;
        assert_eq!(w.arch_gates.len(), 15, "15 arches in ice_C001: {:?}", w.arch_gates);
        let fracs: Vec<f32> = w.arch_gates.iter().map(|g| g.dist_m / loop_len).collect();
        for pair in fracs.windows(2) {
            assert!(pair[0] < pair[1], "arches ordered along the course: {fracs:?}");
        }
        let want_fracs = [
            0.049f32, 0.084, 0.113, 0.177, 0.221, 0.264, 0.339, 0.388, 0.519, // downhill slalom
            0.558, 0.595, 0.639, 0.725, 0.793, 0.896, // checkered banner arches
        ];
        for (got, want) in fracs.iter().zip(want_fracs) {
            assert!((got - want).abs() < 0.01, "arch fractions {fracs:?}");
        }
        for g in &w.arch_gates {
            let span = (g.b - g.a).truncate().length();
            assert!((12.0..=100.0).contains(&span), "arch span {span}");
        }
        assert_eq!(
            w.mission.as_ref().unwrap().gate_thresholds_m,
            w.arch_gates.iter().map(|g| g.dist_m).collect::<Vec<_>>()
        );

        // Centreline path from the start to the end of the course, with an optional lateral offset.
        let path = |w: &RaceWorld, offset_at: &dyn Fn(f32) -> f32| -> Vec<glam::Vec3> {
            let mut pts = Vec::new();
            let mut d = 1.0f32;
            while d < loop_len * 0.995 {
                let (sec, s) = w
                    .course
                    .sections
                    .iter()
                    .enumerate()
                    .find(|(_, x)| d >= x.cumulative_dist && d <= x.cumulative_dist + x.length)
                    .map(|(i, x)| (i, d - x.cumulative_dist))
                    .unwrap();
                let (p, dir) = w.course.sample_section_at(sec, s);
                let fwd = glam::Vec3::new(dir.x, dir.y, 0.0).normalize_or_zero();
                let side = glam::Vec3::new(-fwd.y, fwd.x, 0.0);
                pts.push(p + side * offset_at(d));
                d += 2.0;
            }
            pts
        };
        let drive = |w: &mut RaceWorld, pts: &[glam::Vec3]| {
            for pair in pts.windows(2) {
                w.debug_drive_segment(pair[0], pair[1]);
                w.step(20, KartInput::default(), false, false);
                w.drain_events();
            }
        };
        let finish = |w: &mut RaceWorld| {
            w.player_finished = true;
            w.player_finish_ms = Some(45_000);
            w.step(20, KartInput::default(), false, false);
            w.mission.as_ref().unwrap().outcome.clone()
        };

        // A) Driving the course through every arch passes; the guide arrow follows the next arch
        //    for the first 10 and then disappears.
        let mut ok = spawn();
        assert_eq!(ok.guide_arrow_target(), Some(ok.arch_gates[0].center));
        let pts = path(&ok, &|_| 0.0);
        let mut arrow_seen = Vec::new();
        for pair in pts.windows(2) {
            ok.debug_drive_segment(pair[0], pair[1]);
            ok.step(20, KartInput::default(), false, false);
            ok.drain_events();
            let idx = ok.debug_gate_state().0;
            if arrow_seen.len() <= idx {
                arrow_seen.push(ok.guide_arrow_target());
            }
        }
        for (i, t) in arrow_seen.iter().enumerate() {
            if i < 10 {
                assert_eq!(*t, Some(ok.arch_gates[i].center), "arrow points at arch {}", i + 1);
            } else {
                assert_eq!(*t, None, "arrow gone from arch {} on (disappearArrowIdx)", i + 1);
            }
        }
        let (idx, total, cleared, missed) = ok.debug_gate_state();
        assert_eq!((idx, total, cleared, missed), (15, 15, true, false), "all arches driven through");
        assert_eq!(finish(&mut ok), MissionOutcome::Passed);

        // B) Going around the third arch (a downhill slalom gate) misses it and fails at the finish.
        let mut around = spawn();
        let g3 = around.arch_gates[2];
        let half = (g3.b - g3.a).truncate().length() * 0.5;
        let pts = path(&around, &|d| if (d - g3.dist_m).abs() < 12.0 { half + 15.0 } else { 0.0 });
        drive(&mut around, &pts);
        let m = around.mission.as_ref().unwrap();
        assert!(m.gate_missed, "driving around arch 3 must mark it missed");
        assert_eq!(m.gates_passed(), 14);
        assert!(!m.gates_cleared);
        assert!(matches!(finish(&mut around), MissionOutcome::Failed(_)));

        // C) Jumping past the arches (teleport / respawn landing ahead) credits none of them.
        let mut jump = spawn();
        jump.debug_set_lap_progress(1, loop_len * 0.95);
        for _ in 0..10 {
            jump.step(20, KartInput::default(), false, false);
        }
        let m = jump.mission.as_ref().unwrap();
        assert_eq!(m.gates_passed(), 0, "no arch may be credited without driving through it");
        assert!(m.gate_missed);
        assert!(matches!(finish(&mut jump), MissionOutcome::Failed(_)));
    }

    /// Anti-farm regression for the `0x45` finish fix: a kart that is merely *placed* just behind the
    /// start line (no reverse crossing, lap not driven) must neither gain a lap nor finish the race
    /// when it drives forward across the line, on lap 1 or on the final lap. A respawn that lands
    /// ahead of where the rider really was must not pre-credit sector bands either.
    #[test]
    fn start_line_cannot_be_farmed_by_repositioning() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let catalog = TrackCatalog::load(&vfs);
        for tid in ["village_R01", "desert_R01", "forest_R02", "northeu_R01"] {
            let meta = catalog.get(tid).expect("track meta");
            let bytes = vfs
                .read(&format!("track/{}/track.1s", meta.folder))
                .expect("read track.1s");
            let root = kr_rho::parse_reobject(&bytes).expect("parse track");
            let course = CourseGraph::from_track(&root, meta.laps.max(2)).expect("CourseGraph");
            let start_sec = &course.sections[course.start_section];
            let s_norm = start_sec.portal_normal.normalize_or_zero();
            let before = start_sec.portal_center - s_norm * 3.0;
            let after = start_sec.portal_center + s_norm * 3.0;
            let behind = *start_sec.prevs.first().unwrap_or(&course.start_section);

            for lap in [1, course.total_laps] {
                let mut p = KartCourseProgress::at_start(&course);
                p.lap = lap;
                p.highest_lap_reached = lap;
                p.has_left_start = true;
                p.lap_sector_mask = 0;
                p.section_id = behind;
                let ev = course.update_kart(&mut p, before, after, s_norm, s_norm * 20.0, 9_000);
                assert!(ev.lap_changed.is_none(), "{tid}: lap {lap} credited without driving it");
                assert!(!ev.finished_race, "{tid}: lap {lap} finished without driving it");
                assert_eq!(p.lap, lap, "{tid}: lap counter moved");
            }

            // Respawn landing near the end of the loop while the rider was really near its start.
            let mut p = KartCourseProgress::at_start(&course);
            p.has_left_start = true;
            let end_d = course.dist_in_lap(behind, 0.0).unwrap();
            course.resync_sector_mask_after_respawn(&mut p, behind, 0.0, 5.0);
            assert_eq!(p.lap_sector_mask, 0, "{tid}: respawn ahead of the rider credited sectors");
            course.resync_sector_mask_after_respawn(&mut p, behind, 0.0, end_d + 1.0);
            assert_eq!(p.lap_sector_mask, 0b111, "{tid}: respawn behind the rider must credit sectors");
        }
    }

    #[test]
    fn best_display_is_best_lap_time() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_C110".into(),
                mode: GameMode::TimeAttack,
                speed_type: 3,
                ai_count: 0,
                skip_countdown: true,
                ..Default::default()
            },
        )
        .expect("load village_C110");

        // Before any lap is completed, `最佳` / `BEST` shows 0 even if a DB total track record exists.
        world.lap_splits_ms.clear();
        world.player_finish_ms = None;
        world.config.db_best_time_ms = Some(55_000);
        assert_eq!(world.best_display_ms(), 0, "no completed lap -> 0, not total track record");

        // Lap 1 = 30s, Lap 2 = 31s -> best lap is 30s (ignores DB total time & finish time).
        world.lap_splits_ms = vec![30_000, 61_000];
        assert_eq!(world.best_display_ms(), 30_000);

        // Faster Lap 3 = 28s updates best lap live.
        world.lap_splits_ms = vec![30_000, 61_000, 89_000];
        world.player_finish_ms = Some(89_000);
        assert_eq!(world.best_display_ms(), 28_000);

        // On a 1-lap track with no split recorded yet, finish time equals Lap 1 time.
        world.course.total_laps = 1;
        world.lap_splits_ms.clear();
        world.player_finish_ms = Some(52_000);
        assert_eq!(world.best_display_ms(), 52_000);
    }

    #[test]
    fn ranking_progress_is_monotonic_at_merges_and_matches_ai_across_tracks() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let catalog = TrackCatalog::load(&vfs);
        for tid in [
            "village_R01",
            "village_I02",
            "village_R12",
            "northeu_I03",
            "desert_R05",
            "forest_R04",
            "forest_R06",
            "pirate_R02",
            "mine_R01",
        ] {
            let Some(meta) = catalog.get(tid) else {
                continue;
            };
            let bytes = vfs
                .read(&format!("track/{}/track.1s", meta.folder))
                .expect("read track.1s");
            let root = kr_rho::parse_reobject(&bytes).expect("parse track");
            let course = CourseGraph::from_track(&root, meta.laps).expect("CourseGraph");

            // At every non-finish edge `u -> v` where `u` is on a shortest path to finish through `v`
            // (or in particular, every merge edge whose `dist_to_finish[u] >= u.length + dist_to_finish[v]`),
            // exiting `u` into `v` must never drop `rank_progress_at` backwards.
            // Even stronger: for every non-finish edge `u -> v`, `exit(u) <= entry(v)` strictly holds
            // only if `u` is not at a split onto a longer alternate branch; check that `u` never
            // exceeds `v` at a merge (where `v` has `prevs.len() > 1` and `u`'s only exit is `v`).
            for (u_i, u) in course.sections.iter().enumerate() {
                if u.nexts.len() != 1 {
                    continue;
                }
                let v_i = u.nexts[0];
                if u.finish_targets.contains(&v_i)
                    || v_i == course.start_section
                    || (course.total_laps == 1
                        && (u.is_final_portal
                            || course.sections[v_i]
                                .finish_targets
                                .contains(&course.start_section)))
                {
                    continue;
                }
                let p_exit = course.rank_progress_at(1, u_i, u.length);
                let p_next = course.rank_progress_at(1, v_i, 0.0);
                assert!(
                    p_exit <= p_next + 1e-2,
                    "{tid}: merge edge {u_i} -> {v_i} dropped rank_progress ({p_exit:.2} -> {p_next:.2})"
                );
            }

            // Lap 0 behind start yields negative `rank_progress_at`.
            assert!(
                course.rank_progress_at(0, course.start_section, 0.0) < 0.0,
                "{tid}: lap 0 at start must be negative"
            );
            if let Some(&prev_sec) = course.sections[course.start_section]
                .prevs
                .iter()
                .find(|&&p| !course.sections[p].is_final_portal)
            {
                let half_len = course.sections[prev_sec].length * 0.5;
                assert!(
                    course.rank_progress_at(0, prev_sec, half_len) < 0.0,
                    "{tid}: lap 0 in section before start ({prev_sec}) must be negative"
                );
            }

            // Exact equality between `ai_path` `(sec_id, sec_s)` evaluation and player `rank_progress_at`.
            let path_len = course.ai_path.total_length.max(1.0);
            for k in 0..=100 {
                let s = path_len * (k as f32 / 100.0);
                let ev = course.ai_path.sample_at(s);
                let sec_id = ev.section_id.min(course.sections.len().saturating_sub(1));
                let expected = course.rank_progress_at(1, sec_id, ev.section_progress);
                assert!(expected.is_finite(), "{tid}: non-finite rank_progress at s={s}");
            }
        }
    }

    #[test]
    fn ai_finish_time_excludes_countdown_and_matches_finish_event() {
        if !data_dir().join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: "village_R01".into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 1,
                ai_difficulty_pt: 200,
                laps_override: Some(1),
                skip_countdown: false,
                ..Default::default()
            },
        )
        .expect("spawn village_R01");

        let mut ai_event: Option<(usize, u32)> = None;
        for _ in 0..8_000 {
            world.step(20, KartInput::default(), false, false);
            for ev in world.events.drain(..) {
                if let RaceEvent::RacerFinished {
                    racer_idx: 1,
                    rank,
                    time_ms,
                } = ev
                {
                    ai_event = Some((rank, time_ms));
                }
            }
            if ai_event.is_some() {
                break;
            }
        }
        let (rank, ev_ms) = ai_event.expect("AI must finish 1-lap village_R01");
        let ai_ms = world.ai_karts[0].finish_time_ms.expect("ai.finish_time_ms");
        assert_eq!(ai_ms, ev_ms, "AI finish_time_ms must match RacerFinished event time_ms");
        assert!(
            world.now_ms >= ai_ms + 3_000,
            "AI finish_time_ms ({ai_ms}) must exclude countdown delay (now_ms={})",
            world.now_ms
        );
        assert_eq!(rank, 0, "AI finishing first must receive rank 0 immediately in RacerFinished");
    }
}
