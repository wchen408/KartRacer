//! Generic data-driven Driver License Academy engine loaded from `content/licenses.json`
//! and localized via `content/locales/campaign/<lang>.json`.
//!
//! Zero license tiers, exam rules, rivals, or localized strings are hardcoded in source.

use std::collections::HashMap;
use std::fmt::Write as _;

use kr_rho::Vfs;
use kr_store::{LocaleTable, escape_json};
#[cfg(not(target_arch = "wasm32"))]
use kr_store::{JsonValue, load_content_json};

use crate::campaign_i18n::campaign_locales;
use crate::mission::{MissionConfig, MissionKind, MissionRivalSpec};
use crate::stage::TeamId;

#[cfg(not(target_arch = "wasm32"))]
const EMBED_LICENSES_JSON: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/licenses.json"));

/// One Driver License level descriptor (`0..=7`) loaded from `content/licenses.json`.
#[derive(Debug, Clone)]
pub struct LicenseLevelMeta {
    pub level: u8,
    pub label_key: String,
    pub short_key: String,
}

/// Practice Kart naming & upgrade rules loaded from `content/licenses.json`.
#[derive(Debug, Clone)]
pub struct PracticeKartRules {
    pub base_folder_prefix: String,
    pub upgraded_folder_prefix: String,
    pub upgrade_exam_id: String,
    pub base_name_key: String,
    pub upgraded_name_key: String,
    pub tier_tag_keys: Vec<String>,
}

impl Default for PracticeKartRules {
    fn default() -> Self {
        Self {
            base_folder_prefix: "practice".into(),
            upgraded_folder_prefix: "practiceblack".into(),
            upgrade_exam_id: "0x17".into(),
            base_name_key: "license.practiceKart.base".into(),
            upgraded_name_key: "license.practiceKart.upgraded".into(),
            tier_tag_keys: (0..5)
                .map(|i| format!("license.practiceKart.tier.{i}"))
                .collect(),
        }
    }
}

/// Metadata for one Driver License tier loaded from `content/licenses.json`.
#[derive(Debug, Clone)]
pub struct LicenseTierMeta {
    pub tier: u8,
    pub key: String,
    pub name_key: String,
    pub short_name_key: String,
    pub subtitle_key: String,
    pub badge_index: u8,
    pub tip_scene_name: Option<String>,
    pub speed_type: u8,
    pub accent_hex: String,
}

/// One coaching slide loaded from `content/licenses.json`.
#[derive(Debug, Clone)]
pub struct LicenseTipSlide {
    pub exam_code: String,
    pub title_key: String,
    pub text_key: String,
    pub title: String,
    pub text: String,
    pub image_file: Option<String>,
    pub image2_file: Option<String>,
    pub emotion_file: Option<String>,
}

/// Rival / target dummy entry configured in `content/licenses.json`.
#[derive(Debug, Clone)]
pub struct LicenseRivalTemplate {
    pub name_key: String,
    pub char_name: String,
    pub kart_id: i16,
    pub difficulty_pt: u32,
    pub team: TeamId,
    pub start_lead_m: f32,
    pub is_target_dummy: bool,
    pub dummy_name: Option<String>,
    /// Explicit AI cruise speed (m/s) from the original challenge data (see
    /// `MissionRivalSpec::explicit_speed_ms`); `None` = derive from `difficulty_pt`.
    pub explicit_speed_ms: Option<f32>,
}

/// Complete specification of a single Driver License exam loaded from `content/licenses.json`.
#[derive(Debug, Clone)]
pub struct LicenseExamSpec {
    pub id: String,
    pub code: String,
    pub tier: u8,
    pub speed_type: u8,
    pub index_in_tier: u8,
    pub is_bonus: bool,
    pub is_license_grant: bool,
    pub grant_license_level: u8,
    pub title_key: String,
    pub desc1_key: String,
    pub desc2_key: String,
    pub pass_msg_key: String,
    pub reward_label_key: String,
    /// Default-locale resolved fields (for direct callers & tests).
    pub title_cn: String,
    pub desc1_cn: String,
    pub desc2_cn: String,
    pub pass_msg_cn: String,
    pub require_exam_id: Option<String>,
    pub track_id: String,
    pub laps: i32,
    pub game_type: String,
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
    /// Ordered arch/gate fractions along the loop (`checkPoint` list, `0..=1`).
    pub gate_progress: Vec<f32>,
    /// Number of arches the rider must pass in order (`mission_count`); `0` = no gate check.
    pub gate_count: u8,
    /// The guide arrow points at the next arch only while fewer than this many arches have been
    /// dealt with (`challenge.xml` `disappearArrowIdx`); `0` = no guide arrow.
    pub arrow_gate_limit: u8,
    pub rivals: Vec<LicenseRivalTemplate>,
    pub practice_rules: PracticeKartRules,
}

impl LicenseExamSpec {
    /// Practice Kart tier index (`0..=4`).
    pub fn practice_level(&self) -> u8 {
        self.tier.saturating_sub(1).min(4)
    }

    /// Mandatory Practice Kart VFS folder (`practice0..4` or `practiceblack0..4`).
    pub fn assigned_kart_folder(&self, has_black_practice: bool) -> String {
        let lvl = self.practice_level();
        let prefix = if has_black_practice {
            &self.practice_rules.upgraded_folder_prefix
        } else {
            &self.practice_rules.base_folder_prefix
        };
        format!("{prefix}{lvl}")
    }

    /// Localized Practice Kart display name for any language code.
    pub fn assigned_kart_name_for_lang(&self, lang: &str, has_black_practice: bool) -> String {
        let loc = campaign_locales();
        let idx = (self.practice_level() as usize).min(self.practice_rules.tier_tag_keys.len().saturating_sub(1));
        let tier_tag = self
            .practice_rules
            .tier_tag_keys
            .get(idx)
            .map(|k| loc.get(lang, k))
            .unwrap_or("");
        let tpl_key = if has_black_practice {
            &self.practice_rules.upgraded_name_key
        } else {
            &self.practice_rules.base_name_key
        };
        loc.fmt(lang, tpl_key, &[("tier", tier_tag)])
    }

    pub fn assigned_kart_name_cn(&self, has_black_practice: bool) -> String {
        self.assigned_kart_name_for_lang("zh-CN", has_black_practice)
    }

    pub fn assigned_kart_name_en(&self, has_black_practice: bool) -> String {
        self.assigned_kart_name_for_lang("en", has_black_practice)
    }

    /// Localized pass message for `lang`.
    pub fn pass_msg_for_lang(&self, lang: &str) -> String {
        campaign_locales()
            .get_or(lang, &self.pass_msg_key, &self.pass_msg_cn)
            .to_string()
    }

    /// Builds a runnable [`MissionConfig`] using the baseline Practice Kart.
    pub fn to_mission_config(&self) -> MissionConfig {
        self.to_mission_config_for_lang("zh-CN", false)
    }

    /// Builds a runnable [`MissionConfig`] in the default locale with upgrade state.
    pub fn to_mission_config_for_progress(&self, has_black_practice: bool) -> MissionConfig {
        self.to_mission_config_for_lang("zh-CN", has_black_practice)
    }

    /// Builds a runnable [`MissionConfig`] localized for `lang`.
    pub fn to_mission_config_for_lang(&self, lang: &str, has_black_practice: bool) -> MissionConfig {
        let loc = campaign_locales();
        let title = loc.get_or(lang, &self.title_key, &self.title_cn).to_string();
        let desc1 = loc.get_or(lang, &self.desc1_key, &self.desc1_cn);
        let desc2 = loc.get_or(lang, &self.desc2_key, &self.desc2_cn);
        let tier_name_key = format!("license.tier.{}.name", self.tier);
        let subtitle = loc.get(lang, &tier_name_key).to_string();

        let objective_text = if !desc1.is_empty() {
            if !desc2.is_empty() && desc1.chars().count() < 24 {
                format!("{desc1} · {desc2}")
            } else {
                desc1.to_string()
            }
        } else {
            title.clone()
        };

        let rivals: Vec<MissionRivalSpec> = self
            .rivals
            .iter()
            .map(|r| MissionRivalSpec {
                name: loc.get_or(lang, &r.name_key, &r.char_name).to_string(),
                char_name: r.char_name.clone(),
                kart_id: r.kart_id,
                difficulty_pt: r.difficulty_pt,
                team: r.team,
                start_lead_m: r.start_lead_m,
                is_target_dummy: r.is_target_dummy,
                dummy_name: r.dummy_name.clone(),
                explicit_speed_ms: r.explicit_speed_ms,
            })
            .collect();

        MissionConfig {
            source_kind: "license".into(),
            mission_id: self.id.clone(),
            chapter_id: 0,
            step_id: self.index_in_tier,
            tier: self.tier,
            title,
            subtitle,
            objective_text,
            kind: self.mission_kind,
            track_id: self.track_id.clone(),
            laps: self.laps.max(1),
            game_type: self.game_type.clone(),
            speed_type: self.speed_type,
            time_limit_ms: self.time_limit_ms,
            checkpoint_bonuses_ms: Vec::new(),
            gate_progress: self.gate_progress.clone(),
            gate_count: self.gate_count,
            arrow_gate_limit: self.arrow_gate_limit,
            max_collisions: 0,
            distance_m: 30.0,
            start_offset_ms: 0,
            fixed_kart_id: Some(0),
            fixed_kart_folder: Some(self.assigned_kart_folder(has_black_practice)),
            itemslot0: self.itemslot0.clone(),
            itemslot1: self.itemslot1.clone(),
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

/// Complete Driver License Academy catalog loaded from `content/licenses.json`.
#[derive(Debug, Clone, Default)]
pub struct LicenseCatalog {
    pub levels: Vec<LicenseLevelMeta>,
    pub practice_rules: PracticeKartRules,
    pub tiers: Vec<LicenseTierMeta>,
    pub exams: Vec<LicenseExamSpec>,
    pub tips_by_tier: HashMap<u8, Vec<LicenseTipSlide>>,
}

impl LicenseCatalog {
    /// Loads the Driver License catalog from `content/licenses.json`.
    pub fn load_content() -> Self {
        Self::load_with_locales(campaign_locales())
    }

    /// Backwards-compatible entry point (now loads generically from `content/licenses.json`).
    pub fn load(_vfs: &Vfs) -> Self {
        Self::load_content()
    }

    /// Loads the Driver License catalog resolving default fields via `locales`.
    pub fn load_with_locales(locales: &LocaleTable) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Ok(root) = load_content_json("licenses.json", EMBED_LICENSES_JSON) else {
                return Self::default();
            };
            parse_licenses_json(&root, locales)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = locales;
            Self::default()
        }
    }

    pub fn tiers(&self) -> &[LicenseTierMeta] {
        &self.tiers
    }

    /// Resolves localized label for a player's license level (`0..=7`) in `lang`.
    pub fn level_label<'a>(&self, level: u8, lang: &'a str) -> String {
        let loc = campaign_locales();
        if let Some(meta) = self.levels.iter().find(|l| l.level == level) {
            return loc.get(lang, &meta.label_key).to_string();
        }
        if let Some(last) = self.levels.last() {
            return loc.get(lang, &last.label_key).to_string();
        }
        format!("L{level}")
    }

    pub fn get(&self, exam_id: &str) -> Option<&LicenseExamSpec> {
        let key = exam_id.trim().to_ascii_lowercase();
        self.exams.iter().find(|e| e.id == key || e.code == key)
    }

    pub fn exams_for_tier(&self, tier: u8) -> Vec<&LicenseExamSpec> {
        self.exams.iter().filter(|e| e.tier == tier).collect()
    }

    pub fn is_unlocked(&self, exam: &LicenseExamSpec, passed_ids: &[String]) -> bool {
        let Some(ref req) = exam.require_exam_id else {
            return true;
        };
        passed_ids.iter().any(|p| p.eq_ignore_ascii_case(req))
    }

    /// Serialize full catalog + caller's progress in default locale.
    pub fn to_catalog_json(
        &self,
        player_license_level: u8,
        progress: &HashMap<String, (bool, Option<u32>, u32)>,
        unlock_all: bool,
    ) -> String {
        self.to_catalog_json_for_lang("zh-CN", player_license_level, progress, unlock_all)
    }

    /// Serialize full catalog + caller's progress localized for `lang`.
    pub fn to_catalog_json_for_lang(
        &self,
        lang: &str,
        player_license_level: u8,
        progress: &HashMap<String, (bool, Option<u32>, u32)>,
        unlock_all: bool,
    ) -> String {
        let loc = campaign_locales();
        let canon_lang = loc.normalize_lang(lang);
        let passed_ids: Vec<String> = progress
            .iter()
            .filter_map(|(k, (passed, _, _))| if *passed { Some(k.clone()) } else { None })
            .collect();

        let license_label = self.level_label(player_license_level, canon_lang);

        let mut s = String::with_capacity(20 * 1024);
        let _ = write!(
            s,
            "{{\"lang\":\"{}\",\"licenseLevel\":{},\"licenseLabel\":\"{}\",\"levelLabels\":{{",
            escape_json(canon_lang),
            player_license_level,
            escape_json(&license_label),
        );
        for (li, lm) in self.levels.iter().enumerate() {
            if li > 0 {
                s.push(',');
            }
            let lbl = loc.get(canon_lang, &lm.label_key);
            let _ = write!(s, "\"{}\":\"{}\"", lm.level, escape_json(lbl));
        }
        let _ = write!(
            s,
            "}},\"totalExams\":{},\"clearedCount\":{},\"tiers\":[",
            self.exams.len(),
            passed_ids.len()
        );
        for (ti, tm) in self.tiers.iter().enumerate() {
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

            let name_loc = loc.get(canon_lang, &tm.name_key);
            let sub_loc = loc.get(canon_lang, &tm.subtitle_key);
            let name_cn = loc.get("zh-CN", &tm.name_key);
            let name_en = loc.get("en", &tm.short_name_key);
            let sub_cn = loc.get("zh-CN", &tm.subtitle_key);

            let earned_level = tier_exams
                .iter()
                .filter(|e| e.is_license_grant && !e.is_bonus)
                .map(|e| e.grant_license_level)
                .max()
                .unwrap_or(tm.tier);

            let _ = write!(
                s,
                "{{\"tier\":{},\"key\":\"{}\",\"name\":\"{}\",\"subtitle\":\"{}\",\"nameCn\":\"{}\",\"nameEn\":\"{}\",\"subtitleCn\":\"{}\",\"badgeIndex\":{},\"accent\":\"{}\",\"earned\":{},\"tierTotal\":{},\"tierCleared\":{},\"coreTotal\":{},\"coreCleared\":{},\"tips\":[",
                tm.tier,
                escape_json(&tm.key),
                escape_json(name_loc),
                escape_json(sub_loc),
                escape_json(name_cn),
                escape_json(name_en),
                escape_json(sub_cn),
                tm.badge_index,
                escape_json(&tm.accent_hex),
                player_license_level >= earned_level,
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
                    let tip_title = loc.get_or(canon_lang, &slide.title_key, &slide.title);
                    let tip_text = loc.get_or(canon_lang, &slide.text_key, &slide.text);
                    let _ = write!(
                        s,
                        "{{\"examCode\":\"{}\",\"title\":\"{}\",\"text\":\"{}\",\"image\":{},\"image2\":{},\"emotion\":{}}}",
                        escape_json(&slide.exam_code),
                        escape_json(tip_title),
                        escape_json(tip_text),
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

        let upgrade_id = &self.practice_rules.upgrade_exam_id;
        let has_black_practice = passed_ids.iter().any(|p| p.eq_ignore_ascii_case(upgrade_id));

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
            let assigned_name = ex.assigned_kart_name_for_lang(canon_lang, has_black_practice);
            let assigned_name_cn = ex.assigned_kart_name_cn(has_black_practice);
            let assigned_name_en = ex.assigned_kart_name_en(has_black_practice);
            let mission_json = ex
                .to_mission_config_for_lang(canon_lang, has_black_practice)
                .to_json();

            let title = loc.get_or(canon_lang, &ex.title_key, &ex.title_cn);
            let desc1 = loc.get_or(canon_lang, &ex.desc1_key, &ex.desc1_cn);
            let desc2 = loc.get_or(canon_lang, &ex.desc2_key, &ex.desc2_cn);
            let pass_msg = loc.get_or(canon_lang, &ex.pass_msg_key, &ex.pass_msg_cn);
            let reward_label = loc.get_or(canon_lang, &ex.reward_label_key, &ex.reward_label);
            let kind_key = format!("mission.kind.{}", ex.mission_kind.as_str());
            let kind_label = loc.get_or(canon_lang, &kind_key, ex.mission_kind.label_cn());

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
                "\"fixedKartId\":0,\"fixedKartFolder\":\"{}\",\"fixedKartName\":\"{}\",\"fixedKartNameCn\":\"{}\",\"fixedKartNameEn\":\"{}\",\"isPracticeBlack\":{},",
                escape_json(&assigned_folder),
                escape_json(&assigned_name),
                escape_json(&assigned_name_cn),
                escape_json(&assigned_name_en),
                has_black_practice
            );
            let _ = write!(
                s,
                "\"title\":\"{}\",\"desc1\":\"{}\",\"desc2\":\"{}\",\"passMsg\":\"{}\",\"titleCn\":\"{}\",\"desc1Cn\":\"{}\",\"desc2Cn\":\"{}\",\"passMsgCn\":\"{}\",\"trackId\":\"{}\",\"laps\":{},\"timeLimitMs\":{},",
                escape_json(title),
                escape_json(desc1),
                escape_json(desc2),
                escape_json(pass_msg),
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
                "\"rewardLucci\":{},\"rewardRp\":{},\"rewardLabel\":\"{}\",\"kind\":\"{}\",\"kindLabel\":\"{}\",",
                ex.reward_lucci,
                ex.reward_rp,
                escape_json(reward_label),
                ex.mission_kind.as_str(),
                escape_json(kind_label)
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

#[cfg(not(target_arch = "wasm32"))]
fn parse_licenses_json(root: &JsonValue, loc: &LocaleTable) -> LicenseCatalog {
    let def = loc.default_code();

    let levels: Vec<LicenseLevelMeta> = root
        .get_array("licenseLevels")
        .map(|arr| {
            arr.iter()
                .filter_map(|v| {
                    Some(LicenseLevelMeta {
                        level: v.get_u8("level")?,
                        label_key: v.get_str("labelKey")?.to_string(),
                        short_key: v.get_str("shortKey")?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let practice_rules = root
        .get("practiceKart")
        .map(|p| PracticeKartRules {
            base_folder_prefix: p
                .get_str("baseFolderPrefix")
                .unwrap_or("practice")
                .to_string(),
            upgraded_folder_prefix: p
                .get_str("upgradedFolderPrefix")
                .unwrap_or("practiceblack")
                .to_string(),
            upgrade_exam_id: p.get_str("upgradeExamId").unwrap_or("0x17").to_string(),
            base_name_key: p
                .get_str("baseNameKey")
                .unwrap_or("license.practiceKart.base")
                .to_string(),
            upgraded_name_key: p
                .get_str("upgradedNameKey")
                .unwrap_or("license.practiceKart.upgraded")
                .to_string(),
            tier_tag_keys: p
                .get("tierTagKeys")
                .map(JsonValue::as_string_vec)
                .unwrap_or_default(),
        })
        .unwrap_or_default();

    let mut tiers = Vec::new();
    let mut tips_by_tier = HashMap::new();
    let mut speed_by_tier = HashMap::new();

    if let Some(arr) = root.get_array("tiers") {
        for tv in arr {
            let Some(tier) = tv.get_u8("tier") else {
                continue;
            };
            let speed_type = tv.get_u8("speedType").unwrap_or(0);
            speed_by_tier.insert(tier, speed_type);
            tiers.push(LicenseTierMeta {
                tier,
                key: tv.get_str("key").unwrap_or("").to_string(),
                name_key: tv.get_str("nameKey").unwrap_or("").to_string(),
                short_name_key: tv.get_str("shortNameKey").unwrap_or("").to_string(),
                subtitle_key: tv.get_str("subtitleKey").unwrap_or("").to_string(),
                badge_index: tv.get_u8("badgeIndex").unwrap_or(tier),
                tip_scene_name: tv.get_str("tipSceneName").map(str::to_string),
                speed_type,
                accent_hex: tv.get_str("accentHex").unwrap_or("#1e90ff").to_string(),
            });
            if let Some(tarr) = tv.get_array("tips") {
                let slides: Vec<LicenseTipSlide> = tarr
                    .iter()
                    .map(|sv| {
                        let title_key = sv
                            .get_str("titleKey")
                            .unwrap_or("license.tip.title")
                            .to_string();
                        let text_key = sv.get_str("textKey").unwrap_or("").to_string();
                        LicenseTipSlide {
                            exam_code: sv.get_str("examCode").unwrap_or("").to_string(),
                            title: loc.get_or(def, &title_key, "").to_string(),
                            text: loc.get_or(def, &text_key, "").to_string(),
                            title_key,
                            text_key,
                            image_file: sv.get_str("image").map(str::to_string),
                            image2_file: sv.get_str("image2").map(str::to_string),
                            emotion_file: sv.get_str("emotion").map(str::to_string),
                        }
                    })
                    .collect();
                if !slides.is_empty() {
                    tips_by_tier.insert(tier, slides);
                }
            }
        }
    }

    let mut exams = Vec::new();
    if let Some(arr) = root.get_array("exams") {
        for ev in arr {
            let Some(id) = ev.get_str("id").map(str::to_string) else {
                continue;
            };
            let code = ev.get_str("code").unwrap_or("").to_string();
            let tier = ev.get_u8("tier").unwrap_or(1);
            let speed_type = speed_by_tier.get(&tier).copied().unwrap_or(0);

            let title_key = ev.get_str("titleKey").unwrap_or("").to_string();
            let desc1_key = ev.get_str("desc1Key").unwrap_or("").to_string();
            let desc2_key = ev.get_str("desc2Key").unwrap_or("").to_string();
            let pass_msg_key = ev.get_str("passMsgKey").unwrap_or("").to_string();
            let reward_label_key = ev.get_str("rewardLabelKey").unwrap_or("").to_string();

            let rivals: Vec<LicenseRivalTemplate> = ev
                .get_array("rivals")
                .map(|ra| {
                    ra.iter()
                        .map(|r| LicenseRivalTemplate {
                            name_key: r.get_str("nameKey").unwrap_or("").to_string(),
                            char_name: r.get_str("charName").unwrap_or("bazzi").to_string(),
                            kart_id: r.get_i16("kartId").unwrap_or(0),
                            difficulty_pt: r.get_u32("difficultyPt").unwrap_or(0),
                            team: TeamId::from_u8(r.get_u8("team").unwrap_or(1)),
                            start_lead_m: r.get_f32("startLeadM").unwrap_or(0.0),
                            is_target_dummy: r.get_bool("isTargetDummy").unwrap_or(false),
                            dummy_name: r.get_str("dummyName").map(str::to_string),
                            explicit_speed_ms: r.get_f32("speedMs"),
                        })
                        .collect()
                })
                .unwrap_or_default();

            exams.push(LicenseExamSpec {
                id,
                code,
                tier,
                speed_type,
                index_in_tier: ev.get_u8("indexInTier").unwrap_or(1),
                is_bonus: ev.get_bool("isBonus").unwrap_or(false),
                is_license_grant: ev.get_bool("isLicenseGrant").unwrap_or(false),
                grant_license_level: ev.get_u8("grantLicenseLevel").unwrap_or(0),
                title_cn: loc.get_or(def, &title_key, "").to_string(),
                desc1_cn: loc.get_or(def, &desc1_key, "").to_string(),
                desc2_cn: loc.get_or(def, &desc2_key, "").to_string(),
                pass_msg_cn: loc.get_or(def, &pass_msg_key, "").to_string(),
                reward_label: loc.get_or(def, &reward_label_key, "").to_string(),
                title_key,
                desc1_key,
                desc2_key,
                pass_msg_key,
                reward_label_key,
                require_exam_id: ev.get_str("requireExamId").map(str::to_string),
                track_id: ev.get_str("trackId").unwrap_or("").to_string(),
                laps: ev.get_i32("laps").unwrap_or(1).max(1),
                game_type: ev.get_str("gameType").unwrap_or("time").to_string(),
                time_limit_ms: ev.get_u32("timeLimitMs").unwrap_or(0),
                item_slot_cnt: ev.get_u8("itemSlotCnt").unwrap_or(2).clamp(1, 2),
                itemslot0: ev.get_str("itemslot0").map(str::to_string),
                itemslot1: ev.get_str("itemslot1").map(str::to_string),
                cube_items: ev
                    .get("cubeItems")
                    .map(JsonValue::as_string_vec)
                    .unwrap_or_default(),
                target_name: ev.get_str("targetName").map(str::to_string),
                wrong_way_off: ev.get_bool("wrongWayOff").unwrap_or(false),
                hide_minimap: ev.get_bool("hideMinimap").unwrap_or(false),
                show_time_ui: ev.get_bool("showTimeUI").unwrap_or(true),
                minimap_file: ev.get_str("minimapFile").map(str::to_string),
                slide_files: ev
                    .get("slideFiles")
                    .map(JsonValue::as_string_vec)
                    .unwrap_or_default(),
                reward_lucci: ev.get_u32("rewardLucci").unwrap_or(250),
                reward_rp: ev.get_u32("rewardRp").unwrap_or(50),
                reward_kart_id: ev.get("rewardKartId").and_then(JsonValue::as_i16),
                mission_kind: MissionKind::from_str(ev.get_str("missionKind").unwrap_or("time_attack")),
                special_drill: ev.get_str("specialDrill").unwrap_or("").to_string(),
                target_hits_needed: ev.get_u8("targetHitsNeeded").unwrap_or(0),
                gate_progress: ev
                    .get("gateProgress")
                    .map(|v| v.as_f32_vec())
                    .unwrap_or_default(),
                gate_count: ev.get_u8("gateCount").unwrap_or(0),
                arrow_gate_limit: ev.get_u8("disappearArrowIdx").unwrap_or(0),
                rivals,
                practice_rules: practice_rules.clone(),
            });
        }
    }

    LicenseCatalog {
        levels,
        practice_rules,
        tiers,
        exams,
        tips_by_tier,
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

pub fn format_ms_cn(ms: u32) -> String {
    let mins = ms / 60_000;
    let secs = (ms % 60_000) / 1000;
    let cs = (ms % 1000) / 10;
    format!("{mins:02}:{secs:02}.{cs:02}")
}
