//! Unified key-based localization (`LocaleTable`) for all in-canvas Lobby, Waiting Room,
//! Pickers, Store, Audio Settings, Pause, and in-race HUD UI, backed by external JSON bundles
//! under `content/locales/{index,zh-CN,en}.json` and `content/catalog/*.json`.
//!
//! Extensible to any language code (`"zh-CN"`, `"en"`, `"ja"`, `"ko"`, ...) by adding a
//! `<lang>.json` file under `content/locales/` with zero Rust or JS code changes.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use kr_game::GameMode;
use kr_store::{LocaleTable, load_content_json};

const EMBED_LOCALE_INDEX: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/locales/index.json"));
const EMBED_UI_ZH: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/locales/zh-CN.json"));
const EMBED_UI_EN: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/locales/en.json"));

/// Lock-free index into `ui_locales().locales()` for zero-contention 120 FPS HUD rendering.
static ACTIVE_LANG_IDX: AtomicUsize = AtomicUsize::new(0);

/// Global UI [`LocaleTable`] loaded from `content/locales/*.json` (with native disk overrides
/// and auto-discovery of any additional `<lang>.json` files).
pub fn ui_locales() -> &'static LocaleTable {
    static TABLE: OnceLock<LocaleTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = LocaleTable::new("zh-CN");
        if let Ok(idx) = load_content_json("locales/index.json", EMBED_LOCALE_INDEX) {
            table.load_index_json(&idx);
        }
        let _ = table.load_bundle("zh-CN", "locales/zh-CN.json", EMBED_UI_ZH);
        let _ = table.load_bundle("en", "locales/en.json", EMBED_UI_EN);
        table.discover_external_dir("locales");
        table
    })
}

/// Normalizes any language tag/alias (`"zh"`, `"zh-CN"`, `"en-US"`, `"ja"`) to its registered
/// canonical language code.
#[inline]
pub fn normalize_lang(raw: &str) -> &'static str {
    let table = ui_locales();
    let idx = table.lang_index(raw);
    table.code_at(idx)
}

/// Sets the active global HUD language by language code (`"zh-CN"`, `"en"`, etc.).
#[inline]
pub fn set_hud_lang(lang: &str) {
    let idx = ui_locales().lang_index(lang);
    ACTIVE_LANG_IDX.store(idx, Ordering::Relaxed);
}

/// Returns the active canonical HUD language code (e.g. `"zh-CN"` or `"en"`).
#[inline]
pub fn hud_lang() -> &'static str {
    let idx = ACTIVE_LANG_IDX.load(Ordering::Relaxed);
    ui_locales().code_at(idx)
}

/// True when `lang` uses Chinese/CJK bitmap atlases (e.g. `tacho_classic_cn` & `hud_labels_cn`).
#[inline]
pub fn is_cjk_lang(lang: &str) -> bool {
    let low = lang.trim().to_ascii_lowercase();
    low.starts_with("zh") || low == "cn"
}

/// Zero-allocation lookup of `key` in `lang` from `content/locales/<lang>.json`.
#[inline]
pub fn t(lang: &str, key: &str) -> &'static str {
    let table = ui_locales();
    let canon = normalize_lang(lang);
    table.try_get(canon, key).unwrap_or("")
}

/// Shorthand for `t(hud_lang(), key)`.
#[inline]
pub fn t_active(key: &str) -> &'static str {
    t(hud_lang(), key)
}

/// Formats a localized template string in `lang` by replacing `{name}` placeholders.
#[inline]
pub fn t_fmt(lang: &str, key: &str, args: &[(&str, &str)]) -> String {
    ui_locales().fmt(lang, key, args)
}

/// Localized Lobby / Room game mode badge label.
pub fn mode_label(mode: GameMode, lang: &str) -> &'static str {
    let key = match mode {
        GameMode::SpeedIndi => "ui.mode.speed_indi",
        GameMode::ItemIndi => "ui.mode.item_indi",
        GameMode::TimeAttack => "ui.mode.time_attack",
        GameMode::SpeedTeam => "ui.mode.speed_team",
        GameMode::ItemTeam => "ui.mode.item_team",
    };
    t(lang, key)
}

/// Localized speed class chip label matching `Launcher.exe` (`0|1=Rookie`, `3|4=L2 Fast`, `2|5=L1 Pro`).
pub fn speed_label(speed_type: u8, lang: &str) -> &'static str {
    let key = match speed_type {
        0 | 1 => "ui.speed.rookie",
        3 | 4 => "ui.speed.l2",
        _ => "ui.speed.l1",
    };
    t(lang, key)
}

/// Localized Driver License rank badge for the Lobby Rider Card.
pub fn license_short_label(level: u8, lang: &str) -> &'static str {
    let key = match level {
        0 => "ui.license.0",
        1 => "ui.license.1",
        2 => "ui.license.2",
        3 => "ui.license.3",
        4 => "ui.license.4",
        5 => "ui.license.5",
        6 => "ui.license.6",
        _ => "ui.license.7",
    };
    t(lang, key)
}

/// Localized Track Theme filter tab label backed by `content/catalog/themes.json`.
pub fn theme_tab_label(theme: &str, lang: &str) -> &'static str {
    kr_store::theme_catalog().tab_label(theme, lang)
}

/// Localized KartRider Glove Rank label (e.g. `"YELLOW 5"` -> `"黄手套5"`, `"RAINBOW STAR 1"` -> `"彩星1"`).
pub fn glove_rank_label(en_label: &str, lang: &str) -> String {
    if !is_cjk_lang(lang) {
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

/// Localized Character display name backed by `content/catalog/characters.json`.
pub fn char_display_name(folder: &str, lang: &str) -> String {
    kr_store::character_catalog().display_name(folder, lang)
}

/// Concise Character Store bio / tagline backed by `content/catalog/characters.json`.
pub fn char_store_desc(folder: &str, lang: &str) -> &'static str {
    kr_store::character_catalog().store_bio(folder, lang)
}

/// Localized Kart display name by exact `kart_id` + VFS `folder` backed by `content/catalog/karts.json`.
pub fn kart_display_name_for_id(kart_id: i16, folder: &str, lang: &str) -> String {
    if let Some(name) = crate::kart_names::lookup_kart_name_by_id(kart_id, lang) {
        return name.to_string();
    }
    kart_display_name(folder, lang)
}

/// Localized Kart display name by VFS `folder` backed by `content/catalog/karts.json`.
pub fn kart_display_name(folder: &str, lang: &str) -> String {
    if let Some(name) = crate::kart_names::lookup_kart_name_by_folder(folder, lang) {
        return name.to_string();
    }
    if let Some((series, rest)) = kr_store::kart_catalog_cfg().series_name(folder, lang) {
        let r = rest.trim_start_matches('_').to_ascii_uppercase();
        return if r.is_empty() {
            series.to_string()
        } else {
            format!("{series} {r}")
        };
    }
    folder.replace('_', " ").to_ascii_uppercase()
}

/// Concise Kart Garage & Store description backed by `content/catalog/karts.json`.
pub fn kart_store_desc(folder: &str, grade: u8, lang: &str) -> &'static str {
    kr_store::kart_catalog_cfg().kart_desc(folder, grade, lang)
}

/// Localized Track display name for Track Picker & Waiting Room cards.
pub fn track_display_label(track_id: &str, cn_name: &str, lang: &str) -> String {
    if track_id.trim().eq_ignore_ascii_case("random") {
        return t(lang, "ui.track.random").to_string();
    }
    if is_cjk_lang(lang) && !cn_name.trim().is_empty() {
        return cn_name.trim().to_string();
    }
    if is_cjk_lang(lang) {
        let low = track_id.to_ascii_lowercase();
        if let Some((prefix, rest)) = low.split_once('_') {
            if let Some(theme) = kr_store::theme_catalog().full_label_for_prefix(prefix, lang) {
                return format!("{theme} {}", rest.to_ascii_uppercase());
            }
        }
    }
    track_id.to_ascii_uppercase()
}

/// Localized Shadow / Ghost toggle label for Time Attack Waiting Room.
pub fn shadow_mode_label(mode_idx: u8, lang: &str) -> &'static str {
    let key = match mode_idx {
        0 => "ui.shadow.pb",
        1 => "ui.shadow.record",
        _ => "ui.shadow.off",
    };
    t(lang, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cjk_font::glyph_covered;

    #[test]
    fn iconic_chinese_kart_names_match_popkart_cn() {
        assert_eq!(kart_display_name("cotton7", "zh-CN"), "棉花糖 SRX-9");
        assert_eq!(kart_display_name("panda1", "zh-CN"), "熊猫 G3");
        assert_eq!(kart_display_name("slrPro2", "zh-CN"), "黑骑士 SR");
        assert_eq!(kart_display_name("zeno1", "zh-CN"), "飓风 SR");
        assert_eq!(kart_display_name("paragon1", "zh-CN"), "游侠 SR");
        assert_eq!(kart_display_name("monster5", "zh-CN"), "魔怪 SR");
        assert_eq!(kart_display_name("saber6", "zh-CN"), "尖锋 SR");
        assert_eq!(kart_display_name("Brutus_Z7", "zh-CN"), "陆战舰 Z7");
        assert_eq!(kart_display_name("STORM_Z7", "zh-CN"), "威龙 Z7");
        assert_eq!(kart_display_name("horus2", "zh-CN"), "太阳神 Z7");
        assert_eq!(kart_display_name("blackBat1", "zh-CN"), "黑蝙蝠 Z7");
        assert_eq!(kart_display_name("flubber2", "zh-CN"), "胶鞋车 SR");
        assert_eq!(kart_display_name_for_id(33, "pot1", "zh-CN"), "马桶车");
        assert_eq!(kart_display_name_for_id(130, "pot1", "zh-CN"), "无敌马桶车 R4");
        assert_eq!(kart_display_name("cotton7", "en"), "Cotton SRX-9");
        assert_eq!(kart_display_name("slrPro2", "en"), "Black Knight SR");
        assert_eq!(kart_display_name("zeno1", "en"), "Hurricane SR");
        assert_eq!(char_display_name("marid", "zh-CN"), "蓝蓝");
        assert_eq!(char_display_name("mos", "zh-CN"), "小强");
        assert_eq!(char_display_name("uni", "zh-CN"), "小乖");
        assert_eq!(t("zh", "ui.mode.speed_indi"), "个人竞速");
        assert_eq!(t("en", "ui.mode.speed_indi"), "SPEED SOLO");
    }

    #[test]
    fn all_414_kart_names_have_complete_cjk_atlas_coverage() {
        let mut missing = Vec::new();
        for entry in &kr_store::kart_catalog_cfg().by_id_list {
            if let Some(cn) = entry.names.get("zh-CN") {
                for ch in cn.chars() {
                    if !ch.is_ascii() && !glyph_covered(ch) {
                        missing.push((entry.id, cn.clone(), ch));
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "Missing CJK glyphs in kart_ui_cjk_clean.png: {missing:?}"
        );
    }

    #[test]
    fn all_canvas_locale_strings_have_complete_cjk_atlas_coverage() {
        let mut missing = Vec::new();
        if let Some(bundle) = ui_locales().raw_bundle("zh-CN") {
            for (k, v) in bundle {
                if k.starts_with("web.") || k.starts_with("campaign.") {
                    continue;
                }
                for ch in v.chars() {
                    if !ch.is_ascii()
                        && !matches!(ch, '←' | '→' | '↑' | '↓' | '✓' | '·' | '—')
                        && !glyph_covered(ch)
                    {
                        missing.push((k.clone(), v.clone(), ch));
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "Missing CJK glyphs for canvas locale keys: {missing:?}"
        );
    }

    #[test]
    fn all_shipped_and_p3587_tracks_and_themes_have_complete_cjk_atlas_coverage() {
        for theme in &kr_store::theme_catalog().theme_ids {
            let lbl = theme_tab_label(theme, "zh-CN");
            for ch in lbl.chars() {
                assert!(
                    ch.is_ascii() || glyph_covered(ch),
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
                    if !ch.is_ascii() && !glyph_covered(ch) {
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
