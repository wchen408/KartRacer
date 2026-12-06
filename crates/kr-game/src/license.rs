//! Driver License (`驾照考试`) catalog parsed directly from KartRider's native VFS assets:
//! - `track/common/challenge.xml` + `track/common/challengeLocale@cn.xml`
//! - `stage/challengeReady/{code}/descript.bml` (minimap, illustration slides, CN descriptions)
//! - `dialog/challengeTip/scene/scene_{Tier}@cn.bml` (Dao's interactive Chinese tutorial slides)
//! - `etc/level/license{0..5}@cn.png` (authentic Chinese Driver License cards)

use std::collections::HashMap;
use std::fmt::Write as _;

use kr_rho::{BinXmlNode, Vfs};
use kr_store::escape_json;

use crate::course::{decode_xml_text, extract_xml_attr};
use crate::mission::{MissionConfig, MissionKind, MissionRivalSpec};
use crate::stage::TeamId;

/// Authentic KartRider Driver License tier (`0 = 无驾照`, `1 = 新手`, `2 = 初级`, `3 = L3`, `4 = L2`, `5 = L1`, `6 = L1大师`).
#[derive(Debug, Clone)]
pub struct LicenseTierMeta {
    pub tier: u8,
    pub key: &'static str,
    pub name_cn: &'static str,
    pub name_en: &'static str,
    pub subtitle_cn: &'static str,
    pub badge_index: u8,
    pub tip_scene_name: Option<&'static str>,
    pub speed_type: u8,
    pub accent_hex: &'static str,
}

pub const LICENSE_TIERS: [LicenseTierMeta; 5] = [
    LicenseTierMeta {
        tier: 1,
        key: "novice",
        name_cn: "新手驾照",
        name_en: "NOVICE",
        subtitle_cn: "掌握基础加速、转向、道具箱与导弹瞄准",
        badge_index: 1,
        tip_scene_name: Some("Novice"),
        speed_type: 0,
        accent_hex: "#28a745",
    },
    LicenseTierMeta {
        tier: 2,
        key: "rookie",
        name_cn: "初级驾照",
        name_en: "ROOKIE",
        subtitle_cn: "精通水炸弹、护盾防御、磁铁吸附与森林计时赛",
        badge_index: 2,
        tip_scene_name: Some("Rookie"),
        speed_type: 0,
        accent_hex: "#1e90ff",
    },
    LicenseTierMeta {
        tier: 3,
        key: "l3",
        name_cn: "L3 驾照",
        name_en: "L3",
        subtitle_cn: "挑战大魔王反向、漂移集气、U型弯与城镇高速计时赛",
        badge_index: 3,
        tip_scene_name: Some("L3"),
        speed_type: 1,
        accent_hex: "#0d6efd",
    },
    LicenseTierMeta {
        tier: 4,
        key: "l2",
        name_cn: "L2 驾照",
        name_en: "L2",
        subtitle_cn: "连续导弹连射、飞跃漂移、追捕海盗船长与沙漠旋转工地",
        badge_index: 4,
        tip_scene_name: Some("L2"),
        speed_type: 2,
        accent_hex: "#7950f2",
    },
    LicenseTierMeta {
        tier: 5,
        key: "l1",
        name_cn: "L1 驾照",
        name_en: "L1",
        subtitle_cn: "巅峰车手终极考验：平衡行驶、连续冰道与太空蜿蜒跑道",
        badge_index: 5,
        tip_scene_name: None,
        speed_type: 3,
        accent_hex: "#f59f00",
    },
];

pub fn license_tier_label_cn(level: u8) -> &'static str {
    match level {
        0 => "无驾照",
        1 => "新手驾照",
        2 => "初级驾照",
        3 => "L3 驾照",
        4 => "L2 驾照",
        5 => "L1 驾照",
        _ => "L1 大师驾照",
    }
}

pub fn license_tier_short_en(level: u8) -> &'static str {
    match level {
        0 => "UNLICENSED",
        1 => "NOVICE",
        2 => "ROOKIE",
        3 => "L3",
        4 => "L2",
        5 => "L1",
        _ => "L1 PRO",
    }
}

/// One coaching slide from `dialog/challengeTip/scene/scene_{Tier}@cn.bml`.
#[derive(Debug, Clone)]
pub struct LicenseTipSlide {
    /// Exam hex code (`"00"`, `"01"`, `"10"`, etc.) if scoped to a specific exam.
    pub exam_code: String,
    pub title: String,
    pub text: String,
    pub image_file: Option<String>,
    pub image2_file: Option<String>,
    pub emotion_file: Option<String>,
}

/// Complete specification of a single Driver License exam (`0x00`..`0x46`).
#[derive(Debug, Clone)]
pub struct LicenseExamSpec {
    pub id: String,
    pub code: String,
    pub tier: u8,
    pub index_in_tier: u8,
    pub is_bonus: bool,
    pub is_license_grant: bool,
    pub grant_license_level: u8,
    pub title_cn: String,
    pub desc1_cn: String,
    pub desc2_cn: String,
    pub pass_msg_cn: String,
    pub require_exam_id: Option<String>,
    pub track_id: String,
    pub laps: i32,
    pub time_limit_ms: u32,
    pub item_slot_cnt: u8,
    pub itemslot0: Option<String>,
    pub itemslot1: Option<String>,
    pub cube_items: Vec<String>,
    pub target_name: Option<String>,
    pub wrong_way_off: bool,
    pub hide_minimap: bool,
    pub show_time_ui: bool,
    pub minimap_file: Option<String>,
    pub slide_files: Vec<String>,
    pub reward_lucci: u32,
    pub reward_rp: u32,
    pub reward_label: String,
    pub reward_kart_id: Option<i16>,
    pub mission_kind: MissionKind,
    pub special_drill: String,
    pub target_hits_needed: u8,
}

impl LicenseExamSpec {
    /// Authentic native Practice Kart tier index (`challengeId >> 4`, `0..=4`) set by
    /// `ChallengeReadyStage::onEnter` (`0x4d9c0f..0x4d9c29` -> `0x4daf70`).
    pub fn practice_level(&self) -> u8 {
        self.tier.saturating_sub(1).min(4)
    }

    /// Authentic mandatory Practice Kart VFS model folder for this exam, verified from
    /// `ChallengeReadyStage::onEnter` (`0x4d9404`: `mov word [ebp-0x28], 0` forces `kartId = 0`)
    /// and `Avatar::getKartName` (`0x5a9530..0x5a95e7`):
    /// - Before passing Rookie bonus `0x17` (`练习用卡丁车升级`): `practice0`..`practice4`.
    /// - After passing `0x17`: `practiceblack0`..`practiceblack4` (G3-engine Black-Stripe Practice Kart).
    pub fn assigned_kart_folder(&self, has_black_practice: bool) -> String {
        let lvl = self.practice_level();
        if has_black_practice {
            format!("practiceblack{lvl}")
        } else {
            format!("practice{lvl}")
        }
    }

    /// Human-readable Simplified Chinese name for the exam's mandatory Practice Kart.
    pub fn assigned_kart_name_cn(&self, has_black_practice: bool) -> String {
        let tier_tag = match self.practice_level() {
            0 => "新手",
            1 => "初级",
            2 => "L3",
            3 => "L2",
            _ => "L1",
        };
        if has_black_practice {
            format!("黑条纹练习车 · {tier_tag} (G3板车)")
        } else {
            format!("{tier_tag}练习车 (板车)")
        }
    }

    /// Human-readable English name for the exam's mandatory Practice Kart.
    pub fn assigned_kart_name_en(&self, has_black_practice: bool) -> String {
        let tier_tag = match self.practice_level() {
            0 => "Novice",
            1 => "Rookie",
            2 => "L3",
            3 => "L2",
            _ => "L1",
        };
        if has_black_practice {
            format!("Black-Stripe Practice · {tier_tag} (G3)")
        } else {
            format!("{tier_tag} Practice Kart")
        }
    }

    /// Builds a runnable [`MissionConfig`] for `RaceWorld` using the baseline Practice Kart
    /// (`practice0`..`practice4`). Pass `has_black_practice = true` via
    /// [`Self::to_mission_config_for_progress`] when the player has cleared bonus exam `0x17`.
    pub fn to_mission_config(&self) -> MissionConfig {
        self.to_mission_config_for_progress(false)
    }

    /// Builds a runnable [`MissionConfig`] for `RaceWorld`, enforcing native `kart_id = 0`
    /// (Practice Kart / 板车) with `practice{tier-1}` or `practiceblack{tier-1}` (if `0x17` passed).
    pub fn to_mission_config_for_progress(&self, has_black_practice: bool) -> MissionConfig {
        let tier_meta = LICENSE_TIERS
            .iter()
            .find(|t| t.tier == self.tier)
            .unwrap_or(&LICENSE_TIERS[0]);

        let mut rivals = Vec::new();
        let mut game_type = if !self.cube_items.is_empty()
            || self.itemslot0.is_some()
            || self.itemslot1.is_some()
            || self.target_hits_needed > 0
            || matches!(
                self.special_drill.as_str(),
                "shield_block" | "waterbomb_escape" | "slot_changer" | "chase_boss" | "team_item"
            ) {
            "item".to_string()
        } else {
            "time".to_string()
        };

        // Configure authentic rivals / target dummies matching `ChallengeItemStage::onEnter`
        // (`0x738600`) & `ChallengeFlagStage` (`0x7b3190`).
        match self.code.as_str() {
            "04" => {
                // 0x04 Missile Practice on village_C005 (`target0`, native `target2.1s`).
                rivals.push(MissionRivalSpec {
                    name: "海盗机器人".into(),
                    char_name: "bazzi".into(),
                    kart_id: 0,
                    difficulty_pt: 0,
                    team: TeamId::Blue,
                    start_lead_m: 68.0,
                    is_target_dummy: true,
                    dummy_name: Some("target0".into()),
                });
            }
            "11" => {
                // 0x11 Water Bomb Practice on village_C108 (`target0`, native `target.1s`).
                rivals.push(MissionRivalSpec {
                    name: "海盗机器人".into(),
                    char_name: "bazzi".into(),
                    kart_id: 0,
                    difficulty_pt: 0,
                    team: TeamId::Blue,
                    start_lead_m: 85.0,
                    is_target_dummy: true,
                    dummy_name: Some("target0".into()),
                });
            }
            "14" | "16" => {
                // 0x14 Magnet / 0x16 Slot Changer on village_C107: stationary `iron` magnet block at `target0` (`0x738600`)!
                rivals.push(MissionRivalSpec {
                    name: "磁铁铁块".into(),
                    char_name: "mos".into(),
                    kart_id: 0,
                    difficulty_pt: 0,
                    team: TeamId::Blue,
                    start_lead_m: 55.0,
                    is_target_dummy: true,
                    dummy_name: Some("target0".into()),
                });
            }
            "17" => {
                // 0x17 Factory Practice Kart Upgrade (`target_scaver` + `target_brodi`, both must be hit per `0x78b430`!).
                rivals.push(MissionRivalSpec {
                    name: "布罗帝机械卫兵".into(),
                    char_name: "brodi".into(),
                    kart_id: 0,
                    difficulty_pt: 0,
                    team: TeamId::Blue,
                    start_lead_m: 45.0,
                    is_target_dummy: true,
                    dummy_name: Some("target_scaver".into()),
                });
                rivals.push(MissionRivalSpec {
                    name: "布罗帝".into(),
                    char_name: "brodi".into(),
                    kart_id: 0,
                    difficulty_pt: 0,
                    team: TeamId::Blue,
                    start_lead_m: 95.0,
                    is_target_dummy: true,
                    dummy_name: Some("target_brodi".into()),
                });
            }
            "26" => {
                // 0x26 Flag Practice on village_C113: Captain Lodumani holds the flag at `target0` (`0x7b3190`)!
                rivals.push(MissionRivalSpec {
                    name: "海盗船长".into(),
                    char_name: "lodumani".into(),
                    kart_id: 20,
                    difficulty_pt: 0,
                    team: TeamId::Blue,
                    start_lead_m: 40.0,
                    is_target_dummy: true,
                    dummy_name: Some("target0".into()),
                });
            }
            "31" => {
                // 0x31 Consecutive Rocket Attack on village_L04_02 (`0x738600`):
                // ALL 5 stationary targets (`target0..target4`) + stationary `iron` magnet block!
                for i in 0..5u8 {
                    rivals.push(MissionRivalSpec {
                        name: format!("海盗机器人 #{}", i + 1),
                        char_name: "lodumani".into(),
                        kart_id: 0,
                        difficulty_pt: 0,
                        team: TeamId::Blue,
                        start_lead_m: 50.0 + (i as f32) * 55.0,
                        is_target_dummy: true,
                        dummy_name: Some(format!("target{i}")),
                    });
                }
                rivals.push(MissionRivalSpec {
                    name: "磁铁铁块".into(),
                    char_name: "mos".into(),
                    kart_id: 0,
                    difficulty_pt: 0,
                    team: TeamId::Blue,
                    start_lead_m: 320.0,
                    is_target_dummy: true,
                    dummy_name: Some("iron".into()),
                });
            }
            "33" => {
                // 0x33 Chase Captain Lodumani on village_C110 (`0x738600`: 1 rival at 52 m/s).
                rivals.push(MissionRivalSpec {
                    name: "海盗船长".into(),
                    char_name: "lodumani".into(),
                    kart_id: 20,
                    difficulty_pt: 105,
                    team: TeamId::Blue,
                    start_lead_m: 55.0,
                    is_target_dummy: false,
                    dummy_name: None,
                });
            }
            "34" => {
                // 0x34 L2 Team Item Practice on village_L04_05 (`0x738600`: 1 Red teammate + 2 Blue enemies).
                rivals.push(MissionRivalSpec {
                    name: "皮蛋队友".into(),
                    char_name: "dizni".into(),
                    kart_id: 8,
                    difficulty_pt: 95,
                    team: TeamId::Red,
                    start_lead_m: 15.0,
                    is_target_dummy: false,
                    dummy_name: None,
                });
                rivals.push(MissionRivalSpec {
                    name: "海盗手下 A".into(),
                    char_name: "bazzi".into(),
                    kart_id: 10,
                    difficulty_pt: 100,
                    team: TeamId::Blue,
                    start_lead_m: 36.0,
                    is_target_dummy: false,
                    dummy_name: None,
                });
                rivals.push(MissionRivalSpec {
                    name: "海盗手下 B".into(),
                    char_name: "lodumani".into(),
                    kart_id: 10,
                    difficulty_pt: 102,
                    team: TeamId::Blue,
                    start_lead_m: 44.0,
                    is_target_dummy: false,
                    dummy_name: None,
                });
            }
            "42" => {
                // 0x42 L1 Team Item Practice on village_C116 (ally Dizni + 2 Blue rivals).
                rivals.push(MissionRivalSpec {
                    name: "黑妞".into(),
                    char_name: "dizni".into(),
                    kart_id: 25,
                    difficulty_pt: 115,
                    team: TeamId::Red,
                    start_lead_m: 12.0,
                    is_target_dummy: false,
                    dummy_name: None,
                });
                rivals.push(MissionRivalSpec {
                    name: "海盗船长".into(),
                    char_name: "lodumani".into(),
                    kart_id: 25,
                    difficulty_pt: 118,
                    team: TeamId::Blue,
                    start_lead_m: 38.0,
                    is_target_dummy: false,
                    dummy_name: None,
                });
                rivals.push(MissionRivalSpec {
                    name: "海盗大副".into(),
                    char_name: "bazzi".into(),
                    kart_id: 25,
                    difficulty_pt: 114,
                    team: TeamId::Blue,
                    start_lead_m: 30.0,
                    is_target_dummy: false,
                    dummy_name: None,
                });
            }
            _ => {}
        }

        if self.code == "25" || self.code == "35" || self.code == "45" || self.code == "46" {
            game_type = "speed".to_string();
        }
        if self.code == "22" || self.code == "24" || self.code == "30" || self.code == "32" {
            game_type = "speed".to_string();
        }

        let objective_text = if !self.desc1_cn.is_empty() {
            if !self.desc2_cn.is_empty() && self.desc1_cn.chars().count() < 24 {
                format!("{} · {}", self.desc1_cn, self.desc2_cn)
            } else {
                self.desc1_cn.clone()
            }
        } else if self.time_limit_ms > 0 {
            format!(
                "在 {} 内冲过终点线",
                format_ms_cn(self.time_limit_ms)
            )
        } else {
            "顺利驾驶赛车冲过终点线".into()
        };

        // Authentic `challenge.xml` `itemslot1` (on `0x16` Slot Changer, slot0=`timeBomb`, slot1=`magnet`!).
        let itemslot1 = self.itemslot1.clone();

        MissionConfig {
            source_kind: "license".into(),
            mission_id: self.id.clone(),
            chapter_id: 0,
            step_id: self.index_in_tier,
            tier: self.tier,
            title: self.title_cn.clone(),
            subtitle: tier_meta.name_cn.into(),
            objective_text,
            kind: self.mission_kind,
            track_id: self.track_id.clone(),
            laps: self.laps.max(1),
            game_type,
            speed_type: tier_meta.speed_type,
            time_limit_ms: self.time_limit_ms,
            checkpoint_bonuses_ms: Vec::new(),
            max_collisions: 0,
            distance_m: 30.0,
            start_offset_ms: 0,
            fixed_kart_id: Some(0),
            fixed_kart_folder: Some(self.assigned_kart_folder(has_black_practice)),
            itemslot0: self.itemslot0.clone(),
            itemslot1,
            cube_items: self.cube_items.clone(),
            item_slot_cnt: self.item_slot_cnt.clamp(1, 2),
            target_hits_needed: self.target_hits_needed,
            target_name: self.target_name.clone(),
            special_drill: self.special_drill.clone(),
            wrong_way_off: self.wrong_way_off,
            hide_minimap: self.hide_minimap,
            rivals,
        }
    }
}

/// Complete Driver License Academy catalog loaded from the game's native `.rho` archives.
#[derive(Debug, Clone, Default)]
pub struct LicenseCatalog {
    pub exams: Vec<LicenseExamSpec>,
    pub tips_by_tier: HashMap<u8, Vec<LicenseTipSlide>>,
}

impl LicenseCatalog {
    pub fn load(vfs: &Vfs) -> Self {
        let mut locale_by_id: HashMap<String, HashMap<String, String>> = HashMap::new();
        if let Ok(bytes) = vfs.read("track/common/challengeLocale@cn.xml") {
            let txt = decode_xml_text(&bytes);
            for line in txt.lines() {
                if !line.contains("<challenge ") {
                    continue;
                }
                let Some(id) = extract_xml_attr(line, "id") else {
                    continue;
                };
                let mut map = HashMap::new();
                for key in [
                    "name",
                    "passMsg",
                    "track",
                    "time",
                    "require",
                    "lucciPrice",
                    "rewardStockId",
                ] {
                    if let Some(v) = extract_xml_attr(line, key) {
                        map.insert(key.to_string(), v.to_string());
                    }
                }
                locale_by_id.insert(id.to_ascii_lowercase(), map);
            }
        }

        let mut exams = Vec::new();
        let mut tier_counters: [u8; 6] = [0; 6];

        if let Ok(bytes) = vfs.read("track/common/challenge.xml") {
            let txt = decode_xml_text(&bytes);
            for line in txt.lines() {
                if !line.contains("<challenge ") {
                    continue;
                }
                let Some(id_raw) = extract_xml_attr(line, "id") else {
                    continue;
                };
                let id_lower = id_raw.to_ascii_lowercase();
                // Skip non-track judgment entry `0x40` (CN locale directly links 0x41 -> require=0x35).
                if extract_xml_attr(line, "judgment").is_some_and(|v| v.eq_ignore_ascii_case("true"))
                {
                    continue;
                }

                let code = id_lower
                    .strip_prefix("0x")
                    .unwrap_or(&id_lower)
                    .to_string();
                let hex_val = u8::from_str_radix(&code, 16).unwrap_or(0);
                let tier = ((hex_val >> 4) + 1).clamp(1, 5);
                let low_nibble = hex_val & 0x0f;

                let loc = locale_by_id.get(&id_lower);
                let track_id = loc
                    .and_then(|m| m.get("track").cloned())
                    .or_else(|| extract_xml_attr(line, "track").map(str::to_string))
                    .unwrap_or_default();
                if track_id.is_empty() {
                    continue;
                }

                let base_time = extract_xml_attr(line, "time")
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .unwrap_or(0);
                // `challengeLocale@cn.xml` `time` is an additive CN balance adjustment
                // (e.g. 0x35 desert_R01 166000+4000=170000, 0x45 northeu_R01 110000+46000=156000).
                let locale_time_delta = loc
                    .and_then(|m| m.get("time"))
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .unwrap_or(0);
                let time_limit_ms = base_time.saturating_add(locale_time_delta);

                let laps = extract_xml_attr(line, "lap")
                    .and_then(|s| s.trim().parse::<i32>().ok())
                    .unwrap_or_else(|| match track_id.as_str() {
                        "northeu_R01" => 2,
                        "forest_R04" => 1,
                        _ => 1,
                    })
                    .max(1);

                let require_exam_id = loc
                    .and_then(|m| m.get("require").cloned())
                    .or_else(|| extract_xml_attr(line, "require").map(str::to_string))
                    .map(|r| r.to_ascii_lowercase());

                let is_license_grant = extract_xml_attr(line, "isGetLicense")
                    .is_some_and(|v| v.eq_ignore_ascii_case("true"));
                let is_bonus = (tier == 2 && low_nibble >= 6)
                    || (tier == 3 && low_nibble >= 6)
                    || (tier == 5 && low_nibble >= 6);
                let grant_license_level = if !is_license_grant {
                    0
                } else if code == "46" {
                    6 // L1 Master
                } else {
                    tier
                };

                let title_cn = loc
                    .and_then(|m| m.get("name").cloned())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| fallback_exam_title_cn(&code));

                let pass_msg_cn = loc
                    .and_then(|m| m.get("passMsg").cloned())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        if is_license_grant {
                            format!(
                                "恭喜通过 {}！您已成功获得 {}！",
                                title_cn,
                                license_tier_label_cn(grant_license_level)
                            )
                        } else {
                            format!("恭喜通过「{title_cn}」！继续挑战下一科目吧！")
                        }
                    });

                let item_slot_cnt = extract_xml_attr(line, "itemSlotCnt")
                    .and_then(|s| s.trim().parse::<u8>().ok())
                    .unwrap_or(2)
                    .clamp(1, 2);
                let itemslot0 = extract_xml_attr(line, "itemslot0").map(str::to_string);
                let itemslot1 = extract_xml_attr(line, "itemslot1").map(str::to_string);
                let cube_items: Vec<String> = extract_xml_attr(line, "cubeItem")
                    .map(|s| {
                        s.split([',', ';'])
                            .map(|x| x.trim().to_string())
                            .filter(|x| !x.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let target_name = extract_xml_attr(line, "targetName").map(str::to_string);
                let wrong_way_off = extract_xml_attr(line, "wrongWayOff")
                    .is_some_and(|v| v.eq_ignore_ascii_case("true"));
                let hide_minimap = extract_xml_attr(line, "hideMiniMap")
                    .is_some_and(|v| v.eq_ignore_ascii_case("true"));
                let show_time_ui = extract_xml_attr(line, "showTimeUI")
                    .map(|v| !v.eq_ignore_ascii_case("false"))
                    .unwrap_or(true);

                // Parse authentic briefing descriptions & slides from `stage/challengeReady/{code}/descript.bml`.
                let (mut desc1_cn, desc2_cn, minimap_file, slide_files) =
                    parse_challenge_ready(vfs, &code);
                if desc1_cn.is_empty() || desc1_cn.chars().all(|c| c == '?' || c.is_whitespace()) {
                    desc1_cn = fallback_exam_desc_cn(&code, time_limit_ms);
                }

                tier_counters[tier as usize] = tier_counters[tier as usize].saturating_add(1);
                let index_in_tier = tier_counters[tier as usize];

                let (mission_kind, special_drill, target_hits_needed) =
                    classify_license_exam(&code, time_limit_ms, itemslot0.is_some(), !cube_items.is_empty());

                let (reward_lucci, reward_rp, reward_label, reward_kart_id) =
                    compute_exam_reward(&code, tier, is_license_grant, grant_license_level);

                exams.push(LicenseExamSpec {
                    id: id_lower,
                    code,
                    tier,
                    index_in_tier,
                    is_bonus,
                    is_license_grant,
                    grant_license_level,
                    title_cn,
                    desc1_cn,
                    desc2_cn,
                    pass_msg_cn,
                    require_exam_id,
                    track_id,
                    laps,
                    time_limit_ms,
                    item_slot_cnt,
                    itemslot0,
                    itemslot1,
                    cube_items,
                    target_name,
                    wrong_way_off,
                    hide_minimap,
                    show_time_ui,
                    minimap_file,
                    slide_files,
                    reward_lucci,
                    reward_rp,
                    reward_label,
                    reward_kart_id,
                    mission_kind,
                    special_drill,
                    target_hits_needed,
                });
            }
        }

        let mut tips_by_tier = HashMap::new();
        for tm in &LICENSE_TIERS {
            if let Some(scene_name) = tm.tip_scene_name {
                let slides = parse_challenge_tips(vfs, scene_name);
                if !slides.is_empty() {
                    tips_by_tier.insert(tm.tier, slides);
                }
            }
        }

        Self {
            exams,
            tips_by_tier,
        }
    }

    pub fn get(&self, exam_id: &str) -> Option<&LicenseExamSpec> {
        let key = exam_id.trim().to_ascii_lowercase();
        self.exams.iter().find(|e| e.id == key || e.code == key)
    }

    pub fn exams_for_tier(&self, tier: u8) -> Vec<&LicenseExamSpec> {
        self.exams.iter().filter(|e| e.tier == tier).collect()
    }

    /// Check if an exam is unlocked given the set of passed exam IDs.
    pub fn is_unlocked(&self, exam: &LicenseExamSpec, passed_ids: &[String]) -> bool {
        let Some(ref req) = exam.require_exam_id else {
            return true;
        };
        passed_ids.iter().any(|p| p.eq_ignore_ascii_case(req))
    }

    /// Serialize full catalog + caller's progress to JSON for `/api/license/catalog`.
    pub fn to_catalog_json(
        &self,
        player_license_level: u8,
        progress: &HashMap<String, (bool, Option<u32>, u32)>,
        unlock_all: bool,
    ) -> String {
        let passed_ids: Vec<String> = progress
            .iter()
            .filter_map(|(k, (passed, _, _))| if *passed { Some(k.clone()) } else { None })
            .collect();

        let mut s = String::with_capacity(16 * 1024);
        let _ = write!(
            s,
            "{{\"licenseLevel\":{},\"licenseLabel\":\"{}\",\"totalExams\":{},\"clearedCount\":{},\"tiers\":[",
            player_license_level,
            license_tier_label_cn(player_license_level),
            self.exams.len(),
            passed_ids.len()
        );
        for (ti, tm) in LICENSE_TIERS.iter().enumerate() {
            if ti > 0 {
                s.push(',');
            }
            let tier_exams = self.exams_for_tier(tm.tier);
            let tier_total = tier_exams.len();
            let tier_cleared = tier_exams
                .iter()
                .filter(|e| progress.get(&e.id).is_some_and(|p| p.0))
                .count();
            let core_total = tier_exams.iter().filter(|e| !e.is_bonus).count();
            let core_cleared = tier_exams
                .iter()
                .filter(|e| !e.is_bonus && progress.get(&e.id).is_some_and(|p| p.0))
                .count();
            let _ = write!(
                s,
                "{{\"tier\":{},\"key\":\"{}\",\"nameCn\":\"{}\",\"nameEn\":\"{}\",\"subtitleCn\":\"{}\",\"badgeIndex\":{},\"accent\":\"{}\",\"earned\":{},\"tierTotal\":{},\"tierCleared\":{},\"coreTotal\":{},\"coreCleared\":{},\"tips\":[",
                tm.tier,
                tm.key,
                escape_json(tm.name_cn),
                tm.name_en,
                escape_json(tm.subtitle_cn),
                tm.badge_index,
                tm.accent_hex,
                player_license_level >= tm.tier,
                tier_total,
                tier_cleared,
                core_total,
                core_cleared
            );
            if let Some(tips) = self.tips_by_tier.get(&tm.tier) {
                for (si, slide) in tips.iter().enumerate() {
                    if si > 0 {
                        s.push(',');
                    }
                    let _ = write!(
                        s,
                        "{{\"examCode\":\"{}\",\"title\":\"{}\",\"text\":\"{}\",\"image\":{},\"image2\":{},\"emotion\":{}}}",
                        escape_json(&slide.exam_code),
                        escape_json(&slide.title),
                        escape_json(&slide.text),
                        match &slide.image_file {
                            Some(f) => format!("\"{}\"", escape_json(f)),
                            None => "null".to_string(),
                        },
                        match &slide.image2_file {
                            Some(f) => format!("\"{}\"", escape_json(f)),
                            None => "null".to_string(),
                        },
                        match &slide.emotion_file {
                            Some(f) => format!("\"{}\"", escape_json(f)),
                            None => "null".to_string(),
                        }
                    );
                }
            }
            s.push_str("]}");
        }
        let has_black_practice = passed_ids.iter().any(|p| p.eq_ignore_ascii_case("0x17"));
        s.push_str("],\"exams\":[");
        for (i, ex) in self.exams.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let (passed, best_ms, attempts) = progress
                .get(&ex.id)
                .copied()
                .unwrap_or((false, None, 0));
            let unlocked = unlock_all || passed || self.is_unlocked(ex, &passed_ids);
            let assigned_folder = ex.assigned_kart_folder(has_black_practice);
            let assigned_name_cn = ex.assigned_kart_name_cn(has_black_practice);
            let assigned_name_en = ex.assigned_kart_name_en(has_black_practice);
            let mission_json = ex.to_mission_config_for_progress(has_black_practice).to_json();
            let _ = write!(
                s,
                "{{\"id\":\"{}\",\"code\":\"{}\",\"tier\":{},\"indexInTier\":{},\"isBonus\":{},\"isLicenseGrant\":{},\"grantLicenseLevel\":{},",
                escape_json(&ex.id),
                escape_json(&ex.code),
                ex.tier,
                ex.index_in_tier,
                ex.is_bonus,
                ex.is_license_grant,
                ex.grant_license_level
            );
            let _ = write!(
                s,
                "\"fixedKartId\":0,\"fixedKartFolder\":\"{}\",\"fixedKartNameCn\":\"{}\",\"fixedKartNameEn\":\"{}\",\"isPracticeBlack\":{},",
                escape_json(&assigned_folder),
                escape_json(&assigned_name_cn),
                escape_json(&assigned_name_en),
                has_black_practice
            );
            let _ = write!(
                s,
                "\"titleCn\":\"{}\",\"desc1Cn\":\"{}\",\"desc2Cn\":\"{}\",\"passMsgCn\":\"{}\",\"trackId\":\"{}\",\"laps\":{},\"timeLimitMs\":{},",
                escape_json(&ex.title_cn),
                escape_json(&ex.desc1_cn),
                escape_json(&ex.desc2_cn),
                escape_json(&ex.pass_msg_cn),
                escape_json(&ex.track_id),
                ex.laps,
                ex.time_limit_ms
            );
            let _ = write!(
                s,
                "\"rewardLucci\":{},\"rewardRp\":{},\"rewardLabel\":\"{}\",\"kindLabel\":\"{}\",",
                ex.reward_lucci,
                ex.reward_rp,
                escape_json(&ex.reward_label),
                ex.mission_kind.label_cn()
            );
            match &ex.minimap_file {
                Some(f) => {
                    let _ = write!(s, "\"minimapFile\":\"{}\",", escape_json(f));
                }
                None => s.push_str("\"minimapFile\":null,"),
            }
            s.push_str("\"slideFiles\":[");
            for (si, sf) in ex.slide_files.iter().enumerate() {
                if si > 0 {
                    s.push(',');
                }
                let _ = write!(s, "\"{}\"", escape_json(sf));
            }
            s.push_str("],");
            let _ = write!(
                s,
                "\"unlocked\":{},\"passed\":{},\"attempts\":{},\"bestTimeMs\":{},\"mission\":{}}}",
                unlocked,
                passed,
                attempts,
                match best_ms {
                    Some(ms) => ms.to_string(),
                    None => "null".to_string(),
                },
                mission_json
            );
        }
        s.push_str("]}");
        s
    }
}

fn parse_challenge_ready(
    vfs: &Vfs,
    code: &str,
) -> (String, String, Option<String>, Vec<String>) {
    let bml_path = format!("stage/challengeReady/{code}/descript.bml");
    let Ok(bytes) = vfs.read(&bml_path) else {
        return (String::new(), String::new(), None, Vec::new());
    };
    let Ok(root) = BinXmlNode::parse(&bytes) else {
        return (String::new(), String::new(), None, Vec::new());
    };

    let mut desc1 = String::new();
    let mut desc2 = String::new();
    if let Some(sb) = root.child("StringBag") {
        for k in sb.children_named("k") {
            let name = k.attr("n").unwrap_or("");
            let cn = k
                .children_named("m")
                .find(|m| m.attr("c") == Some("cn"))
                .and_then(|m| m.attr("v"))
                .unwrap_or("")
                .trim();
            if name == "desc1" && !cn.is_empty() {
                desc1 = polish_cn_text(&cn.replace('|', " "));
            } else if name == "desc2" && !cn.is_empty() {
                desc2 = polish_cn_text(&cn.replace('|', " "));
            }
        }
    }

    let mut minimap_file = None;
    let mut slide_files = Vec::new();
    collect_challenge_textures(vfs, code, &root, false, &mut minimap_file, &mut slide_files);

    // Deduplicate slides while preserving order.
    let mut dedup = Vec::new();
    for f in slide_files {
        if !dedup.contains(&f) {
            dedup.push(f);
        }
    }

    (desc1, desc2, minimap_file, dedup)
}

fn collect_challenge_textures(
    vfs: &Vfs,
    code: &str,
    node: &BinXmlNode,
    in_minimap: bool,
    minimap_file: &mut Option<String>,
    slides: &mut Vec<String>,
) {
    let now_minimap = in_minimap || node.attr("name") == Some("minimap");
    if node.tag == "Panel" {
        if let Some(tex) = node.attr("texture") {
            if let Some(resolved) = resolve_challenge_asset(vfs, code, tex) {
                if now_minimap {
                    if minimap_file.is_none() {
                        *minimap_file = Some(resolved);
                    }
                } else {
                    slides.push(resolved);
                }
            }
        }
    }
    for ch in &node.children {
        collect_challenge_textures(vfs, code, ch, now_minimap, minimap_file, slides);
    }
}

/// Resolves a texture stem from `stage/challengeReady/{code}/descript.bml` to an actual VFS filename.
pub fn resolve_challenge_asset(vfs: &Vfs, code: &str, tex: &str) -> Option<String> {
    let stem = tex.trim();
    if stem.is_empty() {
        return None;
    }
    let base_no_locale = stem.strip_suffix("@zz").unwrap_or(stem);
    let candidates = [
        format!("{base_no_locale}@cn.png"),
        format!("{base_no_locale}@cn.jpg"),
        format!("{stem}.png"),
        format!("{stem}.jpg"),
        format!("{base_no_locale}.png"),
        format!("{base_no_locale}.jpg"),
    ];
    for c in &candidates {
        let full = format!("stage/challengeReady/{code}/{c}");
        if vfs.contains(&full) {
            return Some(c.clone());
        }
    }
    None
}

fn resolve_tip_asset(vfs: &Vfs, tex: &str) -> Option<String> {
    let t = tex.trim();
    if t.is_empty() {
        return None;
    }
    if t.ends_with(".jpg") || t.ends_with(".png") {
        return vfs
            .contains(&format!("dialog/challengeTip/scene/{t}"))
            .then(|| t.to_string());
    }
    for ext in ["jpg", "png"] {
        let fname = format!("{t}.{ext}");
        if vfs.contains(&format!("dialog/challengeTip/scene/{fname}")) {
            return Some(fname);
        }
    }
    None
}

fn parse_challenge_tips(vfs: &Vfs, scene_name: &str) -> Vec<LicenseTipSlide> {
    let path = format!("dialog/challengeTip/scene/scene_{scene_name}@cn.bml");
    let Ok(bytes) = vfs.read(&path) else {
        return Vec::new();
    };
    let Ok(root) = BinXmlNode::parse(&bytes) else {
        return Vec::new();
    };

    let mut slides = Vec::new();
    for step_node in &root.children {
        // Tag names are `step00`, `step01`, `step10`, `step20`, `step30`, etc.
        let exam_code = step_node
            .tag
            .strip_prefix("step")
            .unwrap_or("")
            .to_ascii_lowercase();
        let mut img1: Option<String> = None;
        let mut img2: Option<String> = None;
        let mut emotion: Option<String> = None;
        let mut cur_text = String::new();

        for ch in &step_node.children {
            match ch.tag.as_str() {
                "Img1" => {
                    if let Some(tex) = ch.attr("texture") {
                        img1 = resolve_tip_asset(vfs, tex);
                    }
                }
                "Img2" => {
                    if let Some(tex) = ch.attr("texture") {
                        img2 = resolve_tip_asset(vfs, tex);
                    }
                }
                "Emotion" => {
                    if let Some(tex) = ch.attr("texture") {
                        emotion = resolve_tip_asset(vfs, tex);
                    }
                }
                "Text" | "Msg" => {
                    if let Some(val) = ch.attr("value").or_else(|| ch.attr("string")) {
                        cur_text = normalize_tip_cn(&val.replace('|', "\n"));
                    }
                }
                "Enter" => {
                    if !cur_text.is_empty() {
                        slides.push(LicenseTipSlide {
                            exam_code: exam_code.clone(),
                            title: "皮蛋教练指导".into(),
                            text: std::mem::take(&mut cur_text),
                            image_file: img1.clone(),
                            image2_file: img2.clone(),
                            emotion_file: emotion.clone(),
                        });
                    }
                }
                _ => {}
            }
        }
        if !cur_text.is_empty() {
            slides.push(LicenseTipSlide {
                exam_code,
                title: "皮蛋教练指导".into(),
                text: cur_text,
                image_file: img1,
                image2_file: img2,
                emotion_file: emotion,
            });
        }
    }
    slides
}

fn classify_license_exam(
    code: &str,
    time_limit_ms: u32,
    has_slot0: bool,
    has_cube_override: bool,
) -> (MissionKind, String, u8) {
    match code {
        "00" => (MissionKind::DrivePractice, "basic_controls".into(), 4),
        "01" => (MissionKind::ItemSkill, "item_pickup".into(), 0),
        "02" => (MissionKind::ItemSkill, "booster_use".into(), 0),
        "04" => (MissionKind::ItemSkill, "rocket_target".into(), 1),
        "05" => (MissionKind::ItemSkill, "lucci_coins".into(), 0),
        "11" => (MissionKind::ItemSkill, "waterbomb_target".into(), 1),
        "12" => (MissionKind::ItemSkill, "shield_block".into(), 0),
        "14" => (MissionKind::ItemSkill, "magnet_boost".into(), 1),
        "16" => (MissionKind::ItemSkill, "slot_changer".into(), 1),
        "17" => (MissionKind::ItemSkill, "factory_boss".into(), 2),
        "21" | "41" => (MissionKind::ItemSkill, "devil_run".into(), 0),
        "22" => (MissionKind::TimeAttack, "drift_boost_req".into(), 0),
        "24" | "32" => (MissionKind::TimeAttack, "drift_practice".into(), 0),
        "23" => (MissionKind::ItemSkill, "waterbomb_escape".into(), 0),
        "26" => (MissionKind::ItemSkill, "flag_run".into(), 1),
        "31" => (MissionKind::ItemSkill, "rocket_combo".into(), 5),
        "33" => (MissionKind::RivalDuel, "chase_boss".into(), 0),
        "34" | "42" => (MissionKind::ItemSkill, "team_item".into(), 0),
        _ if time_limit_ms == 0 => (MissionKind::DrivePractice, String::new(), 0),
        _ if has_slot0 || has_cube_override => (MissionKind::ItemSkill, String::new(), 0),
        _ => (MissionKind::TimeAttack, String::new(), 0),
    }
}

fn compute_exam_reward(
    code: &str,
    tier: u8,
    is_license_grant: bool,
    grant_license_level: u8,
) -> (u32, u32, String, Option<i16>) {
    let base_lucci = 250 + (tier as u32) * 150;
    let base_rp = 50 + (tier as u32) * 30;
    if code == "17" {
        return (
            800,
            150,
            "练习车升级奖励 · +800 金币".into(),
            Some(1), // burst1
        );
    }
    if code == "18" {
        return (
            1_000,
            180,
            "黑条纹卡丁车 · +1000 金币".into(),
            Some(2), // cotton1
        );
    }
    if is_license_grant {
        let lucci = 600 + (grant_license_level as u32) * 450;
        let rp = 120 + (grant_license_level as u32) * 80;
        let label = format!(
            "{} + {} 金币",
            license_tier_label_cn(grant_license_level),
            lucci
        );
        return (lucci, rp, label, None);
    }
    (
        base_lucci,
        base_rp,
        format!("+{base_lucci} 金币 · +{base_rp} 经验"),
        None,
    )
}

fn fallback_exam_title_cn(code: &str) -> String {
    match code {
        "46" => "L1 森林发夹大师赛".into(),
        _ => format!("驾照科目 0x{code}"),
    }
}

fn fallback_exam_desc_cn(code: &str, time_limit_ms: u32) -> String {
    match code {
        "46" => "在 02:07.00 内征服森林发夹，赢得 L1 大师荣誉！".into(),
        _ if time_limit_ms > 0 => format!("在 {} 内完成赛道挑战。", format_ms_cn(time_limit_ms)),
        _ => "按方向键操控赛车驶向终点。".into(),
    }
}

pub fn format_ms_cn(ms: u32) -> String {
    let mins = ms / 60_000;
    let secs = (ms % 60_000) / 1000;
    let cs = (ms % 1000) / 10;
    format!("{mins:02}:{secs:02}.{cs:02}")
}

/// Normalizes stray ASCII sentence-ending periods (`.`) and colons (`:`) right after CJK
/// characters into clean fullwidth punctuation (`。`, `：`), while preserving timestamps
/// (`00:10.00`), ellipses (`...`), and ASCII abbreviations.
pub fn polish_cn_text(raw: &str) -> String {
    let chars: Vec<char> = raw.trim().chars().collect();
    let mut out = String::with_capacity(raw.len() + 8);
    for i in 0..chars.len() {
        let c = chars[i];
        let prev_cjk = i > 0 && chars[i - 1] as u32 >= 0x2E80;
        let next_ch = chars.get(i + 1).copied();
        if c == '.' && prev_cjk && next_ch != Some('.') && !next_ch.is_some_and(|n| n.is_ascii_alphanumeric()) {
            out.push('。');
        } else if c == ':' && prev_cjk && !next_ch.is_some_and(|n| n.is_ascii_digit()) {
            out.push('：');
        } else {
            out.push(c);
        }
    }
    out
}

/// Replaces the 6 untranslated Korean lines left inside KartRider CN's `scene_*@cn.bml`
/// (`0x17` Practice Kart Upgrade & `0x26` Flag Mode) with clean Simplified Chinese.
fn normalize_tip_cn(raw: &str) -> String {
    let trimmed = raw.trim();
    let has_hangul = trimmed.chars().any(|c| ('\u{AC00}'..='\u{D7AF}').contains(&c));
    if has_hangul {
        if trimmed.contains("연습카트가 느리게") {
            return "觉得练习用卡丁车速度不够快的话，就来试试这个挑战吧！".into();
        }
        if trimmed.contains("방해하는 NPC") {
            return "击败赛道途中阻挡前进的对手，全力冲向终点吧！".into();
        }
        if trimmed.contains("놀라운 선물이") {
            return "赛道终点正有丰厚的惊喜奖励在等着你哦！".into();
        }
        if trimmed.contains("플래그전") {
            return "跑跑卡丁车的全新乐趣！夺旗赛！！\n夺旗赛不是以冲线名次，而是以夺取赛道上的旗帜来决定胜负的模式。".into();
        }
        if trimmed.contains("로두마니가 플래그를") {
            return "看到赛道中央拿着旗帜的海盗船长了吗？\n使用导弹攻击海盗船长，就能让他掉落旗帜。\n驾驶赛车经过旗帜即可将其拾取！".into();
        }
        if trimmed.contains("포인트 지점으로") {
            return "拿到旗帜后，赶紧驶向赛道的得分点赢取积分吧！得分点有非常醒目的红蓝光柱标记哦！".into();
        }
    }
    polish_cn_text(raw)
}
