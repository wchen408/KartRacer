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

/// Localized speed class chip label (`0=Rookie`, `1=L3`, `2=L2/Fast`, `3=L1/Pro`).
pub fn speed_label(speed_type: u8, zh: bool) -> &'static str {
    match speed_type {
        0 => tr(zh, "初级频道", "S0 ROOKIE"),
        1 => tr(zh, "L3 频道", "S1 L3"),
        2 => tr(zh, "L2 高速", "S2 FAST"),
        _ => tr(zh, "L1 极速", "S3 PRO"),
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
        "CHINA" => tr(zh, "中国", "CHINA"),
        "MINE" => tr(zh, "矿山", "MINE"),
        "PIRATE" => tr(zh, "海盗", "PIRATE"),
        "FACTORY" => tr(zh, "工厂", "FACTORY"),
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

/// Localized Character display name for Lobby, Room & Character Store.
pub fn char_display_name(folder: &str, zh: bool) -> String {
    let low = folder.to_ascii_lowercase();
    match low.as_str() {
        "dao" => tr(zh, "皮蛋", "DAO").into(),
        "bazzi" => tr(zh, "宝宝", "BAZZI").into(),
        "dizni" => tr(zh, "黑妞", "DIZNI").into(),
        "marid" => tr(zh, "琪琪", "MARID").into(),
        "mos" => tr(zh, "小乖", "MOS").into(),
        "ethi" => tr(zh, "葱头", "ETHI").into(),
        "uni" => tr(zh, "小强", "UNI").into(),
        "kephi" => tr(zh, "胖墩", "KEPHI").into(),
        "kaphae" => tr(zh, "卡帕", "KAPHAE").into(),
        "lodumani" => tr(zh, "海盗船长", "LODUMANI").into(),
        "brodi" => tr(zh, "布罗帝", "BRODI").into(),
        "neo" => tr(zh, "尼欧", "NEO").into(),
        "taki" => tr(zh, "塔奇", "TAKI").into(),
        "mobi" => tr(zh, "奇奇", "MOBI").into(),
        "tiera" => tr(zh, "蒂雅", "TIERA").into(),
        "santa" => tr(zh, "圣诞老人", "SANTA").into(),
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

/// Localized Kart display name for Garage, Store & Lobby Rider Card.
pub fn kart_display_name(folder: &str, zh: bool) -> String {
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
        ("burst", "爆裂"),
        ("solid", "合金"),
        ("marathon", "马拉松"),
        ("saber", "尖锋"),
        ("plasma", "等离子"),
        ("brutus", "布鲁托斯"),
        ("loveme", "摇篮"),
        ("lovelove", "甜心车"),
        ("couple", "情侣车"),
        ("storm", "暴风"),
        ("wind", "疾风"),
        ("boxster", "敞篷跑车"),
        ("spider", "蜘蛛车"),
        ("panda", "熊猫车"),
        ("rudolf", "驯鹿车"),
        ("tiger", "猛虎车"),
        ("dragon", "神龙车"),
        ("pirate", "海盗船"),
        ("police", "警车"),
        ("tank", "坦克车"),
        ("ufo", "飞碟车"),
        ("knight", "骑士车"),
        ("monster", "怪兽车"),
        ("angel", "天使车"),
        ("devil", "恶魔车"),
        ("gold", "黄金车"),
        ("mini", "迷你车"),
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
    if low.starts_with("loveme") {
        return tr(zh, "限定爱心喷射特效道具车", "Special heart-spray nitro");
    }
    if low.starts_with("brutus") {
        return tr(zh, "霸气强攻型 Z7 竞速战车", "Aggressive Z7 powerhouse");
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
    tr(zh, "经典繁荣山丘竞速赛车", "Classic Boom Hill racer")
}

/// Localized Track display name for Track Picker & Waiting Room cards.
/// Uses the official CN name from `trackLocale@cn.xml` in Chinese mode (when present in the
/// baked CJK font atlas) and crisp uppercase track ID in English mode.
pub fn track_display_label(track_id: &str, cn_name: &str, zh: bool) -> String {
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
                "beach" => "海滨",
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
