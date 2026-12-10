//! Shared player profile, Lucci economy, garage ownership, track record, and leaderboard models
//! + zero-dependency JSON serialization/deserialization (works identically on native & WASM).

use std::fmt::Write as _;

/// Authentic starting Lucci for new rider accounts (0 Lucci, 0 RP — earn Lucci & RP by racing).
pub const STARTER_LUCCI: u32 = 0;

/// Canonical KartRider speed channels matching `Launcher.exe` (`FUN_00414d60`):
/// - `0` (alias `1`): S1 / 初级频道 (Rookie)
/// - `3` (alias `4`): S2 / L2 高速 (Fast)
/// - `5` (alias `2`): S3 / L1 极速 (Pro)
pub const SPEED_CHANNEL_ROOKIE: u8 = 0;
pub const SPEED_CHANNEL_L2: u8 = 3;
pub const SPEED_CHANNEL_L1: u8 = 5;

/// Normalizes any raw `speed_type` (`0..=5`) into its canonical speed channel (`0`, `3`, or `5`).
#[inline]
pub const fn canonical_speed_type(speed_type: u8) -> u8 {
    match speed_type {
        0 | 1 => SPEED_CHANNEL_ROOKIE,
        3 | 4 => SPEED_CHANNEL_L2,
        _ => SPEED_CHANNEL_L1,
    }
}

/// Authentic PopKart / KartRider glove rank derived from cumulative RP (`etc/level/leveltable@cn.xml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GloveRank {
    /// 1-based rank index (1 = Yellow 5-Finger Glove at 0 RP).
    pub level: u16,
    /// Exact original PNG filename stem inside `KartRider/etc/level/{glove_asset}.png`.
    pub glove_asset: &'static str,
    /// Short English rank label (e.g. `"YELLOW 5"`, `"GREEN 3"`, `"BLACK 1"`, `"RAINBOW STAR 5"`).
    pub label: &'static str,
    /// Cumulative RP at which this glove rank began (`0` for level 1).
    pub prev_rp: u32,
    /// RP threshold to advance to the next glove (`None` at max rank).
    pub next_rp: Option<u32>,
}

/// Exact PopKart (`leveltable@cn.xml`) `(next_rp, glove_asset, label)` progression table.
/// `next_rp == u32::MAX` marks the top rank.
const GLOVE_TABLE: &[(u32, &str, &str)] = &[
    (70, "노랑5", "YELLOW 5"),
    (190, "노랑4", "YELLOW 4"),
    (380, "노랑3", "YELLOW 3"),
    (650, "노랑2", "YELLOW 2"),
    (1_120, "노랑1", "YELLOW 1"),
    (1_690, "초록5", "GREEN 5"),
    (2_410, "초록4", "GREEN 4"),
    (3_330, "초록3", "GREEN 3"),
    (4_500, "초록2", "GREEN 2"),
    (6_170, "초록1", "GREEN 1"),
    (7_740, "파랑5", "BLUE 5"),
    (9_460, "파랑4", "BLUE 4"),
    (11_380, "파랑3", "BLUE 3"),
    (13_550, "파랑2", "BLUE 2"),
    (16_220, "파랑1", "BLUE 1"),
    (18_790, "빨강5", "RED 5"),
    (21_520, "빨강4", "RED 4"),
    (24_460, "빨강3", "RED 3"),
    (27_660, "빨강2", "RED 2"),
    (31_360, "빨강1", "RED 1"),
    (34_960, "검정5", "BLACK 5"),
    (38_760, "검정4", "BLACK 4"),
    (42_810, "검정3", "BLACK 3"),
    (47_160, "검정2", "BLACK 2"),
    (52_110, "검정1", "BLACK 1"),
    (57_210, "무지개5", "RAINBOW 5"),
    (62_510, "무지개4", "RAINBOW 4"),
    (68_060, "무지개3", "RAINBOW 3"),
    (73_910, "무지개2", "RAINBOW 2"),
    (80_260, "무지개1", "RAINBOW 1"),
    (85_110, "스타노랑5", "STAR YELLOW 5"),
    (90_010, "스타노랑4", "STAR YELLOW 4"),
    (95_010, "스타노랑3", "STAR YELLOW 3"),
    (100_160, "스타노랑2", "STAR YELLOW 2"),
    (105_510, "스타노랑1", "STAR YELLOW 1"),
    (110_760, "스타초록5", "STAR GREEN 5"),
    (116_210, "스타초록4", "STAR GREEN 4"),
    (121_910, "스타초록3", "STAR GREEN 3"),
    (127_860, "스타초록2", "STAR GREEN 2"),
    (134_310, "스타초록1", "STAR GREEN 1"),
    (140_560, "스타파랑5", "STAR BLUE 5"),
    (147_160, "스타파랑4", "STAR BLUE 4"),
    (154_110, "스타파랑3", "STAR BLUE 3"),
    (161_460, "스타파랑2", "STAR BLUE 2"),
    (169_510, "스타파랑1", "STAR BLUE 1"),
    (177_760, "스타빨강5", "STAR RED 5"),
    (186_310, "스타빨강4", "STAR RED 4"),
    (195_260, "스타빨강3", "STAR RED 3"),
    (204_710, "스타빨강2", "STAR RED 2"),
    (214_660, "스타빨강1", "STAR RED 1"),
    (224_810, "스타검정5", "STAR BLACK 5"),
    (235_210, "스타검정4", "STAR BLACK 4"),
    (245_910, "스타검정3", "STAR BLACK 3"),
    (256_960, "스타검정2", "STAR BLACK 2"),
    (269_010, "스타검정1", "STAR BLACK 1"),
    (282_060, "스타무지개5", "STAR RAINBOW 5"),
    (296_160, "스타무지개4", "STAR RAINBOW 4"),
    (311_360, "스타무지개3", "STAR RAINBOW 3"),
    (327_760, "스타무지개2", "STAR RAINBOW 2"),
    (346_160, "스타무지개1", "STAR RAINBOW 1"),
    (349_560, "노랑별1", "YELLOW STAR 1"),
    (353_010, "노랑별2", "YELLOW STAR 2"),
    (356_510, "노랑별3", "YELLOW STAR 3"),
    (360_110, "노랑별4", "YELLOW STAR 4"),
    (363_810, "노랑별5", "YELLOW STAR 5"),
    (368_010, "초록별1", "GREEN STAR 1"),
    (372_810, "초록별2", "GREEN STAR 2"),
    (378_310, "초록별3", "GREEN STAR 3"),
    (384_610, "초록별4", "GREEN STAR 4"),
    (391_910, "초록별5", "GREEN STAR 5"),
    (399_710, "파랑별1", "BLUE STAR 1"),
    (408_310, "파랑별2", "BLUE STAR 2"),
    (417_910, "파랑별3", "BLUE STAR 3"),
    (428_510, "파랑별4", "BLUE STAR 4"),
    (440_210, "파랑별5", "BLUE STAR 5"),
    (452_410, "빨강별1", "RED STAR 1"),
    (465_610, "빨강별2", "RED STAR 2"),
    (480_310, "빨강별3", "RED STAR 3"),
    (497_010, "빨강별4", "RED STAR 4"),
    (515_710, "빨강별5", "RED STAR 5"),
    (535_410, "검정별1", "BLACK STAR 1"),
    (557_110, "검정별2", "BLACK STAR 2"),
    (581_810, "검정별3", "BLACK STAR 3"),
    (610_510, "검정별4", "BLACK STAR 4"),
    (644_210, "검정별5", "BLACK STAR 5"),
    (679_910, "무지개별1", "RAINBOW STAR 1"),
    (718_610, "무지개별2", "RAINBOW STAR 2"),
    (761_310, "무지개별3", "RAINBOW STAR 3"),
    (809_010, "무지개별4", "RAINBOW STAR 4"),
    (u32::MAX, "무지개별5", "RAINBOW STAR 5"),
];

/// Resolves a player's authentic KartRider glove rank (`手套`) from their cumulative RP/EXP.
pub fn glove_rank_for_rp(rp: u32) -> GloveRank {
    let mut prev_rp = 0u32;
    for (idx, &(next_rp, glove_asset, label)) in GLOVE_TABLE.iter().enumerate() {
        if rp < next_rp || next_rp == u32::MAX {
            return GloveRank {
                level: (idx + 1) as u16,
                glove_asset,
                label,
                prev_rp,
                next_rp: if next_rp == u32::MAX {
                    None
                } else {
                    Some(next_rp)
                },
            };
        }
        prev_rp = next_rp;
    }
    let last = GLOVE_TABLE.len() - 1;
    let last_prev = if last > 0 { GLOVE_TABLE[last - 1].0 } else { 0 };
    GloveRank {
        level: GLOVE_TABLE.len() as u16,
        glove_asset: GLOVE_TABLE[last].1,
        label: GLOVE_TABLE[last].2,
        prev_rp: last_prev,
        next_rp: None,
    }
}

/// Default starting kart (`板车` / Novice Practice Kart, `kart_id = 0`, `practice0`).
pub const DEFAULT_KART_ID: i16 = 0;
pub const DEFAULT_KART_FOLDER: &str = "practice0";

/// Ultra-rare flagship Cotton SRX-9 (`cotton7`, `kart_id = 114`) shop ID & collector price.
pub const COTTON_SRX9_KART_ID: i16 = 114;
pub const COTTON_SRX9_PRICE: u32 = 50_000;

/// Starter karts granted automatically to every new account (`practice0` / 板车 only).
pub const STARTER_KART_IDS: &[i16] = &[DEFAULT_KART_ID];

/// Starter characters granted automatically to every new account.
pub const STARTER_CHARS: &[&str] = &["dao", "bazzi", "dizni"];

/// Price in Lucci to buy a character in My Garage Shop.
pub fn char_shop_price(char_name: &str) -> u32 {
    let lower = char_name.trim().to_ascii_lowercase();
    if STARTER_CHARS.iter().any(|&c| c == lower) {
        return 0;
    }
    match lower.as_str() {
        "marid" | "mos" | "ethi" => 2_000,
        "uni" | "kaphae" => 2_500,
        "neo" | "brodi" | "lodumani" | "taki" => 3_500,
        _ => 2_500,
    }
}

/// Price in Lucci to buy a kart in My Garage Shop based on rarity/era/tier.
pub fn kart_shop_price(kart_id: i16, kart_folder: &str) -> u32 {
    if STARTER_KART_IDS.contains(&kart_id) {
        return 0;
    }
    let f = kart_folder.to_ascii_lowercase();
    if kart_id == COTTON_SRX9_KART_ID || f == "cotton7" {
        return COTTON_SRX9_PRICE;
    }
    if f.contains("z7") || f.contains("7") || kart_id >= 250 {
        5_000
    } else if f.contains("6") || f.contains("sr") || f.contains("pro") || kart_id >= 80 {
        3_000
    } else {
        1_500
    }
}

/// Server-authoritative Lucci & RP rewards for completing a race or Time Attack run.
pub fn compute_race_rewards(
    mode: &str,
    rank: u8,
    is_pb: bool,
    is_server_record: bool,
) -> (u32, u32) {
    let base_lucci = if mode.eq_ignore_ascii_case("time") || mode.eq_ignore_ascii_case("timeattack") {
        220
    } else {
        250
    };
    let rank_bonus = match rank {
        1 => 300,
        2 => 200,
        3 => 120,
        _ => 60,
    };
    let pb_bonus = if is_pb { 500 } else { 0 };
    let wr_bonus = if is_server_record { 1_000 } else { 0 };
    let lucci = base_lucci + rank_bonus + pb_bonus + wr_bonus;
    let rp = 100 + if rank == 1 { 80 } else { 40 } + if is_pb { 60 } else { 0 };
    (lucci, rp)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerTrackBest {
    pub track_id: String,
    pub speed_type: u8,
    pub best_time_ms: u32,
    pub kart_id: i16,
    pub kart_folder: String,
    pub char_name: String,
    pub run_id: i64,
    pub has_ghost: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerProfile {
    pub id: i64,
    pub username: String,
    pub has_password: bool,
    pub lucci: u32,
    pub rp: u32,
    /// Earned Driver License tier (`0=None, 1=Novice, 2=Rookie, 3=L3, 4=L2, 5=L1, 6=L1 Master`).
    pub license_level: u8,
    /// Total Driver License exams passed by this rider.
    pub license_exams_cleared: u32,
    /// Total Story Mode episodes cleared across all chapters.
    pub story_steps_cleared: u32,
    pub equipped_kart_id: i16,
    pub equipped_kart_folder: String,
    pub equipped_char: String,
    pub owned_karts: Vec<i16>,
    pub owned_chars: Vec<String>,
    pub unlock_all: bool,
    pub records: Vec<PlayerTrackBest>,
}

impl PlayerProfile {
    pub fn owns_kart(&self, kart_id: i16) -> bool {
        self.unlock_all
            || STARTER_KART_IDS.contains(&kart_id)
            || self.owned_karts.contains(&kart_id)
    }

    pub fn owns_char(&self, char_name: &str) -> bool {
        let lower = char_name.trim().to_ascii_lowercase();
        self.unlock_all
            || STARTER_CHARS.iter().any(|&c| c == lower)
            || self
                .owned_chars
                .iter()
                .any(|c| c.eq_ignore_ascii_case(&lower))
    }

    /// Strictly level-aware personal best lookup: matches ONLY records belonging to the same
    /// canonical speed channel (`Rookie=0`, `L2=3`, `L1=5`) and never falls back across levels.
    pub fn best_for_track(&self, track_id: &str, speed_type: u8) -> Option<&PlayerTrackBest> {
        let canon = canonical_speed_type(speed_type);
        self.records
            .iter()
            .filter(|r| {
                r.track_id.eq_ignore_ascii_case(track_id)
                    && canonical_speed_type(r.speed_type) == canon
            })
            .min_by_key(|r| r.best_time_ms)
    }

    pub fn to_json(&self) -> String {
        let mut s = String::with_capacity(512);
        let _ = write!(
            s,
            "{{\"id\":{},\"username\":\"{}\",\"hasPassword\":{},\"lucci\":{},\"rp\":{},\"licenseLevel\":{},\"licenseExamsCleared\":{},\"storyStepsCleared\":{},\"equippedKartId\":{},\"equippedKartFolder\":\"{}\",\"equippedChar\":\"{}\",\"unlockAll\":{},\"ownedKarts\":[",
            self.id,
            escape_json(&self.username),
            self.has_password,
            self.lucci,
            self.rp,
            self.license_level,
            self.license_exams_cleared,
            self.story_steps_cleared,
            self.equipped_kart_id,
            escape_json(&self.equipped_kart_folder),
            escape_json(&self.equipped_char),
            self.unlock_all,
        );
        for (i, k) in self.owned_karts.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(s, "{k}");
        }
        s.push_str("],\"ownedChars\":[");
        for (i, c) in self.owned_chars.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(s, "\"{}\"", escape_json(c));
        }
        s.push_str("],\"records\":[");
        for (i, r) in self.records.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(
                s,
                "{{\"trackId\":\"{}\",\"speedType\":{},\"bestTimeMs\":{},\"kartId\":{},\"kartFolder\":\"{}\",\"charName\":\"{}\",\"runId\":{},\"hasGhost\":{}}}",
                escape_json(&r.track_id),
                r.speed_type,
                r.best_time_ms,
                r.kart_id,
                escape_json(&r.kart_folder),
                escape_json(&r.char_name),
                r.run_id,
                r.has_ghost
            );
        }
        s.push_str("]}");
        s
    }

    pub fn from_json(json: &str) -> Option<Self> {
        let id = json_i64(json, "id")?;
        let username = json_str(json, "username")?;
        let has_password = json_bool(json, "hasPassword").unwrap_or(false);
        let lucci = json_i64(json, "lucci").unwrap_or(STARTER_LUCCI as i64).max(0) as u32;
        let rp = json_i64(json, "rp").unwrap_or(0).max(0) as u32;
        let license_level = json_i64(json, "licenseLevel").unwrap_or(0).clamp(0, 6) as u8;
        let license_exams_cleared = json_i64(json, "licenseExamsCleared").unwrap_or(0).max(0) as u32;
        let story_steps_cleared = json_i64(json, "storyStepsCleared").unwrap_or(0).max(0) as u32;
        let equipped_kart_id =
            json_i64(json, "equippedKartId").unwrap_or(DEFAULT_KART_ID as i64) as i16;
        let equipped_kart_folder = json_str(json, "equippedKartFolder")
            .unwrap_or_else(|| DEFAULT_KART_FOLDER.to_string());
        let equipped_char = json_str(json, "equippedChar").unwrap_or_else(|| "dao".to_string());
        let unlock_all = json_bool(json, "unlockAll").unwrap_or(false);
        let owned_karts = json_array_slice(json, "ownedKarts")
            .map(|arr| {
                arr.split(',')
                    .filter_map(|p| p.trim().parse::<i16>().ok())
                    .collect()
            })
            .unwrap_or_default();
        let owned_chars = json_array_slice(json, "ownedChars")
            .map(|arr| parse_json_str_list(arr))
            .unwrap_or_default();
        let mut records = Vec::new();
        if let Some(arr) = json_array_slice(json, "records") {
            for obj in split_json_objects(arr) {
                if let (Some(track_id), Some(best_time_ms)) =
                    (json_str(obj, "trackId"), json_i64(obj, "bestTimeMs"))
                {
                    records.push(PlayerTrackBest {
                        track_id,
                        speed_type: json_i64(obj, "speedType").unwrap_or(3) as u8,
                        best_time_ms: best_time_ms.max(0) as u32,
                        kart_id: json_i64(obj, "kartId").unwrap_or(DEFAULT_KART_ID as i64) as i16,
                        kart_folder: json_str(obj, "kartFolder")
                            .unwrap_or_else(|| DEFAULT_KART_FOLDER.to_string()),
                        char_name: json_str(obj, "charName").unwrap_or_else(|| "dao".to_string()),
                        run_id: json_i64(obj, "runId").unwrap_or(0),
                        has_ghost: json_bool(obj, "hasGhost").unwrap_or(false),
                    });
                }
            }
        }
        Some(Self {
            id,
            username,
            has_password,
            lucci,
            rp,
            license_level,
            license_exams_cleared,
            story_steps_cleared,
            equipped_kart_id,
            equipped_kart_folder,
            equipped_char,
            owned_karts,
            owned_chars,
            unlock_all,
            records,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LicenseProgressRow {
    pub exam_id: String,
    pub passed: bool,
    pub best_time_ms: Option<u32>,
    pub attempts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LicenseCompleteResp {
    pub first_clear: bool,
    pub passed: bool,
    pub license_promoted: bool,
    pub new_license_level: u8,
    pub lucci_delta: u32,
    pub rp_delta: u32,
    pub best_time_ms: Option<u32>,
    pub is_new_best: bool,
    pub reward_kart_granted: Option<i16>,
    pub profile: PlayerProfile,
}

impl LicenseCompleteResp {
    pub fn to_json(&self, pass_msg: &str) -> String {
        let mut s = String::with_capacity(640);
        let _ = write!(
            s,
            "{{\"ok\":true,\"passed\":{},\"firstClear\":{},\"licensePromoted\":{},\"newLicenseLevel\":{},\"lucciDelta\":{},\"rpDelta\":{},\"isNewBest\":{},\"bestTimeMs\":{},\"rewardKartGranted\":{},\"passMsg\":\"{}\",\"profile\":{}}}",
            self.passed,
            self.first_clear,
            self.license_promoted,
            self.new_license_level,
            self.lucci_delta,
            self.rp_delta,
            self.is_new_best,
            match self.best_time_ms {
                Some(ms) => ms.to_string(),
                None => "null".to_string(),
            },
            match self.reward_kart_granted {
                Some(k) => k.to_string(),
                None => "null".to_string(),
            },
            escape_json(pass_msg),
            self.profile.to_json()
        );
        s
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryProgressRow {
    pub chapter_id: u8,
    pub step_id: u8,
    pub cleared: bool,
    pub best_time_ms: Option<u32>,
    pub attempts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryCompleteResp {
    pub first_clear: bool,
    pub cleared: bool,
    pub chapter_newly_cleared: bool,
    pub lucci_delta: u32,
    pub rp_delta: u32,
    pub best_time_ms: Option<u32>,
    pub is_new_best: bool,
    pub profile: PlayerProfile,
}

impl StoryCompleteResp {
    pub fn to_json(&self) -> String {
        let mut s = String::with_capacity(640);
        let _ = write!(
            s,
            "{{\"ok\":true,\"cleared\":{},\"firstClear\":{},\"chapterNewlyCleared\":{},\"lucciDelta\":{},\"rpDelta\":{},\"isNewBest\":{},\"bestTimeMs\":{},\"profile\":{}}}",
            self.cleared,
            self.first_clear,
            self.chapter_newly_cleared,
            self.lucci_delta,
            self.rp_delta,
            self.is_new_best,
            match self.best_time_ms {
                Some(ms) => ms.to_string(),
                None => "null".to_string(),
            },
            self.profile.to_json()
        );
        s
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackLeaderboardEntry {
    pub rank: u32,
    pub username: String,
    pub best_time_ms: u32,
    pub kart_id: i16,
    pub kart_folder: String,
    pub char_name: String,
    pub run_id: i64,
    pub has_ghost: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceRunRecord {
    pub run_id: i64,
    pub username: String,
    pub track_id: String,
    pub mode: String,
    pub speed_type: u8,
    pub kart_id: i16,
    pub kart_folder: String,
    pub char_name: String,
    pub finish_time_ms: u32,
    pub lap_splits_ms: Vec<u32>,
    pub rank: u8,
    pub lucci_earned: u32,
    pub rp_earned: u32,
    pub is_pb: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackLeaderboard {
    pub track_id: String,
    pub speed_type: u8,
    pub personal_best: Option<PlayerTrackBest>,
    pub top_records: Vec<TrackLeaderboardEntry>,
    pub recent_runs: Vec<RaceRunRecord>,
}

impl TrackLeaderboard {
    pub fn to_json(&self) -> String {
        let mut s = String::with_capacity(512);
        let _ = write!(
            s,
            "{{\"trackId\":\"{}\",\"speedType\":{},\"personalBest\":",
            escape_json(&self.track_id),
            self.speed_type
        );
        if let Some(ref pb) = self.personal_best {
            let _ = write!(
                s,
                "{{\"trackId\":\"{}\",\"speedType\":{},\"bestTimeMs\":{},\"kartId\":{},\"kartFolder\":\"{}\",\"charName\":\"{}\",\"runId\":{},\"hasGhost\":{}}}",
                escape_json(&pb.track_id),
                pb.speed_type,
                pb.best_time_ms,
                pb.kart_id,
                escape_json(&pb.kart_folder),
                escape_json(&pb.char_name),
                pb.run_id,
                pb.has_ghost
            );
        } else {
            s.push_str("null");
        }
        s.push_str(",\"topRecords\":[");
        for (i, e) in self.top_records.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(
                s,
                "{{\"rank\":{},\"username\":\"{}\",\"bestTimeMs\":{},\"kartId\":{},\"kartFolder\":\"{}\",\"charName\":\"{}\",\"runId\":{},\"hasGhost\":{},\"updatedAt\":{}}}",
                e.rank,
                escape_json(&e.username),
                e.best_time_ms,
                e.kart_id,
                escape_json(&e.kart_folder),
                escape_json(&e.char_name),
                e.run_id,
                e.has_ghost,
                e.updated_at
            );
        }
        s.push_str("],\"recentRuns\":[");
        for (i, r) in self.recent_runs.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(
                s,
                "{{\"runId\":{},\"username\":\"{}\",\"trackId\":\"{}\",\"mode\":\"{}\",\"speedType\":{},\"kartId\":{},\"kartFolder\":\"{}\",\"charName\":\"{}\",\"finishTimeMs\":{},\"lapSplitsMs\":[",
                r.run_id,
                escape_json(&r.username),
                escape_json(&r.track_id),
                escape_json(&r.mode),
                r.speed_type,
                r.kart_id,
                escape_json(&r.kart_folder),
                escape_json(&r.char_name),
                r.finish_time_ms
            );
            for (j, sp) in r.lap_splits_ms.iter().enumerate() {
                if j > 0 {
                    s.push(',');
                }
                let _ = write!(s, "{sp}");
            }
            let _ = write!(
                s,
                "],\"rank\":{},\"lucciEarned\":{},\"rpEarned\":{},\"isPb\":{},\"createdAt\":{}}}",
                r.rank, r.lucci_earned, r.rp_earned, r.is_pb, r.created_at
            );
        }
        s.push_str("]}");
        s
    }

    pub fn from_json(json: &str) -> Option<Self> {
        let track_id = json_str(json, "trackId")?;
        let speed_type = json_i64(json, "speedType").unwrap_or(3) as u8;
        let personal_best = json_object_slice(json, "personalBest").and_then(|obj| {
            Some(PlayerTrackBest {
                track_id: json_str(obj, "trackId").unwrap_or_else(|| track_id.clone()),
                speed_type: json_i64(obj, "speedType").unwrap_or(speed_type as i64) as u8,
                best_time_ms: json_i64(obj, "bestTimeMs")?.max(0) as u32,
                kart_id: json_i64(obj, "kartId").unwrap_or(DEFAULT_KART_ID as i64) as i16,
                kart_folder: json_str(obj, "kartFolder")
                    .unwrap_or_else(|| DEFAULT_KART_FOLDER.to_string()),
                char_name: json_str(obj, "charName").unwrap_or_else(|| "dao".to_string()),
                run_id: json_i64(obj, "runId").unwrap_or(0),
                has_ghost: json_bool(obj, "hasGhost").unwrap_or(false),
            })
        });
        let mut top_records = Vec::new();
        if let Some(arr) = json_array_slice(json, "topRecords") {
            for obj in split_json_objects(arr) {
                if let (Some(username), Some(best_time_ms)) =
                    (json_str(obj, "username"), json_i64(obj, "bestTimeMs"))
                {
                    top_records.push(TrackLeaderboardEntry {
                        rank: json_i64(obj, "rank").unwrap_or((top_records.len() + 1) as i64) as u32,
                        username,
                        best_time_ms: best_time_ms.max(0) as u32,
                        kart_id: json_i64(obj, "kartId").unwrap_or(DEFAULT_KART_ID as i64) as i16,
                        kart_folder: json_str(obj, "kartFolder")
                            .unwrap_or_else(|| DEFAULT_KART_FOLDER.to_string()),
                        char_name: json_str(obj, "charName").unwrap_or_else(|| "dao".to_string()),
                        run_id: json_i64(obj, "runId").unwrap_or(0),
                        has_ghost: json_bool(obj, "hasGhost").unwrap_or(false),
                        updated_at: json_i64(obj, "updatedAt").unwrap_or(0),
                    });
                }
            }
        }
        Some(Self {
            track_id,
            speed_type,
            personal_best,
            top_records,
            recent_runs: Vec::new(),
        })
    }
}

#[derive(Debug, Clone)]
pub struct SubmitRunReq {
    pub track_id: String,
    pub mode: String,
    pub speed_type: u8,
    pub kart_id: i16,
    pub kart_folder: String,
    pub char_name: String,
    pub finish_time_ms: u32,
    pub lap_splits_ms: Vec<u32>,
    pub rank: u8,
    pub ghost_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct SubmitRunResp {
    pub run_id: i64,
    pub is_pb: bool,
    pub is_server_record: bool,
    pub lucci_earned: u32,
    pub rp_earned: u32,
    pub profile: PlayerProfile,
}

impl SubmitRunResp {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"runId\":{},\"isPb\":{},\"isServerRecord\":{},\"lucciEarned\":{},\"rpEarned\":{},\"profile\":{}}}",
            self.run_id,
            self.is_pb,
            self.is_server_record,
            self.lucci_earned,
            self.rp_earned,
            self.profile.to_json()
        )
    }
}

// ---------------------------------------------------------------------------
// Minimal zero-dependency JSON helpers (shared by native server & WASM client)
// ---------------------------------------------------------------------------

pub fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

pub fn json_str(json: &str, key: &str) -> Option<String> {
    let rest = find_json_value(json, key)?;
    if !rest.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = rest[1..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => {
                if let Some(esc) = chars.next() {
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        other => out.push(other),
                    }
                }
            }
            other => out.push(other),
        }
    }
    None
}

pub fn json_i64(json: &str, key: &str) -> Option<i64> {
    let rest = find_json_value(json, key)?;
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '-'))
        .unwrap_or(rest.len());
    rest[..end].parse::<i64>().ok()
}

pub fn json_bool(json: &str, key: &str) -> Option<bool> {
    let rest = find_json_value(json, key)?;
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

pub fn json_u32_array(json: &str, key: &str) -> Vec<u32> {
    json_array_slice(json, key)
        .map(|arr| {
            arr.split(',')
                .filter_map(|p| p.trim().parse::<u32>().ok())
                .collect()
        })
        .unwrap_or_default()
}

pub fn json_array_slice<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let rest = find_json_value(json, key)?;
    if !rest.starts_with('[') {
        return None;
    }
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for (idx, b) in rest.bytes().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest[1..idx]);
                }
            }
            _ => {}
        }
    }
    None
}

pub fn json_object_slice<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let rest = find_json_value(json, key)?;
    if !rest.starts_with('{') {
        return None;
    }
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for (idx, b) in rest.bytes().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest[..=idx]);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_json_value<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\"");
    let bytes = json.as_bytes();
    let mut i = 0usize;
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'{' || b == b'[' {
            depth += 1;
            i += 1;
            continue;
        }
        if b == b'}' || b == b']' {
            depth -= 1;
            i += 1;
            continue;
        }
        if b == b'"' {
            if depth == 1 && json[i..].starts_with(&pat) {
                let after = json[i + pat.len()..].trim_start();
                if let Some(val) = after.strip_prefix(':') {
                    return Some(val.trim_start());
                }
            }
            in_str = true;
            i += 1;
            continue;
        }
        i += 1;
    }
    None
}

fn split_json_objects(arr: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = None;
    let mut in_str = false;
    let mut esc = false;
    for (idx, b) in arr.bytes().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                if depth == 0 {
                    start = Some(idx);
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(s) = start.take() {
                        out.push(&arr[s..=idx]);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn parse_json_str_list(arr: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = arr.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut s = String::new();
            while let Some(ch) = chars.next() {
                match ch {
                    '"' => break,
                    '\\' => {
                        if let Some(e) = chars.next() {
                            s.push(e);
                        }
                    }
                    other => s.push(other),
                }
            }
            out.push(s);
        }
    }
    out
}
