//! Low-level `.rho` archive cryptography, hashing, and PRNG primitives.
//!
//! Verified against `kartrider_unpacked.exe`:
//! - PRNG tables (`0x009df850..0x009e0850`): `prng_tables_4k.bin`
//! - `RhoPrng`: `FUN_00860790` / `FUN_008607d0`
//! - `decrypt_stream`: `FUN_008659c0`
//! - `decrypt_xor64`: `FUN_00865380` / `FUN_008653d0`
//! - `adler32_raw`: `FUN_00842d00`
//! - `name_hash`: `FUN_00423ab0`

const PRNG_TABLES_RAW: &[u8; 4096] = include_bytes!("../prng_tables_4k.bin");

const fn build_prng_tables() -> [[u32; 256]; 4] {
    let mut tables = [[0u32; 256]; 4];
    let mut t = 0;
    while t < 4 {
        let mut i = 0;
        while i < 256 {
            let off = t * 1024 + i * 4;
            tables[t][i] = u32::from_le_bytes([
                PRNG_TABLES_RAW[off],
                PRNG_TABLES_RAW[off + 1],
                PRNG_TABLES_RAW[off + 2],
                PRNG_TABLES_RAW[off + 3],
            ]);
            i += 1;
        }
        t += 1;
    }
    tables
}

static PRNG_TABLES: [[u32; 256]; 4] = build_prng_tables();

/// Stateful 32-bit lookup-table PRNG (`FUN_00860790` / `FUN_008607d0`).
#[derive(Debug, Clone, Copy)]
pub struct RhoPrng {
    state: u32,
}

impl RhoPrng {
    pub fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let u = self.state;
        self.state = u.wrapping_add(1);
        PRNG_TABLES[0][(u & 0xff) as usize]
            ^ PRNG_TABLES[1][((u >> 8) & 0xff) as usize]
            ^ PRNG_TABLES[2][((u >> 16) & 0xff) as usize]
            ^ PRNG_TABLES[3][(u >> 24) as usize]
    }
}

/// Stream cipher used for `.rho` headers and block descriptors (`FUN_008659c0`).
pub fn decrypt_stream(src: &[u8], seed: u32) -> Vec<u8> {
    if seed == 0 {
        return src.to_vec();
    }
    let mut prng = RhoPrng::new(seed);
    let mut out = vec![0u8; src.len()];
    let mut acc: u32 = 0;
    let aligned_len = src.len() & !3;

    let mut i = 0;
    while i < aligned_len {
        let enc = u32::from_le_bytes(src[i..i + 4].try_into().unwrap());
        let plain = enc ^ acc ^ prng.next_u32();
        out[i..i + 4].copy_from_slice(&plain.to_le_bytes());
        acc = acc.wrapping_add(plain);
        i += 4;
    }

    let tail_key = prng.next_u32().to_le_bytes();
    let acc_bytes = acc.to_le_bytes();
    let rem = src.len() - aligned_len;
    for j in 0..rem {
        out[aligned_len + j] = src[aligned_len + j] ^ acc_bytes[j] ^ tail_key[j];
    }

    out
}

/// Repeating 64-byte XOR cipher used for `.rho` blocks with flag bit `4` (`FUN_00865380` / `FUN_008653d0`).
pub fn decrypt_xor64(src: &[u8], key: u32) -> Vec<u8> {
    let mut pad = [0u8; 64];
    let mut cur = key ^ 0x8473_fbc1;
    for i in 0..16 {
        pad[i * 4..i * 4 + 4].copy_from_slice(&cur.to_le_bytes());
        cur = cur.wrapping_sub(0x7b8c_043f);
    }

    let mut out = Vec::with_capacity(src.len());
    for (i, &b) in src.iter().enumerate() {
        out.push(b ^ pad[i & 63]);
    }
    out
}

/// Exact clone of `FUN_00842d00(init, data)`: Adler-32 over raw bytes, typically called with `init = 0`.
pub fn adler32_raw(init: u32, data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut s1 = init & 0xffff;
    let mut s2 = init >> 16;

    for chunk in data.chunks(5552) {
        for &b in chunk {
            s1 += b as u32;
            s2 += s1;
        }
        s1 %= MOD;
        s2 %= MOD;
    }

    (s2 << 16) | s1
}

/// Header checksum helper from `FUN_008734c0`: maps `0` -> `1`.
#[inline]
pub fn adler32_header(data: &[u8]) -> u32 {
    match adler32_raw(0, data) {
        0 => 1,
        v => v,
    }
}

/// File / stem hash (`FUN_00423ab0`): empty -> `0`, else UTF-16LE `adler32_raw(0, ...)` with `0 -> 1`, `0xffffffff -> 2`.
pub fn name_hash(s: &str) -> u32 {
    if s.is_empty() {
        return 0;
    }
    let mut utf16le = Vec::with_capacity(s.len() * 2);
    for u in s.encode_utf16() {
        utf16le.extend_from_slice(&u.to_le_bytes());
    }
    match adler32_raw(0, &utf16le) {
        0 => 1,
        0xffff_ffff => 2,
        v => v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adler_and_name_hash_match_binary() {
        assert_eq!(name_hash(""), 0);
        // Verified against character_bazzi.rho/costume/model/badBear_high.png
        assert_eq!(name_hash("badBear_high"), 0x3ac8_04a0);
        assert_eq!(name_hash("baseball_high"), 0x4896_0535);
    }

    #[test]
    fn xor64_round_trip() {
        let msg = b"hello world! this is a longer buffer crossing 64 bytes of xor pad data!!";
        let enc = decrypt_xor64(msg, 0x1234_5678);
        let dec = decrypt_xor64(&enc, 0x1234_5678);
        assert_eq!(dec, msg);
    }
}
