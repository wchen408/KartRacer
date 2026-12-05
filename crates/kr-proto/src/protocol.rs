//! All 54 request packet handlers + `PcFirstMessage` matching `Launcher.exe` (`0x4119f0` & `0x411ae0`).

use crate::crypto::packet_opcode;
use crate::kart_spec::{RIDER_SCHOOL_FLOATS, write_kart_spec_record};
use crate::packet::{InPacket, OutPacket};

#[derive(Debug, Clone)]
pub struct ItemGrantRange {
    pub item_type: u16,
    pub start_id: i32,
    pub end_id_exclusive: i32,
}

#[derive(Debug, Clone)]
pub struct RiderState {
    pub username: String,
    pub user_no: u32,
    pub nickname: String,
    pub lucci: u32,
    pub rp: u32,
    pub koin: u32,
    pub emblem1: u16,
    pub emblem2: u16,
    /// 15 equipped IDs matching table `0x41a440`:
    /// 0:Character, 1:Paint, 2:Kart, 3:Plate, 4:Goggle, 5:Balloon, 6:HeadBand,
    /// 7:HandGearL, 8:Uniform, 9:Pet, 10:FlyingPet, 11:Aura, 12:SkidMark, 13:RidColor, 14:BonusCard
    pub equipped: [i16; 15],
    pub my_room: i16,
    pub use_room_pwd: u8,
    pub use_item_pwd: u8,
    pub room_pwd: String,
    pub item_pwd: String,
    pub my_room_kart1: i16,
    pub my_room_kart2: i16,
    pub server_ip: [u8; 4],
    pub server_port: u16,
    pub enter_room_flag: u8,
    pub scenario_id: u32,
    pub school_param: u8,
    pub req_type: u8,
    pub speed_type: u8,
    pub kart_id: i16,
    pub track_hash: u32,
    pub ta_flag: u8,
    pub item_ranges: Vec<ItemGrantRange>,
}

impl Default for RiderState {
    fn default() -> Self {
        let mut equipped = [0i16; 15];
        equipped[0] = 3; // Set_Character
        equipped[1] = 1; // Set_Paint
        equipped[2] = 114; // Set_Kart
        Self {
            username: "speed7075".to_string(),
            user_no: 0x0b03fd9f,
            nickname: "跑跑永生o丶".to_string(),
            lucci: 1_000_000,
            rp: 0,
            koin: 0,
            emblem1: 0,
            emblem2: 0,
            equipped,
            my_room: 0,
            use_room_pwd: 0,
            use_item_pwd: 0,
            room_pwd: String::new(),
            item_pwd: String::new(),
            my_room_kart1: 0,
            my_room_kart2: 0,
            server_ip: [127, 0, 0, 1],
            server_port: 39312,
            enter_room_flag: 0,
            scenario_id: 0,
            school_param: 0,
            req_type: 0,
            speed_type: 0,
            kart_id: 0,
            track_hash: 0,
            ta_flag: 0,
            item_ranges: Vec::new(),
        }
    }
}

pub const EQUIP_NAMES: [&str; 15] = [
    "Set_Character",
    "Set_Paint",
    "Set_Kart",
    "Set_Plate",
    "Set_Goggle",
    "Set_Balloon",
    "Set_HeadBand",
    "Set_HandGearL",
    "Set_Uniform",
    "Set_Pet",
    "Set_FlyingPet",
    "Set_Aura",
    "Set_SkidMark",
    "Set_RidColor",
    "Set_BonusCard",
];

pub const REQUEST_NAMES: [&str; 54] = [
    "PqGetRecommandChatServerInfo",
    "LoRqAddRacingTimePacket",
    "SpRqRenameRidPacket",
    "PqGetRider",
    "LoRqGetRiderItemPacket",
    "LoRqSetRiderItemOnPacket",
    "PqGetRiderInfo",
    "PqSetPlaytimeEventTick",
    "LoRqEventTempRewardPacket",
    "ChReRqEnterMyRoomPacket",
    "ChRqEnterRandomMyRoomPacket",
    "ChRqEnterMyRoomPacket",
    "RmFirstRequestPacket",
    "RmNotiMyRoomInfoPacket",
    "ChRqSecedeMyRoomPacket",
    "PqStartScenario",
    "PqCompleteScenarioSingle",
    "PqKartSpec",
    "LoRqGetTrackRankPacket",
    "PqStartTimeAttack",
    "SpRqLotteryPacket",
    "PqGetRiderTaskContext",
    "SpRqGetGiftCountPacket",
    "PqRsbPacket",
    "PqStartRiderSchool",
    "LoRqUpdateRsbPacket",
    "PqRequestExtradata",
    "ChRequestChDynamicRequestPacket",
    "ChRequestChStaticRequestPacket",
    "PqDynamicCommand",
    "PqPubCommandPacket",
    "SpRqRemainCashPacket",
    "SpRqRemainTcCashPacket",
    "SpReqBuyItemPacket",
    "PqGetCurrentRid",
    "PqGetMyCouponList",
    "SpRqGetGiftListIncomingPacket",
    "SpRqGetGiftListReceivedPacket",
    "RmOwnerClearCareerListPacket",
    "PqCareerCompleteCheckPacket",
    "PqCareerRegisterPacket",
    "RmRequestEmblemsPacket",
    "RmRqUpdateMainEmblemPacket",
    "SpRqQueryCoupon",
    "PqShopCashPage",
    "SpReqEnterShopPacket",
    "SpReqLeaveShopPacket",
    "SpRqLucconBalance",
    "PqChannelSwitch",
    "PqChannelMovein",
    "ChGetRoomListRequestPacket",
    "PqCheckPassword",
    "PqServerTime",
    "PqLogin",
];

#[derive(Debug, Default)]
pub struct DispatchResult {
    pub replies: Vec<OutPacket>,
    pub disconnect: bool,
    pub save_equipped: bool,
    pub save_my_room: bool,
}

/// Builds the unencrypted initial handshake `PcFirstMessage` matching `FUN_004119f0`.
pub fn build_first_message() -> OutPacket {
    let mut pkt = OutPacket::with_name("PcFirstMessage");
    pkt.write_u16(0x0bba);
    pkt.write_u16(1);
    pkt.write_u16(0x0368);
    pkt.write_utf16("http://www.popkart.com/patch/");
    pkt.write_u32(0xd650111e);
    pkt.write_u32(0x813f7987);
    pkt.write_u8(0x2f);
    pkt.write_utf16("+B1K8NAOvJd3cXFieRWTkRNj2rlv2qVmALSUdXFpNl0=");
    pkt.write_hex("00 00 00 00 00 00 00 00 0F 00 00 00 00 00 00 00 00 2E 31 2E 31 37 2E 36 00 00 00 00 00 00 00");
    pkt.write_utf16("TwKtPFLx+3AuKg5PFa021r3hKyFDK2sFBzQJJCI26wA=");
    pkt
}

pub fn build_pr_get_rider(state: &RiderState) -> OutPacket {
    let mut pkt = OutPacket::with_name("PrGetRider");
    pkt.write_u8(1);
    pkt.write_utf16(&state.nickname);
    pkt.write_i16(0);
    pkt.write_i16(0);
    pkt.write_u8(4);
    for _ in 0..6 {
        pkt.write_i16(0);
    }
    pkt.write_u16(state.emblem1);
    pkt.write_u16(state.emblem2);
    pkt.write_i16(0);
    pkt.write_i16(state.equipped[0]); // Set_Character
    pkt.write_i16(state.equipped[1]); // Set_Paint
    pkt.write_i16(state.equipped[2]); // Set_Kart
    pkt.write_i16(state.equipped[3]); // Set_Plate
    pkt.write_i16(state.equipped[4]); // Set_Goggle
    pkt.write_i16(state.equipped[5]); // Set_Balloon
    pkt.write_i16(0);
    pkt.write_i16(state.equipped[6]); // Set_HeadBand
    pkt.write_i16(0);
    pkt.write_i16(state.equipped[7]); // Set_HandGearL
    pkt.write_i16(0);
    pkt.write_i16(state.equipped[8]); // Set_Uniform
    pkt.write_i16(0);
    pkt.write_i16(state.equipped[9]); // Set_Pet
    pkt.write_i16(state.equipped[11]); // Set_Aura
    pkt.write_i16(state.equipped[12]); // Set_SkidMark
    pkt.write_i16(0);
    pkt.write_i16(state.equipped[13]); // Set_RidColor
    pkt.write_i16(state.equipped[14]); // Set_BonusCard
    pkt.write_utf16("");
    pkt.write_u32(state.lucci);
    pkt.write_u32(state.rp);
    pkt.write_hex(
        "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 \
         00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 F9 8B 32 00 04 00 00 00 \
         0C 84 BD 82 DE 7A 80 62 1F 10 03 10 00 00 08 2B C9 18 0F 06 00 00 00 67 \
         00 7A 00 62 00 35 00 30 00 30 00 00 00 00 00 00 00 00 00 00 EC 00 00 00 \
         50 08 84 58 00 00 5F 00 00 01 B8 0B 00 00 01 00 00 00 00 00 00 00 00 00 \
         02 00 C4 00 00 01 34 00 00 00 03 00 5C 00 00 01 B8 0B 00 00 04 00 00 00 \
         00 00 00 00 00 00 05 00 00 00 00 00 00 00 00 00 06 00 00 00 00 00 00 00 \
         00 00 07 00 00 00 00 00 00 00 00 00 08 00 00 00 00 00 00 00 00 00 09 00 \
         00 00 00 00 00 00 00 00 70 A4 70 A4 FF 00 00 00 00 00 00 00 00 00 00 00 \
         00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 08 00 00 00 E1 01 01 03 \
         00 00 70 A4 00 00 00 00 E1 01 02 03 00 00 00 00 00 00 00 00 E0 01 01 03 \
         00 00 00 00 00 00 00 00 E0 01 02 03 00 00 00 00 00 00 00 00 E0 01 03 03 \
         00 00 00 00 00 00 00 00 E0 01 04 03 00 00 00 00 00 00 00 00 E0 01 05 03 \
         00 00 00 00 00 00 00 00",
    );
    pkt
}

pub fn build_enter_my_room(state: &RiderState) -> OutPacket {
    let mut pkt = OutPacket::with_name("ChRpEnterMyRoomPacket");
    if state.enter_room_flag == 0 {
        pkt.write_utf16(&state.nickname);
        pkt.write_u8(0);
        pkt.write_i16(state.my_room);
        pkt.write_u8(state.use_room_pwd);
        pkt.write_u8(0);
        pkt.write_u8(state.use_item_pwd);
        pkt.write_utf16(&state.room_pwd);
        pkt.write_utf16("");
        pkt.write_utf16(&state.item_pwd);
        pkt.write_i16(state.my_room_kart1);
        pkt.write_i16(state.my_room_kart2);
    } else {
        pkt.write_utf16("");
        pkt.write_u8(state.enter_room_flag);
        pkt.write_i16(0);
        pkt.write_u8(0);
        pkt.write_u8(0);
        pkt.write_u8(1);
        pkt.write_utf16("");
        pkt.write_utf16("");
        pkt.write_utf16("");
        pkt.write_i16(0);
        pkt.write_i16(0);
    }
    pkt
}

fn handle_kart_spec_or_ta(state: &RiderState) -> DispatchResult {
    let mut out = DispatchResult::default();
    if state.req_type == 1 {
        let mut pkt = OutPacket::with_name("PrKartSpec");
        pkt.write_u8(1);
        if !write_kart_spec_record(&mut pkt, 1, state.speed_type, state.kart_id) {
            out.disconnect = true;
            return out;
        }
        out.replies.push(pkt);
    } else if state.req_type == 3 {
        let mut pkt = OutPacket::with_name("PrStartTimeAttack");
        pkt.write_u8(1);
        if state.ta_flag == 0 {
            if !write_kart_spec_record(&mut pkt, 0, state.speed_type, state.kart_id) {
                out.disconnect = true;
                return out;
            }
        } else {
            if !write_kart_spec_record(&mut pkt, 1, state.speed_type, state.kart_id) {
                out.disconnect = true;
                return out;
            }
            pkt.write_u32(0);
            pkt.write_u32(0);
        }
        out.replies.push(pkt);
    } else {
        out.disconnect = true;
    }
    out
}

/// Processes one decrypted client packet matching `FUN_00411ae0` cases `0..0x35`.
pub fn dispatch_packet(state: &mut RiderState, payload: &[u8]) -> DispatchResult {
    let mut inp = InPacket::new(payload);
    let opcode = inp.read_u32();
    let Some(idx) = REQUEST_NAMES
        .iter()
        .position(|&name| packet_opcode(name) == opcode)
    else {
        return DispatchResult::default();
    };

    let mut res = DispatchResult::default();

    let append_trailing_zero_u32 = |name: &str| -> OutPacket {
        let mut pkt = OutPacket::with_name(name);
        pkt.write_u32(0);
        pkt
    };

    match idx {
        // 0: PqGetRecommandChatServerInfo
        0 => {
            let mut pkt = OutPacket::with_name("PrGetRecommandChatServerInfo");
            pkt.write_zeros(10);
            res.replies.push(pkt);
        }
        // 1: LoRqAddRacingTimePacket, 4: LoRqGetRiderItemPacket, 25: LoRqUpdateRsbPacket -> no-op
        1 | 4 | 25 => {}
        // 2: SpRqRenameRidPacket
        2 => {
            state.nickname = inp.read_utf16(0x40);
            res.replies.push(append_trailing_zero_u32("SpRpRenameRidPacket"));
        }
        // 3: PqGetRider
        3 => {
            for r in &state.item_ranges {
                for id in r.start_id..r.end_id_exclusive {
                    let mut pkt = OutPacket::with_name("LoRpGetRiderItemPacket");
                    pkt.write_u32(1);
                    pkt.write_u32(1);
                    pkt.write_u32(1);
                    pkt.write_u16(r.item_type);
                    pkt.write_u16(id as u16);
                    pkt.write_u16(1);
                    pkt.write_u8(0);
                    pkt.write_u8(0);
                    pkt.write_u16(0xffff);
                    pkt.write_u16(0);
                    res.replies.push(pkt);
                }
            }
            res.replies.push(build_pr_get_rider(state));
        }
        // 5: LoRqSetRiderItemOnPacket
        5 => {
            state.equipped[0] = inp.read_i16(); // Set_Character
            state.equipped[1] = inp.read_i16(); // Set_Paint
            state.equipped[2] = inp.read_i16(); // Set_Kart
            state.equipped[3] = inp.read_i16(); // Set_Plate
            state.equipped[4] = inp.read_i16(); // Set_Goggle
            state.equipped[5] = inp.read_i16(); // Set_Balloon
            let _ = inp.read_i16();
            state.equipped[6] = inp.read_i16(); // Set_HeadBand
            let _ = inp.read_i16();
            state.equipped[7] = inp.read_i16(); // Set_HandGearL
            let _ = inp.read_i16();
            state.equipped[8] = inp.read_i16(); // Set_Uniform
            let _ = inp.read_i16();
            state.equipped[9] = inp.read_i16(); // Set_Pet
            state.equipped[11] = inp.read_i16(); // Set_Aura
            state.equipped[12] = inp.read_i16(); // Set_SkidMark
            let _ = inp.read_i16();
            state.equipped[13] = inp.read_i16(); // Set_RidColor
            res.save_equipped = true;
        }
        // 6: PqGetRiderInfo
        6 => {
            let _ = inp.read_u32();
            let _ = inp.read_u32();
            let target = inp.read_utf16(0x40);
            let mut pkt = OutPacket::with_name("PrGetRiderInfo");
            if target == state.nickname {
                pkt.write_u8(1);
                pkt.write_u32(state.user_no);
                pkt.write_utf16(&state.username);
                pkt.write_utf16(&state.nickname);
                pkt.write_hex("3C 9A 17 43");
                for _ in 0..19 {
                    pkt.write_i16(0);
                }
                pkt.write_u8(0);
                pkt.write_utf16("");
                pkt.write_u32(state.rp);
                pkt.write_zeros(0x1c);
                pkt.write_u16(state.emblem1);
                pkt.write_u16(state.emblem2);
                pkt.write_i16(0);
                for _ in 0..8 {
                    pkt.write_u32(0);
                }
            } else {
                pkt.write_u8(0);
            }
            res.replies.push(pkt);
        }
        // 7: PqSetPlaytimeEventTick
        7 => {
            let mut pkt = OutPacket::with_name("PrSetPlaytimeEventTick");
            pkt.write_u8(0);
            res.replies.push(pkt);
        }
        // 8: LoRqEventTempRewardPacket (writes 0 at LAB_00411e82 + trailing 0 at line 476)
        8 => {
            let mut pkt = OutPacket::with_name("LoRpEventTempRewardPacket");
            pkt.write_u32(0);
            pkt.write_u32(0);
            res.replies.push(pkt);
        }
        // 9: ChReRqEnterMyRoomPacket
        9 => {
            state.enter_room_flag = 0;
            res.replies.push(build_enter_my_room(state));
        }
        // 10: ChRqEnterRandomMyRoomPacket
        10 => {
            state.enter_room_flag = 5;
            res.replies.push(build_enter_my_room(state));
        }
        // 11: ChRqEnterMyRoomPacket
        11 => {
            let nick = inp.read_utf16(0x40);
            state.enter_room_flag = if nick == state.nickname { 0 } else { 3 };
            res.replies.push(build_enter_my_room(state));
        }
        // 12: RmFirstRequestPacket
        12 => {
            let mut pkt = OutPacket::with_name("RmSlotDataPacket");
            pkt.write_u32(state.user_no);
            pkt.write_zeros(0xc);
            pkt.write_utf16(&state.nickname);
            pkt.write_zeros(3);
            pkt.write_u32(state.rp);
            pkt.write_zeros(0x38e);
            res.replies.push(pkt);
        }
        // 13: RmNotiMyRoomInfoPacket
        13 => {
            state.my_room = inp.read_i16();
            state.use_room_pwd = inp.read_u8();
            let _ = inp.read_u8();
            state.use_item_pwd = inp.read_u8();
            state.room_pwd = inp.read_utf16(0x40);
            let _ = inp.read_utf16(0x40);
            state.item_pwd = inp.read_utf16(0x40);
            state.my_room_kart1 = inp.read_i16();
            state.my_room_kart2 = inp.read_i16();
            res.save_my_room = true;

            let mut pkt = OutPacket::with_name("RmNotiMyRoomInfoPacket");
            pkt.write_i16(state.my_room);
            pkt.write_u8(state.use_room_pwd);
            pkt.write_u8(0);
            pkt.write_u8(state.use_item_pwd);
            pkt.write_utf16(&state.room_pwd);
            pkt.write_utf16("");
            pkt.write_utf16(&state.item_pwd);
            pkt.write_i16(state.my_room_kart1);
            pkt.write_i16(state.my_room_kart2);
            res.replies.push(pkt);
        }
        // 14: ChRqSecedeMyRoomPacket
        14 => {
            let mut pkt = OutPacket::with_name("ChRpSecedeMyRoomPacket");
            pkt.write_u8(1);
            res.replies.push(pkt);
        }
        // 15: PqStartScenario
        15 => {
            state.scenario_id = inp.read_u32();
            let mut pkt = OutPacket::with_name("PrStartScenario");
            pkt.write_u32(state.scenario_id);
            pkt.write_u8(0);
            res.replies.push(pkt);
        }
        // 16: PqCompleteScenarioSingle
        16 => {
            let mut pkt = OutPacket::with_name("PrCompleteScenarioSingle");
            pkt.write_u32(state.scenario_id);
            pkt.write_u8(0);
            res.replies.push(pkt);
        }
        // 17: PqKartSpec
        17 => {
            state.speed_type = inp.read_u8();
            state.kart_id = inp.read_i16();
            state.req_type = 1;
            return handle_kart_spec_or_ta(state);
        }
        // 18: LoRqGetTrackRankPacket
        18 => {
            let track = inp.read_u32();
            let mode = inp.read_u8();
            let mut pkt = OutPacket::with_name("LoRpGetTrackRankPacket");
            pkt.write_u32(track);
            pkt.write_u8(mode);
            pkt.write_u32(0);
            res.replies.push(pkt);
        }
        // 19: PqStartTimeAttack
        19 => {
            state.speed_type = inp.read_u8();
            state.kart_id = inp.read_i16();
            state.track_hash = inp.read_u32();
            state.ta_flag = inp.read_u8();
            state.req_type = 3;
            return handle_kart_spec_or_ta(state);
        }
        // 20: SpRqLotteryPacket
        20 => {
            let _ = inp.read_i16();
            let _ = inp.read_u8();
            let _ = inp.read_u32();
            let mut pkt = OutPacket::with_name("SpRpLotteryPacket");
            pkt.write_hex("05 00 00 00 00 00 00 00 FF FF FF FF 00 00 00 00 00 00 00 00 00 00 00");
            res.replies.push(pkt);
        }
        // 21: PqGetRiderTaskContext
        21 => res.replies.push(append_trailing_zero_u32("PrGetRiderTaskContext")),
        // 22: SpRqGetGiftCountPacket
        22 => res.replies.push(append_trailing_zero_u32("SpRpGetGiftCountPacket")),
        // 23: PqRsbPacket
        23 => {
            let mut pkt = OutPacket::with_name("PrRsbPacket");
            for _ in 0..4 {
                pkt.write_u32(0);
            }
            res.replies.push(pkt);
        }
        // 24: PqStartRiderSchool
        24 => {
            state.school_param = inp.read_u8();
            let mut pkt = OutPacket::with_name("PrStartRiderSchool");
            pkt.write_u8(1);
            pkt.write_enc_u8(2);
            pkt.write_enc_u8(2);
            pkt.write_enc_u8(1);
            pkt.write_enc_u8(1);
            pkt.write_enc_u8(0);
            for &v in &RIDER_SCHOOL_FLOATS {
                pkt.write_enc_f32(v);
            }
            pkt.write_enc_u8(0);
            pkt.write_enc_u32(0x3fc00000);
            res.replies.push(pkt);
        }
        // 26: PqRequestExtradata
        26 => {
            let mut pkt = OutPacket::with_name("PrRequestExtradata");
            pkt.write_i16(0);
            res.replies.push(pkt);
        }
        // 27: ChRequestChDynamicRequestPacket
        27 => {
            let mut pkt = OutPacket::with_name("ChRequestChDynamicReplyPacket");
            pkt.write_u8(0);
            pkt.write_u32(0);
            res.replies.push(pkt);
        }
        // 28: ChRequestChStaticRequestPacket
        28 => {
            let mut pkt = OutPacket::with_name("ChRequestChStaticReplyPacket");
            pkt.write_hex(
                "01 EE 00 00 00 53 00 3B 32 B9 EF 06 00 00 00 02 06 00 00 00 6E 00 6F 00\
                 76 00 69 00 63 00 65 00 03 0B 00 00 00 72 00 6F 00 6F 00 6B 00 69 00 65\
                 00 49 00 6E 00 74 00 72 00 6F 00 04 06 00 00 00 72 00 6F 00 6F 00 6B 00\
                 69 00 65 00 05 03 00 00 00 6C 00 76 00 33 00 06 03 00 00 00 6C 00 76 00\
                 32 00 07 03 00 00 00 6C 00 76 00 31 00 06 00 00 00 01 00 06 00 00 00 6E\
                 00 6F 00 76 00 69 00 63 00 65 00 02 FF FF FF FF 02 00 0B 00 00 00 72 00\
                 6F 00 6F 00 6B 00 69 00 65 00 49 00 6E 00 74 00 72 00 6F 00 03 FF FF FF\
                 FF 03 00 06 00 00 00 72 00 6F 00 6F 00 6B 00 69 00 65 00 04 FF FF FF FF\
                 04 00 03 00 00 00 6C 00 76 00 33 00 05 FF FF FF FF 05 00 03 00 00 00 6C\
                 00 76 00 32 00 06 FF FF FF FF 06 00 03 00 00 00 6C 00 76 00 31 00 07 FF\
                 FF FF FF",
            );
            res.replies.push(pkt);
        }
        // 29: PqDynamicCommand
        29 => {
            let mut pkt = OutPacket::with_name("PrDynamicCommand");
            pkt.write_u8(0);
            pkt.write_u32(0);
            res.replies.push(pkt);
        }
        // 30: PqPubCommandPacket (writes 0 + trailing 0)
        30 => {
            let mut pkt = OutPacket::with_name("PrPubCommandPacket");
            pkt.write_u32(0);
            pkt.write_u32(0);
            res.replies.push(pkt);
        }
        // 31: SpRqRemainCashPacket (writes 0 + trailing 0)
        31 => {
            let mut pkt = OutPacket::with_name("SpRpRemainCashPacket");
            pkt.write_u32(0);
            pkt.write_u32(0);
            res.replies.push(pkt);
        }
        // 32: SpRqRemainTcCashPacket
        32 => {
            let mut pkt = OutPacket::with_name("SpRpRemainTcCashPacket");
            pkt.write_u32(99);
            pkt.write_u32(0);
            res.replies.push(pkt);
        }
        // 33: SpReqBuyItemPacket
        33 => {
            let mut pkt = OutPacket::with_name("SpRepBuyItemPacket");
            pkt.write_hex("01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00");
            res.replies.push(pkt);
        }
        // 34: PqGetCurrentRid
        34 => res.replies.push(append_trailing_zero_u32("PrGetCurrentRid")),
        // 35: PqGetMyCouponList
        35 => res.replies.push(append_trailing_zero_u32("PrGetMyCouponList")),
        // 36: SpRqGetGiftListIncomingPacket
        36 => {
            let mut pkt = OutPacket::with_name("SpRpGetGiftListIncomingPacket");
            for _ in 0..3 {
                pkt.write_u32(0);
            }
            res.replies.push(pkt);
        }
        // 37: SpRqGetGiftListReceivedPacket
        37 => res.replies.push(append_trailing_zero_u32("SpRpGetGiftListReceivedPacket")),
        // 38: RmOwnerClearCareerListPacket
        38 => {
            let mut pkt = OutPacket::with_name("RmRpClearCareerListPacket");
            for _ in 0..3 {
                pkt.write_u32(0);
            }
            res.replies.push(pkt);
        }
        // 39: PqCareerCompleteCheckPacket
        39 => res.replies.push(append_trailing_zero_u32("PrCareerCompleteCheckPacket")),
        // 40: PqCareerRegisterPacket
        40 => res.replies.push(append_trailing_zero_u32("PrCareerRegisterPacket")),
        // 41: RmRequestEmblemsPacket (writes 1, 1 + trailing 0)
        41 => {
            let mut pkt = OutPacket::with_name("RmOwnerEmblemPacket");
            pkt.write_u32(1);
            pkt.write_u32(1);
            pkt.write_u32(0);
            res.replies.push(pkt);
        }
        // 42: RmRqUpdateMainEmblemPacket
        42 => {
            state.emblem1 = inp.read_u16();
            state.emblem2 = inp.read_u16();
            let mut pkt = OutPacket::with_name("RmRpUpdateMainEmblemPacket");
            pkt.write_u8(1);
            pkt.write_u8(0);
            res.replies.push(pkt);
        }
        // 43: SpRqQueryCoupon (writes 1 + trailing 0)
        43 => {
            let mut pkt = OutPacket::with_name("SpRpQueryCoupon");
            pkt.write_u32(1);
            pkt.write_u32(0);
            res.replies.push(pkt);
        }
        // 44: PqShopCashPage
        44 => {
            let mut pkt = OutPacket::with_name("PrShopCashPage");
            pkt.write_utf16("https://ripay.nexon.com/Payment/Index");
            res.replies.push(pkt);
        }
        // 45: SpReqEnterShopPacket
        45 => res.replies.push(append_trailing_zero_u32("SpRepEnterShopPacket")),
        // 46: SpReqLeaveShopPacket
        46 => res.replies.push(append_trailing_zero_u32("SpRepLeaveShopPacket")),
        // 47: SpRqLucconBalance
        47 => res.replies.push(append_trailing_zero_u32("SpRpLucconBalance")),
        // 48: PqChannelSwitch
        48 => {
            let ch = inp.read_u8();
            let mut pkt = OutPacket::with_name("PrChannelSwitch");
            pkt.write_u32(0);
            pkt.write_u32((ch as i32).wrapping_sub(1) as u32);
            pkt.write_ipv4_port(state.server_ip, state.server_port);
            res.replies.push(pkt);
        }
        // 49: PqChannelMovein
        49 => {
            let mut pkt = OutPacket::with_name("PrChannelMoveIn");
            pkt.write_u8(1);
            pkt.write_ipv4_port(state.server_ip, state.server_port);
            res.replies.push(pkt);
        }
        // 50: ChGetRoomListRequestPacket
        50 => {
            let mut pkt = OutPacket::with_name("ChGetRoomListReplyPacket");
            for _ in 0..4 {
                pkt.write_u32(0);
            }
            res.replies.push(pkt);
        }
        // 51: PqCheckPassword
        51 => res.replies.push(append_trailing_zero_u32("PrCheckPassword")),
        // 52: PqServerTime
        52 => {
            let mut pkt = OutPacket::with_name("PrServerTime");
            pkt.write_hex("4F 9E 00 00");
            res.replies.push(pkt);
        }
        // 53: PqLogin
        53 => {
            if state.lucci > 2_000_000 {
                state.lucci = 2_000_000;
            }
            state.school_param = 0;
            state.scenario_id = 0;
            state.req_type = 0;
            state.speed_type = 0;
            state.kart_id = 0;
            state.track_hash = 0;
            state.ta_flag = 0;

            let mut pkt = OutPacket::with_name("PrLogin");
            pkt.write_u32(0);
            pkt.write_hex("4F 9E 00 00");
            pkt.write_u32(state.user_no);
            pkt.write_utf16(&state.username);
            pkt.write_u8(0xff);
            pkt.write_u8(0);
            pkt.write_u8(0);
            pkt.write_u32(0);
            pkt.write_u8(0);
            pkt.write_u32(0x545f_ffff);
            pkt.write_u32(state.koin);
            for _ in 0..18 {
                pkt.write_u32(0);
            }
            res.replies.push(pkt);
        }
        _ => {}
    }

    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_message_starts_with_pc_first_message_opcode() {
        let pkt = build_first_message();
        let mut inp = InPacket::new(&pkt.buf);
        assert_eq!(inp.read_u32(), packet_opcode("PcFirstMessage"));
        assert_eq!(inp.read_u16(), 0x0bba);
        assert_eq!(inp.read_u16(), 1);
        assert_eq!(inp.read_u16(), 0x0368);
        assert_eq!(inp.read_utf16(128), "http://www.popkart.com/patch/");
    }

    #[test]
    fn pq_kart_spec_and_start_ta_match_launcher_lengths() {
        let mut st = RiderState::default();
        let mut req1 = OutPacket::with_name("PqKartSpec");
        req1.write_u8(2); // L3
        req1.write_i16(114);
        let r1 = dispatch_packet(&mut st, &req1.buf);
        assert!(!r1.disconnect);
        assert_eq!(r1.replies.len(), 1);
        let mut i1 = InPacket::new(&r1.replies[0].buf);
        assert_eq!(i1.read_u32(), packet_opcode("PrKartSpec"));
        assert_eq!(i1.read_u8(), 1);

        let mut req2 = OutPacket::with_name("PqStartTimeAttack");
        req2.write_u8(5); // PRO
        req2.write_i16(114);
        req2.write_u32(0x12345678);
        req2.write_u8(0);
        let r2 = dispatch_packet(&mut st, &req2.buf);
        assert!(!r2.disconnect);
        assert_eq!(r2.replies.len(), 1);
    }
}
