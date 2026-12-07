//! Global Simplified Chinese (`zh`, default) and English (`en`) localization for all in-canvas
//! Lobby, Waiting Room, Track Picker, Kart Store, Character Store, Audio Settings, and Pause UI.
//!
//! Every Chinese character emitted by this module is baked at 2x Retina resolution inside
//! `crates/kr-ui/assets/kart_ui_cjk_clean.png` (`cjk_font.rs`) so mixed CJK + ASCII text renders
//! with zero layout shift on both WebAssembly (WebGPU/WebGL) and native macOS Metal.

use std::sync::atomic::{AtomicBool, Ordering};
use kr_game::GameMode;

static HUD_LANG_ZH: AtomicBool = AtomicBool::new(true);

#[inline]
pub fn set_hud_lang_zh(zh: bool) {
    HUD_LANG_ZH.store(zh, Ordering::Relaxed);
}

#[inline]
pub fn hud_lang_zh() -> bool {
    HUD_LANG_ZH.load(Ordering::Relaxed)
}

/// Selects Simplified Chinese when `zh == true`, otherwise English.
#[inline]
pub const fn tr(zh: bool, cn: &'static str, en: &'static str) -> &'static str {
    if zh { cn } else { en }
}

/// Localized Lobby / Room game mode badge label.
pub fn mode_label(mode: GameMode, zh: bool) -> &'static str {
    match mode {
        GameMode::SpeedIndi => tr(zh, "个人竞速", "SPEED SOLO"),
        GameMode::ItemIndi => tr(zh, "个人道具", "ITEM SOLO"),
        GameMode::TimeAttack => tr(zh, "计时赛", "TIME ATTACK"),
        GameMode::SpeedTeam => tr(zh, "组队竞速", "SPEED TEAM"),
        GameMode::ItemTeam => tr(zh, "组队道具", "ITEM TEAM"),
    }
}

/// Localized speed class chip label matching `Launcher.exe` (`0|1=Rookie`, `3|4=L2 Fast`, `2|5=L1 Pro`).
pub fn speed_label(speed_type: u8, zh: bool) -> &'static str {
    match speed_type {
        0 | 1 => tr(zh, "初级频道", "S1 ROOKIE"),
        3 | 4 => tr(zh, "L2 高速", "L2 FAST"),
        _ => tr(zh, "L1 极速", "L1 PRO"),
    }
}

/// Localized Driver License rank badge for the Lobby Rider Card.
pub fn license_short_label(level: u8, zh: bool) -> &'static str {
    match level {
        0 => tr(zh, "无驾照", "UNLICENSED"),
        1 => tr(zh, "新手驾照", "NOVICE"),
        2 => tr(zh, "初级驾照", "ROOKIE"),
        3 => tr(zh, "L3 驾照", "L3"),
        4 => tr(zh, "L2 驾照", "L2"),
        5 => tr(zh, "L1 驾照", "L1"),
        _ => tr(zh, "L1 大师", "L1 MASTER"),
    }
}

/// Localized Track Theme filter tab label.
pub fn theme_tab_label(theme: &str, zh: bool) -> &'static str {
    match theme {
        "ALL" => tr(zh, "全部", "ALL"),
        "VILLAGE" => tr(zh, "城镇", "VILLAGE"),
        "CASTLE" => tr(zh, "城堡", "CASTLE"),
        "FOREST" => tr(zh, "森林", "FOREST"),
        "ICE" => tr(zh, "冰河", "ICE"),
        "DESERT" => tr(zh, "沙漠", "DESERT"),
        "NORTHEU" => tr(zh, "太空", "NORTHEU"),
        "TOMB" => tr(zh, "墓地", "TOMB"),
        "CHINA" => tr(zh, "华夏", "CHINA"),
        "MINE" => tr(zh, "矿山", "MINE"),
        "PIRATE" => tr(zh, "海盗", "PIRATE"),
        "FACTORY" => tr(zh, "工厂", "FACTORY"),
        "MOONHILL" => tr(zh, "月光", "MOONHILL"),
        "GOLD" => tr(zh, "黄金", "GOLD"),
        "FAIRY" => tr(zh, "童话", "FAIRY"),
        "NYMPH" => tr(zh, "精灵", "NYMPH"),
        "BEACH" => tr(zh, "海滨", "BEACH"),
        "WKC" => tr(zh, "WKC", "WKC"),
        "WORLD" => tr(zh, "世界", "WORLD"),
        "JURASSIC" => tr(zh, "侏罗纪", "JURASSIC"),
        "NEMO" => tr(zh, "积木", "NEMO"),
        "SWORD" => tr(zh, "刀剑", "SWORD"),
        "ABYSS" => tr(zh, "深海", "ABYSS"),
        "GOD" => tr(zh, "神国", "MYTH"),
        "OLYMPOS" => tr(zh, "奥林匹斯", "OLYMPUS"),
        "CAMELOT" => tr(zh, "亚瑟", "CAMELOT"),
        "FENGSHEN" => tr(zh, "封神", "FENGSHEN"),
        "MAPLE" => tr(zh, "冒险岛", "MAPLE"),
        "MABI" => tr(zh, "洛奇", "MABI"),
        "BRODI" => tr(zh, "布罗帝", "BRODI"),
        "MECHANIC" => tr(zh, "机械", "MECH"),
        "STEAM" => tr(zh, "蒸汽", "STEAM"),
        "TRANSFORMER" => tr(zh, "变形金刚", "TRANSFORM"),
        "PARK" => tr(zh, "游乐园", "PARK"),
        _ => tr(zh, "其他", "OTHER"),
    }
}

/// Localized KartRider Glove Rank label (e.g. `"YELLOW 5"` -> `"黄手套5"`, `"RAINBOW STAR 1"` -> `"彩虹星1"`).
pub fn glove_rank_label(en_label: &str, zh: bool) -> String {
    if !zh {
        return en_label.to_string();
    }
    let parts: Vec<&str> = en_label.split_whitespace().collect();
    if parts.is_empty() {
        return "黄手套5".into();
    }
    let num = parts.last().copied().unwrap_or("");
    let color = |c: &str| match c {
        "YELLOW" => "黄",
        "GREEN" => "绿",
        "BLUE" => "蓝",
        "RED" => "红",
        "BLACK" => "黑",
        "RAINBOW" => "彩",
        _ => "",
    };
    if parts.len() == 2 {
        format!("{}手套{num}", color(parts[0]))
    } else if parts.len() == 3 && parts[0] == "STAR" {
        format!("星{}手套{num}", color(parts[1]))
    } else if parts.len() == 3 && parts[1] == "STAR" {
        format!("{}星{num}", color(parts[0]))
    } else {
        en_label.to_string()
    }
}

/// Localized Character display name for Lobby, Room & Character Store (official 世纪天成 CN names).
pub fn char_display_name(folder: &str, zh: bool) -> String {
    let low = folder.to_ascii_lowercase();
    match low.as_str() {
        "dao" => tr(zh, "皮蛋", "DAO").into(),
        "bazzi" => tr(zh, "宝宝", "BAZZI").into(),
        "dizni" => tr(zh, "黑妞", "DIZNI").into(),
        "marid" => tr(zh, "蓝蓝", "MARID").into(),
        "mos" => tr(zh, "小强", "MOS").into(),
        "ethi" => tr(zh, "葱头", "ETHI").into(),
        "uni" => tr(zh, "小乖", "UNI").into(),
        "kephi" => tr(zh, "胖墩", "KEPHI").into(),
        "kaphae" => tr(zh, "卡帕", "KAPHAE").into(),
        "lodumani" => tr(zh, "海盗船长", "LODUMANI").into(),
        "brodi" => tr(zh, "神秘工头", "BRODI").into(),
        "neo" => tr(zh, "尼欧", "NEO").into(),
        "taki" => tr(zh, "奇奇", "TAKI").into(),
        "mobi" => tr(zh, "阿菲", "MOBI").into(),
        "erini" => tr(zh, "妮妮", "ERINI").into(),
        "tiera" => tr(zh, "蒂雅", "TIERA").into(),
        "drmad" => tr(zh, "R博士", "DR. R").into(),
        "revaski" => tr(zh, "Q博士", "DR. Q").into(),
        "devilkim" => tr(zh, "蓝魔", "DEVIL KIM").into(),
        "tutu" => tr(zh, "图图", "TUTU").into(),
        "kwanwoo" => tr(zh, "关羽", "GUAN YU").into(),
        "ward" => tr(zh, "华德", "WARD").into(),
        "sonogong" => tr(zh, "小悟空", "WUKONG").into(),
        "wonwon" => tr(zh, "雯雯", "WONWON").into(),
        "santa" | "summersanta" => tr(zh, "圣诞老人", "SANTA").into(),
        _ => folder.to_ascii_uppercase(),
    }
}

/// Concise Character Store bio / tagline (1 line, bilingual).
pub fn char_store_desc(folder: &str, zh: bool) -> &'static str {
    let low = folder.to_ascii_lowercase();
    match low.as_str() {
        "dao" => tr(zh, "繁荣山丘热血王牌车手", "Boom Hill's ace speedster"),
        "bazzi" => tr(zh, "慵懒却极具天赋的冲刺手", "Laid-back drift prodigy"),
        "dizni" => tr(zh, "冷静沉着的弯道操控达人", "Calm precision cornering"),
        "marid" => tr(zh, "自信闪耀的道具战术高手", "Stylish item tactician"),
        "mos" => tr(zh, "稳健耐撞的团队守护车手", "Steady heavyweight racer"),
        "ethi" => tr(zh, "热爱改装机械的天才技师", "Kart tuning genius"),
        "uni" => tr(zh, "活泼敏捷的新锐竞速车手", "Agile rising star"),
        "kephi" => tr(zh, "实力强劲的欢乐赛道伙伴", "Powerhouse track buddy"),
        "kaphae" => tr(zh, "神秘敏捷的夜行车手", "Mysterious night drifter"),
        "lodumani" => tr(zh, "横行赛场的海盗霸主", "Fearless pirate captain"),
        "brodi" => tr(zh, "工厂机械核心总设计师", "Factory chief engineer"),
        "neo" => tr(zh, "守护月光之城的蒙面英雄", "Moonhill masked hero"),
        _ => tr(zh, "繁荣山丘人气车手", "Boom Hill racing star"),
    }
}

/// Localized Kart display name by exact `kart_id` + VFS `folder` (official CN PopKart names).
pub fn kart_display_name_for_id(kart_id: i16, folder: &str, zh: bool) -> String {
    if let Some(name) = crate::kart_names::lookup_kart_name_by_id(kart_id, zh) {
        return name.to_string();
    }
    kart_display_name(folder, zh)
}

/// Localized Kart display name by VFS `folder` for Garage, Store, Room & Lobby Rider Card.
pub fn kart_display_name(folder: &str, zh: bool) -> String {
    if let Some(name) = crate::kart_names::lookup_kart_name_by_folder(folder, zh) {
        return name.to_string();
    }
    if !zh {
        return folder.replace('_', " ").to_ascii_uppercase();
    }
    let low = folder.to_ascii_lowercase();
    let tier_suffix = |rest: &str| -> String {
        let r = rest.trim_start_matches('_').to_ascii_uppercase();
        if r.is_empty() {
            String::new()
        } else {
            format!(" {r}")
        }
    };
    let series: &[(&str, &str)] = &[
        ("practice", "练习车"),
        ("cotton", "棉花糖"),
        ("burst", "爆烈"),
        ("solid", "合金"),
        ("marathon", "马拉松"),
        ("saber", "尖锋"),
        ("plasma", "等离子"),
        ("brutus", "陆战舰"),
        ("loveme", "甜蜜情侣车"),
        ("lovelove", "花篮车"),
        ("couple", "甜蜜情侣车"),
        ("storm", "威龙"),
        ("vise", "疾风"),
        ("zeno", "飓风"),
        ("slrpro", "黑骑士"),
        ("paragon", "游侠"),
        ("monster", "魔怪"),
        ("boxter", "雷霆"),
        ("guardian", "捍卫者"),
        ("justice", "正义"),
        ("panda", "熊猫"),
        ("rudolf", "红鼻驯鹿车"),
        ("horus", "太阳神"),
        ("blackbat", "黑蝙蝠"),
        ("blackshark", "黑鲨"),
        ("pot", "无敌马桶车"),
        ("skuna", "海盗船"),
        ("flubber", "胶鞋车"),
    ];
    for &(prefix, cn) in series {
        if let Some(rest) = low.strip_prefix(prefix) {
            return format!("{cn}{}", tier_suffix(rest));
        }
    }
    folder.replace('_', " ").to_ascii_uppercase()
}

/// Concise Kart Garage & Store description (1 line, bilingual).
pub fn kart_store_desc(folder: &str, grade: u8, zh: bool) -> &'static str {
    let low = folder.to_ascii_lowercase();
    if low.starts_with("practice") {
        return tr(zh, "新手入门专用标准练习车", "Classic rookie trainer");
    }
    if low.starts_with("cotton") {
        return tr(zh, "均衡顺滑的经典竞速系列", "Balanced all-round racer");
    }
    if low.starts_with("burst") {
        return tr(zh, "强劲加速爆发型竞速赛车", "High-torque burst power");
    }
    if low.starts_with("solid") {
        return tr(zh, "稳健抗撞的装甲防撞赛车", "Heavy anti-bump stability");
    }
    if low.starts_with("marathon") {
        return tr(zh, "超长氮气续航的耐力赛驹", "Extended nitro endurance");
    }
    if low.starts_with("saber") {
        return tr(zh, "极限弯道速度的锋锐战车", "Razor-sharp drift speed");
    }
    if low.starts_with("plasma") {
        return tr(zh, "高效集气的等离子竞速车", "Rapid plasma nitro charge");
    }
    if low.starts_with("slrpro") {
        return tr(zh, "暗黑流线顶级极速黑骑士", "Elite dark-knight speedster");
    }
    if low.starts_with("paragon") {
        return tr(zh, "弯道与极速兼备的游侠神车", "Legendary cornering speed");
    }
    if low.starts_with("zeno") {
        return tr(zh, "凌厉气动操控的飓风竞速车", "Agile aerodynamic hurricane");
    }
    if low.starts_with("monster") {
        return tr(zh, "狂暴弯道爆发力的魔怪战车", "Ferocious drift acceleration");
    }
    if low.starts_with("panda") {
        return tr(zh, "国宝萌系熊猫专属加速道具车", "Iconic panda booster kart");
    }
    if low.starts_with("storm") {
        return tr(zh, "威猛霸气的威龙系列战车", "Fierce Storm Dragon chassis");
    }
    if low.starts_with("boxter") {
        return tr(zh, "凌厉疾驰的雷霆系列跑车", "Lightning-fast Boxster racer");
    }
    if low.starts_with("guardian") || low.starts_with("justice") {
        return tr(zh, "守护赛道的正义铁甲战车", "Armored track defender");
    }
    if low.starts_with("horus") {
        return tr(zh, "黄金文明太阳神尊贵道具车", "Golden Sun God defender");
    }
    if low.starts_with("blackbat") {
        return tr(zh, "暗夜出击的黑蝙蝠特战车", "Stealthy night-bat attacker");
    }
    if low.starts_with("bike") {
        return tr(zh, "灵活切弯的高速竞速摩托", "Nimble high-speed racing bike");
    }
    if low.starts_with("loveme") || low.starts_with("couple") {
        return tr(zh, "限定爱心喷射特效情侣车", "Special heart-spray nitro");
    }
    if low.starts_with("brutus") {
        return tr(zh, "霸气强攻型陆战舰 Z7 战车", "Aggressive Brutus Z7 dreadnought");
    }
    if grade >= 8 {
        return tr(zh, "次世代高阶引擎竞速战车", "Next-gen high-output racer");
    }
    if low.contains("z7") || grade >= 7 {
        return tr(zh, "Z7 世代高阶变形氮气赛车", "Z7 transforming boost");
    }
    if low.contains("sr") || grade >= 6 {
        return tr(zh, "SR 世代高极速变形赛车", "SR high-speed series");
    }
    if low.contains("pro") || grade >= 5 {
        return tr(zh, "PRO 专业级操控竞速车", "PRO precision handling");
    }
    if grade == 4 {
        return tr(zh, "R4 经典均衡动力竞速车", "R4 classic balanced chassis");
    }
    if grade == 3 {
        return tr(zh, "G3 第三代经典动力赛车", "G3 classic 3rd-gen engine");
    }
    if grade == 2 {
        return tr(zh, "E2 经典入门轻量化赛车", "E2 classic 2nd-gen engine");
    }
    tr(zh, "C1 繁荣山丘初代经典赛车", "C1 original Boom Hill classic")
}

/// Localized Track display name for Track Picker & Waiting Room cards.
/// Uses the official CN name from `trackLocale@cn.xml` in Chinese mode (when present in the
/// baked CJK font atlas) and crisp uppercase track ID in English mode.
pub fn track_display_label(track_id: &str, cn_name: &str, zh: bool) -> String {
    if track_id.trim().eq_ignore_ascii_case("random") {
        return tr(zh, "随机赛道", "ALL RANDOM").to_string();
    }
    if zh && !cn_name.trim().is_empty() {
        return cn_name.trim().to_string();
    }
    if zh {
        let low = track_id.to_ascii_lowercase();
        if let Some((prefix, rest)) = low.split_once('_') {
            let theme = match prefix {
                "village" => "城镇",
                "forest" => "森林",
                "ice" => "冰河",
                "desert" => "沙漠",
                "tomb" => "墓地",
                "mine" => "矿山",
                "northeu" => "太空",
                "factory" => "工厂",
                "pirate" => "海盗",
                "china" => "华夏",
                "moonhill" => "月光",
                "gold" => "黄金",
                "castle" => "城堡",
                "fairy" => "童话",
                "nymph" => "精灵",
                "beach" => "海滨",
                "wkc" => "WKC",
                "world" => "世界",
                "jurassic" => "侏罗纪",
                "nemo" => "积木",
                "sword" => "刀剑",
                "abyss" => "深海",
                "god" => "神之国度",
                "olympos" => "奥林匹斯",
                "camelot" => "亚瑟传说",
                "fengshen" => "封神传说",
                "maple" => "冒险岛",
                "mabi" => "洛奇",
                "brodi" => "布罗帝",
                "mechanic" => "机械战场",
                "steam" => "蒸汽朋克",
                "transformer" => "变形金刚",
                "park" => "游乐园",
                _ => "",
            };
            if !theme.is_empty() {
                return format!("{theme} {}", rest.to_ascii_uppercase());
            }
        }
    }
    track_id.to_ascii_uppercase()
}

/// Localized Shadow / Ghost toggle label for Time Attack Waiting Room.
pub fn shadow_mode_label(mode_idx: u8, zh: bool) -> &'static str {
    match mode_idx {
        0 => tr(zh, "影子:个人最佳", "GHOST:PB"),
        1 => tr(zh, "影子:全服第一", "GHOST:#1"),
        _ => tr(zh, "影子:关闭", "GHOST:OFF"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cjk_font::cjk_slot;
    use crate::kart_names::KART_NAMES_BY_ID;

    #[test]
    fn iconic_chinese_kart_names_match_popkart_cn() {
        assert_eq!(kart_display_name("cotton7", true), "棉花糖 SRX-9");
        assert_eq!(kart_display_name("panda1", true), "熊猫 G3");
        assert_eq!(kart_display_name("slrPro2", true), "黑骑士 SR");
        assert_eq!(kart_display_name("zeno1", true), "飓风 SR");
        assert_eq!(kart_display_name("paragon1", true), "游侠 SR");
        assert_eq!(kart_display_name("monster5", true), "魔怪 SR");
        assert_eq!(kart_display_name("saber6", true), "尖锋 SR");
        assert_eq!(kart_display_name("Brutus_Z7", true), "陆战舰 Z7");
        assert_eq!(kart_display_name("STORM_Z7", true), "威龙 Z7");
        assert_eq!(kart_display_name("horus2", true), "太阳神 Z7");
        assert_eq!(kart_display_name("blackBat1", true), "黑蝙蝠 Z7");
        assert_eq!(kart_display_name("flubber2", true), "胶鞋车 SR");
        assert_eq!(kart_display_name_for_id(33, "pot1", true), "马桶车");
        assert_eq!(kart_display_name_for_id(130, "pot1", true), "无敌马桶车 R4");
        assert_eq!(kart_display_name("cotton7", false), "Cotton SRX-9");
        assert_eq!(kart_display_name("slrPro2", false), "Black Knight SR");
        assert_eq!(kart_display_name("zeno1", false), "Hurricane SR");
        assert_eq!(char_display_name("marid", true), "蓝蓝");
        assert_eq!(char_display_name("mos", true), "小强");
        assert_eq!(char_display_name("uni", true), "小乖");
    }

    #[test]
    fn all_414_kart_names_have_complete_cjk_atlas_coverage() {
        let mut missing = Vec::new();
        for &(id, cn, _) in KART_NAMES_BY_ID {
            for ch in cn.chars() {
                if !ch.is_ascii() && cjk_slot(ch).is_none() {
                    missing.push((id, cn, ch));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "Missing CJK glyphs in kart_ui_cjk_clean.png: {missing:?}"
        );
    }

    #[test]
    fn all_shipped_and_p3587_tracks_and_themes_have_complete_cjk_atlas_coverage() {
        for &theme in crate::menu_ui::TRACK_THEMES.iter() {
            let lbl = theme_tab_label(theme, true);
            for ch in lbl.chars() {
                assert!(
                    ch.is_ascii() || cjk_slot(ch).is_some(),
                    "Missing CJK glyph '{ch}' in theme tab {theme} ({lbl})"
                );
            }
        }
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = kr_rho::Vfs::open_data_dir(&data_dir).expect("open_data_dir");
        let cat = kr_game::TrackCatalog::load(&vfs);
        let mut missing = Vec::new();
        for id in cat.all_ids() {
            if let Some(meta) = cat.get(id) {
                for ch in meta.display_name.chars() {
                    if !ch.is_ascii() && cjk_slot(ch).is_none() {
                        missing.push((id.to_string(), meta.display_name.clone(), ch));
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "Missing CJK glyphs across track catalog: {missing:?}"
        );
    }
}
