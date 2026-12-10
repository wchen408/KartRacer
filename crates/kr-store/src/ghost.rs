//! Compact Time Attack (`计时赛`) ghost / shadow replay recording, delta-quantized zlib
//! compression (~12-18 KB for a 2-minute 20 Hz run), and 60/120+ FPS smooth playback.

use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use glam::{Quat, Vec3};

pub const GHOST_MAGIC: &[u8; 4] = b"KRGH";
pub const GHOST_VERSION_V1: u8 = 1;
pub const GHOST_VERSION: u8 = 2;
pub const GHOST_SAMPLE_INTERVAL_MS: u32 = 50; // 20 Hz keyframes

/// Bit flags stored per `GhostSample`.
pub const GHOST_FLAG_DRIFTING: u8 = 1 << 0;
pub const GHOST_FLAG_BOOSTING: u8 = 1 << 1;
pub const GHOST_FLAG_TRANSFORMED: u8 = 1 << 2;
pub const GHOST_FLAG_GROUNDED: u8 = 1 << 3;
pub const GHOST_FLAG_FINISHED: u8 = 1 << 4;

/// Single 20 Hz recorded kart keyframe.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GhostSample {
    pub t_ms: u32,
    pub pos: [f32; 3],
    pub quat: [f32; 4], // xyzw
    pub speed_kmh: f32,
    pub steer: f32, // [-1.0, 1.0]
    pub flags: u8,
    pub lap: u8,
    /// Normalized committed N2O accumulator (`0..=255` -> `0.0..=1.0`); `0` for legacy v1 ghosts.
    pub n2o_gauge: u8,
    /// Normalized unbanked red drift charge (`0..=255` -> `0.0..=1.0`); `0` for legacy v1 ghosts.
    pub n2o_pending: u8,
    /// Held N2O booster bottles (`0..=3`); `0` for legacy v1 ghosts.
    pub n2o_stock: u8,
}

/// Smoothly interpolated 3D ghost pose at any sub-millisecond race clock time.
#[derive(Debug, Clone, Copy)]
pub struct GhostPose {
    pub t_ms: u32,
    pub pos: Vec3,
    pub rot: Quat,
    pub speed_kmh: f32,
    pub steer: f32,
    pub drifting: bool,
    pub boosting: bool,
    pub transformed: bool,
    pub grounded: bool,
    pub finished: bool,
    pub lap: u8,
    pub n2o_gauge: f32,
    pub n2o_pending: f32,
    pub n2o_stock: u8,
}

/// Complete recorded ghost run for a track & speed class.
#[derive(Debug, Clone)]
pub struct GhostTrack {
    pub track_id: String,
    pub speed_type: u8,
    pub kart_id: i16,
    pub kart_folder: String,
    pub char_name: String,
    pub rider_name: String,
    pub finish_time_ms: u32,
    pub samples: Vec<GhostSample>,
}

impl GhostTrack {
    /// Delta-quantize and zlib-compress this ghost track into a compact binary blob.
    pub fn encode_compressed(&self) -> Result<Vec<u8>, String> {
        let mut raw = Vec::with_capacity(128 + self.samples.len() * 18);
        raw.extend_from_slice(GHOST_MAGIC);
        raw.push(GHOST_VERSION);
        raw.push(self.speed_type);
        raw.extend_from_slice(&self.kart_id.to_le_bytes());
        raw.extend_from_slice(&self.finish_time_ms.to_le_bytes());
        write_str(&mut raw, &self.track_id);
        write_str(&mut raw, &self.kart_folder);
        write_str(&mut raw, &self.char_name);
        write_str(&mut raw, &self.rider_name);
        raw.extend_from_slice(&(self.samples.len() as u32).to_le_bytes());

        let mut prev_t: u32 = 0;
        let mut prev_p = [0i32; 3];
        for s in &self.samples {
            let dt = s.t_ms.saturating_sub(prev_t).min(u16::MAX as u32) as u16;
            prev_t = s.t_ms;
            raw.extend_from_slice(&dt.to_le_bytes());

            // 1 mm quantization with delta coding compresses super tightly under zlib!
            for axis in 0..3 {
                let q = (s.pos[axis] * 1000.0).round() as i32;
                let dp = q.wrapping_sub(prev_p[axis]);
                prev_p[axis] = q;
                write_varint_i32(&mut raw, dp);
            }

            // Normalize quaternion & enforce positive w hemisphere for smooth interpolation.
            let mut q = Quat::from_xyzw(s.quat[0], s.quat[1], s.quat[2], s.quat[3]).normalize();
            if q.w < 0.0 {
                q = -q;
            }
            for c in [q.x, q.y, q.z] {
                let qi = (c.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                raw.extend_from_slice(&qi.to_le_bytes());
            }

            let spd = (s.speed_kmh.clamp(0.0, 650.0) * 10.0).round() as u16;
            raw.extend_from_slice(&spd.to_le_bytes());
            let steer_i = (s.steer.clamp(-1.0, 1.0) * 127.0).round() as i8;
            raw.push(steer_i as u8);
            raw.push(s.flags);
            raw.push(s.lap);
            raw.push(s.n2o_gauge);
            raw.push(s.n2o_pending);
            raw.push(s.n2o_stock.min(3));
        }

        let mut enc = ZlibEncoder::new(Vec::with_capacity(raw.len() / 2), Compression::default());
        enc.write_all(&raw)
            .map_err(|e| format!("ghost compress write: {e}"))?;
        enc.finish()
            .map_err(|e| format!("ghost compress finish: {e}"))
    }

    /// Decompress and decode a binary ghost blob produced by `encode_compressed`.
    pub fn decode_compressed(bytes: &[u8]) -> Result<Self, String> {
        if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 {
            return Err("ghost blob size out of range".into());
        }
        let mut dec = ZlibDecoder::new(bytes);
        let mut raw = Vec::new();
        dec.read_to_end(&mut raw)
            .map_err(|e| format!("ghost decompress: {e}"))?;

        let mut cur = 0usize;
        if raw.len() < 12 || &raw[0..4] != GHOST_MAGIC {
            return Err("invalid ghost magic".into());
        }
        cur += 4;
        let ver = read_u8(&raw, &mut cur)?;
        if ver != GHOST_VERSION_V1 && ver != GHOST_VERSION {
            return Err(format!("unsupported ghost version {ver}"));
        }
        let speed_type = read_u8(&raw, &mut cur)?;
        let kart_id = i16::from_le_bytes(read_arr(&raw, &mut cur)?);
        let finish_time_ms = u32::from_le_bytes(read_arr(&raw, &mut cur)?);
        let track_id = read_str(&raw, &mut cur)?;
        let kart_folder = read_str(&raw, &mut cur)?;
        let char_name = read_str(&raw, &mut cur)?;
        let rider_name = read_str(&raw, &mut cur)?;
        let count = u32::from_le_bytes(read_arr(&raw, &mut cur)?) as usize;
        if count > 240_000 {
            return Err("ghost sample count exceeds limit".into());
        }

        let mut samples = Vec::with_capacity(count);
        let mut prev_t: u32 = 0;
        let mut prev_p = [0i32; 3];
        for _ in 0..count {
            let dt = u16::from_le_bytes(read_arr(&raw, &mut cur)?) as u32;
            prev_t = prev_t.saturating_add(dt);

            let mut pos = [0.0f32; 3];
            for axis in 0..3 {
                let dp = read_varint_i32(&raw, &mut cur)?;
                prev_p[axis] = prev_p[axis].wrapping_add(dp);
                pos[axis] = prev_p[axis] as f32 * 0.001;
            }

            let qx = i16::from_le_bytes(read_arr(&raw, &mut cur)?) as f32 / 32767.0;
            let qy = i16::from_le_bytes(read_arr(&raw, &mut cur)?) as f32 / 32767.0;
            let qz = i16::from_le_bytes(read_arr(&raw, &mut cur)?) as f32 / 32767.0;
            let qw = (1.0 - (qx * qx + qy * qy + qz * qz)).max(0.0).sqrt();
            let q = Quat::from_xyzw(qx, qy, qz, qw).normalize();

            let spd = u16::from_le_bytes(read_arr(&raw, &mut cur)?) as f32 * 0.1;
            let steer = (read_u8(&raw, &mut cur)? as i8) as f32 / 127.0;
            let flags = read_u8(&raw, &mut cur)?;
            let lap = read_u8(&raw, &mut cur)?;
            let (n2o_gauge, n2o_pending, n2o_stock) = if ver >= GHOST_VERSION {
                (
                    read_u8(&raw, &mut cur)?,
                    read_u8(&raw, &mut cur)?,
                    read_u8(&raw, &mut cur)?.min(3),
                )
            } else {
                (0, 0, 0)
            };

            samples.push(GhostSample {
                t_ms: prev_t,
                pos,
                quat: [q.x, q.y, q.z, q.w],
                speed_kmh: spd,
                steer,
                flags,
                lap,
                n2o_gauge,
                n2o_pending,
                n2o_stock,
            });
        }

        Ok(Self {
            track_id,
            speed_type,
            kart_id,
            kart_folder,
            char_name,
            rider_name,
            finish_time_ms,
            samples,
        })
    }

    /// Interpolates the recorded ghost pose smoothly at race timestamp `t_ms`.
    pub fn sample_at(&self, t_ms: u32) -> Option<GhostPose> {
        if self.samples.is_empty() {
            return None;
        }
        if self.samples.len() == 1 || t_ms <= self.samples[0].t_ms {
            return Some(pose_from_sample(&self.samples[0], t_ms));
        }
        let last = self.samples.last().unwrap();
        if t_ms >= last.t_ms {
            return Some(pose_from_sample(last, t_ms));
        }
        let idx = self
            .samples
            .partition_point(|s| s.t_ms <= t_ms)
            .saturating_sub(1);
        let a = &self.samples[idx];
        let b = &self.samples[(idx + 1).min(self.samples.len() - 1)];
        let span = b.t_ms.saturating_sub(a.t_ms).max(1) as f32;
        let alpha = (t_ms.saturating_sub(a.t_ms) as f32 / span).clamp(0.0, 1.0);

        let pa = Vec3::from_array(a.pos);
        let pb = Vec3::from_array(b.pos);
        let qa = Quat::from_xyzw(a.quat[0], a.quat[1], a.quat[2], a.quat[3]).normalize();
        let qb = Quat::from_xyzw(b.quat[0], b.quat[1], b.quat[2], b.quat[3]).normalize();
        let pos = pa.lerp(pb, alpha);
        let rot = qa.slerp(qb, alpha);
        let flags = if alpha < 0.5 { a.flags } else { b.flags };
        let interp_bar = |va: u8, vb: u8| -> f32 {
            let fa = va as f32 / 255.0;
            let fb = vb as f32 / 255.0;
            if vb >= va {
                fa + (fb - fa) * alpha
            } else if alpha < 0.5 {
                fa
            } else {
                fb
            }
        };
        Some(GhostPose {
            t_ms,
            pos,
            rot,
            speed_kmh: a.speed_kmh + (b.speed_kmh - a.speed_kmh) * alpha,
            steer: a.steer + (b.steer - a.steer) * alpha,
            drifting: (flags & GHOST_FLAG_DRIFTING) != 0,
            boosting: (flags & GHOST_FLAG_BOOSTING) != 0,
            transformed: (flags & GHOST_FLAG_TRANSFORMED) != 0,
            grounded: (flags & GHOST_FLAG_GROUNDED) != 0,
            finished: (flags & GHOST_FLAG_FINISHED) != 0,
            lap: a.lap,
            n2o_gauge: interp_bar(a.n2o_gauge, b.n2o_gauge),
            n2o_pending: interp_bar(a.n2o_pending, b.n2o_pending),
            n2o_stock: if alpha < 0.5 { a.n2o_stock } else { b.n2o_stock },
        })
    }
}

fn pose_from_sample(s: &GhostSample, t_ms: u32) -> GhostPose {
    GhostPose {
        t_ms,
        pos: Vec3::from_array(s.pos),
        rot: Quat::from_xyzw(s.quat[0], s.quat[1], s.quat[2], s.quat[3]).normalize(),
        speed_kmh: s.speed_kmh,
        steer: s.steer,
        drifting: (s.flags & GHOST_FLAG_DRIFTING) != 0,
        boosting: (s.flags & GHOST_FLAG_BOOSTING) != 0,
        transformed: (s.flags & GHOST_FLAG_TRANSFORMED) != 0,
        grounded: (s.flags & GHOST_FLAG_GROUNDED) != 0,
        finished: (s.flags & GHOST_FLAG_FINISHED) != 0,
        lap: s.lap,
        n2o_gauge: s.n2o_gauge as f32 / 255.0,
        n2o_pending: s.n2o_pending as f32 / 255.0,
        n2o_stock: s.n2o_stock,
    }
}

fn write_str(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    let len = b.len().min(255) as u8;
    out.push(len);
    out.extend_from_slice(&b[..len as usize]);
}

fn read_str(buf: &[u8], cur: &mut usize) -> Result<String, String> {
    let len = read_u8(buf, cur)? as usize;
    if *cur + len > buf.len() {
        return Err("truncated ghost string".into());
    }
    let s = String::from_utf8_lossy(&buf[*cur..*cur + len]).into_owned();
    *cur += len;
    Ok(s)
}

fn read_u8(buf: &[u8], cur: &mut usize) -> Result<u8, String> {
    if *cur >= buf.len() {
        return Err("truncated ghost byte".into());
    }
    let b = buf[*cur];
    *cur += 1;
    Ok(b)
}

fn read_arr<const N: usize>(buf: &[u8], cur: &mut usize) -> Result<[u8; N], String> {
    if *cur + N > buf.len() {
        return Err("truncated ghost field".into());
    }
    let mut out = [0u8; N];
    out.copy_from_slice(&buf[*cur..*cur + N]);
    *cur += N;
    Ok(out)
}

fn write_varint_i32(out: &mut Vec<u8>, v: i32) {
    // ZigZag encoding so small negative & positive deltas fit in 1-2 bytes!
    let mut u = ((v << 1) ^ (v >> 31)) as u32;
    loop {
        let mut byte = (u & 0x7F) as u8;
        u >>= 7;
        if u != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if u == 0 {
            break;
        }
    }
}

fn read_varint_i32(buf: &[u8], cur: &mut usize) -> Result<i32, String> {
    let mut u: u32 = 0;
    let mut shift = 0u32;
    for _ in 0..5 {
        let b = read_u8(buf, cur)?;
        u |= ((b & 0x7F) as u32) << shift;
        if (b & 0x80) == 0 {
            return Ok(((u >> 1) as i32) ^ -((u & 1) as i32));
        }
        shift += 7;
    }
    Err("malformed ghost varint".into())
}
