//! Shared multiplayer Room Lobby & Settings protocol + binary WebSocket relay envelope.
//!
//! Used identically on native (`kr-ui` server/client) and browser WASM (`kr-web`) with zero
//! external serialization dependencies.

pub const MAX_ROOM_SLOTS: usize = 8;
pub const SERVER_SENDER_SLOT: u8 = 255;

/// Canonical KartRider speed channels matching `Launcher.exe` (`FUN_00414d60`):
/// - `0` (alias `1`): S1 / 初级频道 (Rookie) — open to all riders (`license_level >= 0`)
/// - `3` (alias `4`): S2 / L2 高速 (Fast) — requires `L2 驾照` (`license_level >= 4`)
/// - `5` (alias `2`): S3 / L1 极速 (Pro) — requires `L1 驾照` (`license_level >= 5`)
pub const SPEED_CHANNEL_ROOKIE: u8 = 0;
pub const SPEED_CHANNEL_L2: u8 = 3;
pub const SPEED_CHANNEL_L1: u8 = 5;
pub const SPEED_CHANNELS: [u8; 3] = [SPEED_CHANNEL_ROOKIE, SPEED_CHANNEL_L2, SPEED_CHANNEL_L1];

/// Normalizes any raw `speed_type` (`0..=5`) into its canonical speed channel (`0`, `3`, or `5`).
#[inline]
pub const fn canonical_speed_type(speed_type: u8) -> u8 {
    match speed_type {
        0 | 1 => SPEED_CHANNEL_ROOKIE,
        3 | 4 => SPEED_CHANNEL_L2,
        _ => SPEED_CHANNEL_L1,
    }
}

/// Minimum Driver License tier (`players.license_level`) required to compete in `speed_type`:
/// - `0 | 1` (初级频道 / S1 Rookie): `0` (`无驾照`, open to everyone)
/// - `3 | 4` (L2 高速 / S2 Fast): `4` (`L2 驾照`)
/// - `2 | 5` (L1 极速 / S3 Pro): `5` (`L1 驾照`)
#[inline]
pub const fn required_license_for_speed_channel(speed_type: u8) -> u8 {
    match canonical_speed_type(speed_type) {
        SPEED_CHANNEL_ROOKIE => 0,
        SPEED_CHANNEL_L2 => 4,
        _ => 5,
    }
}

/// Returns true iff a rider with `(license_level, unlock_all)` is permitted in `speed_type`.
#[inline]
pub const fn can_enter_speed_channel(license_level: u8, unlock_all: bool, speed_type: u8) -> bool {
    unlock_all || license_level >= required_license_for_speed_channel(speed_type)
}

/// Default speed channel for a rider based on their earned Driver License tier.
#[inline]
pub const fn default_speed_channel_for_license(license_level: u8, unlock_all: bool) -> u8 {
    if unlock_all {
        SPEED_CHANNEL_L2
    } else if license_level >= 5 {
        SPEED_CHANNEL_L1
    } else if license_level >= 4 {
        SPEED_CHANNEL_L2
    } else {
        SPEED_CHANNEL_ROOKIE
    }
}

/// Normalizes `speed_type` and downgrades it to the highest channel allowed for `(license_level, unlock_all)`.
#[inline]
pub const fn clamp_speed_channel_for_license(
    speed_type: u8,
    license_level: u8,
    unlock_all: bool,
) -> u8 {
    let canon = canonical_speed_type(speed_type);
    if can_enter_speed_channel(license_level, unlock_all, canon) {
        canon
    } else if can_enter_speed_channel(license_level, unlock_all, SPEED_CHANNEL_L2) {
        SPEED_CHANNEL_L2
    } else {
        SPEED_CHANNEL_ROOKIE
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomPhase {
    Lobby,
    Loading,
    Racing,
}

impl RoomPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lobby => "lobby",
            Self::Loading => "loading",
            Self::Racing => "racing",
        }
    }

    pub fn parse(s: &str) -> Self {
        if s.eq_ignore_ascii_case("racing") {
            Self::Racing
        } else if s.eq_ignore_ascii_case("loading") {
            Self::Loading
        } else {
            Self::Lobby
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomSettings {
    pub track_id: String,
    pub mode: String,
    pub speed_type: u8,
    pub ai_count: usize,
}

impl Default for RoomSettings {
    fn default() -> Self {
        Self {
            track_id: "village_R01".to_string(),
            mode: "speed".to_string(),
            speed_type: SPEED_CHANNEL_ROOKIE,
            ai_count: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomMember {
    pub slot: u8,
    pub name: String,
    pub rp: u32,
    /// Earned Driver License level (`0 = 无驾照`, `1 = 新手`, `2 = 初级`, `3 = L3`, `4 = L2`, `5 = L1`, `6 = L1大师`).
    pub license_level: u8,
    pub kart_id: i16,
    pub kart_folder: String,
    pub char_name: String,
    /// Team assignment (`0` = Red Team, `1` = Blue Team) used in `SpeedTeam` / `ItemTeam`.
    pub team: u8,
    pub ready: bool,
    pub loaded: bool,
    pub is_owner: bool,
    pub finished: bool,
    pub finish_time_ms: Option<u32>,
    /// True iff this member is actively participating in the current `Loading` / `Racing` match.
    /// False in `Lobby`, or when this member entered the room while a match was already in progress
    /// and is waiting in the room for the next round.
    pub in_race: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomSnapshot {
    pub room_code: String,
    pub room_name: String,
    pub has_password: bool,
    pub you_slot: u8,
    pub owner_slot: u8,
    pub phase: RoomPhase,
    pub race_id: u32,
    pub server_now_ms: u32,
    pub server_race_start_ms: u32,
    pub server_now_us: u64,
    pub server_race_start_us: u64,
    pub finish_countdown_end_us: u64,
    /// Server-advertised maximum telemetry sync rate (Hz) based on current server load
    /// (defaults to `60` when omitted by older servers; always bounded in `[20, 60]`).
    pub sync_hz: u8,
    pub winner_slot: Option<u8>,
    pub settings: RoomSettings,
    pub members: Vec<RoomMember>,
    pub notice: Option<String>,
}

impl RoomSnapshot {
    /// Returns the local player's `RoomMember` entry (`slot == you_slot`), if present.
    pub fn local_member(&self) -> Option<&RoomMember> {
        self.members.iter().find(|m| m.slot == self.you_slot)
    }

    /// Number of human members actively participating in the current match (`in_race == true`).
    pub fn active_racer_count(&self) -> usize {
        self.members.iter().filter(|m| m.in_race).count()
    }

    /// True iff a race is in `Loading`/`Racing` AND the local player is an active participant
    /// (as opposed to a late-joiner waiting in the room for the next round).
    pub fn local_in_active_race(&self) -> bool {
        matches!(self.phase, RoomPhase::Loading | RoomPhase::Racing)
            && self.local_member().is_some_and(|m| m.in_race)
    }

    /// True iff a race is in `Loading`/`Racing` while the local player is waiting in the room
    /// lobby for the current match to finish.
    pub fn is_waiting_for_match(&self) -> bool {
        matches!(self.phase, RoomPhase::Loading | RoomPhase::Racing)
            && self.local_member().is_some_and(|m| !m.in_race)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomListing {
    pub room_code: String,
    pub room_name: String,
    pub has_password: bool,
    pub owner_name: String,
    pub track_id: String,
    pub mode: String,
    pub speed_type: u8,
    pub player_count: usize,
    pub max_players: usize,
    pub phase: RoomPhase,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomCmd {
    ListRooms,
    LeaveRoom,
    CreateOrJoin {
        room_code: Option<String>,
        name: String,
        kart_id: i16,
        kart_folder: String,
        char_name: String,
        room_name: Option<String>,
        password: Option<String>,
    },
    UpdateMember {
        name: Option<String>,
        kart_id: Option<i16>,
        kart_folder: Option<String>,
        char_name: Option<String>,
        ready: Option<bool>,
        team: Option<u8>,
    },
    UpdateSettings(RoomSettings),
    UpdateRoomMeta {
        room_name: Option<String>,
        /// `None` keeps existing password; `Some("")` removes password; `Some(pw)` sets password.
        password: Option<String>,
    },
    TransferOwner {
        target_slot: u8,
    },
    KickMember {
        target_slot: u8,
    },
    StartRace,
    ReportLoaded {
        race_id: u32,
    },
    ReportFinished {
        race_id: u32,
        finish_time_ms: u32,
    },
    ReturnToLobby,
    Chat {
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomServerMsg {
    Snapshot(RoomSnapshot),
    RoomList {
        rooms: Vec<RoomListing>,
    },
    Chat {
        slot: u8,
        name: String,
        text: String,
    },
    Kicked { reason: String },
    Error { message: String },
}

/// Wraps a binary payload with the originating room slot byte for WebSocket broadcast.
pub fn pack_relay_frame(sender_slot: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + payload.len());
    out.push(sender_slot);
    out.extend_from_slice(payload);
    out
}

/// Unwraps `(sender_slot, payload)` from a WebSocket relay binary frame.
pub fn unpack_relay_frame(frame: &[u8]) -> Option<(u8, &[u8])> {
    let (&slot, rest) = frame.split_first()?;
    Some((slot, rest))
}

/// Normalizes a room code (trimmed ASCII uppercase alphanumeric, <= 12 chars).
pub fn normalize_room_code(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(12)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Normalizes a custom room title (trimmed, no control chars, <= 32 Unicode scalar values).
/// Supports arbitrary UTF-8 (Chinese, Japanese, Korean, emoji, punctuation, symbols, etc.).
pub fn normalize_room_name(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(32)
        .collect()
}

/// Normalizes an optional room password (trimmed, no control chars, <= 24 chars; empty -> `None`).
pub fn normalize_room_password(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(24)
        .collect();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl RoomSnapshot {
    pub fn to_json(&self) -> String {
        let mut s = String::with_capacity(512);
        s.push_str("{\"kind\":\"snapshot\",\"roomCode\":");
        s.push_str(&json_escape(&self.room_code));
        s.push_str(",\"roomName\":");
        s.push_str(&json_escape(&self.room_name));
        s.push_str(",\"hasPassword\":");
        s.push_str(if self.has_password { "true" } else { "false" });
        s.push_str(",\"youSlot\":");
        s.push_str(&self.you_slot.to_string());
        s.push_str(",\"ownerSlot\":");
        s.push_str(&self.owner_slot.to_string());
        s.push_str(",\"phase\":");
        s.push_str(&json_escape(self.phase.as_str()));
        s.push_str(",\"raceId\":");
        s.push_str(&self.race_id.to_string());
        s.push_str(",\"serverNowMs\":");
        s.push_str(&self.server_now_ms.to_string());
        s.push_str(",\"serverRaceStartMs\":");
        s.push_str(&self.server_race_start_ms.to_string());
        s.push_str(",\"serverNowUs\":");
        s.push_str(&self.server_now_us.to_string());
        s.push_str(",\"serverRaceStartUs\":");
        s.push_str(&self.server_race_start_us.to_string());
        s.push_str(",\"finishCountdownEndUs\":");
        s.push_str(&self.finish_countdown_end_us.to_string());
        s.push_str(",\"syncHz\":");
        s.push_str(&self.sync_hz.to_string());
        if let Some(ws) = self.winner_slot {
            s.push_str(",\"winnerSlot\":");
            s.push_str(&ws.to_string());
        }
        s.push_str(",\"settings\":{\"trackId\":");
        s.push_str(&json_escape(&self.settings.track_id));
        s.push_str(",\"mode\":");
        s.push_str(&json_escape(&self.settings.mode));
        s.push_str(",\"speedType\":");
        s.push_str(&self.settings.speed_type.to_string());
        s.push_str(",\"aiCount\":");
        s.push_str(&self.settings.ai_count.to_string());
        s.push_str("},\"members\":[");
        for (i, m) in self.members.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str("{\"slot\":");
            s.push_str(&m.slot.to_string());
            s.push_str(",\"name\":");
            s.push_str(&json_escape(&m.name));
            s.push_str(",\"rp\":");
            s.push_str(&m.rp.to_string());
            s.push_str(",\"licenseLevel\":");
            s.push_str(&m.license_level.to_string());
            s.push_str(",\"kartId\":");
            s.push_str(&m.kart_id.to_string());
            s.push_str(",\"kartFolder\":");
            s.push_str(&json_escape(&m.kart_folder));
            s.push_str(",\"charName\":");
            s.push_str(&json_escape(&m.char_name));
            s.push_str(",\"team\":");
            s.push_str(&(m.team & 1).to_string());
            s.push_str(",\"ready\":");
            s.push_str(if m.ready { "true" } else { "false" });
            s.push_str(",\"loaded\":");
            s.push_str(if m.loaded { "true" } else { "false" });
            s.push_str(",\"isOwner\":");
            s.push_str(if m.is_owner { "true" } else { "false" });
            s.push_str(",\"finished\":");
            s.push_str(if m.finished { "true" } else { "false" });
            s.push_str(",\"inRace\":");
            s.push_str(if m.in_race { "true" } else { "false" });
            if let Some(ft) = m.finish_time_ms {
                s.push_str(",\"finishTimeMs\":");
                s.push_str(&ft.to_string());
            }
            s.push('}');
        }
        s.push(']');
        if let Some(ref notice) = self.notice {
            s.push_str(",\"notice\":");
            s.push_str(&json_escape(notice));
        }
        s.push('}');
        s
    }
}

impl RoomServerMsg {
    pub fn to_json(&self) -> String {
        match self {
            Self::Snapshot(snap) => snap.to_json(),
            Self::RoomList { rooms } => {
                let mut s = String::with_capacity(128 + rooms.len() * 120);
                s.push_str("{\"kind\":\"roomList\",\"rooms\":[");
                for (i, r) in rooms.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    s.push_str("{\"roomCode\":");
                    s.push_str(&json_escape(&r.room_code));
                    s.push_str(",\"roomName\":");
                    s.push_str(&json_escape(&r.room_name));
                    s.push_str(",\"hasPassword\":");
                    s.push_str(if r.has_password { "true" } else { "false" });
                    s.push_str(",\"ownerName\":");
                    s.push_str(&json_escape(&r.owner_name));
                    s.push_str(",\"trackId\":");
                    s.push_str(&json_escape(&r.track_id));
                    s.push_str(",\"mode\":");
                    s.push_str(&json_escape(&r.mode));
                    s.push_str(",\"speedType\":");
                    s.push_str(&r.speed_type.to_string());
                    s.push_str(",\"playerCount\":");
                    s.push_str(&r.player_count.to_string());
                    s.push_str(",\"maxPlayers\":");
                    s.push_str(&r.max_players.to_string());
                    s.push_str(",\"phase\":");
                    s.push_str(&json_escape(r.phase.as_str()));
                    s.push('}');
                }
                s.push_str("]}");
                s
            }
            Self::Chat { slot, name, text } => format!(
                "{{\"kind\":\"chat\",\"slot\":{slot},\"name\":{},\"text\":{}}}",
                json_escape(name),
                json_escape(text),
            ),
            Self::Kicked { reason } => {
                format!("{{\"kind\":\"kicked\",\"reason\":{}}}", json_escape(reason))
            }
            Self::Error { message } => {
                format!("{{\"kind\":\"error\",\"message\":{}}}", json_escape(message))
            }
        }
    }

    pub fn from_json(text: &str) -> Option<Self> {
        let obj = parse_json_value(text)?;
        let kind = obj.get_str("kind")?;
        match kind {
            "snapshot" => {
                let settings_obj = obj.get("settings")?;
                let settings = RoomSettings {
                    track_id: settings_obj.get_str("trackId")?.to_string(),
                    mode: settings_obj.get_str("mode")?.to_string(),
                    speed_type: settings_obj.get_i64("speedType")?.clamp(0, 5) as u8,
                    ai_count: settings_obj.get_i64("aiCount")?.clamp(0, 7) as usize,
                };
                let phase = RoomPhase::parse(obj.get_str("phase")?);
                let members_arr = obj.get("members")?.as_array()?;
                let mut members = Vec::with_capacity(members_arr.len());
                for mv in members_arr {
                    let slot = mv.get_i64("slot")?.clamp(0, 7) as u8;
                    members.push(RoomMember {
                        slot,
                        name: mv.get_str("name")?.to_string(),
                        rp: mv.get_i64("rp").unwrap_or(0).max(0) as u32,
                        license_level: mv.get_i64("licenseLevel").unwrap_or(0).clamp(0, 6) as u8,
                        kart_id: mv.get_i64("kartId")?.clamp(-1, 2000) as i16,
                        kart_folder: mv.get_str("kartFolder")?.to_string(),
                        char_name: mv.get_str("charName").unwrap_or("dao").to_string(),
                        team: mv
                            .get_i64("team")
                            .map(|v| (v & 1) as u8)
                            .unwrap_or(slot & 1),
                        ready: mv.get_bool("ready")?,
                        loaded: mv.get_bool("loaded").unwrap_or(false),
                        is_owner: mv.get_bool("isOwner")?,
                        finished: mv.get_bool("finished").unwrap_or(false),
                        finish_time_ms: mv.get_i64("finishTimeMs").map(|v| v.max(0) as u32),
                        in_race: mv.get_bool("inRace").unwrap_or(phase != RoomPhase::Lobby),
                    });
                }
                let server_now_ms = obj.get_i64("serverNowMs")?.max(0) as u32;
                let server_race_start_ms = obj.get_i64("serverRaceStartMs")?.max(0) as u32;
                let server_now_us = obj
                    .get_i64("serverNowUs")
                    .map(|v| v.max(0) as u64)
                    .unwrap_or_else(|| server_now_ms as u64 * 1000);
                let server_race_start_us = obj
                    .get_i64("serverRaceStartUs")
                    .map(|v| v.max(0) as u64)
                    .unwrap_or_else(|| server_race_start_ms as u64 * 1000);
                let finish_countdown_end_us = obj
                    .get_i64("finishCountdownEndUs")
                    .map(|v| v.max(0) as u64)
                    .unwrap_or(0);
                let sync_hz = obj
                    .get_i64("syncHz")
                    .unwrap_or(crate::sync::SYNC_MAX_HZ as i64)
                    .clamp(
                        crate::sync::SYNC_MIN_CLOSE_HZ as i64,
                        crate::sync::SYNC_MAX_HZ as i64,
                    ) as u8;
                let winner_slot = obj.get_i64("winnerSlot").map(|v| v.clamp(0, 7) as u8);
                Some(Self::Snapshot(RoomSnapshot {
                    room_code: obj.get_str("roomCode")?.to_string(),
                    room_name: obj
                        .get_str("roomName")
                        .map(normalize_room_name)
                        .unwrap_or_default(),
                    has_password: obj.get_bool("hasPassword").unwrap_or(false),
                    you_slot: obj.get_i64("youSlot")?.clamp(0, 7) as u8,
                    owner_slot: obj.get_i64("ownerSlot")?.clamp(0, 7) as u8,
                    phase,
                    race_id: obj.get_i64("raceId")?.max(0) as u32,
                    server_now_ms,
                    server_race_start_ms,
                    server_now_us,
                    server_race_start_us,
                    finish_countdown_end_us,
                    sync_hz,
                    winner_slot,
                    settings,
                    members,
                    notice: obj.get_str("notice").map(str::to_string),
                }))
            }
            "roomList" => {
                let arr = obj.get("rooms")?.as_array()?;
                let mut rooms = Vec::with_capacity(arr.len());
                for rv in arr {
                    rooms.push(RoomListing {
                        room_code: rv.get_str("roomCode")?.to_string(),
                        room_name: rv
                            .get_str("roomName")
                            .map(normalize_room_name)
                            .unwrap_or_default(),
                        has_password: rv.get_bool("hasPassword").unwrap_or(false),
                        owner_name: rv.get_str("ownerName").unwrap_or("Host").to_string(),
                        track_id: rv.get_str("trackId").unwrap_or("village_R01").to_string(),
                        mode: rv.get_str("mode").unwrap_or("speed").to_string(),
                        speed_type: rv
                            .get_i64("speedType")
                            .unwrap_or(SPEED_CHANNEL_ROOKIE as i64)
                            .clamp(0, 5) as u8,
                        player_count: rv.get_i64("playerCount").unwrap_or(1).clamp(0, 8) as usize,
                        max_players: rv.get_i64("maxPlayers").unwrap_or(8).clamp(1, 8) as usize,
                        phase: RoomPhase::parse(rv.get_str("phase").unwrap_or("lobby")),
                    });
                }
                Some(Self::RoomList { rooms })
            }
            "chat" => Some(Self::Chat {
                slot: obj.get_i64("slot")?.clamp(0, 7) as u8,
                name: obj.get_str("name").unwrap_or("Racer").to_string(),
                text: obj.get_str("text")?.chars().take(64).collect(),
            }),
            "kicked" => Some(Self::Kicked {
                reason: obj.get_str("reason").unwrap_or("Removed by owner").to_string(),
            }),
            "error" => Some(Self::Error {
                message: obj.get_str("message").unwrap_or("Room error").to_string(),
            }),
            _ => None,
        }
    }
}

impl RoomCmd {
    pub fn to_json(&self) -> String {
        match self {
            Self::ListRooms => "{\"cmd\":\"listRooms\"}".to_string(),
            Self::LeaveRoom => "{\"cmd\":\"leaveRoom\"}".to_string(),
            Self::CreateOrJoin {
                room_code,
                name,
                kart_id,
                kart_folder,
                char_name,
                room_name,
                password,
            } => {
                let rc = room_code
                    .as_deref()
                    .map(json_escape)
                    .unwrap_or_else(|| "null".to_string());
                let mut parts = vec![
                    "\"cmd\":\"join\"".to_string(),
                    format!("\"roomCode\":{rc}"),
                    format!("\"name\":{}", json_escape(name)),
                    format!("\"kartId\":{kart_id}"),
                    format!("\"kartFolder\":{}", json_escape(kart_folder)),
                    format!("\"charName\":{}", json_escape(char_name)),
                ];
                if let Some(rn) = room_name.as_deref().map(normalize_room_name) {
                    if !rn.is_empty() {
                        parts.push(format!("\"roomName\":{}", json_escape(&rn)));
                    }
                }
                if let Some(pw) = password.as_deref().and_then(normalize_room_password) {
                    parts.push(format!("\"password\":{}", json_escape(&pw)));
                }
                format!("{{{}}}", parts.join(","))
            }
            Self::UpdateMember {
                name,
                kart_id,
                kart_folder,
                char_name,
                ready,
                team,
            } => {
                let mut parts = vec!["\"cmd\":\"member\"".to_string()];
                if let Some(v) = name {
                    parts.push(format!("\"name\":{}", json_escape(v)));
                }
                if let Some(v) = kart_id {
                    parts.push(format!("\"kartId\":{v}"));
                }
                if let Some(v) = kart_folder {
                    parts.push(format!("\"kartFolder\":{}", json_escape(v)));
                }
                if let Some(v) = char_name {
                    parts.push(format!("\"charName\":{}", json_escape(v)));
                }
                if let Some(v) = ready {
                    parts.push(format!("\"ready\":{}", if *v { "true" } else { "false" }));
                }
                if let Some(v) = team {
                    parts.push(format!("\"team\":{}", *v & 1));
                }
                format!("{{{}}}", parts.join(","))
            }
            Self::UpdateSettings(s) => format!(
                "{{\"cmd\":\"settings\",\"trackId\":{},\"mode\":{},\"speedType\":{},\"aiCount\":{}}}",
                json_escape(&s.track_id),
                json_escape(&s.mode),
                s.speed_type,
                s.ai_count,
            ),
            Self::UpdateRoomMeta {
                room_name,
                password,
            } => {
                let mut parts = vec!["\"cmd\":\"roomMeta\"".to_string()];
                if let Some(rn) = room_name {
                    parts.push(format!(
                        "\"roomName\":{}",
                        json_escape(&normalize_room_name(rn))
                    ));
                }
                if let Some(pw) = password {
                    let clean_pw = normalize_room_password(pw).unwrap_or_default();
                    parts.push(format!("\"password\":{}", json_escape(&clean_pw)));
                }
                format!("{{{}}}", parts.join(","))
            }
            Self::TransferOwner { target_slot } => {
                format!("{{\"cmd\":\"transfer\",\"targetSlot\":{target_slot}}}")
            }
            Self::KickMember { target_slot } => {
                format!("{{\"cmd\":\"kick\",\"targetSlot\":{target_slot}}}")
            }
            Self::StartRace => "{\"cmd\":\"start\"}".to_string(),
            Self::ReportLoaded { race_id } => {
                format!("{{\"cmd\":\"loaded\",\"raceId\":{race_id}}}")
            }
            Self::ReportFinished {
                race_id,
                finish_time_ms,
            } => {
                format!("{{\"cmd\":\"finished\",\"raceId\":{race_id},\"finishTimeMs\":{finish_time_ms}}}")
            }
            Self::ReturnToLobby => "{\"cmd\":\"lobby\"}".to_string(),
            Self::Chat { text } => {
                format!("{{\"cmd\":\"chat\",\"text\":{}}}", json_escape(text))
            }
        }
    }

    pub fn from_json(text: &str) -> Option<Self> {
        let obj = parse_json_value(text)?;
        let cmd = obj.get_str("cmd")?;
        match cmd {
            "listRooms" => Some(Self::ListRooms),
            "leaveRoom" => Some(Self::LeaveRoom),
            "join" => {
                let room_code = obj
                    .get_str("roomCode")
                    .map(normalize_room_code)
                    .filter(|s| !s.is_empty());
                Some(Self::CreateOrJoin {
                    room_code,
                    name: obj
                        .get_str("name")
                        .unwrap_or("Racer")
                        .chars()
                        .take(20)
                        .collect(),
                    kart_id: obj.get_i64("kartId").unwrap_or(0).clamp(0, 2000) as i16,
                    kart_folder: obj.get_str("kartFolder").unwrap_or("practice0").to_string(),
                    char_name: obj.get_str("charName").unwrap_or("dao").to_string(),
                    room_name: obj
                        .get_str("roomName")
                        .map(normalize_room_name)
                        .filter(|s| !s.is_empty()),
                    password: obj.get_str("password").and_then(normalize_room_password),
                })
            }
            "member" => Some(Self::UpdateMember {
                name: obj
                    .get_str("name")
                    .map(|s| s.chars().take(20).collect()),
                kart_id: obj.get_i64("kartId").map(|v| v.clamp(0, 2000) as i16),
                kart_folder: obj.get_str("kartFolder").map(str::to_string),
                char_name: obj.get_str("charName").map(str::to_string),
                ready: obj.get_bool("ready"),
                team: obj.get_i64("team").map(|v| (v & 1) as u8),
            }),
            "settings" => Some(Self::UpdateSettings(RoomSettings {
                track_id: obj
                    .get_str("trackId")
                    .unwrap_or("village_R01")
                    .to_string(),
                mode: obj.get_str("mode").unwrap_or("speed").to_string(),
                speed_type: obj
                    .get_i64("speedType")
                    .unwrap_or(SPEED_CHANNEL_ROOKIE as i64)
                    .clamp(0, 5) as u8,
                ai_count: obj.get_i64("aiCount").unwrap_or(0).clamp(0, 7) as usize,
            })),
            "roomMeta" => Some(Self::UpdateRoomMeta {
                room_name: obj.get_str("roomName").map(normalize_room_name),
                password: obj
                    .get_str("password")
                    .map(|s| normalize_room_password(s).unwrap_or_default()),
            }),
            "transfer" => Some(Self::TransferOwner {
                target_slot: obj.get_i64("targetSlot")?.clamp(0, 7) as u8,
            }),
            "kick" => Some(Self::KickMember {
                target_slot: obj.get_i64("targetSlot")?.clamp(0, 7) as u8,
            }),
            "start" => Some(Self::StartRace),
            "loaded" => Some(Self::ReportLoaded {
                race_id: obj.get_i64("raceId").unwrap_or(0).max(0) as u32,
            }),
            "finished" => Some(Self::ReportFinished {
                race_id: obj.get_i64("raceId").unwrap_or(0).max(0) as u32,
                finish_time_ms: obj.get_i64("finishTimeMs").unwrap_or(0).max(0) as u32,
            }),
            "lobby" => Some(Self::ReturnToLobby),
            "chat" => {
                let text: String = obj
                    .get_str("text")?
                    .trim()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(64)
                    .collect();
                if text.is_empty() {
                    None
                } else {
                    Some(Self::Chat { text })
                }
            }
            _ => None,
        }
    }
}

// --- Tiny self-contained JSON parser (supports Objects, Arrays, Strings, Ints, Bools, Null) ---

#[derive(Debug, Clone)]
enum JsonVal {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

impl JsonVal {
    fn get(&self, key: &str) -> Option<&JsonVal> {
        let Self::Obj(entries) = self else {
            return None;
        };
        entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn get_str(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn get_i64(&self, key: &str) -> Option<i64> {
        match self.get(key)? {
            Self::Int(n) => Some(*n),
            _ => None,
        }
    }

    fn get_bool(&self, key: &str) -> Option<bool> {
        match self.get(key)? {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[JsonVal]> {
        match self {
            Self::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.b.len() && self.b[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.b.get(self.pos).copied()
    }

    fn parse_val(&mut self, depth: u8) -> Option<JsonVal> {
        if depth > 16 {
            return None;
        }
        let ch = self.peek()?;
        match ch {
            b'{' => self.parse_obj(depth + 1),
            b'[' => self.parse_arr(depth + 1),
            b'"' => self.parse_str().map(JsonVal::Str),
            b't' if self.b[self.pos..].starts_with(b"true") => {
                self.pos += 4;
                Some(JsonVal::Bool(true))
            }
            b'f' if self.b[self.pos..].starts_with(b"false") => {
                self.pos += 5;
                Some(JsonVal::Bool(false))
            }
            b'n' if self.b[self.pos..].starts_with(b"null") => {
                self.pos += 4;
                Some(JsonVal::Null)
            }
            b'-' | b'0'..=b'9' => self.parse_int().map(JsonVal::Int),
            _ => None,
        }
    }

    fn parse_obj(&mut self, depth: u8) -> Option<JsonVal> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(JsonVal::Obj(entries));
        }
        loop {
            if self.peek()? != b'"' {
                return None;
            }
            let key = self.parse_str()?;
            if self.peek()? != b':' {
                return None;
            }
            self.pos += 1;
            let val = self.parse_val(depth)?;
            entries.push((key, val));
            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Some(JsonVal::Obj(entries));
                }
                _ => return None,
            }
        }
    }

    fn parse_arr(&mut self, depth: u8) -> Option<JsonVal> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some(JsonVal::Arr(items));
        }
        loop {
            let v = self.parse_val(depth)?;
            items.push(v);
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(JsonVal::Arr(items));
                }
                _ => return None,
            }
        }
    }

    fn parse_str(&mut self) -> Option<String> {
        self.skip_ws();
        if *self.b.get(self.pos)? != b'"' {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.b.len() {
            let byte = self.b[self.pos];
            if byte == b'"' {
                self.pos += 1;
                return Some(out);
            }
            if byte == b'\\' {
                self.pos += 1;
                let esc = *self.b.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.b.get(self.pos..self.pos + 4)?).ok()?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        self.pos += 4;
                        if (0xD800..=0xDBFF).contains(&code) {
                            if self.b.get(self.pos..self.pos + 2) == Some(b"\\u") {
                                let lo_hex = std::str::from_utf8(
                                    self.b.get(self.pos + 2..self.pos + 6)?,
                                )
                                .ok()?;
                                let lo = u32::from_str_radix(lo_hex, 16).ok()?;
                                if (0xDC00..=0xDFFF).contains(&lo) {
                                    let cp = 0x10000 + (((code - 0xD800) << 10) | (lo - 0xDC00));
                                    out.push(char::from_u32(cp)?);
                                    self.pos += 6;
                                    continue;
                                }
                            }
                            return None;
                        }
                        out.push(char::from_u32(code)?);
                    }
                    _ => return None,
                }
            } else {
                let s = std::str::from_utf8(&self.b[self.pos..]).ok()?;
                let ch = s.chars().next()?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        None
    }

    fn parse_int(&mut self) -> Option<i64> {
        let start = self.pos;
        if self.b.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.pos < self.b.len() && self.b[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        // Ignore fractional suffix cleanly if a JS float ever slips in
        if self.b.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            while self.pos < self.b.len() && self.b[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            let s = std::str::from_utf8(&self.b[start..self.pos]).ok()?;
            return s.parse::<f64>().ok().map(|f| f.round() as i64);
        }
        let s = std::str::from_utf8(&self.b[start..self.pos]).ok()?;
        s.parse::<i64>().ok()
    }
}

fn parse_json_value(text: &str) -> Option<JsonVal> {
    let mut p = JsonParser {
        b: text.as_bytes(),
        pos: 0,
    };
    let val = p.parse_val(0)?;
    p.skip_ws();
    if p.pos != p.b.len() {
        return None;
    }
    Some(val)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_json_and_relay_frame_roundtrip() {
        let cmd = RoomCmd::CreateOrJoin {
            room_code: Some(" abcd12 ".into()),
            name: "Player \"1\"".into(),
            kart_id: 114,
            kart_folder: "cotton7".into(),
            char_name: "dao".into(),
            room_name: Some("  Drift Club 房间  ".into()),
            password: Some("  secret99 ".into()),
        };
        let encoded = cmd.to_json();
        let decoded = RoomCmd::from_json(&encoded).unwrap();
        assert_eq!(
            decoded,
            RoomCmd::CreateOrJoin {
                room_code: Some("ABCD12".into()),
                name: "Player \"1\"".into(),
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
                room_name: Some("Drift Club 房间".into()),
                password: Some("secret99".into()),
            }
        );

        let snap = RoomSnapshot {
            room_code: "KART1".into(),
            room_name: "Town Speed Lobby".into(),
            has_password: true,
            you_slot: 1,
            owner_slot: 0,
            phase: RoomPhase::Loading,
            race_id: 4,
            server_now_ms: 12_345,
            server_race_start_ms: 0,
            server_now_us: 12_345_678,
            server_race_start_us: 0,
            finish_countdown_end_us: 22_345_678,
            sync_hz: 45,
            winner_slot: Some(0),
            settings: RoomSettings {
                track_id: "ice_R01".into(),
                mode: "speed".into(),
                speed_type: 3,
                ai_count: 2,
            },
            members: vec![
                RoomMember {
                    slot: 0,
                    name: "Host".into(),
                    rp: 2_500,
                    license_level: 4,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                    team: 0,
                    ready: true,
                    loaded: true,
                    is_owner: true,
                    finished: true,
                    finish_time_ms: Some(41_250),
                    in_race: true,
                },
                RoomMember {
                    slot: 1,
                    name: "Guest".into(),
                    rp: 0,
                    license_level: 0,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                    team: 1,
                    ready: false,
                    loaded: false,
                    is_owner: false,
                    finished: false,
                    finish_time_ms: None,
                    in_race: false,
                },
            ],
            notice: Some("Waiting for racers (1/2)...".into()),
        };
        assert_eq!(snap.active_racer_count(), 1);
        assert!(!snap.local_in_active_race());
        assert!(snap.is_waiting_for_match());
        let msg = RoomServerMsg::Snapshot(snap.clone());
        assert_eq!(RoomServerMsg::from_json(&msg.to_json()), Some(msg));

        let loaded_cmd = RoomCmd::ReportLoaded { race_id: 4 };
        assert_eq!(RoomCmd::from_json(&loaded_cmd.to_json()), Some(loaded_cmd));
        let fin_cmd = RoomCmd::ReportFinished {
            race_id: 4,
            finish_time_ms: 41_250,
        };
        assert_eq!(RoomCmd::from_json(&fin_cmd.to_json()), Some(fin_cmd));

        let wired = pack_relay_frame(3, b"\x01\x02\x03");
        assert_eq!(unpack_relay_frame(&wired), Some((3, &b"\x01\x02\x03"[..])));
    }

    #[test]
    fn speed_channel_license_rules_match_authentic_kartrider_tiers() {
        assert_eq!(RoomSettings::default().speed_type, SPEED_CHANNEL_ROOKIE);
        assert_eq!(canonical_speed_type(0), SPEED_CHANNEL_ROOKIE);
        assert_eq!(canonical_speed_type(1), SPEED_CHANNEL_ROOKIE);
        assert_eq!(canonical_speed_type(3), SPEED_CHANNEL_L2);
        assert_eq!(canonical_speed_type(4), SPEED_CHANNEL_L2);
        assert_eq!(canonical_speed_type(2), SPEED_CHANNEL_L1);
        assert_eq!(canonical_speed_type(5), SPEED_CHANNEL_L1);

        assert_eq!(required_license_for_speed_channel(SPEED_CHANNEL_ROOKIE), 0);
        assert_eq!(required_license_for_speed_channel(SPEED_CHANNEL_L2), 4);
        assert_eq!(required_license_for_speed_channel(SPEED_CHANNEL_L1), 5);

        // Unlicensed..L3 (0..=3): Rookie only!
        for lvl in 0..=3u8 {
            assert!(can_enter_speed_channel(lvl, false, SPEED_CHANNEL_ROOKIE));
            assert!(!can_enter_speed_channel(lvl, false, SPEED_CHANNEL_L2));
            assert!(!can_enter_speed_channel(lvl, false, SPEED_CHANNEL_L1));
            assert_eq!(default_speed_channel_for_license(lvl, false), SPEED_CHANNEL_ROOKIE);
            assert_eq!(clamp_speed_channel_for_license(3, lvl, false), SPEED_CHANNEL_ROOKIE);
            assert_eq!(clamp_speed_channel_for_license(5, lvl, false), SPEED_CHANNEL_ROOKIE);
        }

        // L2 License (4): Rookie + L2 Fast unlocked, L1 Pro still locked!
        assert!(can_enter_speed_channel(4, false, SPEED_CHANNEL_ROOKIE));
        assert!(can_enter_speed_channel(4, false, SPEED_CHANNEL_L2));
        assert!(!can_enter_speed_channel(4, false, SPEED_CHANNEL_L1));
        assert_eq!(default_speed_channel_for_license(4, false), SPEED_CHANNEL_L2);
        assert_eq!(clamp_speed_channel_for_license(5, 4, false), SPEED_CHANNEL_L2);

        // L1 License (5) & L1 Master (6): all channels unlocked!
        for lvl in [5u8, 6u8] {
            assert!(can_enter_speed_channel(lvl, false, SPEED_CHANNEL_ROOKIE));
            assert!(can_enter_speed_channel(lvl, false, SPEED_CHANNEL_L2));
            assert!(can_enter_speed_channel(lvl, false, SPEED_CHANNEL_L1));
            assert_eq!(default_speed_channel_for_license(lvl, false), SPEED_CHANNEL_L1);
            assert_eq!(clamp_speed_channel_for_license(5, lvl, false), SPEED_CHANNEL_L1);
        }

        // unlock_all bypasses gating for sandbox/demo modes.
        assert!(can_enter_speed_channel(0, true, SPEED_CHANNEL_L2));
        assert!(can_enter_speed_channel(0, true, SPEED_CHANNEL_L1));
    }

    #[test]
    fn chinese_and_emoji_chat_roundtrip_utf8() {
        let msg = "豆包输入法测试：来一局城镇高速吧！🏁";
        let cmd = RoomCmd::Chat { text: msg.into() };
        assert_eq!(RoomCmd::from_json(&cmd.to_json()), Some(cmd));

        let srv = RoomServerMsg::Chat {
            slot: 2,
            name: "皮蛋".into(),
            text: msg.into(),
        };
        assert_eq!(RoomServerMsg::from_json(&srv.to_json()), Some(srv));

        // Escaped UTF-16 surrogate pair (`\uD83D\uDE02` = 😂) parses cleanly too!
        let escaped = r#"{"cmd":"chat","text":"\u4F60\u597D\uD83D\uDE02"}"#;
        assert_eq!(
            RoomCmd::from_json(escaped),
            Some(RoomCmd::Chat {
                text: "你好😂".into()
            })
        );
    }

    #[test]
    fn room_meta_and_listing_roundtrip_with_backwards_compat() {
        let meta_set = RoomCmd::UpdateRoomMeta {
            room_name: Some("城镇高速漂移房".into()),
            password: Some("1234".into()),
        };
        assert_eq!(RoomCmd::from_json(&meta_set.to_json()), Some(meta_set));

        let meta_clear = RoomCmd::UpdateRoomMeta {
            room_name: Some("".into()),
            password: Some("".into()),
        };
        assert_eq!(RoomCmd::from_json(&meta_clear.to_json()), Some(meta_clear));

        let meta_keep_pw = RoomCmd::UpdateRoomMeta {
            room_name: Some("Pro Room".into()),
            password: None,
        };
        assert_eq!(
            RoomCmd::from_json(&meta_keep_pw.to_json()),
            Some(meta_keep_pw)
        );

        let list = RoomServerMsg::RoomList {
            rooms: vec![RoomListing {
                room_code: "KR1001".into(),
                room_name: "城镇高速漂移房".into(),
                has_password: true,
                owner_name: "Dao".into(),
                track_id: "village_R01".into(),
                mode: "speed".into(),
                speed_type: SPEED_CHANNEL_ROOKIE,
                player_count: 2,
                max_players: 8,
                phase: RoomPhase::Lobby,
            }],
        };
        assert_eq!(RoomServerMsg::from_json(&list.to_json()), Some(list));

        // Legacy RoomList JSON without roomName/hasPassword still decodes cleanly!
        let legacy = r#"{"kind":"roomList","rooms":[{"roomCode":"KR9999","ownerName":"Host","trackId":"ice_R01","mode":"speed","speedType":1,"playerCount":1,"maxPlayers":8,"phase":"lobby"}]}"#;
        let parsed = RoomServerMsg::from_json(legacy).unwrap();
        match parsed {
            RoomServerMsg::RoomList { rooms } => {
                assert_eq!(rooms.len(), 1);
                assert_eq!(rooms[0].room_name, "");
                assert!(!rooms[0].has_password);
            }
            _ => panic!("expected RoomList"),
        }

        // Legacy RoomSnapshot JSON without syncHz defaults cleanly to 60 Hz; low values clamp to 20 Hz.
        let legacy_snap = r#"{"kind":"snapshot","roomCode":"KR1","youSlot":0,"ownerSlot":0,"phase":"racing","raceId":1,"serverNowMs":10,"serverRaceStartMs":5,"settings":{"trackId":"village_R01","mode":"speed","speedType":0,"aiCount":0},"members":[]}"#;
        match RoomServerMsg::from_json(legacy_snap).unwrap() {
            RoomServerMsg::Snapshot(s) => assert_eq!(s.sync_hz, crate::sync::SYNC_MAX_HZ),
            _ => panic!("expected Snapshot"),
        }
        let low_sync_snap = r#"{"kind":"snapshot","roomCode":"KR1","youSlot":0,"ownerSlot":0,"phase":"racing","raceId":1,"serverNowMs":10,"serverRaceStartMs":5,"syncHz":5,"settings":{"trackId":"village_R01","mode":"speed","speedType":0,"aiCount":0},"members":[]}"#;
        match RoomServerMsg::from_json(low_sync_snap).unwrap() {
            RoomServerMsg::Snapshot(s) => assert_eq!(s.sync_hz, crate::sync::SYNC_MIN_CLOSE_HZ),
            _ => panic!("expected Snapshot"),
        }

        // Arbitrary Unicode room names: uncommon Chinese, Japanese, Korean, emoji, quotes, symbols!
        let exotic = "饕餮飙车🔥日本語한국어★\"\\/🏁";
        assert_eq!(normalize_room_name(&format!("  {exotic}\n\t ")), exotic);
        let cmd = RoomCmd::CreateOrJoin {
            room_code: None,
            name: "Dao".into(),
            kart_id: 114,
            kart_folder: "cotton7".into(),
            char_name: "dao".into(),
            room_name: Some(exotic.into()),
            password: Some("密🔒123".into()),
        };
        assert_eq!(RoomCmd::from_json(&cmd.to_json()), Some(cmd));
        let meta = RoomCmd::UpdateRoomMeta {
            room_name: Some(exotic.into()),
            password: None,
        };
        assert_eq!(RoomCmd::from_json(&meta.to_json()), Some(meta));
    }
}
