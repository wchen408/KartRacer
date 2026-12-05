use std::path::Path;
use std::time::Instant;

use glam::Vec3;
use kr_game::{GameMode, RaceConfig, RaceWorld};
use kr_physics::KartInput;
use kr_rho::Vfs;

fn data_dir() -> &'static Path {
    Path::new("/Users/t/.gemini/antigravity/scratch/KartRider-Native/data")
}

#[test]
fn audit_ai_flicker_and_sim_performance() {
    if !data_dir().join("aaa.pk").exists() {
        return;
    }
    let vfs = Vfs::open_data_dir(data_dir()).expect("mount data");

    for track_id in ["village_R01", "ice_R01", "desert_R01"] {
        let mut world = RaceWorld::from_vfs(
            &vfs,
            RaceConfig {
                track_id: track_id.into(),
                mode: GameMode::SpeedIndi,
                speed_type: 3,
                kart_id: 114,
                ai_count: 7,
                skip_countdown: true,
                laps_override: Some(2),
                ..Default::default()
            },
        )
        .expect("load world");

        let gas = KartInput {
            throttle: 1.0,
            ..Default::default()
        };

        let n_ai = world.ai_karts.len();
        let mut prev_pos: Vec<Vec3> = world.ai_karts.iter().map(|a| a.pos).collect();
        let mut prev_up: Vec<Vec3> = world.ai_karts.iter().map(|a| a.rot.z_axis).collect();
        let mut prev_fwd: Vec<Vec3> = world.ai_karts.iter().map(|a| a.visual_forward).collect();
        let mut prev_grounded: Vec<bool> = world.ai_karts.iter().map(|a| a.grounded).collect();
        let mut prev_lat_vel: Vec<f32> = vec![0.0; n_ai];
        let mut prev2_lat_vel: Vec<f32> = vec![0.0; n_ai];

        let mut max_teleport = 0.0f32;
        let mut max_z_jump = 0.0f32;
        let mut teleport_count = 0usize;
        let mut pingpong_count = 0usize;
        let mut z_snap_count = 0usize;
        let mut grounded_flips = 0usize;
        let mut up_snaps = 0usize;
        let mut fwd_snaps = 0usize;
        let mut max_fwd_deg = 0.0f32;
        let mut max_fwd_dps = 0.0f32;

        let mut printed = 0usize;
        // Simulate 15 seconds at 60Hz (900 frames) using the exact `step_frame_paced` cadence (`14 + 2 ms`)
        let frames = 900usize;
        let t0 = Instant::now();
        for f in 0..frames {
            for &sub_ms in &[14u32, 2] {
                world.step(sub_ms, gas, false, false);
                let dt_s = sub_ms as f32 * 0.001;
                for i in 0..n_ai {
                    let ai = &world.ai_karts[i];
                    let dp = ai.pos - prev_pos[i];
                    let dp_xy = Vec3::new(dp.x, dp.y, 0.0);
                    let expected_fwd = ai.speed * dt_s;
                    // True positional teleport / snap above smooth forward + bounded lane speed!
                    let extra_disp = (dp_xy.length() - expected_fwd).max(0.0);
                    let teleport_thresh = (16.0 * dt_s).max(0.14);
                    let z_d = dp.z.abs();
                    if extra_disp > teleport_thresh {
                        teleport_count += 1;
                        if printed < 8 {
                            println!(
                                "  [{track_id} f={f} t={}ms ai={i}] POS_SNAP extra={extra_disp:.3}m dp_xy={:.3}m exp={expected_fwd:.3}m z={z_d:.3}m sec={} s={:.1} bounce={}",
                                world.now_ms, dp_xy.length(), ai.progress.section_id, ai.progress.section_progress, ai.bounce_active
                            );
                            printed += 1;
                        }
                    }
                    // Detect true back-and-forth sideways oscillation (L -> R -> L flicker, not a one-way S-bend).
                    let right = ai.forward.cross(Vec3::Z).normalize_or(ai.rot.x_axis);
                    let lat_vel = dp_xy.dot(right) / dt_s;
                    if prev2_lat_vel[i].abs() > 8.0
                        && prev_lat_vel[i].abs() > 8.0
                        && lat_vel.abs() > 8.0
                        && prev2_lat_vel[i].signum() != prev_lat_vel[i].signum()
                        && prev_lat_vel[i].signum() != lat_vel.signum()
                    {
                        pingpong_count += 1;
                        if printed < 8 {
                            println!(
                                "  [{track_id} f={f} t={}ms ai={i}] PINGPONG {:.1} -> {:.1} -> {lat_vel:.1} m/s",
                                world.now_ms, prev2_lat_vel[i], prev_lat_vel[i]
                            );
                            printed += 1;
                        }
                    }
                    prev2_lat_vel[i] = prev_lat_vel[i];
                    prev_lat_vel[i] = lat_vel;
                    if z_d > 0.45 {
                        z_snap_count += 1;
                    }
                    max_teleport = max_teleport.max(extra_disp);
                    max_z_jump = max_z_jump.max(z_d);
                    if ai.grounded != prev_grounded[i] {
                        grounded_flips += 1;
                    }
                    let cur_up = ai.rot.z_axis.normalize_or(Vec3::Z);
                    if cur_up.dot(prev_up[i]) < 0.985 {
                        up_snaps += 1;
                    }
                    let cur_fwd = ai.visual_forward.normalize_or(Vec3::Y);
                    let deg = cur_fwd.dot(prev_fwd[i]).clamp(-1.0, 1.0).acos().to_degrees();
                    let dps = deg / dt_s;
                    max_fwd_deg = max_fwd_deg.max(deg);
                    max_fwd_dps = max_fwd_dps.max(dps);
                    if deg > 9.0 || dps > 700.0 {
                        fwd_snaps += 1;
                        if printed < 10 {
                            println!(
                                "  [{track_id} f={f} t={}ms ai={i}] FWD_SNAP deg={deg:.2} ({dps:.0}deg/s) sec={} s={:.1} drift={} bounce={}",
                                world.now_ms, ai.progress.section_id, ai.progress.section_progress, ai.is_drifting, ai.bounce_active
                            );
                            printed += 1;
                        }
                    }
                    prev_pos[i] = ai.pos;
                    prev_up[i] = cur_up;
                    prev_fwd[i] = cur_fwd;
                    prev_grounded[i] = ai.grounded;
                }
            }
        }
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let us_per_frame = (elapsed_ms * 1000.0) / frames as f64;
        println!(
            "[AUDIT {track_id}] 7-AI 900f: {us_per_frame:.1} us/frame ({elapsed_ms:.1}ms total) | pos_snaps={teleport_count} (max_extra={max_teleport:.3}m) | pingpong={pingpong_count} | z_snaps={z_snap_count} (max={max_z_jump:.3}m) | grounded_flips={grounded_flips} | up_snaps={up_snaps} | fwd_snaps={fwd_snaps} (max={max_fwd_deg:.2}deg, {max_fwd_dps:.0}deg/s)"
        );
        assert_eq!(
            teleport_count, 0,
            "{track_id}: AI position snap/teleport detected (max_extra={max_teleport:.3}m)"
        );
        assert_eq!(
            pingpong_count, 0,
            "{track_id}: AI lateral ping-pong flicker detected"
        );
        assert_eq!(
            z_snap_count, 0,
            "{track_id}: AI vertical Z snaps detected (max={max_z_jump:.3}m)"
        );
        assert_eq!(
            grounded_flips, 0,
            "{track_id}: AI grounded shadow flicker flips detected"
        );
        assert_eq!(
            up_snaps, 0,
            "{track_id}: AI road-normal orientation snaps detected"
        );
        assert_eq!(
            fwd_snaps, 0,
            "{track_id}: AI visual heading flicker snaps detected (max={max_fwd_deg:.2}deg)"
        );
    }

    // Also benchmark 0-AI (pure player physics) on village_R01 for comparison!
    let mut world0 = RaceWorld::from_vfs(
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
    .expect("load world0");
    let gas = KartInput {
        throttle: 1.0,
        ..Default::default()
    };
    let frames = 900usize;
    let t0 = Instant::now();
    for _ in 0..frames {
        for &sub_ms in &[14u32, 2] {
            world0.step(sub_ms, gas, false, false);
        }
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "[AUDIT village_R01] 0-AI (player only) 900f: {:.1} us/frame ({elapsed_ms:.1}ms total)",
        (elapsed_ms * 1000.0) / frames as f64
    );
}
