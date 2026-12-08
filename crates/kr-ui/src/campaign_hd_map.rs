//! Pure-ASCII filename mappings for Story Mode & License Examination HD art assets.
//!
//! All remastered files under `web/assets/campaign_hd/` strictly use pure ASCII filenames
//! so macOS APFS/HFS+ DMG packaging and cross-platform CI deploys never encounter
//! Unicode NFC/NFD normalization mismatches. This module composes Hangul Jamo (NFD -> NFC)
//! before looking up Korean asset filenames referenced by original KartRider BML/JSON files.

use std::borrow::Cow;

/// Composes Hangul Jamo sequences (NFD) into canonical precomposed Hangul syllables (NFC).
/// Fast-paths pure ASCII strings with zero allocations.
pub fn normalize_hangul_nfc(input: &str) -> Cow<'_, str> {
    if input.is_ascii() {
        return Cow::Borrowed(input);
    }
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i] as u32;
        if (0x1100..=0x1112).contains(&c) && i + 1 < chars.len() {
            let v = chars[i + 1] as u32;
            if (0x1161..=0x1175).contains(&v) {
                let l_idx = c - 0x1100;
                let v_idx = v - 0x1161;
                let mut t_idx = 0u32;
                let mut consumed = 2;
                if i + 2 < chars.len() {
                    let t = chars[i + 2] as u32;
                    if (0x11A8..=0x11C2).contains(&t) {
                        t_idx = t - 0x11A7;
                        consumed = 3;
                    }
                }
                let code = 0xAC00 + (l_idx * 21 + v_idx) * 28 + t_idx;
                if let Some(ch) = char::from_u32(code) {
                    out.push(ch);
                    i += consumed;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    Cow::Owned(out)
}

/// Maps an original Story visual-novel character portrait filename (NFC or NFD)
/// to its pure-ASCII remastered filename under `web/assets/campaign_hd/scene_char/`.
pub fn map_scene_char_ascii(file: &str) -> Option<&'static str> {
    let nfc = normalize_hangul_nfc(file);
    match nfc.as_ref() {
        "고디우스_기본.png" => Some("godius_default.png"),
        "고디우스_오로라.png" => Some("godius_aurora.png"),
        "다오_01.png" => Some("dao_01.png"),
        "다오_02.png" => Some("dao_02.png"),
        "다오_03.png" => Some("dao_03.png"),
        "다오_04.png" => Some("dao_04.png"),
        "다오_05.png" => Some("dao_05.png"),
        "다오_06.png" => Some("dao_06.png"),
        "다오_07.png" => Some("dao_07.png"),
        "다오_08.png" => Some("dao_08.png"),
        "디지니_01.png" => Some("dizni_01.png"),
        "디지니_02.png" => Some("dizni_02.png"),
        "디지니_03.png" => Some("dizni_03.png"),
        "디지니_04.png" => Some("dizni_04.png"),
        "디지니_05.png" => Some("dizni_05.png"),
        "디지니_06.png" => Some("dizni_06.png"),
        "디지니_07.png" => Some("dizni_07.png"),
        "로두마니_정면기본.png" => Some("lodumani_front_default.png"),
        "로두마니_측면놀람.png" => Some("lodumani_side_surprised.png"),
        "로두마니_측면웃음.png" => Some("lodumani_side_smile.png"),
        "로두마니_측면화냄.png" => Some("lodumani_side_angry.png"),
        "마리드_01.png" => Some("marid_01.png"),
        "마리드_02.png" => Some("marid_02.png"),
        "마리드_03.png" => Some("marid_03.png"),
        "마리드_04.png" => Some("marid_04.png"),
        "마리드_05.png" => Some("marid_05.png"),
        "마리드_06.png" => Some("marid_06.png"),
        "마리드_07.png" => Some("marid_07.png"),
        "모스_01.png" => Some("mos_01.png"),
        "모스_02.png" => Some("mos_02.png"),
        "모스_03.png" => Some("mos_03.png"),
        "모스_04.png" => Some("mos_04.png"),
        "모스_05.png" => Some("mos_05.png"),
        "모스_06.png" => Some("mos_06.png"),
        "모스_07.png" => Some("mos_07.png"),
        "모스_08.png" => Some("mos_08.png"),
        "배찌_01.png" => Some("bazzi_01.png"),
        "배찌_02.png" => Some("bazzi_02.png"),
        "배찌_03.png" => Some("bazzi_03.png"),
        "배찌_04.png" => Some("bazzi_04.png"),
        "배찌_05.png" => Some("bazzi_05.png"),
        "배찌_06.png" => Some("bazzi_06.png"),
        "에띠_01.png" => Some("ethi_01.png"),
        "에띠_02.png" => Some("ethi_02.png"),
        "에띠_03.png" => Some("ethi_03.png"),
        "에띠_04.png" => Some("ethi_04.png"),
        "에띠_05.png" => Some("ethi_05.png"),
        "에띠_06.png" => Some("ethi_06.png"),
        "에띠_07.png" => Some("ethi_07.png"),
        "우니_01.png" => Some("uni_01.png"),
        "우니_02.png" => Some("uni_02.png"),
        "우니_03.png" => Some("uni_03.png"),
        "우니_05.png" => Some("uni_05.png"),
        "우니_06.png" => Some("uni_06.png"),
        "우니_07.png" => Some("uni_07.png"),
        "의문라이더_정면.png" => Some("mystery_rider_front.png"),
        "의문라이더_측면.png" => Some("mystery_rider_side.png"),
        "쟈콥1_기본.png" => Some("jacob1_default.png"),
        "쟈콥1_벙.png" => Some("jacob1_stunned.png"),
        "쟈콥1_웃음.png" => Some("jacob1_smile.png"),
        "쟈콥1_측면.png" => Some("jacob1_side.png"),
        "쟈콥1_하이.png" => Some("jacob1_hi.png"),
        "쟈콥1_화냄.png" => Some("jacob1_angry.png"),
        "쟈콥2_기본.png" => Some("jacob2_default.png"),
        "쟈콥2_벙.png" => Some("jacob2_stunned.png"),
        "쟈콥2_웃음.png" => Some("jacob2_smile.png"),
        "쟈콥2_측면.png" => Some("jacob2_side.png"),
        "쟈콥2_하이.png" => Some("jacob2_hi.png"),
        "쟈콥2_화냄.png" => Some("jacob2_angry.png"),
        "제사장_기본.png" => Some("priest_default.png"),
        "제사장_화냄.png" => Some("priest_angry.png"),
        "카파에_기본.png" => Some("kaphae_default.png"),
        "카파에_벙.png" => Some("kaphae_stunned.png"),
        "카파에_웃음.png" => Some("kaphae_smile.png"),
        "카파에_하이.png" => Some("kaphae_hi.png"),
        "카파에_화냄.png" => Some("kaphae_angry.png"),
        "케피_01.png" => Some("kephi_01.png"),
        "케피_02.png" => Some("kephi_02.png"),
        "케피_03.png" => Some("kephi_03.png"),
        "케피_04.png" => Some("kephi_04.png"),
        "케피_05.png" => Some("kephi_05.png"),
        "케피_06.png" => Some("kephi_06.png"),
        "해적부하_측면기본.png" => Some("pirate_minion_side_default.png"),
        "해적부하_측면놀람.png" => Some("pirate_minion_side_surprised.png"),
        "해적부하_측면웃기.png" => Some("pirate_minion_side_laugh.png"),
        "해적부하_측면화냄.png" => Some("pirate_minion_side_angry.png"),
        _ => None,
    }
}

/// Maps an original License exam image (`challenge_img/<code>/<file>`, NFC or NFD)
/// — including all 34 exam track minimaps and Korean exam slide filenames — to its
/// pure-ASCII filename under `web/assets/campaign_hd/challenge_img/<code>/`.
pub fn map_challenge_img_ascii(code: &str, file: &str) -> Option<&'static str> {
    let nfc = normalize_hangul_nfc(file);
    match (code, nfc.as_ref()) {
        ("26", "L3플래그전1.jpg") => Some("l3_flag_1.jpg"),
        ("26", "L3플래그전2.jpg") => Some("l3_flag_2.jpg"),
        ("31", "L2연속유도탄스샷1.png") => Some("l2_missile_1.jpg"),
        ("31", "L2연속유도탄스샷2.png") => Some("l2_missile_2.jpg"),
        ("00", "주행하기.png") => Some("minimap.png"),
        ("01", "배우기부스터연습.png") => Some("minimap.png"),
        ("02", "배우기부스터연습.png") => Some("minimap.png"),
        ("03", "미니맵이미지.png") => Some("minimap.png"),
        ("04", "주행하기.png") => Some("minimap.png"),
        ("05", "뱅크트랙 돌기.png") => Some("minimap.png"),
        ("10", "미니맵이미지.png") => Some("minimap.png"),
        ("11", "L3물폭탄연습.png") => Some("minimap.png"),
        ("12", "미니맵이미지.png") => Some("minimap.png"),
        ("13", "루키타임어택트랙이미지.png") => Some("minimap.png"),
        ("14", "루키자석연습.png") => Some("minimap.png"),
        ("15", "미니맵이미지.png") => Some("minimap.png"),
        ("16", "루키슬롯체인저.png") => Some("minimap.png"),
        ("17", "루키연카업그레이드.png") => Some("minimap.png"),
        ("18", "미니맵이미지.png") => Some("minimap.png"),
        ("20", "미니맵이미지.png") => Some("minimap.png"),
        ("21", "미니맵이미지.png") => Some("minimap.png"),
        ("22", "미니맵이미지.png") => Some("minimap.png"),
        ("23", "미니맵이미지.png") => Some("minimap.png"),
        ("24", "미니맵이미지.png") => Some("minimap.png"),
        ("25", "L3트랙타임어택.png") => Some("minimap.png"),
        ("26", "L3플래그전.png") => Some("minimap.png"),
        ("30", "미니맵이미지.png") => Some("minimap.png"),
        ("31", "L2연속유도탄.png") => Some("minimap.png"),
        ("32", "미니맵이미지.png") => Some("minimap.png"),
        ("33", "L2로두마니잡기.png") => Some("minimap.png"),
        ("34", "미니맵이미지.png") => Some("minimap.png"),
        ("35", "L2트랙타임어택.png") => Some("minimap.png"),
        ("41", "L1_01_track.png") => Some("minimap.png"),
        ("42", "L1로두마니잡기.png") => Some("minimap.png"),
        ("43", "L1_03_track.png") => Some("minimap.png"),
        ("44", "L1_04_track.png") => Some("minimap.png"),
        ("45", "L1_05_track@cn.png") => Some("minimap.png"),
        ("46", "L1_06_track.png") => Some("minimap.png"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn repo_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .expect("workspace root")
            .to_path_buf()
    }

    #[test]
    fn normalizes_hangul_nfd_to_nfc_and_maps_ascii_hd_files() {
        // Precomposed (NFC) and decomposed (NFD) for "다오_02.png"
        assert_eq!(map_scene_char_ascii("다오_02.png"), Some("dao_02.png"));
        assert_eq!(
            map_scene_char_ascii("\u{1103}\u{1161}\u{110B}\u{1169}_02.png"),
            Some("dao_02.png")
        );
        // Trailing consonant (jongseong) NFD -> NFC for "해적부하_측면웃기.png"
        assert_eq!(
            map_scene_char_ascii("해적부하_측면웃기.png"),
            Some("pirate_minion_side_laugh.png")
        );
        assert_eq!(
            map_scene_char_ascii("\u{1112}\u{1162}\u{110C}\u{1165}\u{11A8}\u{1107}\u{116E}\u{1112}\u{1161}_\u{110E}\u{1173}\u{11A8}\u{1106}\u{1167}\u{11AB}\u{110B}\u{116E}\u{11BA}\u{1100}\u{1175}.png"),
            Some("pirate_minion_side_laugh.png")
        );
        // License exam slide & minimap NFD -> NFC
        assert_eq!(
            map_challenge_img_ascii("26", "L3\u{1111}\u{1173}\u{11AF}\u{1105}\u{1162}\u{1100}\u{1173}\u{110C}\u{1165}\u{11AB}1.jpg"),
            Some("l3_flag_1.jpg")
        );
        assert_eq!(
            map_challenge_img_ascii("00", "\u{110C}\u{116E}\u{1112}\u{1162}\u{11BC}\u{1112}\u{1161}\u{1100}\u{1175}.png"),
            Some("minimap.png")
        );
        assert_eq!(
            map_challenge_img_ascii("45", "L1_05_track@cn.png"),
            Some("minimap.png")
        );
    }

    #[test]
    fn all_campaign_hd_assets_exist_and_are_pure_ascii() {
        let root = repo_root();
        let hd_root = root.join("web/assets/campaign_hd");
        assert!(hd_root.is_dir(), "missing {}", hd_root.display());

        // 1. Zero non-ASCII filenames anywhere under web/assets/campaign_hd
        fn check_ascii_dir(dir: &Path) -> usize {
            let mut count = 0;
            for entry in std::fs::read_dir(dir).expect("read_dir") {
                let entry = entry.expect("dir entry");
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                assert!(
                    name_str.is_ascii(),
                    "non-ASCII filename in campaign_hd: {}",
                    entry.path().display()
                );
                if entry.path().is_dir() {
                    count += check_ascii_dir(&entry.path());
                } else {
                    count += 1;
                }
            }
            count
        }
        let total_files = check_ascii_dir(&hd_root);
        assert!(
            total_files >= 450,
            "expected >=450 remastered campaign HD files, found {total_files}"
        );

        // 2. Every License exam minimap, slide, and tip image in LicenseCatalog resolves to HD
        let lic = kr_game::LicenseCatalog::load_content();
        assert!(!lic.exams.is_empty(), "expected non-empty license exams");

        for idx in 0..=5 {
            let p = hd_root.join(format!("license_badge/{idx}.png"));
            assert!(p.is_file(), "missing license badge {}", p.display());
        }

        for exam in &lic.exams {
            let code = exam.code.as_str();
            if let Some(mm) = exam.minimap_file.as_deref() {
                let mapped = map_challenge_img_ascii(code, mm)
                    .unwrap_or_else(|| panic!("unmapped minimap {code}/{mm}"));
                let p = hd_root.join("challenge_img").join(code).join(mapped);
                assert!(p.is_file(), "missing HD minimap {}", p.display());
            }
            for f in &exam.slide_files {
                let resolved = if let Some(m) = map_challenge_img_ascii(code, f) {
                    hd_root.join("challenge_img").join(code).join(m)
                } else {
                    let direct = hd_root.join("challenge_img").join(code).join(f);
                    if direct.is_file() {
                        direct
                    } else {
                        let stem = f.rsplit_once('.').map(|(s, _)| s).unwrap_or(f);
                        hd_root
                            .join("challenge_img")
                            .join(code)
                            .join(format!("{stem}.jpg"))
                    }
                };
                assert!(
                    resolved.is_file(),
                    "missing HD challenge slide for {code}/{f}: {}",
                    resolved.display()
                );
            }
        }

        for tips in lic.tips_by_tier.values() {
            for tip in tips {
                for opt in [&tip.image_file, &tip.image2_file, &tip.emotion_file] {
                    if let Some(f) = opt.as_deref() {
                        let p = hd_root.join("tip_img").join(f);
                        assert!(p.is_file(), "missing HD tip image {}", p.display());
                    }
                }
            }
        }

        // 3. Verify counts for Story backgrounds (35), portraits (117), maps (6), banners (6)
        let bg_cnt = std::fs::read_dir(hd_root.join("scene_bg")).unwrap().count();
        let char_cnt = std::fs::read_dir(hd_root.join("scene_char")).unwrap().count();
        let map_cnt = std::fs::read_dir(hd_root.join("story_map")).unwrap().count();
        let banner_cnt = std::fs::read_dir(hd_root.join("story_banner")).unwrap().count();
        assert_eq!(bg_cnt, 35, "expected 35 HD scene_bg panoramas");
        assert_eq!(char_cnt, 117, "expected 117 HD scene_char portraits");
        assert_eq!(map_cnt, 6, "expected 6 HD story_map panoramas");
        assert_eq!(banner_cnt, 6, "expected 6 HD story_banner images");
    }
}
