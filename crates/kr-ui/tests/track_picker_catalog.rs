//! Regression tests for Track Picker deduplication, restored missing maps, Speed/Item mode
//! separation, natural per-theme ordering, and complete CJK font atlas coverage.

use kr_game::{GameMode, KartCatalog, TrackCatalog};
use kr_rho::Vfs;
use kr_ui::cjk_font::cjk_slot;
use kr_ui::menu_ui::{MODES, MenuState};
use kr_ui::ui_i18n::{theme_tab_label, track_display_label};
use std::collections::{BTreeMap, BTreeSet};

fn open_test_vfs() -> Option<Vfs> {
    let dir = kr_rho::default_data_dir();
    if !dir.join("aaa.pk").exists() {
        return None;
    }
    Some(Vfs::open_data_dir(&dir).expect("open_data_dir"))
}

#[test]
fn track_picker_has_zero_duplicates_and_restores_classic_maps() {
    let Some(vfs) = open_test_vfs() else {
        return;
    };
    let cat = TrackCatalog::load(&vfs);
    let karts = KartCatalog::load(&vfs);
    let mut menu = MenuState::from_catalog_vfs(&cat, &karts, None, Some(&vfs));

    // 1) Native vs WASM manifest-only parity: both must produce the exact same clean track list.
    let native_ids = cat.picker_track_ids(Some(&vfs), false);
    let manifest_ids = {
        let dir = kr_rho::default_data_dir();
        let aaa = std::fs::read(dir.join("aaa.pk")).expect("aaa.pk");
        let mut mv = Vfs::from_pk_bytes(&aaa).expect("from_pk_bytes");
        if let Some(extra_dir) = kr_rho::vfs::extra_data_dir_for(&dir) {
            let extra = extra_dir.join("extra.pk");
            if extra.is_file() {
                mv.merge_extra_manifest(&std::fs::read(extra).expect("extra.pk"))
                    .expect("merge_extra_manifest");
            }
        }
        cat.picker_track_ids(Some(&mv), true)
    };
    assert_eq!(
        native_ids, manifest_ids,
        "Native VFS and WASM manifest-only Track Picker lists must match identically"
    );

    // 2) No deadRacing (_A*), Running-Man ([奔跑车手]*), blocked story (_S*), or license (_L*) tracks.
    for id in &menu.track_ids {
        let m = cat.get(id).expect("track in catalog");
        assert!(
            m.game_type.eq_ignore_ascii_case("speed") || m.game_type.eq_ignore_ascii_case("item"),
            "unexpected non-speed/item track {id} (gameType={})",
            m.game_type
        );
        assert!(
            !m.display_name.starts_with("[奔跑车手]"),
            "choosable=false Running-Man track leaked into picker: {id}"
        );
        if let Some((_, suf)) = id.to_ascii_lowercase().split_once('_') {
            assert!(
                !(suf.starts_with('s') && !id.eq_ignore_ascii_case("mine_S02")),
                "story/scenario duplicate leaked into picker: {id}"
            );
            assert!(
                !suf.starts_with('l'),
                "license track leaked into picker: {id}"
            );
        }
    }

    // 3) Check Speed mode (`SpeedIndi`) and Item mode (`ItemIndi`) separately:
    //    - ZERO duplicate track IDs
    //    - ZERO exact or whitespace-normalized Chinese display name duplicates
    //    - ZERO English display name duplicates
    for &(mode, want_item) in &[(GameMode::SpeedIndi, false), (GameMode::ItemIndi, true)] {
        menu.mode_idx = MODES.iter().position(|&m| m == mode).unwrap();
        menu.track_theme_idx = 0;
        let ids = menu.filtered_track_ids();
        assert!(ids.len() >= 100, "expected >=100 tracks for {mode:?}, got {}", ids.len());
        assert_eq!(
            ids.first().copied(),
            Some(kr_ui::menu_ui::RANDOM_TRACK_ID),
            "ALL tab Slot 0 must be Random Map in {mode:?}"
        );

        let mut seen_ids = BTreeSet::new();
        let mut by_zh_norm: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut by_en: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for &id in &ids {
            assert!(seen_ids.insert(id.to_ascii_lowercase()), "duplicate ID {id} in {mode:?}");
            if kr_ui::menu_ui::is_random_track_id(id) {
                let zh = track_display_label(id, "", "zh-CN");
                assert_eq!(zh, "随机赛道");
                assert_eq!(track_display_label(id, "", "en"), "ALL RANDOM");
                continue;
            }
            let m = cat.get(id).expect("meta");
            assert_eq!(
                m.game_type.eq_ignore_ascii_case("item"),
                want_item,
                "track {id} has gameType={} in mode {mode:?}",
                m.game_type
            );
            let zh = track_display_label(id, &m.display_name, "zh-CN");
            let zh_norm: String = zh.chars().filter(|c| !c.is_whitespace()).collect();
            by_zh_norm.entry(zh_norm).or_default().push(format!("{id}({zh})"));
            let en = track_display_label(id, &m.display_name, "en");
            by_en.entry(en).or_default().push(id.to_string());
        }
        let zh_dups: Vec<_> = by_zh_norm.into_iter().filter(|(_, v)| v.len() > 1).collect();
        assert!(
            zh_dups.is_empty(),
            "duplicate Chinese track names in {mode:?}: {zh_dups:?}"
        );
        let en_dups: Vec<_> = by_en.into_iter().filter(|(_, v)| v.len() > 1).collect();
        assert!(
            en_dups.is_empty(),
            "duplicate English track names in {mode:?}: {en_dups:?}"
        );
    }

    // 4) Specific user-reported regressions:
    //    - `village_R04` (城镇万里长城赛道) AND `village_R07` (城镇 命运之桥) MUST appear on Page 1 of VILLAGE Speed!
    //    - `desert_R05` (沙漠五圈金字塔) MUST appear on Page 1 of DESERT Speed!
    //    - `china_R01` (龙行华夏龙之遗迹) and `china_R03` (龙行华夏 龙之遗迹2) MUST appear cleanly on Page 1 of CHINA Speed,
    //      while `china_C01` (龙行华夏 龙之遗迹（道具）) MUST ONLY appear in Item mode!
    menu.mode_idx = MODES.iter().position(|&m| m == GameMode::SpeedIndi).unwrap();
    let speed_themes = menu.active_track_themes();

    let village_ti = speed_themes.iter().position(|&t| t == "VILLAGE").unwrap();
    menu.track_theme_idx = village_ti;
    let village_speed = menu.filtered_track_ids();
    assert!(
        village_speed.iter().take(9).any(|&id| id.eq_ignore_ascii_case("village_R04")),
        "expected village_R04 (城镇万里长城赛道) on Page 1 of VILLAGE Speed, got {:?}",
        &village_speed[..village_speed.len().min(9)]
    );
    assert!(
        village_speed.iter().take(9).any(|&id| id.eq_ignore_ascii_case("village_R07")),
        "expected restored village_R07 (城镇 命运之桥) on Page 1 of VILLAGE Speed, got {:?}",
        &village_speed[..village_speed.len().min(9)]
    );

    let desert_ti = speed_themes.iter().position(|&t| t == "DESERT").unwrap();
    menu.track_theme_idx = desert_ti;
    let desert_speed = menu.filtered_track_ids();
    assert!(
        desert_speed.iter().take(9).any(|&id| id.eq_ignore_ascii_case("desert_R05")),
        "expected restored desert_R05 (沙漠五圈金字塔) on Page 1 of DESERT Speed, got {:?}",
        &desert_speed[..desert_speed.len().min(9)]
    );

    let china_ti = speed_themes.iter().position(|&t| t == "CHINA").unwrap();
    menu.track_theme_idx = china_ti;
    let china_speed = menu.filtered_track_ids();
    assert!(china_speed.iter().take(9).any(|&id| id.eq_ignore_ascii_case("china_R01")));
    assert!(china_speed.iter().take(9).any(|&id| id.eq_ignore_ascii_case("china_R03")));
    assert!(china_speed.iter().take(9).any(|&id| id.eq_ignore_ascii_case("china_R05")));
    assert!(
        !china_speed.iter().any(|&id| id.eq_ignore_ascii_case("china_C01")),
        "item variant china_C01 must NOT appear in Speed mode"
    );

    // Switch to Item mode -> china_C01 appears cleanly under CHINA, and WKC/PARK empty tabs are omitted!
    menu.mode_idx = MODES.iter().position(|&m| m == GameMode::ItemIndi).unwrap();
    menu.ensure_track_matches_mode();
    assert!(
        cat.get(menu.current_track_id())
            .unwrap()
            .game_type
            .eq_ignore_ascii_case("item"),
        "ensure_track_matches_mode must switch to an item track when entering Item mode"
    );
    let item_themes = menu.active_track_themes();
    assert!(!item_themes.contains(&"WKC"), "WKC has 0 item tracks and must be hidden in Item mode");
    let china_item_ti = item_themes.iter().position(|&t| t == "CHINA").unwrap();
    menu.track_theme_idx = china_item_ti;
    let china_item = menu.filtered_track_ids();
    assert!(china_item.iter().any(|&id| id.eq_ignore_ascii_case("china_C01")));
    assert!(!china_item.iter().any(|&id| id.eq_ignore_ascii_case("china_R01")));

    // 5) Every picker title string and active theme tab has 100% CJK glyph coverage.
    for s in ["选择竞速赛道", "选择道具赛道", "主题"] {
        for ch in s.chars() {
            assert!(
                ch.is_ascii() || cjk_slot(ch).is_some(),
                "Missing CJK glyph '{ch}' in picker title '{s}'"
            );
        }
    }
    for &t in &speed_themes {
        for ch in theme_tab_label(t, "zh-CN").chars() {
            assert!(ch.is_ascii() || cjk_slot(ch).is_some());
        }
    }
}
