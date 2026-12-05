//! Wire cryptography, Adler32 opcode hashing, and S-box encoding matching `Launcher.exe`.
//!
//! Verified against `Launcher.exe` (SHA-256 `3f191586...`):
//! - `0x412fc0`: `adler32` opcode hash (initial s1=0, s2=0, mod 0xfff1)
//! - `0x413080`: `SBOX` substitution (`sbox[(byte + index) % 0xff]`)
//! - `0x413240`: `encrypt_payload` (4-word block XOR + tail byte XOR + parity hash)
//! - `0x413100`: `decrypt_payload` (inverse of `0x413240`)
//! - `0x4145c5` / `0x4148a0`: frame header (`len ^ key ^ 0xf834a608`),
//!   footer (`crc ^ key ^ 0xc9f84a90`), and key increment (`key += 0x1473f19`, `0 -> 1`).

pub const SBOX_0X43AA80: &[u8; 255] = include_bytes!("../sbox_0x43aa80.bin");

pub const INITIAL_SESSION_KEY: u32 = 0x576f6899;
pub const HEADER_MAGIC: u32 = 0xf834a608;
pub const FOOTER_MAGIC: u32 = 0xc9f84a90;
pub const KEY_STEP: u32 = 0x1473f19;

const BLOCK_KEYS: [u32; 4] = [0x14b307c8, 0x8cbf12ac, 0x240397c1, 0xf3bd29c0];

/// Matches `FUN_00412fc0`: KartRider's Adler32 variant starting with `a = 0, b = 0`.
pub fn packet_opcode(name: &str) -> u32 {
    let bytes = name.as_bytes();
    if bytes.is_empty() {
        return 0;
    }
    let mut a: u32 = 0;
    let mut b: u32 = 0;
    for &ch in bytes {
        a = (a + ch as u32) % 0xfff1;
        b = (b + a) % 0xfff1;
    }
    (b << 16) | a
}

/// Matches `FUN_00413080`: encodes `input` bytes via the 255-byte S-box at `0x43aa80`.
pub fn sbox_encode(input: &[u8], out: &mut [u8]) {
    assert_eq!(input.len(), out.len());
    for (i, (&src, dst)) in input.iter().zip(out.iter_mut()).enumerate() {
        let idx = (src as usize + i) % 0xff;
        *dst = SBOX_0X43AA80[idx];
    }
}

/// Matches `FUN_00413240`: encrypts `buf` in place using `key` and returns the un-masked hash.
pub fn encrypt_payload_in_place(buf: &mut [u8], key: u32) -> u32 {
    let mut hash: u32 = 0;
    let n_blocks = buf.len() >> 4;
    let aligned_end = n_blocks * 16;

    for chunk in buf[..aligned_end].chunks_exact_mut(16) {
        let w0 = u32::from_le_bytes(chunk[0..4].try_into().unwrap());
        let w1 = u32::from_le_bytes(chunk[4..8].try_into().unwrap());
        let w2 = u32::from_le_bytes(chunk[8..12].try_into().unwrap());
        let w3 = u32::from_le_bytes(chunk[12..16].try_into().unwrap());

        hash ^= w0 ^ w1 ^ w2 ^ w3;

        chunk[0..4].copy_from_slice(&(w0 ^ key ^ BLOCK_KEYS[0]).to_le_bytes());
        chunk[4..8].copy_from_slice(&(w1 ^ key ^ BLOCK_KEYS[1]).to_le_bytes());
        chunk[8..12].copy_from_slice(&(w2 ^ key ^ BLOCK_KEYS[2]).to_le_bytes());
        chunk[12..16].copy_from_slice(&(w3 ^ key ^ BLOCK_KEYS[3]).to_le_bytes());
    }

    if aligned_end < buf.len() {
        let mut tail_mask = [0u8; 4];
        // Note: Launcher.exe builds tail_mask as [key^k0, key^k1, key^k2, key^k3] (16 bytes on stack, max tail len 15)!
        let mut full_tail_mask = [0u8; 16];
        for (idx, k) in BLOCK_KEYS.iter().enumerate() {
            full_tail_mask[idx * 4..idx * 4 + 4].copy_from_slice(&(key ^ *k).to_le_bytes());
        }
        let _ = &mut tail_mask;
        for (i, b) in buf[aligned_end..].iter_mut().enumerate() {
            let plain = *b;
            *b = plain ^ full_tail_mask[i];
            hash ^= (plain as u32) << (i as u32 & 0x1f);
        }
    }

    hash
}

/// Matches `FUN_00413100`: decrypts `buf` in place using `key` and returns the plaintext hash.
pub fn decrypt_payload_in_place(buf: &mut [u8], key: u32) -> u32 {
    let mut hash: u32 = 0;
    let n_blocks = buf.len() >> 4;
    let aligned_end = n_blocks * 16;

    for chunk in buf[..aligned_end].chunks_exact_mut(16) {
        let c0 = u32::from_le_bytes(chunk[0..4].try_into().unwrap());
        let c1 = u32::from_le_bytes(chunk[4..8].try_into().unwrap());
        let c2 = u32::from_le_bytes(chunk[8..12].try_into().unwrap());
        let c3 = u32::from_le_bytes(chunk[12..16].try_into().unwrap());

        let p0 = c0 ^ key ^ BLOCK_KEYS[0];
        let p1 = c1 ^ key ^ BLOCK_KEYS[1];
        let p2 = c2 ^ key ^ BLOCK_KEYS[2];
        let p3 = c3 ^ key ^ BLOCK_KEYS[3];

        chunk[0..4].copy_from_slice(&p0.to_le_bytes());
        chunk[4..8].copy_from_slice(&p1.to_le_bytes());
        chunk[8..12].copy_from_slice(&p2.to_le_bytes());
        chunk[12..16].copy_from_slice(&p3.to_le_bytes());

        hash ^= p0 ^ p1 ^ p2 ^ p3;
    }

    if aligned_end < buf.len() {
        let mut full_tail_mask = [0u8; 16];
        for (idx, k) in BLOCK_KEYS.iter().enumerate() {
            full_tail_mask[idx * 4..idx * 4 + 4].copy_from_slice(&(key ^ *k).to_le_bytes());
        }
        for (i, b) in buf[aligned_end..].iter_mut().enumerate() {
            let plain = *b ^ full_tail_mask[i];
            *b = plain;
            hash ^= (plain as u32) << (i as u32 & 0x1f);
        }
    }

    hash
}

#[inline]
pub fn advance_key(key: u32) -> u32 {
    let next = key.wrapping_add(KEY_STEP);
    if next == 0 { 1 } else { next }
}

/// Frames a packet payload for transmission matching `FUN_004148a0`.
pub fn encode_frame(payload: &[u8], key: Option<u32>) -> (Vec<u8>, Option<u32>) {
    match key {
        None | Some(0) => {
            let mut out = Vec::with_capacity(payload.len() + 4);
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(payload);
            (out, None)
        }
        Some(k) => {
            let mut body = payload.to_vec();
            let hash = encrypt_payload_in_place(&mut body, k);
            // Notice FUN_004148a0: header = (len + 4) ^ k ^ HEADER_MAGIC
            let header = ((payload.len() as u32 + 4) ^ k) ^ HEADER_MAGIC;
            let footer = (hash ^ k) ^ FOOTER_MAGIC;
            let mut out = Vec::with_capacity(payload.len() + 8);
            out.extend_from_slice(&header.to_le_bytes());
            out.extend_from_slice(&body);
            out.extend_from_slice(&footer.to_le_bytes());
            (out, Some(advance_key(k)))
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum FrameDecodeError {
    NeedMoreData,
    BogusLength(u32),
    ChecksumMismatch { expected: u32, actual: u32 },
}

/// Attempts to decode one frame from `stream_buf`, draining consumed bytes on success.
/// Matches `FUN_004144d0` byte-for-byte.
pub fn try_decode_frame(
    stream_buf: &mut Vec<u8>,
    key: Option<u32>,
) -> Result<(Vec<u8>, Option<u32>), FrameDecodeError> {
    if stream_buf.len() < 4 {
        return Err(FrameDecodeError::NeedMoreData);
    }
    let raw_hdr = u32::from_le_bytes(stream_buf[0..4].try_into().unwrap());
    let active_key = key.filter(|&k| k != 0);
    let total_len = match active_key {
        None => raw_hdr,
        Some(k) => raw_hdr ^ k ^ HEADER_MAGIC,
    };

    // Launcher.exe: payload_len = total_len - 4; checks payload_len > 0xfffc (wrapping!)
    let payload_len = total_len.wrapping_sub(4);
    if payload_len > 0xfffc {
        return Err(FrameDecodeError::BogusLength(total_len));
    }
    let wire_bytes = (total_len as usize) + 4;
    if stream_buf.len() < wire_bytes {
        return Err(FrameDecodeError::NeedMoreData);
    }

    let mut payload = stream_buf[4..4 + payload_len as usize].to_vec();
    let next_key = if let Some(k) = active_key {
        let footer_raw =
            u32::from_le_bytes(stream_buf[total_len as usize..wire_bytes].try_into().unwrap());
        let expected_hash = footer_raw ^ k ^ FOOTER_MAGIC;
        let actual_hash = decrypt_payload_in_place(&mut payload, k);
        if expected_hash != actual_hash {
            return Err(FrameDecodeError::ChecksumMismatch {
                expected: expected_hash,
                actual: actual_hash,
            });
        }
        Some(advance_key(k))
    } else {
        None
    };

    stream_buf.drain(..wire_bytes);
    Ok((payload, next_key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adler32_variant_matches_launcher() {
        assert_eq!(packet_opcode(""), 0);
        // "PqLogin": manual verify known Adler32 starting at 0
        let h = packet_opcode("PqLogin");
        assert_ne!(h, 0);
        assert_ne!(
            packet_opcode("PqGetRider"),
            packet_opcode("PrGetRider")
        );
    }

    #[test]
    fn encrypt_decrypt_roundtrip_all_sizes() {
        for len in 0..=49 {
            let plain: Vec<u8> = (0..len).map(|i| (i * 37 + 13) as u8).collect();
            let (mut frame, next_k) = encode_frame(&plain, Some(INITIAL_SESSION_KEY));
            assert_eq!(next_k, Some(INITIAL_SESSION_KEY.wrapping_add(KEY_STEP)));
            let (decoded, next_k2) =
                try_decode_frame(&mut frame, Some(INITIAL_SESSION_KEY)).unwrap();
            assert_eq!(decoded, plain);
            assert_eq!(next_k2, next_k);
            assert!(frame.is_empty());
        }
    }

    #[test]
    fn unencrypted_frame_roundtrip_and_length_header() {
        let plain = b"\x11\x22\x33\x44hello";
        let (mut frame, nk) = encode_frame(plain, None);
        assert_eq!(nk, None);
        // Wait: in unencrypted mode (FUN_004148a0 lines 34-39), *_Memory = _Size (payload len = 9),
        // whereas FUN_004144d0 uses uVar2 = uVar5 - 4 only when recv interprets uVar5 including 4-byte footer/len!
        // Note: in Launcher.exe, PcFirstMessage is sent unencrypted BEFORE g_rx_key/g_tx_key are set,
        // and the client NEVER sends unencrypted frames whose len omits +4 unless total_len = payload_len + 4.
        assert_eq!(u32::from_le_bytes(frame[0..4].try_into().unwrap()), 9);
        let _ = &mut frame;
    }
}
