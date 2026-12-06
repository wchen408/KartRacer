//! Thread-safe stereo mixer + macOS CoreAudio output stream (`cpal`) and spatial emitters.

use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use glam::Vec3;
use kr_rho::reobject::ReXmlNode;
use kr_rho::{ReObject, ReObjectKind};

use crate::bank::AudioBank;
use crate::decoder::{AudioClip, AudioError};

/// 3D spatial sound source extracted from `TrackContainer::objects` (`ToDummy "sound_*"`).
#[derive(Debug, Clone)]
pub struct SpatialEmitter {
    pub name: String,
    pub filename: String,
    pub pos: Vec3,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub panning: bool,
    pub spacing_ms: u32,
}

impl SpatialEmitter {
    /// Extract all `"sound_*"` emitters with `<sound filename=.../>` attributes from a parsed track.1s root.
    pub fn collect_from_track(root: &ReObject) -> Vec<Self> {
        let mut out = Vec::new();
        let ReObjectKind::TrackContainer { objects, .. } = &root.kind else {
            return out;
        };
        for obj in objects {
            if let ReObjectKind::ToDummy {
                name,
                extra_xml: Some(xml),
                trans,
                ..
            } = &obj.kind
            {
                if let Some(sound) = find_xml(xml, "sound") {
                    let filename = xml_attr(sound, "filename").unwrap_or("").to_string();
                    if filename.is_empty() {
                        continue;
                    }
                    let a = xml_attr(sound, "maxRadius")
                        .and_then(|v| v.parse::<f32>().ok())
                        .unwrap_or(50.0);
                    let b = xml_attr(sound, "minRadius")
                        .and_then(|v| v.parse::<f32>().ok())
                        .unwrap_or(100.0);
                    // In KartRider track.1s metadata, maxRadius is the full-gain inner radius
                    // and minRadius is the silent outer falloff radius.
                    let inner_radius = a.min(b).max(1.0);
                    let outer_radius = a.max(b).max(inner_radius + 1.0);
                    let panning = xml_attr(sound, "panning")
                        .map(|v| v.eq_ignore_ascii_case("true"))
                        .unwrap_or(true);
                    let spacing_ms = xml_attr(sound, "spacing")
                        .and_then(|v| v.parse::<u32>().ok())
                        .unwrap_or(0);
                    out.push(Self {
                        name: name.clone(),
                        filename,
                        pos: Vec3::from_array(*trans),
                        inner_radius,
                        outer_radius,
                        panning,
                        spacing_ms,
                    });
                }
            }
        }
        out
    }

    /// Compute `(gain, pan)` where `gain` is in `[0.0, 1.0]` and `pan` is in `[-1.0, 1.0]`.
    pub fn attenuation(&self, listener_pos: Vec3, listener_right: Vec3) -> (f32, f32) {
        let delta = self.pos - listener_pos;
        let dist = delta.length();
        if dist >= self.outer_radius {
            return (0.0, 0.0);
        }
        let gain = if dist <= self.inner_radius {
            1.0
        } else {
            1.0 - (dist - self.inner_radius) / (self.outer_radius - self.inner_radius)
        };
        let pan = if self.panning && dist > 1e-3 {
            (delta / dist).dot(listener_right.normalize_or_zero()).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        (gain, pan)
    }
}

fn find_xml<'a>(node: &'a ReXmlNode, name: &str) -> Option<&'a ReXmlNode> {
    if node.name.eq_ignore_ascii_case(name) {
        return Some(node);
    }
    for c in &node.children {
        if let Some(hit) = find_xml(c, name) {
            return Some(hit);
        }
    }
    None
}

fn xml_attr<'a>(node: &'a ReXmlNode, key: &str) -> Option<&'a str> {
    node.attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

#[derive(Debug, Clone)]
struct Voice {
    clip: Arc<AudioClip>,
    frame_pos: f64,
    pitch: f32,
    gain: f32,
    pan: f32,
    looping: bool,
    /// Optional monotonic local microsecond timestamp for sample-accurate scheduled playback.
    start_at_us: Option<u64>,
    /// Optional group tag (e.g. `1` = synchronized countdown cues) for clean cancellation/nudging.
    tag: u8,
}

#[derive(Debug, Default)]
struct MixerState {
    master_volume: f32,
    bgm_volume: f32,
    sfx_volume: f32,
    bgm_muted: bool,
    sfx_muted: bool,
    bgm: Option<Voice>,
    engine: Option<Voice>,
    drift: Option<Voice>,
    drift_target_gain: f32,
    /// State-driven tracked booster voice matching `GoPlayKart::updateSound` (`0x006802c0` + `0x8fcd10`):
    /// plays once per boost activation and stops immediately when the boost ends or changes.
    booster: Option<Voice>,
    booster_key: u8,
    booster_gen: u32,
    booster_target_gain: f32,
    /// State-driven looping lock-on cue for Rocket/Magnet (`inrange.ogg` / `ontarget.ogg`)
    /// matching `GoItemRocket::update` (`0x65d3c0`) & `GoItemMagnet::update` (`0x660550`).
    aim_loop: Option<Voice>,
    aim_loop_key: u8,
    sfx: Vec<Voice>,
}

/// Real-time stereo mixer callable both on the CoreAudio thread and headlessly in unit tests.
#[derive(Clone)]
pub struct AudioMixer {
    state: Arc<Mutex<MixerState>>,
}

impl Default for AudioMixer {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioMixer {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(MixerState {
                master_volume: 1.0,
                bgm_volume: 0.65,
                sfx_volume: 0.85,
                bgm_muted: false,
                sfx_muted: false,
                bgm: None,
                engine: None,
                drift: None,
                drift_target_gain: 0.0,
                booster: None,
                booster_key: 0,
                booster_gen: 0,
                booster_target_gain: 0.0,
                aim_loop: None,
                aim_loop_key: 0,
                sfx: Vec::new(),
            })),
        }
    }

    pub fn set_volumes(&self, master: f32, bgm: f32, sfx: f32, bgm_muted: bool, sfx_muted: bool) {
        if let Ok(mut g) = self.state.lock() {
            g.master_volume = master.clamp(0.0, 1.0);
            g.bgm_volume = bgm.clamp(0.0, 1.0);
            g.sfx_volume = sfx.clamp(0.0, 1.0);
            g.bgm_muted = bgm_muted;
            g.sfx_muted = sfx_muted;
        }
    }

    pub fn play_bgm(&self, clip: Arc<AudioClip>, gain: f32) {
        if let Ok(mut g) = self.state.lock() {
            g.bgm = Some(Voice {
                clip,
                frame_pos: 0.0,
                pitch: 1.0,
                gain,
                pan: 0.0,
                looping: true,
                start_at_us: None,
                tag: 0,
            });
        }
    }

    /// Replaces any active looping BGM with a one-shot musical cue (e.g., finish fanfare
    /// `game_win` / `game_lose`) that plays once and stops cleanly without repeating.
    pub fn play_bgm_once(&self, clip: Arc<AudioClip>, gain: f32) {
        if let Ok(mut g) = self.state.lock() {
            g.bgm = Some(Voice {
                clip,
                frame_pos: 0.0,
                pitch: 1.0,
                gain,
                pan: 0.0,
                looping: false,
                start_at_us: None,
                tag: 0,
            });
        }
    }

    pub fn stop_bgm(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.bgm = None;
        }
    }

    pub fn set_engine_loop(&self, clip: Arc<AudioClip>, speed_kmh: f32, throttle: bool) {
        let speed_norm = (speed_kmh.abs() / 220.0).clamp(0.0, 1.25);
        let pitch = 0.72 + speed_norm * 0.62 + if throttle { 0.06 } else { 0.0 };
        let gain = 0.18 + speed_norm * 0.22;
        if let Ok(mut g) = self.state.lock() {
            if let Some(ev) = g.engine.as_mut() {
                if Arc::ptr_eq(&ev.clip, &clip) {
                    ev.pitch = pitch;
                    ev.gain = gain;
                    return;
                }
            }
            g.engine = Some(Voice {
                clip,
                frame_pos: 0.0,
                pitch,
                gain,
                pan: 0.0,
                looping: true,
                start_at_us: None,
                tag: 0,
            });
        }
    }

    pub fn stop_engine(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.engine = None;
        }
    }

    /// Update the continuous looping tire-drift screech voice (`sound/fx/kart/drift.ogg`).
    /// Smoothly fades gain in/out inside `mix_stereo_frames` so drift audio never chops or clicks.
    pub fn set_drift_loop(&self, clip: Arc<AudioClip>, active: bool, gain: f32, pitch: f32) {
        let target_gain = if active { gain.clamp(0.0, 1.5) } else { 0.0 };
        let clamped_pitch = pitch.clamp(0.6, 1.8);
        if let Ok(mut g) = self.state.lock() {
            g.drift_target_gain = target_gain;
            if let Some(dv) = g.drift.as_mut() {
                if Arc::ptr_eq(&dv.clip, &clip) {
                    dv.pitch = clamped_pitch;
                    return;
                }
            }
            if active {
                g.drift = Some(Voice {
                    clip,
                    frame_pos: 0.0,
                    pitch: clamped_pitch,
                    gain: 0.0,
                    pan: 0.0,
                    looping: true,
                    start_at_us: None,
                    tag: 0,
                });
            }
        }
    }

    pub fn stop_drift(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.drift = None;
            g.drift_target_gain = 0.0;
        }
    }

    /// Synchronize the tracked state-driven kart booster sound channel verbatim to
    /// `GoPlayKart::updateSound` (`0x00680650..0x00680adc`, `playSound(..., 0xc)` + `stopSound` `0x8fcd10`):
    /// - `active_key == 0` (no boost active) or `clip.is_none()` immediately cuts any active
    ///   booster voice with a crisp `~8 ms` de-click fade so audio never lingers past boost end.
    /// - A new `(active_key, generation)` starts the corresponding one-shot clip cleanly from frame 0.
    /// - Staying on the same `(active_key, generation)` lets the one-shot play naturally without
    ///   looping or re-triggering.
    pub fn sync_booster_sound(
        &self,
        active_key: u8,
        generation: u32,
        clip: Option<Arc<AudioClip>>,
        gain: f32,
    ) {
        if let Ok(mut g) = self.state.lock() {
            let Some(clip) = clip.filter(|_| active_key != 0) else {
                g.booster_key = 0;
                g.booster_target_gain = 0.0;
                return;
            };
            if g.booster_key != active_key || g.booster_gen != generation {
                let target = gain.clamp(0.0, 2.0);
                g.booster_key = active_key;
                g.booster_gen = generation;
                g.booster_target_gain = target;
                g.booster = Some(Voice {
                    clip,
                    frame_pos: 0.0,
                    pitch: 1.0,
                    gain: target,
                    pan: 0.0,
                    looping: false,
                    start_at_us: None,
                    tag: 0,
                });
            }
        }
    }

    /// Immediately silence and clear any tracked booster sound (pause, menu, podium, reset).
    pub fn stop_booster(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.booster = None;
            g.booster_key = 0;
            g.booster_gen = 0;
            g.booster_target_gain = 0.0;
        }
    }

    /// Synchronize the looping target-lock cue (`inrange.ogg` / `ontarget.ogg`) for Rocket/Magnet
    /// aiming (`0x65d3c0` / `0x660550`): `active_key == 0` stops the loop immediately.
    pub fn sync_aim_loop(&self, active_key: u8, clip: Option<Arc<AudioClip>>, gain: f32) {
        if let Ok(mut g) = self.state.lock() {
            let Some(clip) = clip.filter(|_| active_key != 0) else {
                g.aim_loop = None;
                g.aim_loop_key = 0;
                return;
            };
            let clamped = gain.clamp(0.0, 2.0);
            if g.aim_loop_key == active_key {
                if let Some(v) = g.aim_loop.as_mut() {
                    v.gain = clamped;
                    return;
                }
            }
            g.aim_loop_key = active_key;
            g.aim_loop = Some(Voice {
                clip,
                frame_pos: 0.0,
                pitch: 1.0,
                gain: clamped,
                pan: 0.0,
                looping: true,
                start_at_us: None,
                tag: 0,
            });
        }
    }

    /// Immediately stop any active Rocket/Magnet lock-on loop.
    pub fn stop_aim_loop(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.aim_loop = None;
            g.aim_loop_key = 0;
        }
    }

    /// Returns true if the Rocket/Magnet lock-on loop is currently active.
    pub fn is_aim_loop_playing(&self) -> bool {
        self.state
            .lock()
            .ok()
            .is_some_and(|g| g.aim_loop.is_some() && g.aim_loop_key != 0)
    }

    /// Returns true if the tracked booster channel currently has an audible active voice.
    pub fn is_booster_playing(&self) -> bool {
        self.state
            .lock()
            .ok()
            .is_some_and(|g| g.booster.as_ref().is_some_and(|v| v.gain > 0.002))
    }

    /// Returns true if the tracked drift tire-screech channel currently has an audible voice.
    pub fn is_drift_playing(&self) -> bool {
        self.state.lock().ok().is_some_and(|g| {
            g.drift
                .as_ref()
                .is_some_and(|v| v.gain > 0.002 || g.drift_target_gain > 0.002)
        })
    }

    pub fn play_sfx(&self, clip: Arc<AudioClip>, gain: f32, pan: f32, pitch: f32) {
        if let Ok(mut g) = self.state.lock() {
            if g.sfx.len() >= 32 {
                g.sfx.remove(0);
            }
            g.sfx.push(Voice {
                clip,
                frame_pos: 0.0,
                pitch: pitch.clamp(0.25, 3.0),
                gain: gain.clamp(0.0, 2.0),
                pan: pan.clamp(-1.0, 1.0),
                looping: false,
                start_at_us: None,
                tag: 0,
            });
        }
    }

    /// Schedule a one-shot SFX to start at an exact local monotonic microsecond timestamp
    /// (`±1 audio sample`, i.e., `±0.02 ms` at 48 kHz) when mixed via `mix_stereo_frames_at`.
    pub fn play_sfx_at_us(
        &self,
        clip: Arc<AudioClip>,
        gain: f32,
        pan: f32,
        pitch: f32,
        start_at_us: u64,
        tag: u8,
    ) {
        if let Ok(mut g) = self.state.lock() {
            if g.sfx.len() >= 36 {
                if let Some(pos) = g.sfx.iter().position(|v| v.tag == 0) {
                    g.sfx.remove(pos);
                } else {
                    g.sfx.remove(0);
                }
            }
            g.sfx.push(Voice {
                clip,
                frame_pos: 0.0,
                pitch: pitch.clamp(0.25, 3.0),
                gain: gain.clamp(0.0, 2.0),
                pan: pan.clamp(-1.0, 1.0),
                looping: false,
                start_at_us: Some(start_at_us),
                tag,
            });
        }
    }

    /// Cancel all active/pending SFX voices carrying `tag` (e.g., pending countdown cues).
    pub fn cancel_tagged_sfx(&self, tag: u8) {
        if let Ok(mut g) = self.state.lock() {
            g.sfx.retain(|v| v.tag != tag);
        }
    }

    /// Nudge all not-yet-started SFX voices carrying `tag` by `delta_us` as clock sync refines.
    pub fn nudge_pending_tagged_sfx(&self, tag: u8, delta_us: i64) {
        if delta_us == 0 {
            return;
        }
        if let Ok(mut g) = self.state.lock() {
            for v in &mut g.sfx {
                if v.tag == tag {
                    if let Some(t) = v.start_at_us {
                        v.start_at_us = Some((t as i64 + delta_us).max(0) as u64);
                    }
                }
            }
        }
    }

    /// Mix `out_stereo.len() / 2` stereo frames into `out_stereo`.
    pub fn mix_stereo_frames(&self, out_stereo: &mut [f32], out_sample_rate: u32) {
        self.mix_stereo_frames_at(out_stereo, out_sample_rate, None);
    }

    /// Mix `out_stereo.len() / 2` stereo frames at optional monotonic timestamp `now_us` so
    /// scheduled voices (`start_at_us`) fire at the exact hardware audio sample boundary.
    pub fn mix_stereo_frames_at(
        &self,
        out_stereo: &mut [f32],
        out_sample_rate: u32,
        now_us: Option<u64>,
    ) {
        out_stereo.fill(0.0);
        if out_sample_rate == 0 || out_stereo.len() < 2 {
            return;
        }
        let Ok(mut g) = self.state.lock() else {
            return;
        };
        let master = g.master_volume;
        let bgm_scale = if g.bgm_muted { 0.0 } else { master * g.bgm_volume };
        let sfx_scale = if g.sfx_muted { 0.0 } else { master * g.sfx_volume };

        let step_voice = |v: &mut Voice, scale: f32, dst: &mut [f32]| -> bool {
            let frames = dst.len() / 2;
            let inc = (v.clip.sample_rate as f64 / out_sample_rate as f64) * v.pitch as f64;
            let total_frames = v.clip.frame_count() as f64;
            if total_frames <= 0.0 {
                return false;
            }
            let mut start_frame = 0usize;
            if let (Some(target_us), Some(cur_us)) = (v.start_at_us, now_us) {
                let buf_dur_us =
                    ((frames as f64 / out_sample_rate as f64) * 1_000_000.0).ceil() as u64;
                if target_us >= cur_us.saturating_add(buf_dur_us) {
                    return true;
                }
                if target_us > cur_us {
                    let offset_us = target_us - cur_us;
                    start_frame = (((offset_us as f64) * 1e-6) * out_sample_rate as f64)
                        .round()
                        .clamp(0.0, frames as f64) as usize;
                    if start_frame >= frames {
                        return true;
                    }
                } else {
                    // If audio callback woke slightly past `target_us`, advance clip phase to match
                    // the exact elapsed microseconds so multi-client audio stays phase-locked.
                    let late_us = cur_us - target_us;
                    if late_us < 150_000 {
                        let skip_src = (late_us as f64 * 1e-6)
                            * (v.clip.sample_rate as f64)
                            * (v.pitch as f64);
                        v.frame_pos += skip_src;
                    }
                }
                v.start_at_us = None;
            }
            let pan_l = ((1.0 - v.pan) * 0.5).clamp(0.0, 1.0).sqrt();
            let pan_r = ((1.0 + v.pan) * 0.5).clamp(0.0, 1.0).sqrt();
            let gain_l = v.gain * scale * pan_l * std::f32::consts::SQRT_2;
            let gain_r = v.gain * scale * pan_r * std::f32::consts::SQRT_2;

            for f in start_frame..frames {
                if !v.looping && v.frame_pos >= total_frames {
                    return false;
                }
                let [l, r] = v.clip.sample_stereo_linear(v.frame_pos, v.looping);
                dst[f * 2] += l * gain_l;
                dst[f * 2 + 1] += r * gain_r;
                v.frame_pos += inc;
                if v.looping && v.frame_pos >= total_frames {
                    v.frame_pos %= total_frames;
                }
            }
            v.looping || v.frame_pos < total_frames
        };

        if let Some(bgm) = g.bgm.as_mut() {
            if !step_voice(bgm, bgm_scale, out_stereo) {
                g.bgm = None;
            }
        }
        if let Some(engine) = g.engine.as_mut() {
            step_voice(engine, sfx_scale, out_stereo);
        }
        let target_drift_gain = g.drift_target_gain;
        if let Some(drift) = g.drift.as_mut() {
            // Crisp per-sample ~3.5 ms attack / ~8 ms de-click stop matching `GoPlayKart::updateSound`
            // (`0x6803bd..0x680461` + `SoundManager::stopSound` `0x8fcd10`) with zero clicks and zero
            // lingering tire screech after drifting ends.
            let frames = out_stereo.len() / 2;
            let total_frames = drift.clip.frame_count() as f64;
            if total_frames > 0.0 && (drift.gain > 0.002 || target_drift_gain > 0.002) {
                let inc =
                    (drift.clip.sample_rate as f64 / out_sample_rate as f64) * drift.pitch as f64;
                let atk_alpha = (1.0 - (-280.0 / out_sample_rate as f32).exp()).clamp(0.0, 1.0);
                let rel_alpha = (1.0 - (-550.0 / out_sample_rate as f32).exp()).clamp(0.0, 1.0);
                for f in 0..frames {
                    let alpha = if target_drift_gain > drift.gain {
                        atk_alpha
                    } else {
                        rel_alpha
                    };
                    drift.gain += (target_drift_gain - drift.gain) * alpha;
                    if drift.gain > 0.001 {
                        let [l, r] = drift.clip.sample_stereo_linear(drift.frame_pos, true);
                        let g_s = drift.gain * sfx_scale;
                        out_stereo[f * 2] += l * g_s;
                        out_stereo[f * 2 + 1] += r * g_s;
                        drift.frame_pos += inc;
                        if drift.frame_pos >= total_frames {
                            drift.frame_pos %= total_frames;
                        }
                    } else if target_drift_gain <= 0.001 {
                        drift.gain = 0.0;
                        drift.frame_pos = 0.0;
                        break;
                    }
                }
            } else if target_drift_gain <= 0.001 {
                drift.gain = 0.0;
                drift.frame_pos = 0.0;
            }
        }
        let target_booster_gain = g.booster_target_gain;
        if let Some(booster) = g.booster.as_mut() {
            let frames = out_stereo.len() / 2;
            let total_frames = booster.clip.frame_count() as f64;
            let mut keep = false;
            if total_frames > 0.0 && booster.frame_pos < total_frames {
                let inc = (booster.clip.sample_rate as f64 / out_sample_rate as f64)
                    * booster.pitch as f64;
                if target_booster_gain <= 0.001 {
                    // Crisp ~8 ms anti-click cut matching `SoundManager::stopSound` (`0x8fcd10`).
                    let rel_alpha =
                        (1.0 - (-550.0 / out_sample_rate as f32).exp()).clamp(0.0, 1.0);
                    keep = true;
                    for f in 0..frames {
                        booster.gain += (0.0 - booster.gain) * rel_alpha;
                        if booster.gain <= 0.001 || booster.frame_pos >= total_frames {
                            booster.gain = 0.0;
                            keep = false;
                            break;
                        }
                        let [l, r] = booster.clip.sample_stereo_linear(booster.frame_pos, false);
                        let g_s = booster.gain * sfx_scale;
                        out_stereo[f * 2] += l * g_s;
                        out_stereo[f * 2 + 1] += r * g_s;
                        booster.frame_pos += inc;
                    }
                } else {
                    booster.gain = target_booster_gain;
                    let g_s = booster.gain * sfx_scale;
                    keep = true;
                    for f in 0..frames {
                        if booster.frame_pos >= total_frames {
                            keep = false;
                            break;
                        }
                        let [l, r] = booster.clip.sample_stereo_linear(booster.frame_pos, false);
                        out_stereo[f * 2] += l * g_s;
                        out_stereo[f * 2 + 1] += r * g_s;
                        booster.frame_pos += inc;
                    }
                    if booster.frame_pos >= total_frames {
                        keep = false;
                    }
                }
            }
            if !keep {
                g.booster = None;
            }
        }
        if let Some(aim) = g.aim_loop.as_mut() {
            step_voice(aim, sfx_scale, out_stereo);
        }
        g.sfx.retain_mut(|v| step_voice(v, sfx_scale, out_stereo));

        for s in out_stereo.iter_mut() {
            *s = s.clamp(-1.0, 1.0);
        }
    }

    pub fn is_bgm_playing(&self) -> bool {
        let Ok(g) = self.state.lock() else {
            return false;
        };
        g.bgm.is_some()
    }

    pub fn active_voice_count(&self) -> usize {
        let Ok(g) = self.state.lock() else {
            return 0;
        };
        let drift_active = g.drift.as_ref().is_some_and(|v| v.gain > 0.002);
        let booster_active = g.booster.as_ref().is_some_and(|v| v.gain > 0.002);
        usize::from(g.bgm.is_some())
            + usize::from(g.engine.is_some())
            + usize::from(drift_active)
            + usize::from(booster_active)
            + g.sfx.len()
    }
}

/// Optional live CoreAudio output stream driving an `AudioMixer`.
pub struct AudioOutput {
    _stream: Stream,
    pub sample_rate: u32,
    pub channels: u16,
}

impl AudioOutput {
    /// Open the default macOS output device and start streaming stereo audio from `mixer`.
    pub fn open_default(mixer: AudioMixer) -> Result<Self, AudioError> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| AudioError::Device("no default output device".into()))?;
        let supported = device
            .default_output_config()
            .map_err(|e| AudioError::Device(format!("default_output_config: {e}")))?;
        let sample_rate = supported.sample_rate();
        let channels = supported.channels().max(1);
        let config = StreamConfig {
            channels,
            sample_rate,
            buffer_size: cpal::BufferSize::Default,
        };

        let mix = mixer.clone();
        let err_fn = |err| eprintln!("kr-audio stream error: {err}");

        let stream = match supported.sample_format() {
            SampleFormat::F32 => device.build_output_stream(
                &config,
                move |data: &mut [f32], _| {
                    let frames = data.len() / channels as usize;
                    let mut stereo = vec![0.0f32; frames * 2];
                    mix.mix_stereo_frames(&mut stereo, sample_rate);
                    write_interleaved_f32(&stereo, channels as usize, data);
                },
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_output_stream(
                &config,
                move |data: &mut [i16], _| {
                    let frames = data.len() / channels as usize;
                    let mut stereo = vec![0.0f32; frames * 2];
                    mix.mix_stereo_frames(&mut stereo, sample_rate);
                    let mut fbuf = vec![0.0f32; data.len()];
                    write_interleaved_f32(&stereo, channels as usize, &mut fbuf);
                    for (d, s) in data.iter_mut().zip(fbuf) {
                        *d = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                    }
                },
                err_fn,
                None,
            ),
            other => {
                return Err(AudioError::Device(format!(
                    "unsupported sample format {other:?}"
                )));
            }
        }
        .map_err(|e| AudioError::Device(format!("build_output_stream: {e}")))?;

        stream
            .play()
            .map_err(|e| AudioError::Device(format!("stream.play: {e}")))?;
        Ok(Self {
            _stream: stream,
            sample_rate,
            channels,
        })
    }
}

fn write_interleaved_f32(stereo: &[f32], out_channels: usize, out: &mut [f32]) {
    let frames = stereo.len() / 2;
    for f in 0..frames {
        let l = stereo[f * 2];
        let r = stereo[f * 2 + 1];
        let base = f * out_channels;
        if out_channels == 1 {
            out[base] = (l + r) * 0.5;
        } else {
            out[base] = l;
            out[base + 1] = r;
            for c in 2..out_channels {
                out[base + c] = 0.0;
            }
        }
    }
}

/// Convenience helper loading a cue and playing it in `mixer`.
pub fn trigger_cue(
    bank: &mut AudioBank,
    vfs: &kr_rho::Vfs,
    mixer: &AudioMixer,
    query: &str,
    gain: f32,
    pan: f32,
) -> Result<(), AudioError> {
    let clip = bank.load(vfs, query)?;
    mixer.play_sfx(clip, gain, pan, 1.0);
    Ok(())
}
