//! Binary packet reader/writer primitives matching `Launcher.exe`:
//! - `0x412c20..0x412d20`: `InPacket`
//! - `0x4137c0..0x414140`: `OutPacket`

use crate::crypto::{packet_opcode, sbox_encode};

#[derive(Debug, Clone)]
pub struct InPacket<'a> {
    data: &'a [u8],
    cursor: usize,
    pub overflow: bool,
}

impl<'a> InPacket<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            cursor: 0,
            overflow: false,
        }
    }

    pub fn read_u8(&mut self) -> u8 {
        if self.overflow || self.cursor + 1 > self.data.len() {
            self.overflow = true;
            return 0;
        }
        let v = self.data[self.cursor];
        self.cursor += 1;
        v
    }

    pub fn read_i16(&mut self) -> i16 {
        self.read_u16() as i16
    }

    pub fn read_u16(&mut self) -> u16 {
        if self.overflow || self.cursor + 2 > self.data.len() {
            self.overflow = true;
            return 0;
        }
        let v = u16::from_le_bytes(self.data[self.cursor..self.cursor + 2].try_into().unwrap());
        self.cursor += 2;
        v
    }

    pub fn read_u32(&mut self) -> u32 {
        if self.overflow || self.cursor + 4 > self.data.len() {
            self.overflow = true;
            return 0;
        }
        let v = u32::from_le_bytes(self.data[self.cursor..self.cursor + 4].try_into().unwrap());
        self.cursor += 4;
        v
    }

    /// Matches `FUN_00412d20`: reads `u32` UTF-16 character count, then reads `char_count * 2` bytes.
    /// Truncates into max `max_chars - 1` wide chars if bounded.
    pub fn read_utf16(&mut self, max_chars: usize) -> String {
        if self.overflow || self.cursor + 4 > self.data.len() {
            self.overflow = true;
            return String::new();
        }
        let char_count_u32 = self.read_u32();
        let remaining_bytes = self.data.len() - self.cursor;
        if (char_count_u32 as i32) < 0 || remaining_bytes < (char_count_u32 as usize) * 2 {
            self.overflow = true;
            return String::new();
        }
        let mut units = Vec::with_capacity(char_count_u32 as usize);
        for i in 0..char_count_u32 as usize {
            let u = self.read_u16();
            if i + 1 < max_chars {
                units.push(u);
            }
        }
        String::from_utf16_lossy(&units)
    }

    pub fn remaining(&self) -> &[u8] {
        &self.data[self.cursor..]
    }
}

#[derive(Debug, Clone)]
pub struct OutPacket {
    pub buf: Vec<u8>,
}

impl OutPacket {
    /// Matches `FUN_00413ca0`: initializes buffer and writes the 32-bit Adler32 packet opcode.
    pub fn with_name(name: &str) -> Self {
        let mut pkt = Self {
            buf: Vec::with_capacity(64),
        };
        pkt.write_u32(packet_opcode(name));
        pkt
    }

    pub fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn write_i16(&mut self, v: i16) {
        self.write_u16(v as u16);
    }

    pub fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_zeros(&mut self, count: usize) {
        self.buf.resize(self.buf.len() + count, 0);
    }

    /// Matches `FUN_00413f60`: writes `u32` UTF-16 code unit count followed by raw UTF-16LE units (no trailing NUL).
    pub fn write_utf16(&mut self, s: &str) {
        let units: Vec<u16> = s.encode_utf16().collect();
        self.write_u32(units.len() as u32);
        for u in units {
            self.write_u16(u);
        }
    }

    /// Matches `FUN_00413a30`: parses ASCII hex pairs (skipping spaces/non-hex) and appends raw bytes.
    pub fn write_hex(&mut self, hex_str: &str) {
        let mut hi: Option<u8> = None;
        for b in hex_str.bytes() {
            let nibble = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => continue,
            };
            if let Some(h) = hi.take() {
                self.buf.push((h << 4) | nibble);
            } else {
                hi = Some(nibble);
            }
        }
    }

    /// Matches `FUN_00413880`: encodes 1 byte through S-box `0x43aa80`.
    pub fn write_enc_u8(&mut self, v: u8) {
        let mut out = [0u8; 1];
        sbox_encode(&[v], &mut out);
        self.buf.push(out[0]);
    }

    /// Matches `FUN_004137c0` / `FUN_00413860` / `FUN_00413870`: encodes 4 little-endian bytes through S-box `0x43aa80`.
    pub fn write_enc_u32(&mut self, v: u32) {
        let src = v.to_le_bytes();
        let mut out = [0u8; 4];
        sbox_encode(&src, &mut out);
        self.buf.extend_from_slice(&out);
    }

    pub fn write_enc_f32(&mut self, v: f32) {
        self.write_enc_u32(v.to_bits());
    }

    /// Matches `FUN_00413920`: writes IPv4 as 4 big-endian octets (host-order `u32 >> 24..0`) and port as `u16` little-endian.
    pub fn write_ipv4_port(&mut self, ip: [u8; 4], port: u16) {
        self.buf.extend_from_slice(&ip);
        self.write_u16(port);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_out_packet_roundtrip() {
        let mut out = OutPacket::with_name("TestPkt");
        out.write_u8(0xab);
        out.write_i16(-2);
        out.write_u32(0xdeadbeef);
        out.write_utf16("跑跑永生o丶");
        out.write_hex("4F 9E 00 00");
        let mut inp = InPacket::new(&out.buf);
        assert_eq!(inp.read_u32(), packet_opcode("TestPkt"));
        assert_eq!(inp.read_u8(), 0xab);
        assert_eq!(inp.read_i16(), -2);
        assert_eq!(inp.read_u32(), 0xdeadbeef);
        assert_eq!(inp.read_utf16(0x40), "跑跑永生o丶");
        assert_eq!(inp.read_u32(), 0x00009e4f);
        assert!(!inp.overflow);
        assert!(inp.remaining().is_empty());
    }
}
