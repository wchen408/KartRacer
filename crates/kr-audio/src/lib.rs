//! Native macOS audio subsystem for KartRider (`sound_*.rho` `.ogg`/`.flac` decoding & mixing).

pub mod bank;
pub mod decoder;
pub mod mixer;

pub use bank::AudioBank;
pub use decoder::{AudioClip, AudioError, IncrementalAudioDecoder, decode_audio_bytes};
pub use mixer::{AudioMixer, AudioOutput, SpatialEmitter, trigger_cue};

pub fn crate_ready() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use glam::Vec3;
    use kr_rho::Vfs;

    use super::*;

    #[test]
    fn decodes_shipped_ogg_and_flac_assets_and_mixes() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("mount data dir");
        let mut bank = AudioBank::from_vfs(&vfs);
        assert!(bank.asset_count() >= 950, "got {} audio assets", bank.asset_count());

        let bgm_tracks = bank.bgm_tracks_for_theme("village");
        assert!(!bgm_tracks.is_empty(), "missing village BGM");
        let bgm = bank.load(&vfs, &bgm_tracks[0]).expect("decode village ogg");
        assert!(bgm.sample_rate >= 22050);
        assert!(bgm.duration_secs() > 10.0);

        let go_flac = bank
            .load(&vfs, "sound/fx/etc/count_go")
            .expect("decode count_go.flac");
        assert!(go_flac.duration_secs() > 0.2);

        let wrongway = bank
            .load(&vfs, "sound/fx/etc/wrongway")
            .expect("decode wrongway.flac");
        let motor_path = bank
            .resolve_kart_engine("pro", "motor")
            .expect("resolve pro motor")
            .to_string();
        let motor = bank.load(&vfs, &motor_path).expect("decode motor.ogg");
        let rocket = bank
            .load(&vfs, "sound/fx/item/rocket/shooting")
            .expect("decode rocket shooting.ogg");

        // Verify mixing BGM + pitch-shifted engine + spatially panned SFX.
        let mixer = AudioMixer::new();
        mixer.play_bgm(bgm, 0.7);
        mixer.set_engine_loop(motor, 180.0, true);
        mixer.play_sfx(go_flac, 1.0, 0.0, 1.0);
        mixer.play_sfx(rocket, 0.9, -0.5, 1.0);
        mixer.play_sfx(wrongway, 0.8, 0.5, 1.0);
        assert_eq!(mixer.active_voice_count(), 5);

        let mut stereo = vec![0.0f32; 2048 * 2];
        mixer.mix_stereo_frames(&mut stereo, 44100);
        let peak = stereo.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.01 && peak <= 1.0, "unexpected peak amplitude {peak}");

        // Verify SpatialEmitter extraction & gain math on village_R01.
        let village = kr_rho::parse_reobject(
            &vfs.read("track/village_R01/track.1s").expect("read track"),
        )
        .expect("parse track");
        let emitters = SpatialEmitter::collect_from_track(&village);
        assert_eq!(emitters.len(), 4);
        let (gain_near, _) = emitters[0].attenuation(emitters[0].pos, Vec3::X);
        assert!((gain_near - 1.0).abs() < 1e-5);
        let (gain_far, _) =
            emitters[0].attenuation(emitters[0].pos + Vec3::X * 500.0, Vec3::X);
        assert_eq!(gain_far, 0.0);

        // Verify track ambient emitter names resolve into sound bank when present.
        let resolved_fountain = bank.resolve_ambient("분수");
        assert!(resolved_fountain.is_some(), "expected ambient 분수 in sound/fx/surround");

        assert!(
            bank.resolve_kart_engine("pro", "boosterStart").is_some(),
            "expected boosterStart cue"
        );
        assert!(bank.resolve_path("sound/bgm/main/game_win").is_some());
        assert!(bank.resolve_path("sound/bgm/main/game_lose").is_some());
        assert!(bank.resolve_path("sound/fx/etc/race_over").is_some());

        eprintln!(
            "kr-audio verified: total_assets={} castle_bgm={:?} emitter0=({:?}, r={}..{}) fountain={resolved_fountain:?} mix_peak={peak:.3}",
            bank.asset_count(),
            bank.bgm_tracks_for_theme("castle"),
            emitters[0].filename,
            emitters[0].inner_radius,
            emitters[0].outer_radius,
        );
    }

    #[test]
    fn scheduled_sfx_starts_at_exact_microsecond_sample_boundary() {
        let clip = std::sync::Arc::new(AudioClip {
            sample_rate: 48_000,
            channels: 1,
            samples: std::sync::Arc::new(vec![0.8f32; 480]),
        });
        let mixer = AudioMixer::new();
        mixer.set_volumes(1.0, 1.0, 1.0, false, false);
        // Schedule 2500 us (+120 samples @ 48 kHz) into a 256-sample buffer starting at t=100_000 us.
        mixer.play_sfx_at_us(clip, 1.0, 0.0, 1.0, 102_500, 1);

        // Earlier buffer [90_000 .. 95_333 us] must remain completely silent.
        let mut buf_early = vec![0.0f32; 256 * 2];
        mixer.mix_stereo_frames_at(&mut buf_early, 48_000, Some(90_000));
        assert!(buf_early.iter().all(|&s| s == 0.0));

        // Buffer starting at 100_000 us must be silent for samples 0..120 and active at sample 120!
        let mut buf_hit = vec![0.0f32; 256 * 2];
        mixer.mix_stereo_frames_at(&mut buf_hit, 48_000, Some(100_000));
        assert!(buf_hit[..120 * 2].iter().all(|&s| s == 0.0));
        assert!(
            buf_hit[120 * 2].abs() > 0.5,
            "expected sample-accurate onset at frame 120, got {}",
            buf_hit[120 * 2]
        );
    }

    #[test]
    fn state_driven_booster_and_drift_stop_promptly_without_lingering() {
        let sr = 48_000u32;
        // 4-second constant-amplitude synthetic clip so we can verify exact early stop behavior.
        let long_clip = std::sync::Arc::new(AudioClip {
            sample_rate: sr,
            channels: 1,
            samples: std::sync::Arc::new(vec![0.6f32; (sr as usize) * 4]),
        });
        let short_clip = std::sync::Arc::new(AudioClip {
            sample_rate: sr,
            channels: 1,
            samples: std::sync::Arc::new(vec![0.6f32; 480]), // 10 ms one-shot
        });
        let mixer = AudioMixer::new();
        mixer.set_volumes(1.0, 1.0, 1.0, false, false);

        // 1) State-driven booster plays while active and cuts cleanly within 15 ms on boost end!
        mixer.sync_booster_sound(1, 1, Some(std::sync::Arc::clone(&long_clip)), 0.9);
        assert!(mixer.is_booster_playing());
        let mut buf = vec![0.0f32; 512 * 2];
        mixer.mix_stereo_frames(&mut buf, sr);
        assert!(buf.iter().any(|&s| s.abs() > 0.4), "booster must produce audible output");

        // Boost ends early (e.g. releasing Up key / respawn / finish) -> must stop within 15 ms (720 frames)!
        mixer.sync_booster_sound(0, 0, None, 0.0);
        let mut stop_buf = vec![0.0f32; 720 * 2];
        mixer.mix_stereo_frames(&mut stop_buf, sr);
        assert!(
            !mixer.is_booster_playing(),
            "booster voice must stop within 15 ms of boost end (no lingering audio)"
        );
        let mut post_buf = vec![0.0f32; 256 * 2];
        mixer.mix_stereo_frames(&mut post_buf, sr);
        assert!(
            post_buf.iter().all(|&s| s == 0.0),
            "no residual booster samples may play after stop"
        );

        // 2) Same (key, generation) one-shot does NOT loop or re-trigger after finishing naturally.
        mixer.sync_booster_sound(2, 2, Some(std::sync::Arc::clone(&short_clip)), 0.85);
        assert!(mixer.is_booster_playing());
        let mut finish_buf = vec![0.0f32; 1024 * 2];
        mixer.mix_stereo_frames(&mut finish_buf, sr);
        assert!(!mixer.is_booster_playing());
        mixer.sync_booster_sound(2, 2, Some(short_clip), 0.85);
        assert!(
            !mixer.is_booster_playing(),
            "staying on same (key, generation) must not re-trigger finished one-shot"
        );

        // 3) Drift loop engages crisply and cuts cleanly within 15 ms when drift stops!
        mixer.set_drift_loop(std::sync::Arc::clone(&long_clip), true, 0.55, 1.0);
        assert!(mixer.is_drift_playing());
        mixer.mix_stereo_frames(&mut buf, sr);
        assert!(buf.iter().any(|&s| s.abs() > 0.2), "drift must be audible while drifting");

        mixer.set_drift_loop(long_clip, false, 0.0, 1.0);
        mixer.mix_stereo_frames(&mut stop_buf, sr);
        assert!(
            !mixer.is_drift_playing(),
            "drift screech must stop within 15 ms of drift end"
        );
        mixer.mix_stereo_frames(&mut post_buf, sr);
        assert!(
            post_buf.iter().all(|&s| s == 0.0),
            "no residual drift samples may play after drift stops"
        );
    }

    #[test]
    fn incremental_decoder_matches_full_decode_bit_for_bit() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("mount data dir");
        let mut bank = AudioBank::from_vfs(&vfs);
        let bgm_tracks = bank.bgm_tracks_for_theme("village");
        let path = bgm_tracks[0].clone();
        let (resolved, mut inc) = bank.open_incremental(&vfs, &path).expect("open incremental");
        let mut steps = 0usize;
        let inc_clip = loop {
            steps += 1;
            if let Some(clip) = inc.step_packets(8).expect("step") {
                break std::sync::Arc::new(clip);
            }
        };
        assert!(steps > 5, "expected multiple incremental steps, got {steps}");
        let full_clip = bank.load(&vfs, &path).expect("full load");
        assert_eq!(inc_clip.sample_rate, full_clip.sample_rate);
        assert_eq!(inc_clip.channels, full_clip.channels);
        assert_eq!(inc_clip.samples.as_slice(), full_clip.samples.as_slice());
        assert!(bank.is_cached(&resolved));
    }
}
