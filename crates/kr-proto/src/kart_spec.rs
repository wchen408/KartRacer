//! Exact `Launcher.exe` kart specifications (`0x41a640`, 1001 records x 132 bytes),
//! `SpeedType` modifiers (`0x414d60`), and `RiderSchool` tuning (`0x41a5a0`).

use crate::packet::OutPacket;

pub const KART_SPEC_STRIDE: usize = 0x84;
pub const KART_SPEC_COUNT: usize = 1001;
pub const KART_SPECS_RAW: &[u8; KART_SPEC_COUNT * KART_SPEC_STRIDE] =
    include_bytes!("../kart_specs_1001.bin");

pub const RIDER_SCHOOL_FLOATS: [f32; 29] = [
    100.0, 3.0, 0.6990001, 2250.0, 1815.0, 2070.0, 1415.0, 10.0, 24.05, 5.0, 5.0, 0.2, 0.2, 0.2,
    2750.0, 0.225, 0.07, 0.01, 4300.0, 3000.0, 4500.0, 4000.0, 1.4955, 1.494, 1000.0, 1000.0,
    2250.0, 2250.0, 0.0,
];

#[derive(Debug, Clone, Copy)]
pub struct SpeedTypeDelta {
    pub f800: f32, // offset +0x10
    pub f804: f32, // offset +0x14
    pub f808: f32, // offset +0x18
    pub f80c: f32, // offset +0x1c
    pub f810: f32, // offset +0x20
    pub f814: f32, // offset +0x28
    pub f818: f32, // offset +0x40
    pub f81c: f32, // offset +0x44
    pub f820: f32, // offset +0x50
    pub f824: f32, // offset +0x60
    pub f828: f32, // offset +0x64
    pub f82c: f32, // offset +0x70
    pub f830: f32, // offset +0x74
}

impl SpeedTypeDelta {
    /// Matches `FUN_00414d60`: returns `None` if `speed_type > 5`.
    pub fn for_speed_type(speed_type: u8) -> Option<Self> {
        let bits: [u32; 13] = match speed_type {
            // rookie speed (0, 1)
            0 | 1 => [
                0xbc23d70a, 0xc3160000, 0xc3610000, 0xc3870000, 0xc3570000, 0xbe800000, 0xc2c80000,
                0x3ca3d70a, 0x442f0000, 0x3b9374bc, 0x3bc49ba6, 0x43e10000, 0x43e10000,
            ],
            // L3 speed (2) or PRO speed (5) — notice identical float bit table in FUN_00414d60!
            2 | 5 => [
                0x3d50e560, 0x443b8000, 0x43e10000, 0x44070000, 0x43a28000, 0x3f400000, 0x44898000,
                0x3ca3d70a, 0x44d48000, 0x3b9374bc, 0x3bc49ba6, 0x44a8c000, 0x44a8c000,
            ],
            // L2 speed (3, 4)
            3 | 4 => [
                0xbbe56042, 0x43af0000, 0x43bb8000, 0x43a50000, 0x43430000, 0x3f11eb85, 0x44480000,
                0x3ca3d70a, 0x44480000, 0x3b9374bc, 0x3bc49ba6, 0x43c80000, 0x43c80000,
            ],
            _ => return None,
        };
        Some(Self {
            f800: f32::from_bits(bits[0]),
            f804: f32::from_bits(bits[1]),
            f808: f32::from_bits(bits[2]),
            f80c: f32::from_bits(bits[3]),
            f810: f32::from_bits(bits[4]),
            f814: f32::from_bits(bits[5]),
            f818: f32::from_bits(bits[6]),
            f81c: f32::from_bits(bits[7]),
            f820: f32::from_bits(bits[8]),
            f824: f32::from_bits(bits[9]),
            f828: f32::from_bits(bits[10]),
            f82c: f32::from_bits(bits[11]),
            f830: f32::from_bits(bits[12]),
        })
    }
}

#[inline]
fn read_le_f32(rec: &[u8], off: usize) -> f32 {
    f32::from_bits(read_le_u32(rec, off))
}

#[inline]
fn read_le_u32(rec: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(rec[off..off + 4].try_into().unwrap())
}

/// Serializes kart spec record matching `FUN_004154b0(mode, rec)` bit-for-bit.
pub fn write_kart_spec_record(pkt: &mut OutPacket, mode: u8, speed_type: u8, kart_id: i16) -> bool {
    let Some(delta) = SpeedTypeDelta::for_speed_type(speed_type) else {
        return false;
    };
    if kart_id < 0 || (kart_id as usize) >= KART_SPEC_COUNT {
        return false;
    }
    let base = kart_id as usize * KART_SPEC_STRIDE;
    let rec = &KART_SPECS_RAW[base..base + KART_SPEC_STRIDE];

    if mode == 0 {
        pkt.write_enc_u32(rec[0] as u32);
        pkt.write_enc_u8(rec[3]);
        pkt.write_enc_u32(0);
        pkt.write_enc_u8(rec[4]);
    } else {
        pkt.write_enc_u8(rec[0]);
        pkt.write_enc_u8(rec[1]);
        pkt.write_enc_u8(rec[2]);
        pkt.write_enc_u8(rec[3]);
        pkt.write_enc_u8(rec[4]);
    }

    pkt.write_enc_u32(read_le_u32(rec, 0x08));
    pkt.write_enc_u32(read_le_u32(rec, 0x0c));
    pkt.write_enc_f32(delta.f800 + read_le_f32(rec, 0x10));
    pkt.write_enc_f32(delta.f804 + read_le_f32(rec, 0x14));
    pkt.write_enc_f32(delta.f808 + read_le_f32(rec, 0x18));
    pkt.write_enc_f32(delta.f80c + read_le_f32(rec, 0x1c));
    pkt.write_enc_f32(delta.f810 + read_le_f32(rec, 0x20));
    pkt.write_enc_u32(read_le_u32(rec, 0x24));
    pkt.write_enc_f32(delta.f814 + read_le_f32(rec, 0x28));
    pkt.write_enc_u32(read_le_u32(rec, 0x2c));
    pkt.write_enc_u32(read_le_u32(rec, 0x30));
    pkt.write_enc_u32(read_le_u32(rec, 0x34));
    pkt.write_enc_u32(read_le_u32(rec, 0x38));
    pkt.write_enc_u32(read_le_u32(rec, 0x3c));
    pkt.write_enc_f32(delta.f818 + read_le_f32(rec, 0x40));
    pkt.write_enc_f32(delta.f81c + read_le_f32(rec, 0x44));
    pkt.write_enc_u32(read_le_u32(rec, 0x48));
    pkt.write_enc_u32(read_le_u32(rec, 0x4c));
    pkt.write_enc_f32(delta.f820 + read_le_f32(rec, 0x50));
    pkt.write_enc_u32(read_le_u32(rec, 0x54));
    pkt.write_enc_u32(read_le_u32(rec, 0x58));
    if mode == 0 {
        pkt.write_enc_f32(delta.f828 + read_le_f32(rec, 0x64));
    } else {
        pkt.write_enc_u32(read_le_u32(rec, 0x5c));
    }
    pkt.write_enc_f32(delta.f824 + read_le_f32(rec, 0x60));
    pkt.write_enc_f32(delta.f828 + read_le_f32(rec, 0x64));
    pkt.write_enc_u32(read_le_u32(rec, 0x68));
    pkt.write_enc_u32(read_le_u32(rec, 0x6c));
    pkt.write_enc_f32(delta.f82c + read_le_f32(rec, 0x70));
    pkt.write_enc_f32(delta.f830 + read_le_f32(rec, 0x74));
    pkt.write_enc_u32(read_le_u32(rec, 0x78));
    pkt.write_enc_u8(rec[0x7c]);
    pkt.write_enc_u32(read_le_u32(rec, 0x80));
    pkt.write_u8(0);
    true
}
