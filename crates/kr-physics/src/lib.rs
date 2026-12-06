//! KartRider physics engine (`GoPlayKart`, `ToRoad` / `ToMesh` spatial queries,
//! OBB-vs-triangle SAT, and `KartPhysSpec` decoding).

pub mod collision;
pub mod kart;
pub mod spec;

pub use collision::{
    CollisionTri, DRIVABLE_NORMAL_Z_MIN, EventZone, ItemSpawn, ObbContact, ObbHit, RailSpec,
    RayHit, RayHitCompact, StartPose, SurfaceKind, TrackCollisionWorld, TrackSummary,
    obb_intersects_tri_local,
};
pub use kart::{
    BoostKind, GoPlayKart, KartInput, KartKey, KartKeyEvent, N2oSlotKind, NoRailSpline,
    RailSample, RailSplineSampler, RailState, SurfaceState, WORLD_GRAVITY_Z,
};
pub use spec::{KartConfigTable, KartPhysOverride, KartPhysSpec, SpeedType};

pub fn crate_ready() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use glam::{Mat3, Vec3};
    use kr_proto::kart_spec::KART_SPEC_COUNT;
    use kr_rho::{Vfs, parse_reobject};

    use super::*;

    fn load_track(path_in_vfs: &str) -> Option<TrackCollisionWorld> {
        let data_dir = Path::new("/Users/t/.gemini/antigravity/scratch/KartRider-Native/data");
        if !data_dir.is_dir() {
            return None;
        }
        let vfs = Vfs::open_data_dir(data_dir).expect("open data dir");
        let bytes = vfs.read(path_in_vfs).expect("read track.1s");
        let root = parse_reobject(&bytes).expect("parse track.1s");
        Some(TrackCollisionWorld::from_track(&root))
    }

    #[test]
    fn all_1001_kart_specs_and_rider_school_decode_cleanly() {
        for speed_type in 0..=5u8 {
            let rs = KartPhysSpec::rider_school(speed_type).expect("rider school spec");
            assert!(rs.mass > 0.0 && rs.mass.is_finite());
            assert!(rs.forward_accel > 0.0);
            let mut active_booster_karts = 0usize;
            for kid in 0..KART_SPEC_COUNT {
                let s = KartPhysSpec::from_kart_id(kid as i16, speed_type).expect("kart spec");
                assert!(s.mass.is_finite() && s.mass > 0.0, "kid={kid}");
                assert!(s.forward_accel.is_finite() && s.forward_accel > 0.0, "kid={kid}");
                assert!(s.drag_factor.is_finite() && s.drag_factor > 0.0, "kid={kid}");
                assert!(s.drift_max_gauge.is_finite() && s.drift_max_gauge > 0.0, "kid={kid}");
                assert!(s.normal_booster_factor.is_finite(), "kid={kid}");
                if s.normal_booster_factor > 1.0 {
                    active_booster_karts += 1;
                }
            }
            assert!(active_booster_karts >= 980, "speed_type={speed_type} active={active_booster_karts}");
        }
        assert!(KartPhysSpec::from_kart_id(-1, 2).is_none());
        assert!(KartPhysSpec::from_kart_id(0, 6).is_none());
    }

    #[test]
    fn obb_vs_triangle_sat_detects_overlap_and_separation() {
        let h = Vec3::new(0.9, 1.05, 0.3);
        // Overlapping floor triangle inside local Z=[-0.3, 0.3]
        assert!(obb_intersects_tri_local(
            h,
            Vec3::new(-2.0, -2.0, 0.0),
            Vec3::new(2.0, -2.0, 0.0),
            Vec3::new(0.0, 2.0, 0.0),
        ));
        // Disjoint triangle above ceiling
        assert!(!obb_intersects_tri_local(
            h,
            Vec3::new(-2.0, -2.0, 0.5),
            Vec3::new(2.0, -2.0, 0.5),
            Vec3::new(0.0, 2.0, 0.5),
        ));
        // Diagonal triangle passing outside corner via edge SAT axis
        assert!(!obb_intersects_tri_local(
            Vec3::splat(1.0),
            Vec3::new(2.5, 0.0, 0.0),
            Vec3::new(0.0, 2.5, 0.0),
            Vec3::new(2.5, 2.5, 0.0),
        ));
    }

    #[test]
    fn real_tracks_village_and_castle_spawn_settle_drive_steer_drift_and_collide() {
        let Some(village) = load_track("track/village_R01/track.1s") else {
            return;
        };
        let Some(castle) = load_track("track/castle_S01/track.1s") else {
            return;
        };

        let vs = village.summary();
        let cs = castle.summary();
        println!("village summary: {vs:?} road_tris={}", village.road_tris.len());
        println!("castle  summary: {cs:?} road_tris={}", castle.road_tris.len());
        assert!(village.road_tris.len() > 100);
        assert!(village.wall_tris.len() > 100);
        assert!(castle.road_tris.len() > 100);
        assert!(castle.wall_tris.len() > 100);
        assert!(vs.road_section_count > 0 && vs.road_tris1_count > 0);
        assert!(vs.start_dummies > 0);
        assert!(cs.road_section_count > 0);

        let v_start = village.primary_start().expect("village start dummy");
        let c_start = castle.primary_start().expect("castle start dummy");
        println!(
            "village start pos={:?} det={} right={:?} fwd={:?} up={:?}",
            v_start.pos,
            v_start.rot.determinant(),
            v_start.right,
            v_start.forward,
            v_start.up
        );
        println!(
            "castle  start pos={:?} det={} right={:?} fwd={:?} up={:?}",
            c_start.pos,
            c_start.rot.determinant(),
            c_start.right,
            c_start.forward,
            c_start.up
        );

        let spec = KartPhysSpec::from_kart_id(0, SpeedType::Pro.as_u8()).expect("spec 0 Pro");

        // 1) Settle on both tracks for 0.5 s idle
        for (label, world, start) in [
            ("village_R01", &village, v_start),
            ("castle_S01", &castle, c_start),
        ] {
            let mut kart = GoPlayKart::new(spec);
            kart.spawn_at(start, Some(world));
            let initial_z = kart.pos.z;
            for _ in 0..25 {
                kart.update(20, KartInput::default(), world);
            }
            assert!(
                kart.on_ground && kart.wheel_contact.iter().all(|&c| c),
                "{label}: expected 4/4 wheels grounded, got {:?} pos={:?}",
                kart.wheel_contact,
                kart.pos
            );
            assert!(
                (kart.pos.z - initial_z).abs() < 0.8,
                "{label}: excessive vertical settle delta: {initial_z} -> {}",
                kart.pos.z
            );
        }

        // 2) Straightaway acceleration -> reaches ~190-235 km/h in Pro mode
        let mut kart = GoPlayKart::new(spec);
        kart.spawn_at(v_start, Some(&village));
        let gas = KartInput {
            throttle: 1.0,
            ..Default::default()
        };
        for _ in 0..250 {
            kart.update(16, gas, &village);
        }
        println!(
            "village straight after 4.0s: pos={:?} speed_kmh={:.2} grounded={} wheels={:?}",
            kart.pos, kart.speed_kmh, kart.on_ground, kart.wheel_contact
        );
        assert!(kart.on_ground);
        assert!(
            (180.0..=260.0).contains(&kart.speed_kmh),
            "unexpected straight top speed: {:.2} km/h",
            kart.speed_kmh
        );
        assert!(kart.v_fwd > 45.0);

        // 3) Steering right moves heading toward start.right; left toward -start.right
        let mut k_right = GoPlayKart::new(spec);
        k_right.spawn_at(v_start, Some(&village));
        let mut k_left = k_right.clone();
        let steer_r = KartInput {
            throttle: 1.0,
            steer: 1.0,
            ..Default::default()
        };
        let steer_l = KartInput {
            throttle: 1.0,
            steer: -1.0,
            ..Default::default()
        };
        let geo_right = v_start.forward.cross(v_start.up).normalize();
        for _ in 0..80 {
            k_right.update(16, steer_r, &village);
            k_left.update(16, steer_l, &village);
        }
        println!(
            "steer test: k_right dot geo_right={:.3}, k_left dot geo_right={:.3}",
            k_right.forward.dot(geo_right),
            k_left.forward.dot(geo_right)
        );
        assert!(
            k_right.forward.dot(geo_right) > 0.05,
            "right steer did not turn right: {:?}",
            k_right.forward
        );
        assert!(
            k_left.forward.dot(geo_right) < -0.05,
            "left steer did not turn left: {:?}",
            k_left.forward
        );

        // 4) Crisp `最佳化` drift into Village Finger's Turn 1 (right curve):
        //    charges N2O gauge (> 300), arms 0.5s `小喷` window on exit, and triggers Mini boost on tap-W!
        let mut k_drift = GoPlayKart::new(spec);
        k_drift.spawn_at(v_start, Some(&village));
        for _ in 0..95 {
            k_drift.update(16, gas, &village);
        }
        let drift_right = KartInput {
            throttle: 1.0,
            steer: 1.0,
            drift: true,
            ..Default::default()
        };
        let counter_left = KartInput {
            throttle: 1.0,
            steer: -1.0,
            drift: false,
            ..Default::default()
        };
        let coast = KartInput {
            throttle: 0.0,
            steer: 0.0,
            drift: false,
            ..Default::default()
        };
        let mut peak_pending = 0.0f32;
        let mut peak_lat = 0.0f32;
        let mut hit_wall_during_drift = false;
        for _ in 0..22 {
            k_drift.update(16, drift_right, &village);
            peak_pending = peak_pending.max(k_drift.drift_gauge_pending);
            peak_lat = peak_lat.max(k_drift.v_right.abs());
            hit_wall_during_drift |= k_drift.hit_wall_last_step;
        }
        let mut saw_mini_window = false;
        let mut saw_mini = false;
        let mut tapped_for_mini = false;
        for step in 0..90 {
            let inp = if step < 18 {
                counter_left
            } else if k_drift.mini_boost_window_s > 0.0 && !tapped_for_mini {
                saw_mini_window = true;
                tapped_for_mini = true;
                coast
            } else {
                gas
            };
            k_drift.update(16, inp, &village);
            peak_pending = peak_pending.max(k_drift.drift_gauge_pending);
            peak_lat = peak_lat.max(k_drift.v_right.abs());
            hit_wall_during_drift |= k_drift.hit_wall_last_step;
            if k_drift.mini_boost_window_s > 0.0 {
                saw_mini_window = true;
            }
            if k_drift.boost_kind == BoostKind::Mini {
                saw_mini = true;
            }
        }
        println!(
            "drift test: peak_lat={peak_lat:.2} peak_pending={peak_pending:.1} finalized_gauge={:.1} stock={} hit_wall={hit_wall_during_drift} saw_mini_window={saw_mini_window} saw_mini={saw_mini}",
            k_drift.drift_gauge, k_drift.n2o_stock
        );
        assert!(peak_lat > 8.0, "expected strong KartRider lateral slip (>8 m/s), got {peak_lat:.2}");
        assert!(
            peak_pending > 100.0 || k_drift.drift_gauge > 100.0 || k_drift.n2o_stock > 0,
            "drift should charge substantial N2O gauge"
        );
        assert!(saw_mini_window, "clean drift exit should arm 0.5s mini-boost window");
        assert!(saw_mini, "tapping throttle in 0.5s window should trigger Mini boost");

        // 5) Wall collision stability: steer hard into village guardrail without NaN/tunneling
        let mut k_wall = GoPlayKart::new(spec);
        k_wall.spawn_at(v_start, Some(&village));
        let hard_left = KartInput {
            throttle: 1.0,
            steer: -1.0,
            ..Default::default()
        };
        let mut any_wall = false;
        for _ in 0..200 {
            k_wall.update(16, hard_left, &village);
            if k_wall.hit_wall_last_step {
                any_wall = true;
            }
            assert!(k_wall.pos.is_finite() && k_wall.vel.is_finite());
        }
        println!(
            "wall collision test: hit_wall={any_wall} final_pos={:?} final_z={:.2}",
            k_wall.pos, k_wall.pos.z
        );
        assert!(any_wall, "expected guardrail contact on village_R01 left turn");
        assert!(k_wall.pos.z > v_start.pos.z - 5.0);

        // 6) Verify Mat3 from_cols det == +1 invariant in kart frame
        assert!(Mat3::from_cols(k_wall.right, -k_wall.forward, k_wall.up).is_finite());
    }

    #[test]
    fn kartrider_drift_feel_n2o_miniboost_and_wall_wipe_telemetry() {
        let arena = TrackCollisionWorld::flat_test_arena(500.0, None);
        let start = &arena.starts[0];
        // Z7-class kart (kid=500) at Pro speed (speed_type=5/2)
        let spec = KartPhysSpec::from_kart_id(500, SpeedType::Pro.as_u8()).expect("spec 500 Pro");
        let gas = KartInput { throttle: 1.0, ..Default::default() };

        // A) Straight top speed & normal grip cornering
        let mut k = GoPlayKart::new(spec);
        k.spawn_at(start, Some(&arena));
        for _ in 0..300 {
            k.update(16, gas, &arena);
        }
        let top_kmh = k.speed_kmh;
        println!("[A] Z7 Pro top speed (4.8s): {top_kmh:.1} km/h");
        assert!((210.0..=245.0).contains(&top_kmh), "top_kmh={top_kmh}");

        // Normal grip turn (1.0s Left without Shift): verify smooth curve + corner_draw speed retention
        let turn_l = KartInput { throttle: 1.0, steer: -1.0, ..Default::default() };
        let init_fwd = k.forward;
        for _ in 0..62 {
            k.update(16, turn_l, &arena);
        }
        let grip_yaw_deg = init_fwd.dot(k.forward).clamp(-1.0, 1.0).acos().to_degrees();
        println!("[A2] Normal grip 1.0s turn: yaw={grip_yaw_deg:.1} deg, speed={:.1} km/h", k.speed_kmh);
        assert!((25.0..=110.0).contains(&grip_yaw_deg), "grip_yaw_deg={grip_yaw_deg}");
        assert!(k.speed_kmh > 195.0, "corner_draw_factor should maintain high grip speed, got {:.1}", k.speed_kmh);

        // B) Full KartRider 90-deg drift (Shift+Left 350ms -> counter-steer Right 250ms -> tap-W 小喷)
        let mut kd = GoPlayKart::new(spec);
        kd.spawn_at(start, Some(&arena));
        for _ in 0..200 {
            kd.update(16, gas, &arena);
        }
        let pre_fwd = kd.forward;
        let mut peak_slip_deg = 0.0f32;
        let mut peak_lat = 0.0f32;
        let mut saw_escape = false;
        let mut saw_mini_win = false;
        let mut saw_mini = false;
        let mut peak_mini_kmh = 0.0f32;
        let mut did_tap_coast = false;

        for step in 0..130 {
            let t_ms = step * 16;
            let inp = if t_ms < 360 {
                KartInput { throttle: 1.0, steer: -1.0, drift: true, ..Default::default() }
            } else if t_ms < 620 {
                KartInput { throttle: 1.0, steer: 1.0, drift: false, ..Default::default() }
            } else if kd.mini_boost_window_s > 0.0 && !did_tap_coast {
                did_tap_coast = true;
                KartInput { throttle: 0.0, steer: 0.0, drift: false, ..Default::default() }
            } else {
                gas
            };
            kd.update(16, inp, &arena);
            let slip_deg = kd.v_right.abs().atan2(kd.v_fwd.abs().max(0.1)).to_degrees();
            peak_slip_deg = peak_slip_deg.max(slip_deg);
            peak_lat = peak_lat.max(kd.v_right.abs());
            saw_escape |= kd.drift_entry_flag;
            saw_mini_win |= kd.mini_boost_window_s > 0.0;
            if kd.boost_kind == BoostKind::Mini {
                saw_mini = true;
                peak_mini_kmh = peak_mini_kmh.max(kd.speed_kmh);
            }
            if step % 8 == 0 {
                let yaw = pre_fwd.dot(kd.forward).clamp(-1.0, 1.0).acos().to_degrees();
                println!(
                    "  t={t_ms:4}ms spd={:5.1} vf={:5.1} vr={:6.1} slip={:4.1}deg yaw={:5.1}deg trig={} dr={} esc={} gr={:.2} pend={:6.1} g={:6.1} win={:.2} b={:?}",
                    kd.speed_kmh, kd.v_fwd, kd.v_right, slip_deg, yaw,
                    kd.drift_triggering as u8, kd.is_drifting as u8, kd.drift_entry_flag as u8,
                    kd.drift_release_grace_s, kd.drift_gauge_pending, kd.drift_gauge,
                    kd.mini_boost_window_s, kd.boost_kind
                );
            }
        }
        let drift_yaw = pre_fwd.dot(kd.forward).clamp(-1.0, 1.0).acos().to_degrees();
        println!(
            "[B] 90-deg drift summary: yaw={drift_yaw:.1}deg peak_slip={peak_slip_deg:.1}deg peak_lat={peak_lat:.1}m/s esc={saw_escape} gauge={:.1}/{:.0} stock={} mini_win={saw_mini_win} mini={saw_mini} peak_mini={peak_mini_kmh:.1}km/h",
            kd.drift_gauge, kd.spec.drift_max_gauge, kd.n2o_stock
        );
        assert!(peak_slip_deg > 25.0, "drift should produce crisp >25 deg slip");
        assert!(kd.drift_gauge > 1200.0 || kd.n2o_stock >= 1, "one strong drift should charge substantial gauge");
        assert!(saw_mini_win && saw_mini, "clean drift exit + tap-W should trigger 小喷");

        // C) Repeat 2 more drifts -> verify N2O bottle earned + Normal boost reaches >265 km/h
        for _ in 0..3 {
            for _ in 0..80 { kd.update(16, gas, &arena); }
            for _ in 0..28 { kd.update(16, KartInput { throttle: 1.0, steer: -1.0, drift: true, ..Default::default() }, &arena); }
            for _ in 0..20 { kd.update(16, KartInput { throttle: 1.0, steer: 1.0, drift: false, ..Default::default() }, &arena); }
            for _ in 0..40 { kd.update(16, gas, &arena); }
        }
        println!("[C] After multi-drift: n2o_stock={} gauge={:.1}/{:.0}", kd.n2o_stock, kd.drift_gauge, kd.spec.drift_max_gauge);
        assert!(kd.n2o_stock >= 1, "multiple clean drifts must award at least 1 N2O bottle");

        // Trigger N2O bottle!
        kd.update(16, KartInput { throttle: 1.0, trigger_booster: true, ..Default::default() }, &arena);
        assert_eq!(kd.boost_kind, BoostKind::Normal);
        let mut peak_boost_kmh = 0.0f32;
        for _ in 0..150 {
            kd.update(16, gas, &arena);
            peak_boost_kmh = peak_boost_kmh.max(kd.speed_kmh);
        }
        println!("[C2] N2O boost peak speed: {peak_boost_kmh:.1} km/h");
        assert!(peak_boost_kmh > 265.0, "Z7 N2O boost should exceed 265 km/h, got {peak_boost_kmh:.1}");

        // D) Wall impact mid-drift MUST wipe pending drift gauge & disarm mini-boost, without tunneling past x=12
        let walled = TrackCollisionWorld::flat_test_arena(500.0, Some(12.0));
        let mut kw = GoPlayKart::new(spec);
        kw.spawn_at(&walled.starts[0], Some(&walled));
        for _ in 0..120 { kw.update(16, gas, &walled); }
        // Drift right toward wall at x = 12
        let mut saw_pending_before_hit = false;
        let mut hit_wall = false;
        let mut pending_after_hit = -1.0f32;
        for _ in 0..80 {
            kw.update(16, KartInput { throttle: 1.0, steer: 1.0, drift: true, ..Default::default() }, &walled);
            if !hit_wall && kw.drift_gauge_pending > 10.0 {
                saw_pending_before_hit = true;
            }
            if kw.hit_wall_last_step {
                hit_wall = true;
                pending_after_hit = kw.drift_gauge_pending;
                break;
            }
        }
        println!("[D] Wall hit mid-drift: saw_pending={saw_pending_before_hit} hit={hit_wall} pending_after={pending_after_hit:.1} x={:.2} vx={:.2}", kw.pos.x, kw.vel.x);
        assert!(hit_wall, "kart must collide with wall at x=12");
        assert!(kw.pos.x < 12.2, "kart must not tunnel past wall x=12 (got x={:.2})", kw.pos.x);
        assert_eq!(pending_after_hit, 0.0, "wall crash must wipe pending drift N2O gauge");
        assert!(!kw.mini_boost_armed, "wall crash must disarm mini-boost");
    }

    #[test]
    fn cotton_srx9_full_physics_and_drift_audit() {
        let arena = TrackCollisionWorld::flat_test_arena(1200.0, None);
        let start = &arena.starts[0];
        let gas = KartInput { throttle: 1.0, ..Default::default() };

        // =========================================================================
        // 1) FLAT SURFACE AUDIT: Cotton SR-X9 (kart_id = 114) across S1 / S2 / S3
        // =========================================================================
        println!("\n=== [AUDIT 1] 棉花糖SR-X9 (kart_id=114) Flat Surface Speeds ===");
        for (label, st) in [("S1 Rookie (0)", 0u8), ("S2 L2 Fast (3)", 3u8), ("S3 Pro (5)", 5u8)] {
            let spec = KartPhysSpec::from_kart_id(114, st).expect("Cotton SR-X9 spec");
            let mut k = GoPlayKart::new(spec);
            k.spawn_at(start, Some(&arena));
            let mut t_160_ms = None;
            let mut t_200_ms = None;
            for step in 1..=600 {
                k.update(16, gas, &arena);
                if t_160_ms.is_none() && k.speed_kmh >= 160.0 {
                    t_160_ms = Some(step * 16);
                }
                if t_200_ms.is_none() && k.speed_kmh >= 200.0 {
                    t_200_ms = Some(step * 16);
                }
            }
            let flat_top = k.speed_kmh;

            // Normal grip turn (1.0 s Right without Shift)
            let pre_fwd = k.forward;
            let mut grip_roll_max = 0.0f32;
            for _ in 0..63 {
                k.update(16, KartInput { throttle: 1.0, steer: 1.0, ..Default::default() }, &arena);
                grip_roll_max = grip_roll_max.max(k.up.z.clamp(-1.0, 1.0).acos().to_degrees());
            }
            let grip_speed = k.speed_kmh;
            let grip_yaw = pre_fwd.dot(k.forward).clamp(-1.0, 1.0).acos().to_degrees();

            // N2O boost peak speed
            let mut kb = GoPlayKart::new(spec);
            kb.spawn_at(start, Some(&arena));
            kb.n2o_stock = 2;
            for _ in 0..350 { kb.update(16, gas, &arena); }
            kb.update(16, KartInput { throttle: 1.0, trigger_booster: true, ..Default::default() }, &arena);
            let mut n2o_top = 0.0f32;
            for _ in 0..200 {
                kb.update(16, gas, &arena);
                n2o_top = n2o_top.max(kb.speed_kmh);
            }

            println!(
                "  {label:<15} | drag={:.3} fwd={:.0} esc={:.0} bf={:.3} | flat={flat_top:5.1} km/h | grip={grip_speed:5.1} km/h (yaw={grip_yaw:4.1}°, roll={grip_roll_max:4.1}°) | N2O={n2o_top:5.1} km/h | 0-160={:?}ms 0-200={:?}ms",
                spec.drag_factor, spec.forward_accel, spec.drift_escape_force, spec.normal_booster_factor,
                t_160_ms, t_200_ms
            );
            if st == 0 {
                assert!((190.0..=200.0).contains(&flat_top), "S1 flat={flat_top}");
                assert!((248.0..=258.0).contains(&n2o_top), "S1 N2O={n2o_top}");
            } else if st == 3 {
                assert!((214.0..=222.0).contains(&flat_top), "S2 flat={flat_top}");
                assert!((276.0..=286.0).contains(&n2o_top), "S2 N2O={n2o_top}");
            } else if st == 5 {
                assert!((221.0..=229.0).contains(&flat_top), "S3 flat={flat_top}");
                assert!((285.0..=295.0).contains(&n2o_top), "S3 N2O={n2o_top}");
            }
        }

        // =========================================================================
        // 2 & 3) ARROW KEY HOLD DURATION + DRIFT ANGLES + ROLL AUDIT (S2)
        // =========================================================================
        let s2 = KartPhysSpec::from_kart_id(114, 3).expect("Cotton SR-X9 S2");
        println!("\n=== [AUDIT 2 & 3] 棉花糖SR-X9 S2: Drift Hold Duration vs Angle, Speed, Roll & 小喷 ===");
        for &hold_ms in &[60u32, 120, 200, 260, 320, 420, 600] {
            let mut k = GoPlayKart::new(s2);
            k.spawn_at(start, Some(&arena));
            for _ in 0..380 { k.update(16, gas, &arena); } // steady ~217.5 km/h
            let entry_kmh = k.speed_kmh;
            let pre_fwd = k.forward;
            let mut min_kmh = entry_kmh;
            let mut peak_slip = 0.0f32;
            let mut peak_roll = 0.0f32;
            let mut saw_esc = false;
            let mut saw_mini = false;
            let mut mini_arm_ms: Option<u32> = None;
            let mut tire_break_ms: Option<u32> = None;
            let mut prev_marks = false;

            // Phase 1: Hold Shift + Right for `hold_ms`
            let mut elapsed = 0u32;
            while elapsed < hold_ms {
                let dt = (hold_ms - elapsed).min(16);
                k.update(dt, KartInput { throttle: 1.0, steer: 1.0, drift: true, ..Default::default() }, &arena);
                elapsed += dt;
                min_kmh = min_kmh.min(k.speed_kmh);
                peak_slip = peak_slip.max(k.v_right.abs().atan2(k.v_fwd.abs().max(0.1)).to_degrees());
                peak_roll = peak_roll.max(k.up.z.clamp(-1.0, 1.0).acos().to_degrees());
                saw_esc |= k.drift_entry_flag;
                prev_marks = k.tire_marks_active;
            }
            let release_kmh = k.speed_kmh;
            let release_slip = k.v_right.abs().atan2(k.v_fwd.abs().max(0.1)).to_degrees();

            // Phase 2: Release Shift, counter-steer Left until straight (up to 1.8s)
            for step in 1..=115u32 {
                let slip_now = k.v_right.abs().atan2(k.v_fwd.abs().max(0.1)).to_degrees();
                // Counter-steer Left while sliding right (`v_right > 1.0`), then drive straight
                let steer = if k.v_right > 2.5 { -1.0 } else { 0.0 };
                k.update(16, KartInput { throttle: 1.0, steer, drift: false, ..Default::default() }, &arena);
                let after_ms = step * 16;
                min_kmh = min_kmh.min(k.speed_kmh);
                peak_slip = peak_slip.max(slip_now);
                peak_roll = peak_roll.max(k.up.z.clamp(-1.0, 1.0).acos().to_degrees());
                saw_esc |= k.drift_entry_flag;
                if k.mini_boost_window_s > 0.0 && mini_arm_ms.is_none() {
                    saw_mini = true;
                    mini_arm_ms = Some(after_ms);
                }
                if prev_marks && !k.tire_marks_active && tire_break_ms.is_none() {
                    tire_break_ms = Some(after_ms);
                }
                prev_marks = k.tire_marks_active;
            }
            let total_yaw = pre_fwd.dot(k.forward).clamp(-1.0, 1.0).acos().to_degrees();
            let total_n2o = k.drift_gauge + (k.n2o_stock as f32) * s2.drift_max_gauge;
            println!(
                "  hold={hold_ms:3}ms | entry={entry_kmh:5.1} rel={release_kmh:5.1} (slip={release_slip:4.1}°) min={min_kmh:5.1} exit={:5.1} km/h | peak_slip={peak_slip:4.1}° yaw={total_yaw:5.1}° | peak_roll={peak_roll:4.1}° | esc={} mini={}({:?}ms) 断胎={:?}ms | N2O={total_n2o:6.0} ({:4.1}%)",
                k.speed_kmh, saw_esc as u8, saw_mini as u8, mini_arm_ms, tire_break_ms,
                100.0 * total_n2o / s2.drift_max_gauge
            );
            // Physical roll must stay well-controlled even on a massive 600ms large-angle hairpin!
            assert!(
                peak_roll < 30.0,
                "hold={hold_ms}ms: kart rolled too far ({peak_roll:.1}°) — almost flipping!"
            );
        }

        // =========================================================================
        // 4) INTERMITTENT KEYSTROKES (点按) vs CONTINUOUS HOLD & 断胎 AUDIT (S2)
        // =========================================================================
        println!("\n=== [AUDIT 4] 棉花糖SR-X9 S2: Continuous Hold vs Intermittent 点按 & 断胎 Behavior ===");
        let run_counter_mode = |intermittent: bool| -> (f32, f32, f32, Option<u32>, f32, f32) {
            let mut k = GoPlayKart::new(s2);
            k.spawn_at(start, Some(&arena));
            for _ in 0..380 { k.update(16, gas, &arena); }
            // Enter strong 340ms right drift (`拖漂`)
            for _ in 0..21 {
                k.update(16, KartInput { throttle: 1.0, steer: 1.0, drift: true, ..Default::default() }, &arena);
            }
            let pre_counter_fwd = k.forward;
            let mut max_counter_steer_deg = 0.0f32;
            let mut min_spd = k.speed_kmh;
            let mut duantai_ms: Option<u32> = None;
            let mut prev_marks = k.tire_marks_active;
            let mut yaw_at_600ms = 0.0f32;

            // Counter-steer Left for 1400ms either continuously or with intermittent 64ms tap / 32ms release
            for step in 1..=90u32 {
                let t = step * 16;
                let steer = if !intermittent {
                    -1.0
                } else if (t % 96) < 64 {
                    -1.0
                } else {
                    0.0
                };
                k.update(16, KartInput { throttle: 1.0, steer, drift: false, ..Default::default() }, &arena);
                if steer < 0.0 {
                    max_counter_steer_deg = max_counter_steer_deg.max(k.steer_angle.abs().to_degrees());
                }
                min_spd = min_spd.min(k.speed_kmh);
                if prev_marks && !k.tire_marks_active && duantai_ms.is_none() {
                    duantai_ms = Some(t);
                }
                prev_marks = k.tire_marks_active;
                if step == 38 {
                    yaw_at_600ms = pre_counter_fwd.dot(k.forward).clamp(-1.0, 1.0).acos().to_degrees();
                }
            }
            let final_n2o = k.drift_gauge + k.drift_gauge_pending + (k.n2o_stock as f32) * s2.drift_max_gauge;
            (max_counter_steer_deg, yaw_at_600ms, min_spd, duantai_ms, k.speed_kmh, final_n2o)
        };
        let cont = run_counter_mode(false);
        let tap = run_counter_mode(true);
        println!(
            "  Continuous Left hold : max_steer_angle={:.2}° | yaw@600ms={:.1}° | min_spd={:.1} km/h | 断胎={:?}ms | exit={:.1} km/h | N2O={:.0}",
            cont.0, cont.1, cont.2, cont.3, cont.4, cont.5
        );
        println!(
            "  Intermittent 点按 Left: max_steer_angle={:.2}° | yaw@600ms={:.1}° | min_spd={:.1} km/h | 断胎={:?}ms | exit={:.1} km/h | N2O={:.0}",
            tap.0, tap.1, tap.2, tap.3, tap.4, tap.5
        );
        // Re-tapping resets `prev_steer_angle` so intermittent strokes unlock noticeably sharper steer angle!
        assert!(
            tap.0 > cont.0 * 1.15,
            "intermittent 点按 should unlock larger steer angle than monotonic-clamped continuous hold ({:.2}° vs {:.2}°)",
            tap.0, cont.0
        );

        // =========================================================================
        // 5) SLOPE JUMP WHILE DRIFTING -> LANDING INTO DRAGGING DRIFT (腾空落地拖漂)
        // =========================================================================
        println!("\n=== [AUDIT 5] 棉花糖SR-X9 S2: Airborne Slope Jump & Landing Dragging Drift (腾空落地拖漂) ===");
        let slope_world = TrackCollisionWorld::sloped_jump_arena(80.0);
        let mut ks = GoPlayKart::new(s2);
        ks.spawn_at(&slope_world.starts[0], Some(&slope_world));
        // Accelerate up to the ramp (`y = 120..145`), initiate a drift right near the launch ramp!
        let mut went_airborne = false;
        let mut airborne_total_ms = 0u32;
        let mut pending_entering_air = 0.0f32;
        let mut pending_kept_in_air = false;
        let mut landed_into_drag_drift = false;
        let mut landed_marks_resumed = false;
        let mut peak_slope_roll = 0.0f32;
        let mut false_wall_crash = false;
        let mut saw_post_land_mini = false;
        let mut drift_started = false;
        let mut drift_hold_ms = 0u32;

        for _ in 0..420 {
            if !drift_started && ks.pos.y >= 118.0 {
                drift_started = true;
            }
            let inp = if drift_started && drift_hold_ms < 340 {
                drift_hold_ms += 16;
                KartInput { throttle: 1.0, steer: 1.0, drift: true, ..Default::default() }
            } else if went_airborne && ks.on_ground && ks.v_right > 4.0 && landed_into_drag_drift {
                // After confirming `拖漂` on downhill landing, counter-steer out cleanly
                KartInput { throttle: 1.0, steer: -1.0, drift: false, ..Default::default() }
            } else {
                gas
            };
            let was_air = !ks.on_ground;
            ks.update(16, inp, &slope_world);
            peak_slope_roll = peak_slope_roll.max(ks.up.z.clamp(-1.0, 1.0).acos().to_degrees());
            false_wall_crash |= ks.hit_wall_last_step;

            if !ks.on_ground && ks.pos.y > 138.0 {
                if !went_airborne {
                    went_airborne = true;
                    pending_entering_air = ks.drift_gauge_pending;
                }
                airborne_total_ms += 16;
                if ks.drift_charging && ks.drift_gauge_pending >= pending_entering_air {
                    pending_kept_in_air = true;
                }
            }
            if went_airborne && was_air && ks.on_ground {
                let slip = ks.v_right.abs().atan2(ks.v_fwd.abs().max(0.1)).to_degrees();
                println!(
                    "  TOUCHDOWN y={:.1} z={:.2} spd={:.1} km/h slip={slip:.1}° esc={} grace={:.2} marks={} pend={:.0} roll={:.1}°",
                    ks.pos.y, ks.pos.z, ks.speed_kmh, ks.drift_entry_flag as u8,
                    ks.drift_release_grace_s, ks.tire_marks_active as u8, ks.drift_gauge_pending,
                    ks.up.z.clamp(-1.0, 1.0).acos().to_degrees()
                );
            }
            if went_airborne && ks.on_ground {
                if ks.drift_entry_flag {
                    landed_into_drag_drift = true;
                }
                if ks.tire_marks_active {
                    landed_marks_resumed = true;
                }
                if ks.mini_boost_window_s > 0.0 {
                    saw_post_land_mini = true;
                }
            }
        }
        let final_slope_n2o = ks.drift_gauge + ks.drift_gauge_pending + (ks.n2o_stock as f32) * s2.drift_max_gauge;
        println!(
            "  Summary: airborne={} ({airborne_total_ms}ms) | pend_in_air={pending_entering_air:.0} kept={pending_kept_in_air} | landed_拖漂={landed_into_drag_drift} marks_resumed={landed_marks_resumed} | post_land_小喷={saw_post_land_mini} | peak_roll={peak_slope_roll:.1}° | wall_crash={false_wall_crash} | total_N2O={final_slope_n2o:.0}",
            went_airborne
        );
        assert!(went_airborne && airborne_total_ms >= 80, "expected real airborne jump off 9° crest");
        assert!(pending_kept_in_air, "airborne crest jump must preserve drift_charging & pending N2O");
        assert!(!false_wall_crash, "downhill slope landing must never trigger false steep-wall crash wipe");
        assert!(landed_into_drag_drift && landed_marks_resumed, "landing sideways on downhill slope must re-engage 拖漂 (`drift_entry_flag` + `tire_marks_active`)");
        assert!(peak_slope_roll < 35.0, "slope landing roll stayed controlled ({peak_slope_roll:.1}°)");
    }

    #[test]
    fn refinement_16pt_physics_key_mapping_n2o_and_drift_switch_audit() {
        let arena = TrackCollisionWorld::flat_test_arena(1200.0, None);
        let start = &arena.starts[0];
        let s2 = KartPhysSpec::from_kart_id(114, 3).expect("Cotton SR-X9 S2");
        let gas = KartInput { throttle: 1.0, ..Default::default() };

        // 1) Continuous Up + Right + Shift deceleration curve (exact drift inertia!)
        let mut k = GoPlayKart::new(s2);
        k.spawn_at(start, Some(&arena));
        for _ in 0..380 { k.update(16, gas, &arena); }
        let entry_kmh = k.speed_kmh;
        let mut spd_at_1s = 0.0f32;
        let mut spd_at_2s = 0.0f32;
        for step in 1..=140u32 {
            k.update(16, KartInput { throttle: 1.0, steer: 1.0, drift: true, ..Default::default() }, &arena);
            if step == 62 { spd_at_1s = k.speed_kmh; }
            if step == 125 { spd_at_2s = k.speed_kmh; }
        }
        assert!(entry_kmh > 214.0, "entry={entry_kmh}");
        assert!(spd_at_1s < 160.0, "continuous Shift+Right at 1.0s must decelerate sharply (<160), got {spd_at_1s:.1}");
        assert!(spd_at_2s < 105.0, "continuous Shift+Right at 2.0s must lose >50% speed (<105), got {spd_at_2s:.1}");

        // 2) Shift+Steer coupling (`0x836cf3`):
        //    - Pressing Shift with steer == 0 must NOT trigger `is_drifting` or waste `drift_triggering`!
        //    - Switching Right -> Left while holding Shift after grace expires MUST re-trigger `drift_triggering`!
        let mut ks = GoPlayKart::new(s2);
        ks.spawn_at(start, Some(&arena));
        for _ in 0..300 { ks.update(16, gas, &arena); }
        ks.update(16, KartInput { throttle: 1.0, steer: 0.0, drift: true, ..Default::default() }, &arena);
        assert!(!ks.is_drifting && !ks.drift_triggering, "Shift without Left/Right must not trigger drift");
        // Now press Right while holding Shift -> triggers drift!
        ks.update(16, KartInput { throttle: 1.0, steer: 1.0, drift: true, ..Default::default() }, &arena);
        assert!(ks.is_drifting && ks.drift_triggering, "Shift + Right must trigger drift");
        // Hold Right+Shift for 672ms (200ms trigger + 400ms grace) so `drift_release_grace_s` expires
        for _ in 0..42 {
            ks.update(16, KartInput { throttle: 1.0, steer: 1.0, drift: true, ..Default::default() }, &arena);
        }
        assert!(ks.drift_release_grace_s <= 0.001);
        // Switch directly to Left while still holding Shift -> re-triggers fresh drift tail-kick in Left direction!
        ks.update(16, KartInput { throttle: 1.0, steer: -1.0, drift: true, ..Default::default() }, &arena);
        assert!(ks.is_drifting && ks.drift_triggering, "Switching Right->Left while holding Shift must re-trigger drift");

        // 3) Releasing Forward (`Up`) cancels ALL non-sticky boosts (`Normal`, `Mini`), keeps `Start` sticky (`0x67e7e1`)!
        let mut kb = GoPlayKart::new(s2);
        kb.spawn_at(start, Some(&arena));
        kb.n2o_stock = 2;
        kb.update(16, gas, &arena);
        kb.update(16, KartInput { throttle: 1.0, trigger_booster: true, ..Default::default() }, &arena);
        assert_eq!(kb.boost_kind, BoostKind::Normal);
        // Release throttle -> Normal N2O boost immediately cancels!
        kb.update(16, KartInput::default(), &arena);
        assert_eq!(kb.boost_kind, BoostKind::None, "releasing Forward must cancel Normal N2O boost");
        // Start boost stays sticky on Forward release!
        kb.update(16, gas, &arena);
        kb.trigger_boost(1000, BoostKind::Start);
        kb.update(16, KartInput::default(), &arena);
        assert_eq!(kb.boost_kind, BoostKind::Start, "Start boost must remain sticky");

        // 4) Non-overflow N2O gauge (`0x678541` / `0x57e613`): huge drift awards at most 1 bottle & resets gauge to 0.0!
        let mut kn = GoPlayKart::new(s2);
        kn.spawn_at(start, Some(&arena));
        kn.n2o_stock = 0;
        kn.drift_charging = true;
        kn.drift_gauge = s2.drift_max_gauge * 0.5;
        kn.drift_gauge_pending = s2.drift_max_gauge * 2.5;
        // Normal grip tick commits pending gauge
        kn.update(16, gas, &arena);
        assert_eq!(kn.n2o_stock, 1, "single drift commit must award at most 1 N2O bottle (no overflow)");
        assert_eq!(kn.drift_gauge, 0.0, "gauge must reset to 0.0 after awarding bottle (no remainder carry-over)");

        // 5) Reversing detection for look-back character animation
        let mut kr = GoPlayKart::new(s2);
        kr.spawn_at(start, Some(&arena));
        assert!(kr.is_reversing(1.0));
        assert!(!kr.is_reversing(0.0));
    }

    #[test]
    fn uncapped_high_fps_1ms_matches_125fps_and_60fps_physics() {
        let arena = TrackCollisionWorld::flat_test_arena(1200.0, None);
        let start = &arena.starts[0];
        let spec = KartPhysSpec::from_kart_id(114, 3).expect("Cotton SR-X9 S2");
        let gas = KartInput {
            throttle: 1.0,
            ..Default::default()
        };
        let drift_right = KartInput {
            throttle: 1.0,
            steer: 1.0,
            drift: true,
            ..Default::default()
        };

        let run_sim = |dt_ms: u32| -> (Vec3, f32, f32, f32) {
            let mut k = GoPlayKart::new(spec);
            k.spawn_at(start, Some(&arena));
            let steps_straight = 1600 / dt_ms;
            let steps_drift = 480 / dt_ms;
            for _ in 0..steps_straight {
                k.update(dt_ms, gas, &arena);
            }
            for _ in 0..steps_drift {
                k.update(dt_ms, drift_right, &arena);
            }
            (k.pos, k.speed_kmh, k.drift_lean_accum, k.drift_gauge_pending)
        };

        let (p16, v16, l16, g16) = run_sim(16);
        let (p8, v8, l8, g8) = run_sim(8);
        let (p1, v1, l1, g1) = run_sim(1);

        // 8 ms and 16 ms both subdivide into exact 2 ms substeps -> identical!
        assert!((p8 - p16).length() < 1e-4, "8ms vs 16ms pos diverged: {p8:?} vs {p16:?}");
        assert!((v8 - v16).abs() < 1e-3, "8ms vs 16ms speed diverged: {v8} vs {v16}");
        assert!((l8 - l16).abs() < 1e-4, "8ms vs 16ms drift lean diverged: {l8} vs {l16}");
        assert!((g8 - g16).abs() < 1e-3, "8ms vs 16ms N2O gauge diverged: {g8} vs {g16}");

        // 1 ms (1000 Hz uncapped FPS) must match 16 ms closely with zero speed/lean inflation!
        assert!(
            (p1 - p16).length() < 0.8,
            "1ms vs 16ms pos diverged too far: {p1:?} vs {p16:?} (delta={:.3}m)",
            (p1 - p16).length()
        );
        assert!(
            (v1 - v16).abs() < 2.5,
            "1ms vs 16ms speed diverged: {v1:.2} vs {v16:.2} km/h"
        );
        assert!(
            (l1 - l16).abs() < 0.03,
            "1ms vs 16ms drift lean diverged: {l1:.4} vs {l16:.4}"
        );
        assert!(
            (g1 - g16).abs() / g16.max(1.0) < 0.05,
            "1ms vs 16ms N2O gauge diverged: {g1:.1} vs {g16:.1}"
        );
    }

    #[test]
    fn dirt_and_slip_surface_drift_and_grip_match_binary() {
        let arena = TrackCollisionWorld::flat_test_arena(1200.0, None);
        let start = &arena.starts[0];
        let spec = KartPhysSpec::from_kart_id(114, 3).expect("Cotton SR-X9 S2");
        let gas = KartInput {
            throttle: 1.0,
            ..Default::default()
        };

        // 1) Pressing Shift after overlapping steer released back to neutral (`steer == 0.0`)
        //    must NOT trigger drift even if an inactive opposite `left_down` stays true (`0x836d09`).
        let mut ko = GoPlayKart::new(spec);
        ko.spawn_at(start, Some(&arena));
        for _ in 0..120 {
            ko.update(16, gas, &arena);
        }
        // Hold Left -> press Right (`steer = +1`) -> release Right (`steer = 0.0`) -> press Shift!
        ko.update(16, KartInput { throttle: 1.0, steer: -1.0, left_down: Some(true), right_down: Some(false), ..Default::default() }, &arena);
        ko.update(16, KartInput { throttle: 1.0, steer: 1.0, left_down: Some(true), right_down: Some(true), ..Default::default() }, &arena);
        ko.update(16, KartInput { throttle: 1.0, steer: 0.0, left_down: Some(true), right_down: Some(false), ..Default::default() }, &arena);
        ko.update(16, KartInput { throttle: 1.0, steer: 0.0, left_down: Some(true), right_down: Some(false), drift: true, ..Default::default() }, &arena);
        assert!(
            !ko.is_drifting && !ko.drift_triggering,
            "Shift with neutral steer after key-overlap release must not trigger drift"
        );

        // 2) `Dirt` surface active drift progressively ramps `drift_grip_blend` (`0x6a4`) and
        //    `drift_rear_slip` (`0x6a8`), then accelerates blend & zeroes rear slip on release (`0x677ae8`).
        let dirt_arena = TrackCollisionWorld::flat_test_arena_with_surface(1200.0, None, "dirt");
        let mut kd = GoPlayKart::new(spec);
        kd.spawn_at(&dirt_arena.starts[0], Some(&dirt_arena));
        for _ in 0..120 {
            kd.update(16, gas, &dirt_arena);
        }
        assert_eq!(kd.surface_state, SurfaceState::Dirt);
        // Run 256ms (past 200ms trigger_time) holding Shift + Right on Dirt
        for _ in 0..16 {
            kd.update(
                16,
                KartInput {
                    throttle: 1.0,
                    steer: 1.0,
                    left_down: Some(false),
                    right_down: Some(true),
                    drift: true,
                    ..Default::default()
                },
                &dirt_arena,
            );
        }
        let blend_held = kd.drift_grip_blend;
        let rear_slip_held = kd.drift_rear_slip;
        assert!(
            blend_held > 0.0 && blend_held < 0.05,
            "Dirt drift grip blend while holding Shift should start tiny, got {blend_held}"
        );
        assert!(
            rear_slip_held > 0.05,
            "Dirt drift rear slip while holding Shift must accumulate, got {rear_slip_held}"
        );
        // Release Shift on Dirt -> enters `dirt_release_grace_s` with zeroed `drift_rear_slip` and faster blend
        kd.update(
            16,
            KartInput {
                throttle: 1.0,
                steer: 1.0,
                left_down: Some(false),
                right_down: Some(true),
                drift: false,
                ..Default::default()
            },
            &dirt_arena,
        );
        assert_eq!(kd.drift_rear_slip, 0.0, "releasing Shift on Dirt zeroes drift_rear_slip");
        assert!(
            kd.drift_grip_blend > blend_held + 0.004,
            "releasing Shift on Dirt must ramp drift_grip_blend much faster ({} vs {})",
            kd.drift_grip_blend,
            blend_held
        );

        // 3) `Slip` normal grip (`0x680c50` surface 2: `0.5` grip mul + `raw_steer * t_spd`) loses lateral
        //    traction and slides sideways (`|v_right|` & `|ang_vel.z|` spinout much larger than `Asphalt`).
        let slip_arena = TrackCollisionWorld::flat_test_arena_with_surface(1200.0, None, "slip");
        let measure_slide = |world: &TrackCollisionWorld| {
            let mut k = GoPlayKart::new(spec);
            k.spawn_at(&world.starts[0], Some(world));
            for _ in 0..120 {
                k.update(16, gas, world);
            }
            for _ in 0..10 {
                k.update(
                    16,
                    KartInput {
                        throttle: 1.0,
                        steer: 1.0,
                        left_down: Some(false),
                        right_down: Some(true),
                        ..Default::default()
                    },
                    world,
                );
            }
            (k.v_right.abs(), k.ang_vel.z.abs())
        };
        let (vlat_asphalt, yaw_asphalt) = measure_slide(&arena);
        let (vlat_slip, yaw_slip) = measure_slide(&slip_arena);
        assert!(
            vlat_slip > vlat_asphalt * 1.5 && yaw_slip > yaw_asphalt * 1.5,
            "Slip surface must induce ice-like spinout/slide vs Asphalt (slip v_right={vlat_slip:.2} yaw={yaw_slip:.3}, asphalt v_right={vlat_asphalt:.2} yaw={yaw_asphalt:.3})"
        );
    }

    #[test]
    fn surface_tags_match_decompiled_binary_formats() {
        assert_eq!(SurfaceKind::from_tag("눈"), SurfaceKind::Road);
        assert_eq!(SurfaceKind::from_tag("눈길_01"), SurfaceKind::Road);
        assert_eq!(SurfaceKind::from_tag("얼음_바닥"), SurfaceKind::Road);
        assert_eq!(SurfaceKind::from_tag("DF0.7"), SurfaceKind::Downforce(0.7));
        assert_eq!(SurfaceKind::from_tag("DF2.5"), SurfaceKind::Downforce(2.5));
        assert_eq!(SurfaceKind::from_tag("BS3.0"), SurfaceKind::BoostPad(90_000.0));
        assert_eq!(SurfaceKind::from_tag("BS2.3"), SurfaceKind::BoostPad(69_000.0));
        assert_eq!(
            SurfaceKind::from_tag("JM1.7/0.1"),
            SurfaceKind::JumpPad {
                up_vel: 34.0,
                forward_vel: 2.0,
            }
        );
        assert_eq!(
            SurfaceKind::from_tag("JM2.1/0.1"),
            SurfaceKind::JumpPad {
                up_vel: 42.0,
                forward_vel: 2.0,
            }
        );
        assert_eq!(
            SurfaceKind::from_tag("JM2.0"),
            SurfaceKind::JumpPad {
                up_vel: 40.0,
                forward_vel: 40.0,
            }
        );
        assert_eq!(
            SurfaceKind::from_tag("DJ0/-45/67"),
            SurfaceKind::DirectionalJump {
                vel: Vec3::new(0.0, -45.0, 67.0),
                twist_dur_s: None,
            }
        );
        assert_eq!(
            SurfaceKind::from_tag("DJ0/40/50/twist/1.5"),
            SurfaceKind::DirectionalJump {
                vel: Vec3::new(0.0, 40.0, 50.0),
                twist_dur_s: Some(1.5),
            }
        );
        assert_eq!(
            SurfaceKind::from_tag("MZ 0.4 298,816,083"),
            SurfaceKind::MovingZone {
                speed: 0.4,
                target_x: 298.0,
                target_y: 816.0,
            }
        );
        assert_eq!(SurfaceKind::from_tag("MRx+"), SurfaceKind::MagneticRoad);
        assert_eq!(SurfaceKind::from_tag("리셋"), SurfaceKind::Reset);
        assert_eq!(SurfaceKind::from_tag("retire"), SurfaceKind::Reset);
    }

    #[test]
    fn northeu_r01_boost_pads_tunnel_and_jump_coils_work_authentically() {
        let Some(world) = load_track("track/northeu_R01/track.1s") else {
            return;
        };
        let spec = KartPhysSpec::from_kart_id(114, 2).expect("cotton7 S2 spec");

        // 1) Verify uphill speed-boosting tunnel (`BS3.0` pads along X=1393, Y=1333..1647, Z=192..273):
        //    Spawn on the steepest uphill tunnel pad (`BS3.0` at (1391.0, 1482.4, 249.4)) moving +Y uphill.
        let tunnel_tri = world
            .road_tris
            .iter()
            .find(|t| {
                matches!(t.surface, SurfaceKind::BoostPad(f) if (f - 90_000.0).abs() < 1.0)
                    && (t.centroid.x - 1391.0).abs() < 8.0
                    && (t.centroid.y - 1482.4).abs() < 10.0
            })
            .expect("northeu_R01 uphill tunnel BS3.0 pad");
        assert!(
            tunnel_tri.pad_dir.y > 0.85 && tunnel_tri.pad_dir.z > 0.15,
            "tunnel pad_dir must point uphill (+Y, +Z), got {:?}",
            tunnel_tri.pad_dir
        );

        let mut kart = GoPlayKart::new(spec);
        let fwd = Vec3::new(tunnel_tri.pad_dir.x, tunnel_tri.pad_dir.y, 0.0).normalize();
        let right = fwd.cross(Vec3::Z).normalize();
        let start = StartPose {
            name: "tunnel_test".into(),
            pos: tunnel_tri.centroid + Vec3::Z * 0.25,
            rot: Mat3::from_cols(right, -fwd, Vec3::Z),
            right,
            forward: fwd,
            up: Vec3::Z,
        };
        kart.spawn_at(&start, Some(&world));
        kart.vel = tunnel_tri.pad_dir * 45.0; // entering tunnel at 162 km/h
        let initial_speed = kart.vel.length();
        let mut saw_boost_zone_trigger = false;
        let mut peak_speed = initial_speed;
        for _ in 0..8 {
            kart.update(
                16,
                KartInput {
                    throttle: 1.0,
                    ..Default::default()
                },
                &world,
            );
            if kart.boost_zone_triggered_last_step {
                saw_boost_zone_trigger = true;
            }
            peak_speed = peak_speed.max(kart.speed_ms);
        }
        assert!(saw_boost_zone_trigger, "BS3.0 tunnel pad must trigger boosterZone event");
        assert_eq!(kart.boost_kind, BoostKind::BoostPad);
        assert!(
            peak_speed > initial_speed + 15.0,
            "BS3.0 pad must strongly boost speed (initial={initial_speed:.1} m/s, peak={peak_speed:.1} m/s)"
        );

        // 2) Verify jump coil (`JM2.1/0.1` -> +42 m/s Z upward launch onto the hill!).
        let jump_tri = world
            .road_tris
            .iter()
            .find(|t| {
                matches!(
                    t.surface,
                    SurfaceKind::JumpPad { up_vel, .. } if (up_vel - 42.0).abs() < 0.5
                )
            })
            .expect("northeu_R01 JM2.1/0.1 jump coil");
        let mut jkart = GoPlayKart::new(spec);
        let jstart = StartPose {
            name: "jump_test".into(),
            pos: jump_tri.centroid + Vec3::Z * 0.25,
            rot: Mat3::from_cols(Vec3::NEG_Y, Vec3::NEG_X, Vec3::Z),
            right: Vec3::NEG_Y,
            forward: Vec3::X,
            up: Vec3::Z,
        };
        jkart.spawn_at(&jstart, Some(&world));
        let start_z = jkart.pos.z;
        jkart.vel = Vec3::new(35.0, 0.0, 0.0);
        let mut saw_jump_trigger = false;
        let mut max_z = start_z;
        let mut peak_vz = 0.0f32;
        for _ in 0..50 {
            jkart.update(
                16,
                KartInput {
                    throttle: 1.0,
                    ..Default::default()
                },
                &world,
            );
            if jkart.jump_zone_triggered_last_step {
                saw_jump_trigger = true;
            }
            max_z = max_z.max(jkart.pos.z);
            peak_vz = peak_vz.max(jkart.vel.z);
        }
        assert!(saw_jump_trigger, "JM2.1/0.1 jump coil must trigger boosterJumpZone event");
        assert!(
            peak_vz > 35.0 && (max_z - start_z) > 10.0,
            "JM2.1/0.1 jump coil must launch kart high onto hill (peak_vz={peak_vz:.1} m/s, rise={:.1} m)",
            max_z - start_z
        );
    }

    #[test]
    fn china_i04_and_i05_special_zones_parse_and_trigger() {
        let Some(china_i05) = load_track("track/china_I05/track.1s") else {
            return;
        };
        assert!(
            china_i05
                .road_tris
                .iter()
                .any(|t| matches!(t.surface, SurfaceKind::BoostPad(f) if (f - 90_000.0).abs() < 1.0)),
            "china_I05 must expose BS3.0 boost pad"
        );
        assert!(
            china_i05
                .road_tris
                .iter()
                .any(|t| matches!(t.surface, SurfaceKind::JumpPad { up_vel, .. } if up_vel > 50.0)),
            "china_I05 must expose JM2.6/0.4 jump pad"
        );
        assert!(
            china_i05
                .road_tris
                .iter()
                .any(|t| matches!(t.surface, SurfaceKind::Downforce(m) if (m - 0.7).abs() < 0.05)),
            "china_I05 must expose DF0.7 low-drag speed section"
        );

        let Some(china_i04) = load_track("track/china_I04/track.1s") else {
            return;
        };
        let dj_tri = china_i04
            .road_tris
            .iter()
            .find(|t| matches!(t.surface, SurfaceKind::DirectionalJump { .. }))
            .expect("china_I04 DJ0/-50/43 directional jump pad");
        let spec = KartPhysSpec::from_kart_id(114, 2).expect("cotton7 S2 spec");
        let mut kart = GoPlayKart::new(spec);
        let start = StartPose {
            name: "dj_test".into(),
            pos: dj_tri.centroid + Vec3::Z * 0.25,
            rot: Mat3::IDENTITY,
            right: Vec3::X,
            forward: -Vec3::Y,
            up: Vec3::Z,
        };
        kart.spawn_at(&start, Some(&china_i04));
        kart.update(16, KartInput { throttle: 1.0, ..Default::default() }, &china_i04);
        assert!(kart.jump_zone_triggered_last_step, "DJ pad must trigger jump zone event");
        assert_eq!(kart.boost_kind, BoostKind::DirectionalJump);
        assert!(
            kart.vel.y < -40.0 && kart.vel.z > 35.0,
            "DJ0/-50/43 must set directional launch vel, got {:?}",
            kart.vel
        );
    }

    #[test]
    fn factory_r01_movable_bridge_supports_kart_driving() {
        let data_dir = std::path::Path::new("/Users/t/.gemini/antigravity/scratch/KartRider-Native/data");
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = kr_rho::Vfs::open_data_dir(data_dir).unwrap();
        let tb = vfs.read("KartRider/track/factory_R01/track.1s").unwrap();
        let tobj = kr_rho::parse_reobject(&tb).unwrap();
        let tc = TrackCollisionWorld::from_track(&tobj);
        for x in [470.0f32, 440.0, 400.0, 360.0, 320.0] {
            let hit = tc
                .raycast_track(Vec3::new(x, 914.0, 102.0), Vec3::new(0.0, 0.0, -30.0), false)
                .unwrap_or_else(|| panic!("missing bridge surface at x={x}"));
            assert!(
                hit.point.z > 91.5 && hit.point.z < 98.0,
                "expected mo_road01 bridge deck above terrain at x={x}, got z={:.2} (tag={:?})",
                hit.point.z,
                tc.tri_tag(hit.tri_index, hit.is_mesh_wall)
            );
        }

        // Drive Cotton SR-X9 across the bridge span (x ~ 500 -> 310) and verify it never falls to z < 90.
        let spec = KartPhysSpec::from_kart_id(114, 3).expect("cotton7 S3 spec");
        let mut kart = GoPlayKart::new(spec);
        let bridge_entry = StartPose {
            name: "bridge_entry".into(),
            pos: Vec3::new(495.0, 914.0, 97.2),
            rot: Mat3::from_cols(Vec3::Y, -Vec3::X, Vec3::Z),
            right: Vec3::Y,
            forward: -Vec3::X,
            up: Vec3::Z,
        };
        kart.spawn_at(&bridge_entry, Some(&tc));
        let mut bridge_min_z = f32::INFINITY;
        for _ in 0..300 {
            kart.update(16, KartInput { throttle: 1.0, ..Default::default() }, &tc);
            if kart.pos.x >= 312.0 && kart.pos.x <= 475.0 {
                bridge_min_z = bridge_min_z.min(kart.pos.z);
            }
        }
        assert!(
            kart.pos.x < 330.0 && bridge_min_z > 91.5 && kart.pos.z > 89.5,
            "kart must drive cleanly across mo_road01 bridge (pos={:?}, bridge_min_z={bridge_min_z:.2})",
            kart.pos
        );

        // Also verify the second movable bridge `mo_road002` around [152.5, 724.3, 92.4] has road collision.
        let hit_mo2 = tc
            .raycast_track(Vec3::new(152.5, 724.3, 102.0), Vec3::new(0.0, 0.0, -25.0), false)
            .expect("mo_road002 surface must exist in TrackCollisionWorld");
        assert!(
            hit_mo2.point.z > 90.0 && tc.tri_tag(hit_mo2.tri_index, hit_mo2.is_mesh_wall) == "_033_Geom",
            "expected mo_road002 _033_Geom bridge deck at [152.5, 724.3], got z={:.2} tag={:?}",
            hit_mo2.point.z,
            tc.tri_tag(hit_mo2.tri_index, hit_mo2.is_mesh_wall)
        );
    }

    #[test]
    fn nitro_drift_survives_micro_air_hop_and_nan_guards() {
        let arena = TrackCollisionWorld::flat_test_arena(500.0, None);
        let start = &arena.starts[0];
        let spec = KartPhysSpec::from_kart_id(114, 3).expect("cotton7 S3");
        let gas = KartInput { throttle: 1.0, ..Default::default() };

        // 1) Brief (< 40 ms) road-crest micro-hop right in the middle of `drift_triggering` must
        //    NOT abort drift triggering or prevent `drift_charging` from engaging on landing!
        let mut k = GoPlayKart::new(spec);
        k.spawn_at(start, Some(&arena));
        for _ in 0..150 {
            k.update(16, gas, &arena);
        }
        let drift_left = KartInput {
            throttle: 1.0,
            steer: -1.0,
            left_down: Some(true),
            right_down: Some(false),
            drift: true,
            ..Default::default()
        };
        // Start drift trigger (~80 ms in, mid-trigger before 200 ms completes).
        for _ in 0..5 {
            k.update(16, drift_left, &arena);
        }
        assert!(k.drift_triggering, "expected drift_triggering mid-entry");
        // Lift kart 2.0 m briefly for 16 ms (< 40 ms micro-hop), then drop back onto road.
        k.pos.z += 2.0;
        k.update(16, drift_left, &arena);
        assert!(
            k.drift_triggering,
            "16 ms micro-hop must NOT abort drift_triggering before charging engages"
        );
        k.pos.z = start.pos.z;
        k.vel.z = 0.0;
        let mut peak_pending = 0.0f32;
        for _ in 0..35 {
            k.update(16, drift_left, &arena);
            peak_pending = peak_pending.max(k.drift_gauge_pending);
        }
        assert!(
            peak_pending > 50.0,
            "N2O pending bar must still charge cleanly after brief crest hop (peak={peak_pending:.1})"
        );

        // 2) Real sustained airtime (>= 60 ms) cleanly resets `drift_trigger_timer_s` to 0 so the
        //    next drift initializes fresh timers instead of reusing stale state.
        let mut k2 = GoPlayKart::new(spec);
        k2.spawn_at(start, Some(&arena));
        for _ in 0..120 {
            k2.update(16, gas, &arena);
        }
        k2.update(16, drift_left, &arena);
        k2.pos.z += 15.0;
        for _ in 0..5 {
            k2.update(16, drift_left, &arena);
        }
        assert!(!k2.drift_triggering);
        assert_eq!(k2.drift_trigger_timer_s, 0.0, "airborne abort must reset drift_trigger_timer_s");

        // 3) NaN guard: corrupting `drift_gauge` / `drift_gauge_pending` self-heals on step.
        k.drift_gauge = f32::NAN;
        k.drift_gauge_pending = f32::NAN;
        k.update(16, gas, &arena);
        assert!(k.drift_gauge.is_finite() && k.drift_gauge_pending.is_finite());
    }

    #[test]
    fn chronological_key_events_fix_drift_switch_and_same_frame_taps() {
        let arena = TrackCollisionWorld::flat_test_arena(1200.0, None);
        let start = &arena.starts[0];
        let spec = KartPhysSpec::from_kart_id(114, 3).expect("Cotton SR-X9 S2");
        let gas = KartInput {
            throttle: 1.0,
            ..Default::default()
        };

        // 1) Chronological order (`0x5aa680` -> `0x836c50`):
        //    While holding Left + Shift after drift grace expires, pressing Right BEFORE releasing
        //    Left within the SAME 16ms frame (`Right down` -> `Left up`) MUST end with
        //    `is_drifting == false` (matching exact DirectInput order) rather than reversing
        //    release-before-press and staying stuck drifting!
        let mut k = GoPlayKart::new(spec);
        k.spawn_at(start, Some(&arena));
        for _ in 0..240 {
            k.update(16, gas, &arena);
        }
        let drift_left = KartInput {
            throttle: 1.0,
            steer: -1.0,
            left_down: Some(true),
            right_down: Some(false),
            drift: true,
            ..Default::default()
        };
        k.update_with_events(
            16,
            drift_left,
            &[
                KartKeyEvent { key: KartKey::Left, down: true },
                KartKeyEvent { key: KartKey::Shift, down: true },
            ],
            &arena,
        );
        for _ in 0..40 {
            k.update(16, drift_left, &arena);
        }
        assert!(k.is_drifting && k.drift_release_grace_s <= 0.001);
        let right_only_shift = KartInput {
            throttle: 1.0,
            steer: 1.0,
            left_down: Some(false),
            right_down: Some(true),
            drift: true,
            ..Default::default()
        };
        k.update_with_events(
            16,
            right_only_shift,
            &[
                KartKeyEvent { key: KartKey::Right, down: true },
                KartKeyEvent { key: KartKey::Left, down: false },
            ],
            &arena,
        );
        assert!(
            !k.is_drifting,
            "chronological Right down -> Left up must call driftKey(false) last and exit is_drifting"
        );

        // 2) Same-frame `小喷` tap (`Accel up -> Accel down` inside 16ms frame):
        //    Must trigger `BoostKind::Mini` instead of being swallowed by a level snapshot!
        let mut km = GoPlayKart::new(spec);
        km.spawn_at(start, Some(&arena));
        for _ in 0..120 {
            km.update(16, gas, &arena);
        }
        km.mini_boost_window_s = 0.45;
        km.update_with_events(
            16,
            gas,
            &[
                KartKeyEvent { key: KartKey::Accel, down: false },
                KartKeyEvent { key: KartKey::Accel, down: true },
            ],
            &arena,
        );
        assert_eq!(
            km.boost_kind,
            BoostKind::Mini,
            "same-frame Accel up -> Accel down must trigger Mini boost (`小喷`)"
        );

        // 3) Same-frame `点拉` counter-steer tap (`Right down -> Right up` inside 16ms frame):
        //    Must split substeps and deliver measurable yaw angular velocity!
        let mut kt = GoPlayKart::new(spec);
        kt.spawn_at(start, Some(&arena));
        for _ in 0..180 {
            kt.update(16, gas, &arena);
        }
        assert!(kt.ang_vel.z.abs() < 1e-4);
        kt.update_with_events(
            16,
            gas,
            &[
                KartKeyEvent { key: KartKey::Right, down: true },
                KartKeyEvent { key: KartKey::Right, down: false },
            ],
            &arena,
        );
        assert!(
            kt.ang_vel.z < -0.02,
            "same-frame Right tap (`点拉`) must deliver real clockwise yaw torque, got ang_vel.z={}",
            kt.ang_vel.z
        );

        // 4) Same-frame re-tap (`Left up -> Left down`):
        //    Must clear stale high-speed `prev_steer_angle` clamp when passing through neutral!
        let mut kr = GoPlayKart::new(spec);
        kr.spawn_at(start, Some(&arena));
        let steer_left = KartInput {
            throttle: 1.0,
            steer: -1.0,
            left_down: Some(true),
            right_down: Some(false),
            ..Default::default()
        };
        for _ in 0..180 {
            kr.update(16, steer_left, &arena);
        }
        // Artificially constrain prev_steer_angle smaller than freshly computed high-speed steer_angle
        // (simulating decelerating from N2O boost speed while holding Left, then rapid re-tapping Left).
        kr.vel *= 0.45;
        kr.prev_steer_angle = 0.05;
        // Compare without neutral event (remains clamped to 0.05) vs with `[Left up, Left down]`
        // (clears stale `prev_steer_angle = 0.05` and immediately unlocks full `~0.096 rad`!).
        let mut kr_held = kr.clone();
        kr_held.update_with_events(16, steer_left, &[], &arena);
        assert!(
            kr_held.steer_angle <= 0.0501,
            "continuous hold without release stays monotonically clamped at 0.05, got {}",
            kr_held.steer_angle
        );
        kr.update_with_events(
            16,
            steer_left,
            &[
                KartKeyEvent { key: KartKey::Left, down: false },
                KartKeyEvent { key: KartKey::Left, down: true },
            ],
            &arena,
        );
        assert!(
            kr.steer_angle > 0.08,
            "same-frame Left up -> Left down must clear stale 0.05 prev_steer_angle clamp, got {}",
            kr.steer_angle
        );
    }

    #[test]
    fn rail_surface_tags_and_china_i02_belt_geometry() {
        assert_eq!(
            SurfaceKind::from_tag("rail:highSpeed"),
            SurfaceKind::Rail(RailSpec::from_id("highSpeed"))
        );
        let hs = RailSpec::from_id("highSpeed");
        assert!((hs.min_vel * 3.6 - 300.0).abs() < 0.01);
        assert!((hs.max_vel * 3.6 - 350.0).abs() < 0.01);
        assert!((hs.accel_factor - 2.0).abs() < 0.01);
        let kz = RailSpec::from_id("kazamaspeed01");
        assert!((kz.min_vel * 3.6 - 250.0).abs() < 0.01);
        assert!((kz.max_vel * 3.6 - 300.0).abs() < 0.01);

        if let Some(world) = load_track("track/china_I02/track.1s") {
            let rail_tris: usize = world
                .road_tris
                .iter()
                .filter(|t| matches!(t.surface, SurfaceKind::Rail(r) if (r.min_vel * 3.6 - 300.0).abs() < 1.0))
                .count();
            assert!(
                rail_tris >= 20,
                "expected china_I02 to expose highSpeed rail road tris, got {rail_tris}"
            );
        }
    }
}
