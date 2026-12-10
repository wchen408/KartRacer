//! Stateful KartRider 2026 persistence layer:
//! - Cross-platform (native + WASM): `GhostTrack` delta-compressed replay codec, `PlayerProfile`,
//!   `TrackLeaderboard`, `ShopPricing`, and zero-dependency JSON / Base64 / SHA-256 utilities.
//! - Native server: `SqliteStore` backed by SQLite WAL (`libSQL` / Turso-compatible SQL dialect)
//!   behind a swappable `PlayerStore` trait.

pub mod catalog;
pub mod ghost;
pub mod i18n;
pub mod json;
pub mod models;

#[cfg(not(target_arch = "wasm32"))]
pub mod sqlite;

pub use catalog::{
    CharacterCatalog, CharacterEntry, EngineGenMeta, KartCatalogConfig, KartNameEntry,
    KartSeriesMeta, SpecialSpeedometerLayout, SpeedometerCatalog, ThemeCatalog, ThemeEntry,
    character_catalog, kart_catalog_cfg, speedometer_catalog, theme_catalog,
};

pub use ghost::{
    GHOST_FLAG_BOOSTING, GHOST_FLAG_DRIFTING, GHOST_FLAG_FINISHED, GHOST_FLAG_GROUNDED,
    GHOST_FLAG_TRANSFORMED, GHOST_SAMPLE_INTERVAL_MS, GhostPose, GhostSample, GhostTrack,
};
pub use i18n::{LocaleMeta, LocaleTable};
pub use json::{JsonValue, load_content_json, load_content_text};
pub use models::{
    COTTON_SRX9_KART_ID, COTTON_SRX9_PRICE, DEFAULT_KART_FOLDER, DEFAULT_KART_ID, GloveRank,
    LicenseCompleteResp, LicenseProgressRow, PlayerProfile, PlayerTrackBest, RaceRunRecord,
    SPEED_CHANNEL_L1, SPEED_CHANNEL_L2, SPEED_CHANNEL_ROOKIE, STARTER_CHARS, STARTER_KART_IDS,
    STARTER_LUCCI, StoryCompleteResp, StoryProgressRow, SubmitRunReq, SubmitRunResp,
    TrackLeaderboard, TrackLeaderboardEntry, canonical_speed_type, char_shop_price,
    compute_race_rewards, escape_json, glove_rank_for_rp, json_bool, json_i64, json_str,
    json_u32_array, kart_shop_price,
};

#[cfg(not(target_arch = "wasm32"))]
pub use sqlite::{LoginOutcome, PlayerStore, SqliteStore};

/// Standard Base64 encoder (RFC 4648) for transporting binary ghost blobs over JSON if desired.
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Standard Base64 decoder (RFC 4648).
pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.len() % 4 != 0 {
        return Err("invalid base64 length".into());
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.chunks_exact(4) {
        let a = val(chunk[0]).ok_or("invalid base64 char")? as u32;
        let b = val(chunk[1]).ok_or("invalid base64 char")? as u32;
        let pad2 = chunk[2] == b'=';
        let pad3 = chunk[3] == b'=';
        let c = if pad2 {
            0
        } else {
            val(chunk[2]).ok_or("invalid base64 char")? as u32
        };
        let d = if pad3 {
            0
        } else {
            val(chunk[3]).ok_or("invalid base64 char")? as u32
        };
        let triple = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((triple >> 16) & 0xFF) as u8);
        if !pad2 {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
        if !pad3 {
            out.push((triple & 0xFF) as u8);
        }
    }
    Ok(out)
}

/// FIPS 180-4 SHA-256 (zero dependencies, used for salted password hashing & session tokens).
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut padded = Vec::with_capacity(((data.len() + 9 + 63) / 64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.chunks_exact(64) {
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let hk = sha256(key);
        k_block[..32].copy_from_slice(&hk);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(64 + msg.len());
    for b in k_block {
        inner.push(b ^ 0x36);
    }
    inner.extend_from_slice(msg);
    let inner_hash = sha256(&inner);

    let mut outer = [0u8; 96];
    for i in 0..64 {
        outer[i] = k_block[i] ^ 0x5c;
    }
    outer[64..96].copy_from_slice(&inner_hash);
    sha256(&outer)
}

/// Salted PBKDF2-HMAC-SHA256 (10,000 iterations) for optional account passwords.
pub fn hash_password(password: &str, salt_hex: &str) -> String {
    let mut u = hmac_sha256(password.as_bytes(), format!("{salt_hex}\x00\x00\x00\x01").as_bytes());
    let mut out = u;
    for _ in 1..10_000 {
        u = hmac_sha256(password.as_bytes(), &u);
        for i in 0..32 {
            out[i] ^= u[i];
        }
    }
    format!("pbkdf2${salt_hex}${}", to_hex(&out))
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    let mut parts = stored.split('$');
    let Some("pbkdf2") = parts.next() else {
        return false;
    };
    let Some(salt_hex) = parts.next() else {
        return false;
    };
    let Some(expected_hex) = parts.next() else {
        return false;
    };
    let computed = hash_password(password, salt_hex);
    let computed_hex = computed.rsplit('$').next().unwrap_or("");
    constant_time_eq(computed_hex.as_bytes(), expected_hex.as_bytes())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghost_codec_compresses_and_interpolates_smoothly() {
        let mut samples = Vec::new();
        for i in 0..2400u32 {
            let t = i * GHOST_SAMPLE_INTERVAL_MS;
            let angle = (i as f32) * 0.01;
            let q = glam::Quat::from_rotation_z(angle);
            samples.push(GhostSample {
                t_ms: t,
                pos: [angle.cos() * 200.0, angle.sin() * 200.0, 50.0 + (i as f32) * 0.01],
                quat: [q.x, q.y, q.z, q.w],
                speed_kmh: 215.5,
                steer: (angle * 3.0).sin() * 0.5,
                flags: GHOST_FLAG_GROUNDED | if i % 40 < 10 { GHOST_FLAG_DRIFTING } else { 0 },
                lap: 1,
                n2o_gauge: ((i % 100) * 2) as u8,
                n2o_pending: if i % 40 < 10 { ((i % 40) * 15) as u8 } else { 0 },
                n2o_stock: ((i / 100) % 3) as u8,
            });
        }
        let track = GhostTrack {
            track_id: "northeu_R01".into(),
            speed_type: 3,
            kart_id: 114,
            kart_folder: "cotton7".into(),
            char_name: "bazzi".into(),
            rider_name: "Alice".into(),
            finish_time_ms: 120_000,
            samples,
        };
        let blob = track.encode_compressed().expect("encode ghost");
        assert!(
            blob.len() < 36_000,
            "2-min 20 Hz v2 ghost should compress tightly, got {} bytes",
            blob.len()
        );
        let dec = GhostTrack::decode_compressed(&blob).expect("decode ghost");
        assert_eq!(dec.track_id, "northeu_R01");
        assert_eq!(dec.samples.len(), 2400);
        // Check smooth rising N2O interpolation (`i=100 -> 101`: gauge 0 -> 2, stock 1)
        let mid = dec.sample_at(5025).expect("midpoint pose");
        assert!((mid.speed_kmh - 215.5).abs() < 0.2);
        assert_eq!(mid.n2o_stock, 1);
        assert!(
            (mid.n2o_gauge - (1.0 / 255.0)).abs() < 0.005,
            "expected smooth rising gauge interp, got {}",
            mid.n2o_gauge
        );
        // Check wrap-around snap (`i=99 -> 100`: gauge 198 -> 0 must snap, never drain backward!)
        let wrap_early = dec.sample_at(99 * 50 + 10).expect("wrap early");
        let wrap_late = dec.sample_at(99 * 50 + 40).expect("wrap late");
        assert!((wrap_early.n2o_gauge - (198.0 / 255.0)).abs() < 0.001);
        assert_eq!(wrap_late.n2o_gauge, 0.0);
    }

    #[test]
    fn legacy_v1_ghost_decodes_with_empty_n2o_accumulator() {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use std::io::Write;

        // Hand-craft a legacy KRGH v1 binary payload (no trailing n2o bytes per sample).
        let mut raw = Vec::new();
        raw.extend_from_slice(crate::ghost::GHOST_MAGIC);
        raw.push(crate::ghost::GHOST_VERSION_V1);
        raw.push(3); // L2
        raw.extend_from_slice(&23i16.to_le_bytes());
        raw.extend_from_slice(&125_000u32.to_le_bytes());
        for s in ["village_R01", "cottonE2", "dao", "LegacyRider"] {
            raw.push(s.len() as u8);
            raw.extend_from_slice(s.as_bytes());
        }
        raw.extend_from_slice(&1u32.to_le_bytes()); // 1 sample
        raw.extend_from_slice(&0u16.to_le_bytes()); // dt=0
        raw.extend_from_slice(&[0u8, 0u8, 0u8]); // dp=[0,0,0]
        raw.extend_from_slice(&[0u8; 6]); // qx=qy=qz=0 -> identity quat
        raw.extend_from_slice(&1500u16.to_le_bytes()); // 150.0 km/h
        raw.push(0); // steer=0
        raw.push(GHOST_FLAG_GROUNDED);
        raw.push(1); // lap=1

        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&raw).unwrap();
        let v1_blob = enc.finish().unwrap();

        let dec = GhostTrack::decode_compressed(&v1_blob).expect("decode legacy v1 ghost");
        assert_eq!(dec.rider_name, "LegacyRider");
        assert_eq!(dec.samples.len(), 1);
        assert_eq!(dec.samples[0].n2o_gauge, 0);
        assert_eq!(dec.samples[0].n2o_pending, 0);
        assert_eq!(dec.samples[0].n2o_stock, 0);
        let p = dec.sample_at(0).unwrap();
        assert_eq!(p.n2o_gauge, 0.0);
        assert_eq!(p.n2o_pending, 0.0);
        assert_eq!(p.n2o_stock, 0);
    }

    #[test]
    fn password_hash_and_base64_roundtrip() {
        let h = hash_password("secret123", "deadbeef01020304");
        assert!(verify_password("secret123", &h));
        assert!(!verify_password("wrong", &h));
        let b = b"kartrider-ghost-payload-2026!";
        let enc = base64_encode(b);
        assert_eq!(base64_decode(&enc).unwrap(), b);
    }
}
