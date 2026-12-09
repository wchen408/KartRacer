//! KartRider multiplayer UDP protocol (`GameKartPacket`, `GameControlPacket`, `UdpTimeSync`),
//! `GoNetKart` dead-reckoning interpolation, and non-blocking `UdpCommunicator`.

#[cfg(not(target_arch = "wasm32"))]
pub mod http;
pub mod packets;
pub mod room;
pub mod sync;
pub mod transport;
#[cfg(not(target_arch = "wasm32"))]
pub mod ws;

pub use packets::{
    GameControlPacket, GameKartBumpPacket, GameKartPacket, ITEM_CONTROL_KIND, ItemControlMsg,
    KartRelayInfo, NetPacket, UdpTimeSyncReq, UdpTimeSyncResp, UdpTimeSyncUsReq,
    UdpTimeSyncUsResp, peek_kart_relay_info,
};
pub use room::{
    MAX_ROOM_SLOTS, RoomCmd, RoomMember, RoomPhase, RoomServerMsg, RoomSettings, RoomSnapshot,
    SERVER_SENDER_SLOT, SPEED_CHANNEL_L1, SPEED_CHANNEL_L2, SPEED_CHANNEL_ROOKIE, SPEED_CHANNELS,
    can_enter_speed_channel, canonical_speed_type, clamp_speed_channel_for_license,
    default_speed_channel_for_license, normalize_room_code, pack_relay_frame,
    required_license_for_speed_channel, unpack_relay_frame,
};
pub use sync::{
    ClockSync, GoNetKart, NET_MAX_CATCHUP_MS, NET_STALE_TIMEOUT_MS, NET_SUBSTEP_MS,
    NetSendScheduler, SYNC_MAX_HZ, SYNC_MIN_CLOSE_HZ, SYNC_MIN_FAR_HZ, SYNC_PROX_CLOSE_M,
    SYNC_PROX_FAR_HZ, SYNC_PROX_MID_HZ, SYNC_PROX_MID_M, adaptive_sync_hz,
    adaptive_sync_interval_ms, load_aware_sync_hz,
};
pub use transport::{UdpCommunicator, UdpPeerState};

pub fn crate_ready() -> bool {
    true
}

#[cfg(test)]
mod tests {

    use glam::{Quat, Vec3};
    use kr_physics::{GoPlayKart, KartInput, KartPhysSpec, TrackCollisionWorld};
    use kr_rho::{Vfs, parse_reobject};

    use super::*;

    #[test]
    fn wire_packet_roundtrips_match_binary_spec() {
        let kp = GameKartPacket {
            is_half: false,
            sim_time_ms: 42_180,
            flags: [0b0011_1101, 0x06, 0x0f],
            pos: Vec3::new(143.5, 550.25, 27.1),
            quat: Quat::from_rotation_z(0.45),
            aux_quat: Some(Quat::from_rotation_x(0.15)),
            vel: Vec3::new(1.5, 48.0, -0.2),
            ang_vel: Vec3::new(0.0, 0.0, 0.65),
            forward_vec: Vec3::new(-0.3, 0.95, 0.0).normalize(),
            wheel_vec: Vec3::new(0.12, 48.0, 2.3),
            aux_a: 0.85,
            aux_b: 2500.0,
            ext_flags: 2,
            course_state: [2, 14, 712.5f32.to_bits(), 1],
        };
        let wire = kp.encode();
        let decoded = NetPacket::decode_datagram(&wire).expect("decode GameKartPacket");
        assert_eq!(decoded, NetPacket::Kart(kp.clone()));

        let mut half = kp;
        half.is_half = true;
        half.aux_quat = None;
        half.flags[0] &= 0x1f;
        let hwire = half.encode();
        assert!(hwire.len() < wire.len());
        assert_eq!(
            NetPacket::decode_datagram(&hwire),
            Some(NetPacket::Kart(half))
        );

        let mut ctrl = GameControlPacket {
            timestamp_ms: 9001,
            src_dest: Some((0, 3)),
            kind: 7,
            sub_id: 1,
            param: 1200,
            extra_u16: Some(42),
            payload_head: 0x1234_5678,
            ..Default::default()
        };
        ctrl.payload_a[0] = 0xaa;
        ctrl.payload_b[9] = 0x55;
        let cwire = ctrl.encode();
        assert_eq!(
            NetPacket::decode_datagram(&cwire),
            Some(NetPacket::Control(ctrl))
        );

        let us_req = UdpTimeSyncUsReq {
            client_send_us: 0x0001_2345_6789_abcd,
        };
        assert_eq!(
            NetPacket::decode_datagram(&us_req.encode()),
            Some(NetPacket::TimeSyncUsReq(us_req))
        );
        let us_resp = UdpTimeSyncUsResp {
            client_send_us: 0x0001_2345_6789_abcd,
            server_time_us: 0x0002_fedc_ba98_7654,
        };
        assert_eq!(
            NetPacket::decode_datagram(&us_resp.encode()),
            Some(NetPacket::TimeSyncUsResp(us_resp))
        );
    }

    #[test]
    fn clock_sync_us_rejects_asymmetric_spikes_to_sub_millisecond() {
        let mut clock = ClockSync::default();
        // True offset = +5_123_456 us (5.123456 s).
        // Mix clean 400 us LAN probes with ugly +45,000 us asymmetric download/GC spikes!
        let true_off: i64 = 5_123_456;
        let spikes_us: [u64; 12] = [
            42_000, 380, 18_000, 410, 390, 55_000, 400, 29_000, 395, 405, 60_000, 385,
        ];
        for (i, &rtt) in spikes_us.iter().enumerate() {
            let send = 10_000_000u64 + (i as u64) * 25_000;
            // On spike probes, simulate massive one-way asymmetry (90% outbound stall).
            let one_way_in = if rtt > 2_000 { rtt / 10 } else { rtt / 2 };
            let server = (send as i64 + (rtt - one_way_in) as i64 + true_off) as u64;
            let recv = send + rtt;
            clock.record_reply_us(send, server, recv);
        }
        assert!(clock.is_calibrated());
        let err_us = (clock.offset_us - true_off as f64).abs();
        assert!(
            err_us < 100.0,
            "expected sub-0.1ms accuracy despite 60ms asymmetric spikes, got err={err_us:.1} us"
        );
    }

    #[test]
    fn clock_sync_high_latency_wan_locks_cleanly_and_preserves_baseline() {
        let mut clock = ClockSync::default();
        let true_off: i64 = 12_345_678;

        // Pre-race Waiting Room establishes a clean baseline on a 260ms WAN link.
        for i in 0..4u64 {
            let send = 5_000_000 + i * 400_000;
            let rtt = 260_000 + i * 2_000;
            let server = (send as i64 + (rtt / 2) as i64 + true_off) as u64;
            clock.record_reply_us(send, server, send + rtt);
        }
        assert!(clock.is_calibrated(), "4 probes on >=80ms WAN should calibrate");
        assert!(clock.has_offset());
        let pre_err = (clock.local_to_server_us(20_000_000) - (20_000_000 + true_off)).abs();
        assert!(pre_err < 1_000, "pre-race WAN offset err={pre_err}us");

        // Resetting for post-load calibration preserves baseline offset while fresh probes fly!
        clock.reset_for_calibration();
        assert!(!clock.is_calibrated());
        assert!(clock.has_offset());
        let fallback_err = (clock.local_to_server_us(25_000_000) - (25_000_000 + true_off)).abs();
        assert!(fallback_err < 1_000, "preserved baseline err={fallback_err}us");

        // Fresh post-load probes with one big asymmetric download-tail spike (650ms) + 3 clean ~260ms probes.
        let rtts = [650_000u64, 268_000, 258_000, 262_000];
        for (i, &rtt) in rtts.iter().enumerate() {
            let send = 30_000_000 + (i as u64) * 100_000;
            let one_way_in = if rtt > 400_000 { rtt / 8 } else { rtt / 2 };
            let server = (send as i64 + (rtt - one_way_in) as i64 + true_off) as u64;
            clock.record_reply_us(send, server, send + rtt);
        }
        assert!(clock.is_calibrated());
        let post_err = (clock.offset_us - true_off as f64).abs();
        assert!(
            post_err < 15_000.0,
            "high-latency WAN should converge within 15ms even with 650ms spike, got {post_err:.1}us"
        );
    }

    #[test]
    fn clock_sync_and_udp_dead_reckoning_loopback_with_goplaykart() {
        let mut clock = ClockSync::default();
        // True server offset = +125ms, RTT = 24ms -> server timestamp on arrival = send + 12 + 125
        for i in 0..8u32 {
            let send = 1000 + i * 250;
            let recv = send + 24;
            let server = send + 12 + 125;
            clock.record_reply(send, server, recv);
        }
        assert_eq!(clock.rtt_ms, 24);
        assert!((clock.offset_ms - 125).abs() <= 2);

        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        let root = parse_reobject(&vfs.read("track/village_R01/track.1s").expect("track"))
            .expect("parse track");
        let track = TrackCollisionWorld::from_track(&root);
        let start = track.primary_start().expect("start");
        let spec = KartPhysSpec::from_kart_id(0, 2).expect("spec");
        let mut driver = GoPlayKart::new(spec);
        driver.spawn_at(start, Some(&track));

        let mut tx = UdpCommunicator::bind("127.0.0.1:0").expect("bind tx");
        let mut rx = UdpCommunicator::bind("127.0.0.1:0").expect("bind rx");
        tx.add_peer(1, rx.local_addr().unwrap());
        rx.add_peer(0, tx.local_addr().unwrap());

        let poll_wait = |comm: &mut UdpCommunicator, now: u32| -> Vec<(u8, NetPacket)> {
            let mut all = Vec::new();
            for _ in 0..20 {
                let mut ev = comm.poll_and_step(now);
                if !ev.is_empty() {
                    all.append(&mut ev);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            all
        };

        // Time sync handshake across real OS UDP socket
        assert!(tx.send_time_sync(1, 500));
        let rx_sync = poll_wait(&mut rx, 520);
        assert!(rx_sync.iter().any(|(_, p)| matches!(p, NetPacket::TimeSyncReq(_))));
        let sync_events = poll_wait(&mut tx, 524);
        assert!(
            sync_events
                .iter()
                .any(|(_, p)| matches!(p, NetPacket::TimeSyncResp(_))),
            "expected PrUdpTimeSync reply over loopback UDP"
        );

        let mut max_err = 0.0f32;
        let mut now_ms = 1000u32;
        let input = KartInput {
            throttle: 1.0,
            steer: 0.08,
            ..Default::default()
        };
        for frame in 0..100u32 {
            now_ms += 20;
            driver.update(20, input, &track);
            // Send at ~25 Hz (every 2nd 20ms frame -> simulates 40ms network interval)
            if frame % 2 == 0 {
                let pkt = GameKartPacket::from_go_play_kart(&driver, now_ms, 1, frame, frame as f32, false);
                assert_eq!(tx.send_kart_state(&pkt), 1);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let _ = rx.poll_and_step(now_ms);
            if frame > 5 {
                let peer_kart = &rx.peer(0).unwrap().kart;
                assert!(peer_kart.connected);
                let err = (peer_kart.pos - driver.pos).length();
                max_err = max_err.max(err);
            }
        }
        println!("kr-net loopback 25Hz dead-reckoning max_err={max_err:.4}m rx_pkts={}", rx.peer(0).unwrap().rx_packets);
        assert!(
            max_err < 1.5,
            "dead-reckoning drift exceeded 1.5m under 25Hz packets: {max_err:.3}m"
        );
        assert!(rx.peer(0).unwrap().kart.speed_kmh > 80.0);

        // Item attack control packet over same socket
        let attack = GameControlPacket {
            timestamp_ms: now_ms,
            kind: 7,
            sub_id: 1,
            param: 1,
            ..Default::default()
        };
        assert_eq!(tx.send_control(&attack), 1);
        let evs = poll_wait(&mut rx, now_ms + 20);
        assert!(evs.iter().any(|(_, p)| matches!(p, NetPacket::Control(_))));

        // After 5000ms silence (`0x1389` timeout in GoNetKart::update), peer must disconnect cleanly
        let _ = rx.poll_and_step(now_ms + 5100);
        assert!(!rx.peer(0).unwrap().kart.connected);
    }

    #[test]
    fn net_kart_is_c0_continuous_rejects_stale_and_never_drifts_idle() {
        let mut nk = GoNetKart::default();
        let make_pkt = |t: u32, pos: Vec3, vel: Vec3, yaw: f32| GameKartPacket {
            sim_time_ms: t,
            pos,
            vel,
            quat: Quat::from_rotation_z(yaw),
            ang_vel: Vec3::new(0.0, 0.0, 0.4),
            ..Default::default()
        };

        // First packet initializes pose cleanly.
        nk.apply_packet_with_latency(&make_pkt(1000, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 40.0, 0.0), 0.0), 1000, 10);
        nk.update(1000);
        assert!(nk.connected);

        // Simulate 32ms forward (16x 2ms steps), then inject a packet with a 0.9m lateral offset:
        // rendered position MUST stay C0 continuous right across arrival (no teleport flash!),
        // then smoothly converge without overshooting.
        let mut t = 1000u32;
        for _ in 0..16 {
            t += 2;
            nk.update(t);
        }
        let pos_before = nk.pos;
        nk.apply_packet_with_latency(
            &make_pkt(1032, Vec3::new(0.9, 1.28, 0.0), Vec3::new(0.0, 40.0, 0.0), 0.15),
            t,
            10,
        );
        // Zero instant jump right on packet ingest!
        assert!((nk.pos - pos_before).length() < 1e-4, "packet caused instant pop: {:?} -> {:?}", pos_before, nk.pos);

        // Out-of-order older packet must be ignored completely.
        let target_before = nk.target_pos;
        nk.apply_packet_with_latency(
            &make_pkt(1010, Vec3::new(-5.0, 0.0, 0.0), Vec3::ZERO, 1.5),
            t + 2,
            10,
        );
        assert_eq!(nk.target_pos, target_before);

        // Converge smoothly with no wild sideways overshoot (> 1.1m).
        for _ in 0..80 {
            t += 2;
            nk.update(t);
            assert!(nk.pos.x >= -0.05 && nk.pos.x <= 1.15, "lateral overshoot detected: x={}", nk.pos.x);
        }

        // Stationary kart must not creep or drift when idle.
        nk.apply_packet_with_latency(
            &make_pkt(2000, Vec3::new(10.0, 20.0, 0.0), Vec3::ZERO, 0.0),
            2000,
            25,
        );
        nk.update(2000);
        let idle_pos = nk.pos;
        for step in 1..=50u32 {
            nk.update(2000 + step * 10);
        }
        assert!((nk.pos - idle_pos).length() < 0.05, "stationary kart drifted: {:?} -> {:?}", idle_pos, nk.pos);

        // Verify adaptive NetSendScheduler cadence (60Hz moving, 10Hz idle, immediate on bump/edge).
        let mut sched = NetSendScheduler::default();
        assert_eq!(sched.poll(0, 0.0, false, false, 1, false, false), Some(false)); // initial full
        assert_eq!(sched.poll(16, 0.0, false, false, 1, false, false), None);       // idle throttled <100ms
        assert_eq!(sched.poll(105, 0.0, false, false, 1, false, false), Some(true)); // idle heartbeat
        assert_eq!(sched.poll(16, 120.0, false, false, 1, false, false), Some(true)); // moving 60Hz half
        assert_eq!(sched.poll(5, 120.0, true, false, 1, false, false), Some(false));  // drift edge -> immediate full
        assert_eq!(sched.poll(2, 120.0, true, false, 1, false, true), Some(false));   // bump -> immediate full
    }

    #[test]
    fn kart_bump_packet_roundtrip_and_local_recoil_handover() {
        let bp = GameKartBumpPacket {
            target_slot: 2,
            sim_time_ms: 12_345,
            dv: Vec3::new(4.25, -2.5, 0.1),
            d_omega: Vec3::new(0.0, 0.0, -0.85),
            impact_speed: 6.4,
        };
        let wire = bp.encode();
        assert_eq!(
            NetPacket::decode_datagram(&wire),
            Some(NetPacket::KartBump(bp))
        );

        let bad = GameKartBumpPacket {
            dv: Vec3::new(f32::NAN, 0.0, 0.0),
            ..bp
        };
        assert_eq!(NetPacket::decode_datagram(&bad.encode()), None);

        // Local frame-0 recoil immediately moves remote kart along `recoil_dv` and survives an
        // in-flight pre-bounce packet, then hands over cleanly once peer velocity jumps!
        let mut nk = GoNetKart::default();
        let make_pkt = |t: u32, pos: Vec3, vel: Vec3| GameKartPacket {
            sim_time_ms: t,
            pos,
            vel,
            quat: Quat::IDENTITY,
            ..Default::default()
        };
        nk.apply_packet(&make_pkt(1000, Vec3::ZERO, Vec3::new(0.0, 20.0, 0.0)), 1000);
        nk.update(1000);

        nk.apply_local_bump_recoil(Vec3::new(0.25, 0.0, 0.0), Vec3::new(6.0, 0.0, 0.0), -0.9);
        assert!(nk.pos.x >= 0.24, "expected immediate separation on frame 0");
        nk.update(1030);
        assert!(nk.pos.x > 0.35, "expected predictive recoil movement: x={}", nk.pos.x);

        // In-flight pre-bounce packet (same velocity) must not snap kart backwards.
        let pos_before_inflight = nk.pos;
        nk.apply_packet(&make_pkt(1030, Vec3::new(0.0, 0.6, 0.0), Vec3::new(0.0, 20.0, 0.0)), 1030);
        assert!(
            (nk.pos - pos_before_inflight).length() < 1e-4,
            "in-flight packet must stay C0 continuous"
        );

        // Authoritative post-bounce packet (velocity jumped >3 m/s) smoothly takes over.
        let pos_before_post = nk.pos;
        nk.apply_packet(&make_pkt(1060, Vec3::new(0.55, 1.2, 0.0), Vec3::new(6.0, 20.0, 0.0)), 1060);
        assert!(
            (nk.pos - pos_before_post).length() < 1e-4,
            "post-bounce handover must stay C0 continuous"
        );
    }

    #[test]
    fn remote_kart_per_packet_age_eliminates_jitter_error_steps() {
        let mut nk = GoNetKart::default();
        let vel = Vec3::new(0.0, 50.0, 0.0); // 180 km/h constant speed
        let base_one_way_ms = 20u32;

        // First uncongested packet establishes the baseline (`recv - sim = 20 ms`).
        let pkt0 = GameKartPacket {
            sim_time_ms: 5000,
            pos: Vec3::new(0.0, 0.0, 0.0),
            vel,
            quat: Quat::IDENTITY,
            ..Default::default()
        };
        nk.apply_packet_with_latency(&pkt0, 5020, base_one_way_ms);
        nk.update(5020);
        let mut cur_t = 5020u32;

        // Replay packets spaced 30 ms apart in sender sim time but arriving with 0..22 ms of
        // variable network + rAF-wait jitter. With per-packet age lead, every packet aligns to the
        // dead-reckoned trajectory within < 0.5 mm instead of 14–112+ mm error jumps!
        let jitters_ms: [u32; 8] = [14, 2, 22, 6, 18, 1, 12, 0];
        for (idx, &jit) in jitters_ms.iter().enumerate() {
            let sim_t = 5000 + ((idx as u32) + 1) * 30;
            let recv_t = sim_t + base_one_way_ms + jit;
            while cur_t < recv_t {
                cur_t = (cur_t + 2).min(recv_t);
                nk.update(cur_t);
            }
            let pos_before = nk.pos;
            let true_sender_y = ((sim_t - 5000) as f32 * 0.001) * vel.y;
            let pkt = GameKartPacket {
                sim_time_ms: sim_t,
                pos: Vec3::new(0.0, true_sender_y, 0.0),
                vel,
                quat: Quat::IDENTITY,
                ..Default::default()
            };
            nk.apply_packet_with_latency(&pkt, recv_t, base_one_way_ms);
            let target_err_m = (nk.target_pos - pos_before).length();
            assert!(
                target_err_m < 0.0005,
                "packet {idx} (jit={jit}ms) induced {target_err_m:.4} m target error step (expected < 0.5 mm)"
            );
        }

        // Race restart where sender `sim_time_ms` jumps back > 2000 ms resets clock baseline cleanly.
        let restart_pkt = GameKartPacket {
            sim_time_ms: 100,
            pos: Vec3::new(0.0, 0.0, 0.0),
            vel,
            quat: Quat::IDENTITY,
            ..Default::default()
        };
        nk.apply_packet_with_latency(&restart_pkt, 6000, base_one_way_ms);
        assert!(
            (nk.target_pos.y - vel.y * (base_one_way_ms as f32 * 0.001)).abs() < 0.01,
            "race restart should reset baseline without stale age bias: {:?}",
            nk.target_pos
        );
    }

    #[test]
    fn remote_kart_sender_freeze_rebaselines_without_multi_second_leap() {
        let mut nk = GoNetKart::default();
        let vel = Vec3::new(0.0, 50.0, 0.0); // 180 km/h
        let base_one_way_ms = 20u32;

        // Establish steady baseline over 10 healthy packets at 30 Hz (`recv - sim = 20 ms`).
        for i in 0..10u32 {
            let sim_t = 5000 + i * 33;
            let recv_t = sim_t + base_one_way_ms;
            let y = (i as f32 * 0.033) * vel.y;
            let pkt = GameKartPacket {
                sim_time_ms: sim_t,
                pos: Vec3::new(0.0, y, 0.0),
                vel,
                quat: Quat::IDENTITY,
                ..Default::default()
            };
            nk.apply_packet_with_latency(&pkt, recv_t, base_one_way_ms);
            nk.update(recv_t);
        }

        // Sender freezes for 300 ms: wall time (`recv_t`) advances 300 ms, while sender game clock
        // hits the 100 ms hitch cap (permanently losing 200 ms of sim time).
        let post_freeze_sim = 5000 + 9 * 33 + 100;
        let post_freeze_recv = 5000 + 9 * 33 + base_one_way_ms + 300;
        let base_y = (9.0 * 0.033 + 0.100) * vel.y;
        let freeze_pkt = GameKartPacket {
            sim_time_ms: post_freeze_sim,
            pos: Vec3::new(0.0, base_y, 0.0),
            vel,
            quat: Quat::IDENTITY,
            ..Default::default()
        };
        nk.apply_packet_with_latency(&freeze_pkt, post_freeze_recv, base_one_way_ms);

        // Baseline must reset immediately so `target_pos` leads only by `one_way_ms` (1.0 m), NOT
        // by an extra 100 ms of phantom packet age (6.0 m for 32 packets / ~1.1 s)!
        let expected_y = base_y + vel.y * (base_one_way_ms as f32 * 0.001);
        assert!(
            (nk.target_pos.y - expected_y).abs() < 0.05,
            "sender freeze should re-baseline immediately instead of leaping ahead: got {:.3}m expected {:.3}m",
            nk.target_pos.y,
            expected_y
        );

        // Next steady packet after the freeze must stay locked at `one_way_ms` lead with zero bias.
        let next_sim = post_freeze_sim + 33;
        let next_recv = post_freeze_recv + 33;
        let next_y = base_y + 0.033 * vel.y;
        let next_pkt = GameKartPacket {
            sim_time_ms: next_sim,
            pos: Vec3::new(0.0, next_y, 0.0),
            vel,
            quat: Quat::IDENTITY,
            ..Default::default()
        };
        nk.apply_packet_with_latency(&next_pkt, next_recv, base_one_way_ms);
        let expected_next_y = next_y + vel.y * (base_one_way_ms as f32 * 0.001);
        assert!(
            (nk.target_pos.y - expected_next_y).abs() < 0.05,
            "post-freeze packet retained stale age bias: got {:.3}m expected {:.3}m",
            nk.target_pos.y,
            expected_next_y
        );
    }

    #[test]
    fn item_control_msg_roundtrips_through_game_control_packet() {
        let msgs = [
            ItemControlMsg::CubeBroken {
                cube_idx: 17,
                respawn_delay_ms: 3000,
            },
            ItemControlMsg::ItemCast {
                item_idx: 7, // Rocket
                target_slot: Some(2),
                pos: [12.5, -45.25, 3.0],
                fwd: [0.0, 1.0, 0.0],
            },
            ItemControlMsg::ItemCast {
                item_idx: 9, // WaterBomb (no specific target)
                target_slot: None,
                pos: [-100.0, 220.5, 4.25],
                fwd: [0.6, 0.8, 0.0],
            },
            ItemControlMsg::TrappedBreakout { remaining_ms: 480 },
        ];
        for (i, msg) in msgs.iter().enumerate() {
            let pkt = msg.to_packet(9000 + i as u32 * 50, 1);
            let wire = pkt.encode();
            let decoded_net = NetPacket::decode_datagram(&wire).expect("decode NetPacket::Control");
            match decoded_net {
                NetPacket::Control(cp) => {
                    assert_eq!(cp.kind, ITEM_CONTROL_KIND);
                    let decoded_msg =
                        ItemControlMsg::from_packet(&cp).expect("decode ItemControlMsg");
                    assert_eq!(decoded_msg, *msg);
                }
                other => panic!("expected NetPacket::Control, got {other:?}"),
            }
        }

        // Reject NaN/Inf payload floats and wrong kind tag.
        let mut bad_pkt = ItemControlMsg::ItemCast {
            item_idx: 4,
            target_slot: Some(0),
            pos: [f32::NAN, 0.0, 0.0],
            fwd: [0.0, 1.0, 0.0],
        }
        .to_packet(100, 0);
        assert_eq!(ItemControlMsg::from_packet(&bad_pkt), None);

        bad_pkt.kind = 0x1234_5678;
        assert_eq!(ItemControlMsg::from_packet(&bad_pkt), None);
    }

    #[test]
    fn load_aware_and_proximity_adaptive_sync_respects_tiers_and_lower_bounds() {
        // 1) Server load-aware ceiling smoothly steps 60 -> 45 -> 30 -> 20 Hz and NEVER drops below SYNC_MIN_CLOSE_HZ.
        assert_eq!(load_aware_sync_hz(0, 0), 60);
        assert_eq!(load_aware_sync_hz(5, 280), 60); // 5 full 8-player rooms = 280 streams
        assert_eq!(load_aware_sync_hz(6, 336), 45);
        assert_eq!(load_aware_sync_hz(17, 100), 45); // room count threshold > 16
        assert_eq!(load_aware_sync_hz(13, 728), 30);
        assert_eq!(load_aware_sync_hz(33, 200), 30); // room count threshold > 32
        assert_eq!(load_aware_sync_hz(26, 1_456), SYNC_MIN_CLOSE_HZ);
        assert_eq!(load_aware_sync_hz(100, 10_000), SYNC_MIN_CLOSE_HZ);
        assert_eq!(SYNC_MIN_CLOSE_HZ, 20);
        assert_eq!(SYNC_MIN_FAR_HZ, 10);

        // 2) Proximity scaling under light (60 Hz) and peak (20 Hz) server load.
        assert_eq!(adaptive_sync_hz(None, 60), 60);
        assert_eq!(adaptive_sync_hz(Some(f32::NAN), 60), 60);
        assert_eq!(adaptive_sync_hz(Some(10.0), 60), 60);
        assert_eq!(adaptive_sync_hz(Some(45.0), 60), 60);
        assert_eq!(adaptive_sync_hz(Some(80.0), 60), 30);
        assert_eq!(adaptive_sync_hz(Some(200.0), 60), 15);

        assert_eq!(adaptive_sync_hz(Some(10.0), 45), 45);
        assert_eq!(adaptive_sync_hz(Some(80.0), 45), 30);
        assert_eq!(adaptive_sync_hz(Some(200.0), 45), 15);

        assert_eq!(adaptive_sync_hz(Some(10.0), 30), 30);
        assert_eq!(adaptive_sync_hz(Some(80.0), 30), 20);
        assert_eq!(adaptive_sync_hz(Some(200.0), 30), 10);

        assert_eq!(adaptive_sync_hz(Some(10.0), 20), 20);
        assert_eq!(adaptive_sync_hz(Some(80.0), 20), 15);
        assert_eq!(adaptive_sync_hz(Some(200.0), 20), 10);

        // Hard lower/upper bounds resist invalid server caps.
        assert_eq!(adaptive_sync_hz(Some(5.0), 1), SYNC_MIN_CLOSE_HZ);
        assert_eq!(adaptive_sync_hz(Some(500.0), 1), SYNC_MIN_FAR_HZ);
        assert_eq!(adaptive_sync_hz(Some(5.0), 255), SYNC_MAX_HZ);

        // VSync-aligned ms intervals for 60 / 30 / 20 / 15 / 10 Hz tiers.
        assert_eq!(adaptive_sync_interval_ms(Some(10.0), 60), 15);
        assert_eq!(adaptive_sync_interval_ms(Some(80.0), 60), 32);
        assert_eq!(adaptive_sync_interval_ms(Some(200.0), 60), 65);
        assert_eq!(adaptive_sync_interval_ms(Some(10.0), 20), 49);
        assert_eq!(adaptive_sync_interval_ms(Some(200.0), 20), 99);

        // 3) NetSendScheduler::poll_adaptive respects proximity & load cap while flushing edges immediately.
        let mut sched = NetSendScheduler::default();
        // First packet always flushes as full packet.
        assert_eq!(
            sched.poll_adaptive(0, 120.0, false, false, 1, false, false, Some(250.0), 60),
            Some(false)
        );
        // Far peer (250 m, 60 Hz cap -> 15 Hz = 65 ms): suppressed at 16 ms & 50 ms, fires at 65 ms as half packet.
        assert_eq!(
            sched.poll_adaptive(16, 120.0, false, false, 1, false, false, Some(250.0), 60),
            None
        );
        assert_eq!(
            sched.poll_adaptive(50, 120.0, false, false, 1, false, false, Some(250.0), 60),
            None
        );
        assert_eq!(
            sched.poll_adaptive(65, 120.0, false, false, 1, false, false, Some(250.0), 60),
            Some(true)
        );
        // Close peer (15 m, 60 Hz cap -> 60 Hz = 15 ms): fires right at 16 ms.
        assert_eq!(
            sched.poll_adaptive(16, 120.0, false, false, 1, false, false, Some(15.0), 60),
            Some(true)
        );
        // Under heavy 20 Hz server cap: even a close peer suppresses at 30 ms and fires at 49 ms.
        assert_eq!(
            sched.poll_adaptive(30, 120.0, false, false, 1, false, false, Some(15.0), 20),
            None
        );
        assert_eq!(
            sched.poll_adaptive(49, 120.0, false, false, 1, false, false, Some(15.0), 20),
            Some(true)
        );
        // Discrete boost edge / drift edge / lap edge / forced bump ALWAYS flushes immediately as full packet!
        assert_eq!(
            sched.poll_adaptive(1, 120.0, false, true, 1, false, false, Some(300.0), 20),
            Some(false)
        );
        assert_eq!(
            sched.poll_adaptive(1, 120.0, false, true, 2, false, false, Some(300.0), 20),
            Some(false)
        );
        assert_eq!(
            sched.poll_adaptive(1, 120.0, false, true, 2, false, true, Some(300.0), 20),
            Some(false)
        );
    }

    #[test]
    fn peek_kart_relay_info_extracts_pos_flags_lap_and_ignores_events() {
        let full = GameKartPacket {
            is_half: false,
            sim_time_ms: 99_000,
            flags: [0b0011_1101, 0x02, 0x0f],
            pos: Vec3::new(123.25, -45.5, 6.75),
            quat: Quat::IDENTITY,
            aux_quat: Some(Quat::from_rotation_z(0.5)),
            aux_a: 0.5,
            aux_b: 1200.0,
            course_state: [2, 11, 420.0f32.to_bits(), 0x8000_0000 | 41_200],
            ..Default::default()
        };
        let info_full = peek_kart_relay_info(&full.encode()).expect("peek full kart");
        assert!(info_full.is_full);
        assert_eq!(info_full.pos, full.pos);
        assert_eq!(info_full.flags0 & 0x11, 0x11); // drifting + boosting
        assert_eq!(info_full.lap, 2);
        assert!(info_full.finished);

        let half = GameKartPacket {
            is_half: true,
            sim_time_ms: 100_000,
            flags: [0x01, 0x00, 0x0f],
            pos: Vec3::new(-10.0, 20.0, 3.0),
            course_state: [1, 4, 120.0f32.to_bits(), 0],
            ..Default::default()
        };
        let info_half = peek_kart_relay_info(&half.encode()).expect("peek half kart");
        assert!(!info_half.is_full);
        assert_eq!(info_half.pos, half.pos);
        assert_eq!(info_half.flags0, 0x01);
        assert_eq!(info_half.lap, 1);
        assert!(!info_half.finished);

        // Non-kart discrete events & malformed frames MUST return None so they bypass throttling.
        let bump = GameKartBumpPacket {
            target_slot: 1,
            sim_time_ms: 500,
            dv: Vec3::new(2.0, 0.0, 0.0),
            d_omega: Vec3::ZERO,
            impact_speed: 6.0,
        };
        assert_eq!(peek_kart_relay_info(&bump.encode()), None);

        let ctrl = ItemControlMsg::ItemCast {
            item_idx: 7,
            target_slot: Some(1),
            pos: [0.0, 0.0, 0.0],
            fwd: [0.0, 1.0, 0.0],
        }
        .to_packet(500, 0);
        assert_eq!(peek_kart_relay_info(&ctrl.encode()), None);

        let ts = UdpTimeSyncUsReq {
            client_send_us: 12345,
        };
        assert_eq!(peek_kart_relay_info(&ts.encode()), None);
        assert_eq!(peek_kart_relay_info(&[]), None);

        let nan_kart = GameKartPacket {
            pos: Vec3::new(f32::NAN, 0.0, 0.0),
            ..Default::default()
        };
        assert_eq!(peek_kart_relay_info(&nan_kart.encode()), None);
    }
}
