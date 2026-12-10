//! Shared native KartRider `.1s` `Tontroller` & `KeyTrack` evaluators.
//!
//! Used by both `kr-render::track_anim` (GPU visual animation) and `kr-physics::collision`
//! (dynamic moving-obstacle collision for auto-closing doors, hydraulic presses, bridges, etc.)
//! so visual meshes and collision meshes evaluate identically to the millisecond.

use crate::reobject::{KeyTrack, TontrollerKey};

/// Evaluates native KartRider `Tontroller::computeTime` (`0x8840f0..0x8842f0`).
pub fn eval_tontroller_time(header: [u32; 8], start_ms: f32, end_ms: f32, elapsed_ms: f32) -> f32 {
    let duration = end_ms - start_ms;
    if !duration.is_finite() || duration <= 1e-3 {
        return start_ms;
    }
    let raw_freq = f32::from_bits(header[4]);
    let freq = if raw_freq.is_finite() && raw_freq > 1e-4 && raw_freq < 1000.0 {
        raw_freq
    } else {
        1.0
    };
    let phase = if header[5] < 10_000_000 {
        header[5] as f32
    } else {
        0.0
    };
    let raw = (elapsed_ms.max(0.0) + phase) * freq;
    match header[1] {
        // 0 = LOOP (`0x884224`)
        0 => start_ms + raw.rem_euclid(duration),
        // 1 = PING_PONG (`0x88427d`)
        1 => {
            let cycle = (raw / duration).floor() as i64;
            let rem = raw.rem_euclid(duration);
            if (cycle & 1) == 0 {
                start_ms + rem
            } else {
                end_ms - rem
            }
        }
        // 2 = CLAMP (`0x884240`)
        2 => raw.clamp(start_ms, end_ms),
        _ => start_ms + raw.rem_euclid(duration),
    }
}

pub fn key_time(k: &TontrollerKey) -> Option<f32> {
    match *k {
        TontrollerKey::Float { time, .. }
        | TontrollerKey::FloatTcb { time, .. }
        | TontrollerKey::Vec3 { time, .. }
        | TontrollerKey::Vec3Tcb { time, .. }
        | TontrollerKey::Quat { time, .. }
        | TontrollerKey::QuatTcb { time, .. }
        | TontrollerKey::Color { time, .. }
        | TontrollerKey::Vis { time, .. } => Some(time),
        _ => None,
    }
}

/// Computes `[start_ms, end_ms]` matching `FloatTontroller::setTrack` (`0x5715a0`) & `PRSTontroller::setPos` (`0x70c580`).
pub fn key_track_time_range(track: &KeyTrack) -> Option<(f32, f32)> {
    if track.keys.is_empty() {
        return None;
    }
    match &track.keys[0] {
        TontrollerKey::Vec3Track { x, y, z } | TontrollerKey::EulerTrack { x, y, z } => {
            let mut tmin = f32::INFINITY;
            let mut tmax = f32::NEG_INFINITY;
            for sub in [x.as_ref(), y.as_ref(), z.as_ref()] {
                if let Some((a, b)) = key_track_time_range(sub) {
                    if b > a {
                        tmin = tmin.min(a);
                        tmax = tmax.max(b);
                    }
                }
            }
            if tmin.is_finite() && tmax > tmin {
                Some((tmin, tmax))
            } else {
                None
            }
        }
        _ => {
            if track.keys.len() <= 1 {
                return None;
            }
            let first = key_time(track.keys.first()?)?;
            let last = key_time(track.keys.last()?)?;
            if last > first {
                Some((first, last))
            } else {
                None
            }
        }
    }
}

/// Resolves per-subtrack `[start_ms, end_ms]` for `PRSTontroller` (`params` holds u32 bit-patterns).
pub fn prs_subtrack_range(track: &KeyTrack, param_start: f32, param_end: f32) -> (f32, f32) {
    let ps = param_start.to_bits();
    let pe = param_end.to_bits();
    let key_span = key_track_time_range(track);
    let is_compound = matches!(
        track.keys.first(),
        Some(TontrollerKey::Vec3Track { .. } | TontrollerKey::EulerTrack { .. })
    );
    if is_compound && pe > ps && pe < 10_000_000 {
        let (ks, ke) = key_span.unwrap_or((ps as f32, pe as f32));
        return ((ps as f32).min(ks), (pe as f32).max(ke));
    }
    if let Some((ks, ke)) = key_span {
        return (ks, ke);
    }
    if pe > ps && pe < 10_000_000 {
        (ps as f32, pe as f32)
    } else {
        (0.0, 0.0)
    }
}

pub fn float_track_varies(track: &KeyTrack) -> bool {
    if track.keys.len() <= 1 {
        return false;
    }
    let mut first: Option<f32> = None;
    for k in &track.keys {
        if let TontrollerKey::Float { val, .. } | TontrollerKey::FloatTcb { val, .. } = *k {
            if !val.is_finite() {
                continue;
            }
            match first {
                None => first = Some(val),
                Some(v0) if (val - v0).abs() > 1e-5 => return true,
                _ => {}
            }
        }
    }
    false
}

pub fn vec3_track_varies(track: &KeyTrack) -> bool {
    if track.keys.is_empty() {
        return false;
    }
    if let TontrollerKey::Vec3Track { x, y, z } = &track.keys[0] {
        return float_track_varies(x) || float_track_varies(y) || float_track_varies(z);
    }
    if track.keys.len() <= 1 {
        return false;
    }
    let mut first: Option<[f32; 3]> = None;
    for k in &track.keys {
        if let TontrollerKey::Vec3 { val, .. } | TontrollerKey::Vec3Tcb { val, .. } = *k {
            if !val.iter().all(|c| c.is_finite()) {
                continue;
            }
            match first {
                None => first = Some(val),
                Some(v0) => {
                    let dx = val[0] - v0[0];
                    let dy = val[1] - v0[1];
                    let dz = val[2] - v0[2];
                    if dx * dx + dy * dy + dz * dz > 1e-8 {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[inline]
fn normalize_quat_xyzw(q: [f32; 4]) -> Option<[f32; 4]> {
    if !q.iter().all(|c| c.is_finite()) {
        return None;
    }
    let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if len_sq <= 1e-6 {
        return None;
    }
    let inv = len_sq.sqrt().recip();
    Some([q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv])
}

pub fn quat_track_varies(track: &KeyTrack) -> bool {
    if track.keys.is_empty() {
        return false;
    }
    if let TontrollerKey::EulerTrack { x, y, z } = &track.keys[0] {
        return float_track_varies(x) || float_track_varies(y) || float_track_varies(z);
    }
    if track.keys.len() <= 1 {
        return false;
    }
    let mut first: Option<[f32; 4]> = None;
    for k in &track.keys {
        if let TontrollerKey::Quat { val, .. } | TontrollerKey::QuatTcb { val, .. } = *k {
            let Some(q) = normalize_quat_xyzw([val[1], val[2], val[3], val[0]]) else {
                continue;
            };
            match first {
                None => first = Some(q),
                Some(q0) => {
                    let dot = q0[0] * q[0] + q0[1] * q[1] + q0[2] * q[2] + q0[3] * q[3];
                    if dot.abs() < 0.999_999 {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub fn vis_track_varies(track: &KeyTrack) -> bool {
    if track.keys.len() <= 1 {
        return false;
    }
    let mut first: Option<bool> = None;
    for k in &track.keys {
        if let TontrollerKey::Vis { visible, .. } = *k {
            let b = visible != 0;
            match first {
                None => first = Some(b),
                Some(b0) if b != b0 => return true,
                _ => {}
            }
        }
    }
    false
}

pub fn eval_float_track(track: &KeyTrack, time_ms: f32) -> Option<f32> {
    if track.keys.is_empty() {
        return None;
    }
    let extract = |k: &TontrollerKey| -> Option<(f32, f32)> {
        match *k {
            TontrollerKey::Float { time, val, .. } | TontrollerKey::FloatTcb { time, val, .. } => {
                Some((time, val))
            }
            _ => None,
        }
    };
    let first = extract(&track.keys[0])?;
    if time_ms <= first.0 || track.keys.len() == 1 {
        return Some(first.1);
    }
    // Fast O(log N) binary search for sorted homogeneous tracks (huge win on china_R05's 48k keys).
    let keys = &track.keys;
    if track.interp == 3 {
        let idx = keys.partition_point(|k| extract(k).is_some_and(|(t, _)| t <= time_ms));
        if idx > 0 {
            if let Some((_, val)) = extract(&keys[idx - 1]) {
                return Some(val);
            }
        }
    } else {
        let idx = keys.partition_point(|k| extract(k).is_some_and(|(t, _)| t < time_ms));
        if idx >= keys.len() {
            if let Some((_, val)) = extract(&keys[keys.len() - 1]) {
                return Some(val);
            }
        } else if idx > 0 {
            if let (Some(prev), Some(cur)) = (extract(&keys[idx - 1]), extract(&keys[idx])) {
                if prev.0 <= cur.0 {
                    let span = (cur.0 - prev.0).max(1e-4);
                    let t = ((time_ms - prev.0) / span).clamp(0.0, 1.0);
                    return Some(prev.1 + (cur.1 - prev.1) * t);
                }
            }
        }
    }
    // Fallback linear scan for any heterogeneous or unsorted tracks.
    let mut prev = first;
    for k in track.keys.iter().skip(1) {
        if let Some(cur) = extract(k) {
            if track.interp == 3 {
                if time_ms < cur.0 {
                    return Some(prev.1);
                }
                prev = cur;
                continue;
            }
            if time_ms <= cur.0 {
                let span = (cur.0 - prev.0).max(1e-4);
                let t = ((time_ms - prev.0) / span).clamp(0.0, 1.0);
                return Some(prev.1 + (cur.1 - prev.1) * t);
            }
            prev = cur;
        }
    }
    Some(prev.1)
}

pub fn eval_vec3_track(track: &KeyTrack, time_ms: f32) -> Option<[f32; 3]> {
    if track.keys.is_empty() {
        return None;
    }
    if let TontrollerKey::Vec3Track { x, y, z } = &track.keys[0] {
        let vx = eval_float_track(x, time_ms).unwrap_or(0.0);
        let vy = eval_float_track(y, time_ms).unwrap_or(0.0);
        let vz = eval_float_track(z, time_ms).unwrap_or(0.0);
        let v = [vx, vy, vz];
        return v.iter().all(|c| c.is_finite()).then_some(v);
    }
    let extract = |k: &TontrollerKey| -> Option<(f32, [f32; 3])> {
        match *k {
            TontrollerKey::Vec3 { time, val, .. } | TontrollerKey::Vec3Tcb { time, val, .. } => {
                val.iter().all(|c| c.is_finite()).then_some((time, val))
            }
            _ => None,
        }
    };
    let key_time = |k: &TontrollerKey| -> Option<f32> {
        match *k {
            TontrollerKey::Vec3 { time, .. } | TontrollerKey::Vec3Tcb { time, .. } => Some(time),
            _ => None,
        }
    };
    let first = extract(&track.keys[0])?;
    if time_ms <= first.0 || track.keys.len() == 1 {
        return Some(first.1);
    }
    let keys = &track.keys;
    if track.interp == 3 {
        let idx = keys.partition_point(|k| key_time(k).is_some_and(|t| t <= time_ms));
        if idx > 0 {
            if let Some((_, val)) = extract(&keys[idx - 1]) {
                return Some(val);
            }
        }
    } else {
        let idx = keys.partition_point(|k| key_time(k).is_some_and(|t| t < time_ms));
        if idx >= keys.len() {
            if let Some((_, val)) = extract(&keys[keys.len() - 1]) {
                return Some(val);
            }
        } else if idx > 0 {
            if let (Some(prev), Some(cur)) = (extract(&keys[idx - 1]), extract(&keys[idx])) {
                if prev.0 <= cur.0 {
                    let span = (cur.0 - prev.0).max(1e-4);
                    let t = ((time_ms - prev.0) / span).clamp(0.0, 1.0);
                    return Some([
                        prev.1[0] + (cur.1[0] - prev.1[0]) * t,
                        prev.1[1] + (cur.1[1] - prev.1[1]) * t,
                        prev.1[2] + (cur.1[2] - prev.1[2]) * t,
                    ]);
                }
            }
        }
    }
    let mut prev = first;
    for k in track.keys.iter().skip(1) {
        if let Some(cur) = extract(k) {
            if track.interp == 3 {
                if time_ms < cur.0 {
                    return Some(prev.1);
                }
                prev = cur;
                continue;
            }
            if time_ms <= cur.0 {
                let span = (cur.0 - prev.0).max(1e-4);
                let t = ((time_ms - prev.0) / span).clamp(0.0, 1.0);
                return Some([
                    prev.1[0] + (cur.1[0] - prev.1[0]) * t,
                    prev.1[1] + (cur.1[1] - prev.1[1]) * t,
                    prev.1[2] + (cur.1[2] - prev.1[2]) * t,
                ]);
            }
            prev = cur;
        }
    }
    Some(prev.1)
}

#[inline]
fn slerp_quat_xyzw(q0: [f32; 4], q1_in: [f32; 4], t: f32) -> [f32; 4] {
    let mut q1 = q1_in;
    let mut dot = q0[0] * q1[0] + q0[1] * q1[1] + q0[2] * q1[2] + q0[3] * q1[3];
    if dot < 0.0 {
        dot = -dot;
        q1 = [-q1[0], -q1[1], -q1[2], -q1[3]];
    }
    let out = if dot > 0.9995 {
        [
            q0[0] + (q1[0] - q0[0]) * t,
            q0[1] + (q1[1] - q0[1]) * t,
            q0[2] + (q1[2] - q0[2]) * t,
            q0[3] + (q1[3] - q0[3]) * t,
        ]
    } else {
        let theta = dot.clamp(-1.0, 1.0).acos();
        let inv_sin = theta.sin().recip();
        let w0 = ((1.0 - t) * theta).sin() * inv_sin;
        let w1 = (t * theta).sin() * inv_sin;
        [
            q0[0] * w0 + q1[0] * w1,
            q0[1] * w0 + q1[1] * w1,
            q0[2] * w0 + q1[2] * w1,
            q0[3] * w0 + q1[3] * w1,
        ]
    };
    normalize_quat_xyzw(out).unwrap_or(q0)
}

/// Evaluates a quaternion keyframe track (or ZYX Euler track) and returns normalized `[x, y, z, w]`.
pub fn eval_quat_xyzw_track(track: &KeyTrack, time_ms: f32) -> Option<[f32; 4]> {
    if track.keys.is_empty() {
        return None;
    }
    if let TontrollerKey::EulerTrack { x, y, z } = &track.keys[0] {
        let rx = eval_float_track(x, time_ms).unwrap_or(0.0);
        let ry = eval_float_track(y, time_ms).unwrap_or(0.0);
        let rz = eval_float_track(z, time_ms).unwrap_or(0.0);
        // Matches `glam::Quat::from_euler(EulerRot::ZYX, rz, ry, rx)` (`Rz(rz) * Ry(ry) * Rx(rx)`).
        let (sx, cx) = (rx * 0.5).sin_cos();
        let (sy, cy) = (ry * 0.5).sin_cos();
        let (sz, cz) = (rz * 0.5).sin_cos();
        return normalize_quat_xyzw([
            cz * cy * sx - sz * sy * cx,
            cz * sy * cx + sz * cy * sx,
            sz * cy * cx - cz * sy * sx,
            cz * cy * cx + sz * sy * sx,
        ]);
    }
    let key_time = |k: &TontrollerKey| -> Option<f32> {
        match *k {
            TontrollerKey::Quat { time, .. } | TontrollerKey::QuatTcb { time, .. } => Some(time),
            _ => None,
        }
    };
    let extract = |k: &TontrollerKey| -> Option<(f32, [f32; 4])> {
        match *k {
            // KartRider stores quaternions as `[w, x, y, z]`.
            TontrollerKey::Quat { time, val } | TontrollerKey::QuatTcb { time, val, .. } => {
                normalize_quat_xyzw([val[1], val[2], val[3], val[0]]).map(|q| (time, q))
            }
            _ => None,
        }
    };
    let first = extract(&track.keys[0])?;
    if time_ms <= first.0 || track.keys.len() == 1 {
        return Some(first.1);
    }
    // Binary search on timestamps ONLY — avoids calling `sqrt().recip()` on every skipped key!
    let keys = &track.keys;
    if track.interp == 3 {
        let idx = keys.partition_point(|k| key_time(k).is_some_and(|t| t <= time_ms));
        if idx > 0 {
            if let Some((_, q)) = extract(&keys[idx - 1]) {
                return Some(q);
            }
        }
    } else {
        let idx = keys.partition_point(|k| key_time(k).is_some_and(|t| t < time_ms));
        if idx >= keys.len() {
            if let Some((_, q)) = extract(&keys[keys.len() - 1]) {
                return Some(q);
            }
        } else if idx > 0 {
            if let (Some(prev), Some(cur)) = (extract(&keys[idx - 1]), extract(&keys[idx])) {
                if prev.0 <= cur.0 {
                    let span = (cur.0 - prev.0).max(1e-4);
                    let t = ((time_ms - prev.0) / span).clamp(0.0, 1.0);
                    return Some(slerp_quat_xyzw(prev.1, cur.1, t));
                }
            }
        }
    }
    let mut prev = first;
    for k in track.keys.iter().skip(1) {
        if let Some(cur) = extract(k) {
            if track.interp == 3 {
                if time_ms < cur.0 {
                    return Some(prev.1);
                }
                prev = cur;
                continue;
            }
            if time_ms <= cur.0 {
                let span = (cur.0 - prev.0).max(1e-4);
                let t = ((time_ms - prev.0) / span).clamp(0.0, 1.0);
                return Some(slerp_quat_xyzw(prev.1, cur.1, t));
            }
            prev = cur;
        }
    }
    Some(prev.1)
}

pub fn eval_vis_track(track: &KeyTrack, time_ms: f32) -> Option<bool> {
    if track.keys.is_empty() {
        return None;
    }
    if let TontrollerKey::Vis { time: t0, visible: v0, .. } = track.keys[0] {
        if track.keys.len() == 1 || t0 > time_ms + 1e-3 {
            return Some(v0 != 0);
        }
        let idx = track.keys.partition_point(|k| match *k {
            TontrollerKey::Vis { time, .. } => time <= time_ms + 1e-3,
            _ => false,
        });
        if idx > 0 {
            if let TontrollerKey::Vis { visible, .. } = track.keys[idx - 1] {
                return Some(visible != 0);
            }
        }
    }
    let mut found: Option<bool> = None;
    for k in &track.keys {
        if let TontrollerKey::Vis { time, visible, .. } = *k {
            if found.is_none() || time <= time_ms + 1e-3 {
                found = Some(visible != 0);
            } else {
                break;
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_search_track_eval_matches_boundaries_and_step_mode() {
        let float_lin = KeyTrack {
            interp: 1,
            keys: vec![
                TontrollerKey::Float { time: 100.0, val: 1.0, in_t: 0.0, out_t: 0.0 },
                TontrollerKey::Float { time: 200.0, val: 3.0, in_t: 0.0, out_t: 0.0 },
                TontrollerKey::Float { time: 200.0, val: 9.0, in_t: 0.0, out_t: 0.0 },
                TontrollerKey::Float { time: 400.0, val: 13.0, in_t: 0.0, out_t: 0.0 },
            ],
        };
        assert_eq!(eval_float_track(&float_lin, 0.0), Some(1.0));
        assert_eq!(eval_float_track(&float_lin, 150.0), Some(2.0));
        // Duplicate timestamp hits first matching key (exact linear-scan parity).
        assert_eq!(eval_float_track(&float_lin, 200.0), Some(3.0));
        assert_eq!(eval_float_track(&float_lin, 300.0), Some(11.0));
        assert_eq!(eval_float_track(&float_lin, 999.0), Some(13.0));

        let float_step = KeyTrack {
            interp: 3,
            keys: float_lin.keys.clone(),
        };
        assert_eq!(eval_float_track(&float_step, 199.9), Some(1.0));
        assert_eq!(eval_float_track(&float_step, 200.0), Some(9.0));
        assert_eq!(eval_float_track(&float_step, 500.0), Some(13.0));

        let vis = KeyTrack {
            interp: 3,
            keys: vec![
                TontrollerKey::Vis { time: 100.0, visible: 0, t: 0.0, c: 0.0, b: 0.0 },
                TontrollerKey::Vis { time: 300.0, visible: 1, t: 0.0, c: 0.0, b: 0.0 },
                TontrollerKey::Vis { time: 500.0, visible: 0, t: 0.0, c: 0.0, b: 0.0 },
            ],
        };
        assert_eq!(eval_vis_track(&vis, 0.0), Some(false));
        assert_eq!(eval_vis_track(&vis, 299.0), Some(false));
        assert_eq!(eval_vis_track(&vis, 300.0), Some(true));
        assert_eq!(eval_vis_track(&vis, 500.0), Some(false));
    }
}
