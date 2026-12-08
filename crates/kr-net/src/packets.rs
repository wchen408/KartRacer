//! Binary UDP wire codecs matching `kartrider_unpacked.exe`:
//! - `GameKartPacket` (`0x8228f0` encode / `0x8225b0` decode) & `GameKartHalfPacket` (`0x8263b0`)
//! - `GameControlPacket` (`0x4d8500` encode / `0x4d8320` decode)
//! - `PqUdpTimeSync` (`0x8f3d40`) / `PrUdpTimeSync` (`0x8f3e20`)
//! - `PqGameReportMyBadUdp` / `PrGameReportMyBadUdp`

use glam::{Quat, Vec3};
use kr_physics::GoPlayKart;
use kr_proto::crypto::packet_opcode;
use kr_proto::packet::{InPacket, OutPacket};

pub fn opcode_game_kart() -> u32 {
    packet_opcode("GameKartPacket")
}

pub fn opcode_game_kart_half() -> u32 {
    packet_opcode("GameKartHalfPacket")
}

pub fn opcode_game_control() -> u32 {
    packet_opcode("GameControlPacket")
}

pub fn opcode_game_kart_bump() -> u32 {
    packet_opcode("GameKartBumpPacket")
}

pub fn opcode_pq_time_sync() -> u32 {
    packet_opcode("PqUdpTimeSync")
}

pub fn opcode_pr_time_sync() -> u32 {
    packet_opcode("PrUdpTimeSync")
}

pub fn opcode_pq_time_sync_us() -> u32 {
    packet_opcode("PqUdpTimeSyncUs")
}

pub fn opcode_pr_time_sync_us() -> u32 {
    packet_opcode("PrUdpTimeSyncUs")
}

pub fn opcode_pq_bad_udp() -> u32 {
    packet_opcode("PqGameReportMyBadUdp")
}

pub fn opcode_pr_bad_udp() -> u32 {
    packet_opcode("PrGameReportMyBadUdp")
}

fn write_f32(out: &mut OutPacket, v: f32) {
    out.write_u32(v.to_bits());
}

fn read_f32(inp: &mut InPacket<'_>) -> f32 {
    f32::from_bits(inp.read_u32())
}

fn write_vec3(out: &mut OutPacket, v: Vec3) {
    write_f32(out, v.x);
    write_f32(out, v.y);
    write_f32(out, v.z);
}

fn read_vec3(inp: &mut InPacket<'_>) -> Vec3 {
    Vec3::new(read_f32(inp), read_f32(inp), read_f32(inp))
}

fn write_quat(out: &mut OutPacket, q: Quat) {
    write_f32(out, q.x);
    write_f32(out, q.y);
    write_f32(out, q.z);
    write_f32(out, q.w);
}

fn read_quat(inp: &mut InPacket<'_>) -> Quat {
    let x = read_f32(inp);
    let y = read_f32(inp);
    let z = read_f32(inp);
    let w = read_f32(inp);
    Quat::from_xyzw(x, y, z, w)
}

/// Kart kinematics & progress snapshot (`0x8228f0` / `0x8225b0`, `0x837e9e`).
#[derive(Debug, Clone, PartialEq)]
pub struct GameKartPacket {
    /// True when sent via `GameKartHalfPacket` (`0x8263b0`, identical layout, half send cadence).
    pub is_half: bool,
    /// Sender simulation clock in ms (`+0x10`).
    pub sim_time_ms: u32,
    /// Packed state bitfields (`+0x14..+0x16`):
    /// - `flags[0] & 1`: drifting
    /// - `(flags[0] >> 1) & 1`: brake/reverse
    /// - `(flags[0] >> 2) & 1`: `has_aux_a` (`+0x74`)
    /// - `(flags[0] >> 3) & 1`: `has_aux_b` (`+0x78`)
    /// - `(flags[0] >> 4) & 1`: boosting
    /// - `(flags[0] >> 5) & 7`: effect attachment mode -> if `!= 0`, encodes `aux_quat` (`+0x34`)
    /// - `flags[1] & 0x0f`: active item/effect id
    /// - `(flags[1] >> 4) & 3`: mode/team bits
    /// - `flags[2] & 0x1f`: wheel contact mask / surface bits
    pub flags: [u8; 3],
    pub pos: Vec3,              // +0x18
    pub quat: Quat,             // +0x24
    pub aux_quat: Option<Quat>, // +0x34 when (flags[0] >> 5) != 0
    pub vel: Vec3,              // +0x44
    pub ang_vel: Vec3,          // +0x50
    pub forward_vec: Vec3,      // +0x5c
    pub wheel_vec: Vec3,        // +0x68
    pub aux_a: f32,             // +0x74 when (flags[0] >> 2) & 1 != 0
    pub aux_b: f32,             // +0x78 when (flags[0] >> 3) & 1 != 0
    pub ext_flags: u16,         // +0x7c (`0x488fe0` / `0x489c00`)
    /// `GoCourse` progression snapshot (`0x7779f0` -> `+0x80..+0x8c`).
    pub course_state: [u32; 4],
}

impl Default for GameKartPacket {
    fn default() -> Self {
        Self {
            is_half: false,
            sim_time_ms: 0,
            flags: [0; 3],
            pos: Vec3::ZERO,
            quat: Quat::IDENTITY,
            aux_quat: None,
            vel: Vec3::ZERO,
            ang_vel: Vec3::ZERO,
            forward_vec: Vec3::Y,
            wheel_vec: Vec3::ZERO,
            aux_a: 0.0,
            aux_b: 0.0,
            ext_flags: 0,
            course_state: [0; 4],
        }
    }
}

impl GameKartPacket {
    pub fn is_drifting(&self) -> bool {
        (self.flags[0] & 1) != 0
    }

    pub fn is_boosting(&self) -> bool {
        ((self.flags[0] >> 4) & 1) != 0
    }

    /// Pack live `GoPlayKart` physics + `GoCourse` progress into wire `GameKartPacket`.
    pub fn from_go_play_kart(
        kart: &GoPlayKart,
        sim_time_ms: u32,
        lap: u32,
        section: u32,
        total_progress: f32,
        is_half: bool,
    ) -> Self {
        let mut f0 = 0u8;
        if kart.is_drifting {
            f0 |= 1 << 0;
        }
        if kart.brake_hold_s > 0.01 {
            f0 |= 1 << 1;
        }
        if !is_half && kart.drift_gauge > 0.0 {
            f0 |= 1 << 2;
        }
        if kart.boost_timer_ms > 0 {
            if !is_half {
                f0 |= 1 << 3;
            }
            f0 |= 1 << 4;
        }
        let mut contacts = 0u8;
        for (i, &c) in kart.wheel_contact.iter().enumerate() {
            if c {
                contacts |= 1 << i;
            }
        }
        Self {
            is_half,
            sim_time_ms,
            flags: [f0, kart.boost_kind as u8 & 0x0f, contacts & 0x1f],
            pos: kart.pos,
            quat: kart.quat,
            aux_quat: None,
            vel: kart.vel,
            ang_vel: kart.ang_vel,
            forward_vec: kart.forward,
            wheel_vec: Vec3::new(kart.steer_angle, kart.v_fwd, kart.v_right),
            aux_a: if is_half { 0.0 } else { kart.drift_gauge },
            aux_b: if is_half { 0.0 } else { kart.boost_timer_ms as f32 },
            ext_flags: kart.n2o_stock as u16,
            course_state: [lap, section, total_progress.to_bits(), 0],
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let name = if self.is_half {
            "GameKartHalfPacket"
        } else {
            "GameKartPacket"
        };
        let mut out = OutPacket::with_name(name);
        out.write_u32(self.sim_time_ms);

        let mut f = self.flags;
        if self.aux_quat.is_some() {
            if (f[0] >> 5) == 0 {
                f[0] |= 1 << 5;
            }
        } else {
            f[0] &= 0x1f;
        }
        if self.aux_a != 0.0 {
            f[0] |= 1 << 2;
        }
        if self.aux_b != 0.0 {
            f[0] |= 1 << 3;
        }
        out.write_u8(f[0]);
        out.write_u8(f[1]);
        out.write_u8(f[2]);

        write_vec3(&mut out, self.pos);
        write_quat(&mut out, self.quat);
        if (f[0] >> 5) != 0 {
            write_quat(&mut out, self.aux_quat.unwrap_or(Quat::IDENTITY));
        }
        write_vec3(&mut out, self.vel);
        write_vec3(&mut out, self.ang_vel);
        write_vec3(&mut out, self.forward_vec);
        write_vec3(&mut out, self.wheel_vec);
        if ((f[0] >> 2) & 1) != 0 {
            write_f32(&mut out, self.aux_a);
        }
        if ((f[0] >> 3) & 1) != 0 {
            write_f32(&mut out, self.aux_b);
        }
        out.write_u16(self.ext_flags);
        for &w in &self.course_state {
            out.write_u32(w);
        }
        out.buf
    }

    pub fn decode_body(inp: &mut InPacket<'_>, is_half: bool) -> Option<Self> {
        let sim_time_ms = inp.read_u32();
        let flags = [inp.read_u8(), inp.read_u8(), inp.read_u8()];
        let pos = read_vec3(inp);
        let quat = read_quat(inp);
        let aux_quat = if (flags[0] >> 5) != 0 {
            Some(read_quat(inp))
        } else {
            None
        };
        let vel = read_vec3(inp);
        let ang_vel = read_vec3(inp);
        let forward_vec = read_vec3(inp);
        let wheel_vec = read_vec3(inp);
        let aux_a = if ((flags[0] >> 2) & 1) != 0 {
            read_f32(inp)
        } else {
            0.0
        };
        let aux_b = if ((flags[0] >> 3) & 1) != 0 {
            read_f32(inp)
        } else {
            0.0
        };
        let ext_flags = inp.read_u16();
        let course_state = [
            inp.read_u32(),
            inp.read_u32(),
            inp.read_u32(),
            inp.read_u32(),
        ];
        if inp.overflow {
            return None;
        }
        Some(Self {
            is_half,
            sim_time_ms,
            flags,
            pos,
            quat,
            aux_quat,
            vel,
            ang_vel,
            forward_vec,
            wheel_vec,
            aux_a,
            aux_b,
            ext_flags,
            course_state,
        })
    }
}

/// Reliable-over-UDP item / lap / finish control notification (`0x4d8500` / `0x4d8320`, `0x4d8cb0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameControlPacket {
    pub timestamp_ms: u32,
    pub src_dest: Option<(u32, u32)>,
    pub kind: u32,
    pub sub_id: u32,
    pub param: u32,
    pub extra_u16: Option<u16>,
    pub payload_head: u32,
    pub payload_a: [u8; 40],
    pub payload_b: [u8; 10],
}

impl Default for GameControlPacket {
    fn default() -> Self {
        Self {
            timestamp_ms: 0,
            src_dest: None,
            kind: 0,
            sub_id: 0,
            param: 0,
            extra_u16: None,
            payload_head: 0,
            payload_a: [0; 40],
            payload_b: [0; 10],
        }
    }
}

impl GameControlPacket {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = OutPacket::with_name("GameControlPacket");
        out.write_u32(self.timestamp_ms);
        if let Some((a, b)) = self.src_dest {
            out.write_u8(1);
            out.write_u32(a);
            out.write_u32(b);
        } else {
            out.write_u8(0);
        }
        out.write_u32(self.kind);
        out.write_u32(self.sub_id);
        out.write_u32(self.param);
        if let Some(ex) = self.extra_u16 {
            out.write_u8(1);
            out.write_u16(ex);
        } else {
            out.write_u8(0);
        }
        out.write_u32(self.payload_head);
        out.buf.extend_from_slice(&self.payload_a);
        out.buf.extend_from_slice(&self.payload_b);
        out.buf
    }

    pub fn decode_body(inp: &mut InPacket<'_>) -> Option<Self> {
        let timestamp_ms = inp.read_u32();
        let has_sd = inp.read_u8() != 0;
        let src_dest = if has_sd {
            Some((inp.read_u32(), inp.read_u32()))
        } else {
            None
        };
        let kind = inp.read_u32();
        let sub_id = inp.read_u32();
        let param = inp.read_u32();
        let has_ex = inp.read_u8() != 0;
        let extra_u16 = if has_ex { Some(inp.read_u16()) } else { None };
        let payload_head = inp.read_u32();
        let mut payload_a = [0u8; 40];
        for b in &mut payload_a {
            *b = inp.read_u8();
        }
        let mut payload_b = [0u8; 10];
        for b in &mut payload_b {
            *b = inp.read_u8();
        }
        if inp.overflow {
            return None;
        }
        Some(Self {
            timestamp_ms,
            src_dest,
            kind,
            sub_id,
            param,
            extra_u16,
            payload_head,
            payload_a,
            payload_b,
        })
    }
}

/// Magic `GameControlPacket::kind` tag (`"ITEM"`) for multiplayer Item Mode synchronization.
pub const ITEM_CONTROL_KIND: u32 = 0x4954_454D;

/// Typed multiplayer Item Mode control event packed inside `GameControlPacket`
/// (`NetPacket::Control`), relayed directly over the existing room WebSocket binary channel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ItemControlMsg {
    /// Local peer broke world `ToItemCube` index `cube_idx`.
    CubeBroken {
        cube_idx: u16,
        respawn_delay_ms: u16,
    },
    /// Local peer activated an item (`item_idx` = canonical `.bml` item idx `0..=13`).
    ItemCast {
        item_idx: u8,
        target_slot: Option<u8>,
        pos: [f32; 3],
        fwd: [f32; 3],
    },
    /// Local peer mashed `←/→` to shorten/escape a water bubble trap.
    TrappedBreakout {
        remaining_ms: u16,
    },
}

impl ItemControlMsg {
    pub fn to_packet(self, timestamp_ms: u32, caster_slot: u8) -> GameControlPacket {
        let mut pkt = GameControlPacket {
            timestamp_ms,
            src_dest: Some((caster_slot as u32, 0xFF)),
            kind: ITEM_CONTROL_KIND,
            ..Default::default()
        };
        match self {
            Self::CubeBroken {
                cube_idx,
                respawn_delay_ms,
            } => {
                pkt.sub_id = 1;
                pkt.param = cube_idx as u32;
                pkt.extra_u16 = Some(respawn_delay_ms);
            }
            Self::ItemCast {
                item_idx,
                target_slot,
                pos,
                fwd,
            } => {
                pkt.sub_id = 2;
                pkt.param = item_idx as u32;
                pkt.src_dest = Some((caster_slot as u32, target_slot.unwrap_or(0xFF) as u32));
                pkt.payload_head = 1;
                let vals = [pos[0], pos[1], pos[2], fwd[0], fwd[1], fwd[2]];
                for (i, v) in vals.iter().enumerate() {
                    let b = v.to_le_bytes();
                    pkt.payload_a[i * 4..i * 4 + 4].copy_from_slice(&b);
                }
            }
            Self::TrappedBreakout { remaining_ms } => {
                pkt.sub_id = 3;
                pkt.param = remaining_ms as u32;
            }
        }
        pkt
    }

    pub fn from_packet(pkt: &GameControlPacket) -> Option<Self> {
        if pkt.kind != ITEM_CONTROL_KIND {
            return None;
        }
        match pkt.sub_id {
            1 => {
                let cube_idx = u16::try_from(pkt.param).ok()?;
                let respawn_delay_ms = pkt.extra_u16.unwrap_or(3000);
                Some(Self::CubeBroken {
                    cube_idx,
                    respawn_delay_ms,
                })
            }
            2 => {
                let item_idx = u8::try_from(pkt.param).ok()?;
                let target_slot = pkt
                    .src_dest
                    .and_then(|(_, dst)| u8::try_from(dst).ok())
                    .filter(|&s| s != 0xFF);
                let mut vals = [0.0f32; 6];
                for (i, dst) in vals.iter_mut().enumerate() {
                    let mut b = [0u8; 4];
                    b.copy_from_slice(&pkt.payload_a[i * 4..i * 4 + 4]);
                    let v = f32::from_le_bytes(b);
                    if !v.is_finite() {
                        return None;
                    }
                    *dst = v;
                }
                Some(Self::ItemCast {
                    item_idx,
                    target_slot,
                    pos: [vals[0], vals[1], vals[2]],
                    fwd: [vals[3], vals[4], vals[5]],
                })
            }
            3 => Some(Self::TrappedBreakout {
                remaining_ms: pkt.param.min(u16::MAX as u32) as u16,
            }),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UdpTimeSyncReq {
    pub client_send_ms: u32,
}

impl UdpTimeSyncReq {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = OutPacket::with_name("PqUdpTimeSync");
        out.write_u32(self.client_send_ms);
        out.buf
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UdpTimeSyncResp {
    pub client_send_ms: u32,
    pub server_time_ms: u32,
}

impl UdpTimeSyncResp {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = OutPacket::with_name("PrUdpTimeSync");
        out.write_u32(self.client_send_ms);
        out.write_u32(self.server_time_ms);
        out.buf
    }
}

/// Sub-millisecond (1 us = 0.001 ms) clock sync probe used by the WebSocket/UDP load barrier
/// and countdown discipline so all clients share an identical microsecond server epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UdpTimeSyncUsReq {
    pub client_send_us: u64,
}

impl UdpTimeSyncUsReq {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = OutPacket::with_name("PqUdpTimeSyncUs");
        out.write_u32((self.client_send_us & 0xffff_ffff) as u32);
        out.write_u32((self.client_send_us >> 32) as u32);
        out.buf
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UdpTimeSyncUsResp {
    pub client_send_us: u64,
    pub server_time_us: u64,
}

impl UdpTimeSyncUsResp {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = OutPacket::with_name("PrUdpTimeSyncUs");
        out.write_u32((self.client_send_us & 0xffff_ffff) as u32);
        out.write_u32((self.client_send_us >> 32) as u32);
        out.write_u32((self.server_time_us & 0xffff_ffff) as u32);
        out.write_u32((self.server_time_us >> 32) as u32);
        out.buf
    }
}

/// Symmetric PvP kart-vs-kart elastic bounce impulse relay (`FUN_0067cd00` reaction impulse).
/// Sent by the client that detected an OBB collision so the impacted peer rebounds identically
/// even when RTT causes the sender's next `GameKartPacket` to arrive post-bounce.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GameKartBumpPacket {
    pub target_slot: u8,
    pub sim_time_ms: u32,
    pub dv: Vec3,
    pub d_omega: Vec3,
    pub impact_speed: f32,
}

impl GameKartBumpPacket {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = OutPacket::with_name("GameKartBumpPacket");
        out.write_u8(self.target_slot);
        out.write_u32(self.sim_time_ms);
        write_vec3(&mut out, self.dv);
        write_vec3(&mut out, self.d_omega);
        write_f32(&mut out, self.impact_speed);
        out.buf
    }

    pub fn decode_body(inp: &mut InPacket<'_>) -> Option<Self> {
        let target_slot = inp.read_u8();
        let sim_time_ms = inp.read_u32();
        let dv = read_vec3(inp);
        let d_omega = read_vec3(inp);
        let impact_speed = read_f32(inp);
        if inp.overflow || !dv.is_finite() || !d_omega.is_finite() || !impact_speed.is_finite() {
            return None;
        }
        Some(Self {
            target_slot,
            sim_time_ms,
            dv,
            d_omega,
            impact_speed,
        })
    }
}

/// Lightweight metadata peeked from raw `GameKartPacket` / `GameKartHalfPacket` datagrams
/// on the server relay hot path without decoding or heap allocation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KartRelayInfo {
    pub pos: Vec3,
    pub is_full: bool,
    pub flags0: u8,
    pub lap: u32,
    pub finished: bool,
}

/// Zero-allocation header/tail inspection for raw `GameKartPacket` / `GameKartHalfPacket` payloads.
///
/// Returns `None` for non-kart packets (`GameKartBumpPacket`, `GameControlPacket`, time sync, etc.)
/// or malformed/truncated frames so discrete gameplay events always bypass relay throttling.
pub fn peek_kart_relay_info(bytes: &[u8]) -> Option<KartRelayInfo> {
    // Wire layout (minimum 105 bytes):
    // [0..4] opcode, [4..8] sim_time_ms, [8..11] flags[0..3], [11..23] pos (3 x LE f32),
    // ..., [len-16..len] course_state ([lap, section, progress_bits, finish_word]).
    if bytes.len() < 105 {
        return None;
    }
    static OP_FULL: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    static OP_HALF: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let op_full = *OP_FULL.get_or_init(opcode_game_kart);
    let op_half = *OP_HALF.get_or_init(opcode_game_kart_half);

    let opcode = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
    let is_full = if opcode == op_full {
        true
    } else if opcode == op_half {
        false
    } else {
        return None;
    };

    let flags0 = bytes[8];
    let x = f32::from_le_bytes(bytes[11..15].try_into().ok()?);
    let y = f32::from_le_bytes(bytes[15..19].try_into().ok()?);
    let z = f32::from_le_bytes(bytes[19..23].try_into().ok()?);
    let pos = Vec3::new(x, y, z);
    if !pos.is_finite() {
        return None;
    }
    let len = bytes.len();
    let lap = u32::from_le_bytes(bytes[len - 16..len - 12].try_into().ok()?);
    let finish_word = u32::from_le_bytes(bytes[len - 4..len].try_into().ok()?);
    let finished = (finish_word & 0x8000_0000) != 0;
    Some(KartRelayInfo {
        pos,
        is_full,
        flags0,
        lap,
        finished,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum NetPacket {
    Kart(GameKartPacket),
    KartBump(GameKartBumpPacket),
    Control(GameControlPacket),
    TimeSyncReq(UdpTimeSyncReq),
    TimeSyncResp(UdpTimeSyncResp),
    TimeSyncUsReq(UdpTimeSyncUsReq),
    TimeSyncUsResp(UdpTimeSyncUsResp),
    BadUdp { is_reply: bool, peer_slot: u32, metric: u32 },
}

impl NetPacket {
    pub fn decode_datagram(bytes: &[u8]) -> Option<Self> {
        let mut inp = InPacket::new(bytes);
        let opcode = inp.read_u32();
        if inp.overflow {
            return None;
        }
        if opcode == opcode_game_kart() {
            GameKartPacket::decode_body(&mut inp, false).map(NetPacket::Kart)
        } else if opcode == opcode_game_kart_half() {
            GameKartPacket::decode_body(&mut inp, true).map(NetPacket::Kart)
        } else if opcode == opcode_game_kart_bump() {
            GameKartBumpPacket::decode_body(&mut inp).map(NetPacket::KartBump)
        } else if opcode == opcode_game_control() {
            GameControlPacket::decode_body(&mut inp).map(NetPacket::Control)
        } else if opcode == opcode_pq_time_sync() {
            let client_send_ms = inp.read_u32();
            (!inp.overflow).then_some(NetPacket::TimeSyncReq(UdpTimeSyncReq { client_send_ms }))
        } else if opcode == opcode_pr_time_sync() {
            let client_send_ms = inp.read_u32();
            let server_time_ms = inp.read_u32();
            (!inp.overflow).then_some(NetPacket::TimeSyncResp(UdpTimeSyncResp {
                client_send_ms,
                server_time_ms,
            }))
        } else if opcode == opcode_pq_time_sync_us() {
            let lo = inp.read_u32() as u64;
            let hi = inp.read_u32() as u64;
            let client_send_us = lo | (hi << 32);
            (!inp.overflow)
                .then_some(NetPacket::TimeSyncUsReq(UdpTimeSyncUsReq { client_send_us }))
        } else if opcode == opcode_pr_time_sync_us() {
            let c_lo = inp.read_u32() as u64;
            let c_hi = inp.read_u32() as u64;
            let s_lo = inp.read_u32() as u64;
            let s_hi = inp.read_u32() as u64;
            let client_send_us = c_lo | (c_hi << 32);
            let server_time_us = s_lo | (s_hi << 32);
            (!inp.overflow).then_some(NetPacket::TimeSyncUsResp(UdpTimeSyncUsResp {
                client_send_us,
                server_time_us,
            }))
        } else if opcode == opcode_pq_bad_udp() || opcode == opcode_pr_bad_udp() {
            let peer_slot = inp.read_u32();
            let metric = inp.read_u32();
            (!inp.overflow).then_some(NetPacket::BadUdp {
                is_reply: opcode == opcode_pr_bad_udp(),
                peer_slot,
                metric,
            })
        } else {
            None
        }
    }
}
