//! External JSON catalog loaders for karts, characters, track themes, and speedometers
//! (`content/catalog/{karts,characters,themes,speedometers}.json`).
//!
//! Shared by both `kr-game` and `kr-ui` on native and `wasm32`, supporting external
//! `content/` disk overrides on native targets and zero-cost embedded defaults everywhere.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::json::{JsonValue, load_content_json};

const EMBED_KARTS_JSON: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/catalog/karts.json"));
const EMBED_CHARACTERS_JSON: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/catalog/characters.json"));
const EMBED_THEMES_JSON: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/catalog/themes.json"));
const EMBED_SPEEDOMETERS_JSON: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/catalog/speedometers.json"));

fn canonical_lang(lang: &str) -> &str {
    let t = lang.trim();
    if t.is_empty()
        || t.eq_ignore_ascii_case("zh")
        || t.eq_ignore_ascii_case("zh-cn")
        || t.eq_ignore_ascii_case("cn")
        || t.eq_ignore_ascii_case("zh-hans")
    {
        "zh-CN"
    } else if t.eq_ignore_ascii_case("en") || t.to_ascii_lowercase().starts_with("en-") {
        "en"
    } else {
        t
    }
}

fn parse_lang_map(val: &JsonValue) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(entries) = val.as_object() {
        for (k, v) in entries {
            if let Some(s) = v.as_str() {
                map.insert(canonical_lang(k).to_string(), s.to_string());
            }
        }
    }
    map
}

fn lookup_lang<'a>(map: &'a HashMap<String, String>, lang: &str) -> Option<&'a str> {
    let canon = canonical_lang(lang);
    map.get(canon)
        .or_else(|| map.get("en"))
        .or_else(|| map.get("zh-CN"))
        .map(String::as_str)
}

// =============================================================================
// 1. Kart Catalog Config (`content/catalog/karts.json`)
// =============================================================================

#[derive(Debug, Clone)]
pub struct EngineGenMeta {
    pub engine_gen: u8,
    pub label: String,
    pub color: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct KartSeriesMeta {
    pub prefix: String,
    pub names: HashMap<String, String>,
    pub desc: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct KartNameEntry {
    pub id: i16,
    pub names: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct KartCatalogConfig {
    pub starter_folders: Vec<String>,
    pub preferred_folders: Vec<String>,
    pub bml_kart_id_to_folder: HashMap<i16, String>,
    pub unowned_badge_color: [f32; 4],
    pub default_badge_color: [f32; 4],
    pub engine_gens: Vec<EngineGenMeta>,
    pub series_prefixes: Vec<KartSeriesMeta>,
    pub grade_descriptions: HashMap<u8, HashMap<String, String>>,
    pub by_id_list: Vec<KartNameEntry>,
    pub by_id: HashMap<i16, HashMap<String, String>>,
    pub by_folder: HashMap<String, HashMap<String, String>>,
}

impl KartCatalogConfig {
    pub fn load() -> Self {
        let root = load_content_json("catalog/karts.json", EMBED_KARTS_JSON)
            .expect("valid content/catalog/karts.json");

        let starter_folders = root
            .get("starterFolders")
            .map(JsonValue::as_string_vec)
            .unwrap_or_default();
        let preferred_folders = root
            .get("preferredFolders")
            .map(JsonValue::as_string_vec)
            .unwrap_or_default();

        let mut bml_kart_id_to_folder = HashMap::new();
        if let Some(entries) = root.get_object("bmlKartIdToFolder") {
            for (k, v) in entries {
                if let (Ok(id), Some(folder)) = (k.parse::<i16>(), v.as_str()) {
                    bml_kart_id_to_folder.insert(id, folder.to_string());
                }
            }
        }

        let unowned_badge_color = root
            .get("unownedBadgeColor")
            .and_then(JsonValue::as_f32_array::<4>)
            .unwrap_or([0.34, 0.39, 0.46, 0.90]);
        let default_badge_color = root
            .get("defaultBadgeColor")
            .and_then(JsonValue::as_f32_array::<4>)
            .unwrap_or([0.36, 0.44, 0.56, 0.92]);

        let engine_gens: Vec<EngineGenMeta> = root
            .get_array("engineGenerations")
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| {
                        Some(EngineGenMeta {
                            engine_gen: v.get_u8("gen")?,
                            label: v.get_str("label")?.to_string(),
                            color: v
                                .get("color")
                                .and_then(JsonValue::as_f32_array::<4>)
                                .unwrap_or(default_badge_color),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let series_prefixes: Vec<KartSeriesMeta> = root
            .get_array("seriesPrefixes")
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| {
                        let prefix = v.get_str("prefix")?.to_ascii_lowercase();
                        let mut names = HashMap::new();
                        if let Some(zh) = v.get_str("zh-CN") {
                            names.insert("zh-CN".to_string(), zh.to_string());
                        }
                        if let Some(en) = v.get_str("en") {
                            names.insert("en".to_string(), en.to_string());
                        }
                        if let Some(nm) = v.get("names") {
                            names.extend(parse_lang_map(nm));
                        }
                        let desc = v.get("desc").map(parse_lang_map).unwrap_or_default();
                        Some(KartSeriesMeta {
                            prefix,
                            names,
                            desc,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let mut grade_descriptions = HashMap::new();
        if let Some(entries) = root.get_object("gradeDescriptions") {
            for (k, v) in entries {
                if let Ok(g) = k.parse::<u8>() {
                    grade_descriptions.insert(g, parse_lang_map(v));
                }
            }
        }

        let mut by_id_list = Vec::new();
        let mut by_id = HashMap::new();
        if let Some(arr) = root.get_array("byId") {
            for item in arr {
                let Some(id) = item.get_i16("id") else {
                    continue;
                };
                let mut names = HashMap::new();
                if let Some(entries) = item.as_object() {
                    for (k, v) in entries {
                        if k != "id" {
                            if let Some(s) = v.as_str() {
                                names.insert(canonical_lang(k).to_string(), s.to_string());
                            }
                        }
                    }
                }
                by_id.insert(id, names.clone());
                by_id_list.push(KartNameEntry { id, names });
            }
        }

        let mut by_folder = HashMap::new();
        if let Some(arr) = root.get_array("byFolder") {
            for item in arr {
                let Some(folder) = item.get_str("folder") else {
                    continue;
                };
                let mut names = HashMap::new();
                if let Some(entries) = item.as_object() {
                    for (k, v) in entries {
                        if k != "folder" {
                            if let Some(s) = v.as_str() {
                                names.insert(canonical_lang(k).to_string(), s.to_string());
                            }
                        }
                    }
                }
                by_folder.insert(folder.to_ascii_lowercase(), names);
            }
        }

        Self {
            starter_folders,
            preferred_folders,
            bml_kart_id_to_folder,
            unowned_badge_color,
            default_badge_color,
            engine_gens,
            series_prefixes,
            grade_descriptions,
            by_id_list,
            by_id,
            by_folder,
        }
    }

    pub fn lookup_name_by_id(&self, kart_id: i16, lang: &str) -> Option<&str> {
        self.by_id.get(&kart_id).and_then(|m| lookup_lang(m, lang))
    }

    pub fn lookup_name_by_folder(&self, folder: &str, lang: &str) -> Option<&str> {
        let low = folder.to_ascii_lowercase();
        self.by_folder.get(&low).and_then(|m| lookup_lang(m, lang))
    }

    pub fn bml_folder(&self, kart_id: i16) -> Option<&str> {
        self.bml_kart_id_to_folder.get(&kart_id).map(String::as_str)
    }

    pub fn engine_gen_label(&self, engine_gen: u8) -> &str {
        self.engine_gens
            .iter()
            .find(|g| g.engine_gen == engine_gen)
            .map(|g| g.label.as_str())
            .unwrap_or("SP")
    }

    pub fn engine_gen_badge_color(&self, engine_gen: u8, owned: bool) -> [f32; 4] {
        if !owned {
            return self.unowned_badge_color;
        }
        self.engine_gens
            .iter()
            .find(|g| g.engine_gen == engine_gen)
            .map(|g| g.color)
            .unwrap_or(self.default_badge_color)
    }

    pub fn series_name<'s, 'a>(&'s self, folder: &'a str, lang: &str) -> Option<(&'s str, &'a str)> {
        let low = folder.to_ascii_lowercase();
        for s in &self.series_prefixes {
            if let Some(rest) = low.strip_prefix(s.prefix.as_str()) {
                if let Some(nm) = s.names.get(canonical_lang(lang)) {
                    let rest_start = folder.len() - rest.len();
                    return Some((nm.as_str(), &folder[rest_start..]));
                }
            }
        }
        None
    }

    pub fn kart_desc(&self, folder: &str, grade: u8, lang: &str) -> &str {
        let low = folder.to_ascii_lowercase();
        for s in &self.series_prefixes {
            if low.starts_with(s.prefix.as_str()) && !s.desc.is_empty() {
                if let Some(d) = lookup_lang(&s.desc, lang) {
                    return d;
                }
            }
        }
        let eff_grade = if grade >= 8 {
            8
        } else if low.contains("z7") || grade >= 7 {
            7
        } else if low.contains("sr") || grade >= 6 {
            6
        } else if low.contains("pro") || grade >= 5 {
            5
        } else if grade >= 1 {
            grade
        } else {
            1
        };
        self.grade_descriptions
            .get(&eff_grade)
            .and_then(|m| lookup_lang(m, lang))
            .unwrap_or("")
    }
}

pub fn kart_catalog_cfg() -> &'static KartCatalogConfig {
    static CFG: OnceLock<KartCatalogConfig> = OnceLock::new();
    CFG.get_or_init(KartCatalogConfig::load)
}

// =============================================================================
// 2. Character Catalog (`content/catalog/characters.json`)
// =============================================================================

#[derive(Debug, Clone)]
pub struct CharacterEntry {
    pub id: String,
    pub aliases: Vec<String>,
    pub bml_id: Option<u32>,
    pub core: bool,
    pub preload_face: bool,
    pub color: [f32; 4],
    pub names: HashMap<String, String>,
    pub bio: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct CharacterCatalog {
    pub default_color: [f32; 4],
    pub default_bio: HashMap<String, String>,
    pub characters: Vec<CharacterEntry>,
    by_id: HashMap<String, usize>,
    by_bml_id: HashMap<u32, usize>,
}

impl CharacterCatalog {
    pub fn load() -> Self {
        let root = load_content_json("catalog/characters.json", EMBED_CHARACTERS_JSON)
            .expect("valid content/catalog/characters.json");

        let default_color = root
            .get("defaultColor")
            .and_then(JsonValue::as_f32_array::<4>)
            .unwrap_or([0.10, 0.50, 0.95, 1.0]);
        let default_bio = root
            .get("defaultBio")
            .map(parse_lang_map)
            .unwrap_or_default();

        let mut characters = Vec::new();
        let mut by_id = HashMap::new();
        let mut by_bml_id = HashMap::new();

        if let Some(arr) = root.get_array("characters") {
            for item in arr {
                let Some(id) = item.get_str("id").map(|s| s.to_ascii_lowercase()) else {
                    continue;
                };
                let aliases = item
                    .get("aliases")
                    .map(JsonValue::as_string_vec)
                    .unwrap_or_default();
                let bml_id = item.get_u32("bmlId");
                let core = item.get_bool("core").unwrap_or(false);
                let preload_face = item.get_bool("preloadFace").unwrap_or(false);
                let color = item
                    .get("color")
                    .and_then(JsonValue::as_f32_array::<4>)
                    .unwrap_or(default_color);
                let names = item.get("names").map(parse_lang_map).unwrap_or_default();
                let bio = item.get("bio").map(parse_lang_map).unwrap_or_default();

                let idx = characters.len();
                by_id.insert(id.clone(), idx);
                for a in &aliases {
                    by_id.insert(a.to_ascii_lowercase(), idx);
                }
                if let Some(bid) = bml_id {
                    by_bml_id.insert(bid, idx);
                }
                characters.push(CharacterEntry {
                    id,
                    aliases,
                    bml_id,
                    core,
                    preload_face,
                    color,
                    names,
                    bio,
                });
            }
        }

        Self {
            default_color,
            default_bio,
            characters,
            by_id,
            by_bml_id,
        }
    }

    pub fn get(&self, id: &str) -> Option<&CharacterEntry> {
        let low = id.trim().to_ascii_lowercase();
        self.by_id.get(&low).and_then(|&i| self.characters.get(i))
    }

    pub fn bml_id_to_name(&self, bml_id: u32) -> &str {
        self.by_bml_id
            .get(&bml_id)
            .and_then(|&i| self.characters.get(i))
            .map(|c| c.id.as_str())
            .unwrap_or("bazzi")
    }

    pub fn core_ids(&self) -> impl Iterator<Item = &str> {
        self.characters
            .iter()
            .filter(|c| c.core)
            .map(|c| c.id.as_str())
    }

    pub fn preload_face_ids(&self) -> impl Iterator<Item = &str> {
        self.characters
            .iter()
            .filter(|c| c.preload_face)
            .map(|c| c.id.as_str())
    }

    pub fn signature_color(&self, id: &str) -> [f32; 4] {
        self.get(id).map(|c| c.color).unwrap_or(self.default_color)
    }

    pub fn display_name(&self, id: &str, lang: &str) -> String {
        if let Some(ch) = self.get(id) {
            if let Some(n) = lookup_lang(&ch.names, lang) {
                return n.to_string();
            }
        }
        id.to_ascii_uppercase()
    }

    pub fn store_bio(&self, id: &str, lang: &str) -> &str {
        if let Some(ch) = self.get(id) {
            if let Some(b) = lookup_lang(&ch.bio, lang) {
                return b;
            }
        }
        lookup_lang(&self.default_bio, lang).unwrap_or("")
    }
}

pub fn character_catalog() -> &'static CharacterCatalog {
    static CAT: OnceLock<CharacterCatalog> = OnceLock::new();
    CAT.get_or_init(CharacterCatalog::load)
}

// =============================================================================
// 3. Track Theme Catalog (`content/catalog/themes.json`)
// =============================================================================

#[derive(Debug, Clone)]
pub struct ThemeEntry {
    pub id: String,
    pub prefix: String,
    pub tab: HashMap<String, String>,
    pub full: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct ThemeCatalog {
    pub fallback_tab: HashMap<String, String>,
    pub extra_prefix_labels: HashMap<String, HashMap<String, String>>,
    pub themes: Vec<ThemeEntry>,
    pub theme_ids: Vec<String>,
    by_id: HashMap<String, usize>,
    by_prefix: HashMap<String, usize>,
}

impl ThemeCatalog {
    pub fn load() -> Self {
        let root = load_content_json("catalog/themes.json", EMBED_THEMES_JSON)
            .expect("valid content/catalog/themes.json");

        let fallback_tab = root
            .get("fallbackTab")
            .map(parse_lang_map)
            .unwrap_or_default();

        let mut extra_prefix_labels = HashMap::new();
        if let Some(entries) = root.get_object("extraPrefixLabels") {
            for (k, v) in entries {
                extra_prefix_labels.insert(k.to_ascii_lowercase(), parse_lang_map(v));
            }
        }

        let mut themes = Vec::new();
        let mut theme_ids = Vec::new();
        let mut by_id = HashMap::new();
        let mut by_prefix = HashMap::new();

        if let Some(arr) = root.get_array("themes") {
            for item in arr {
                let Some(id) = item.get_str("id").map(|s| s.to_ascii_uppercase()) else {
                    continue;
                };
                let prefix = item
                    .get_str("prefix")
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_else(|| id.to_ascii_lowercase());
                let tab = item.get("tab").map(parse_lang_map).unwrap_or_default();
                let full = item.get("full").map(parse_lang_map).unwrap_or_default();
                let idx = themes.len();
                by_id.insert(id.clone(), idx);
                by_prefix.insert(prefix.clone(), idx);
                theme_ids.push(id.clone());
                themes.push(ThemeEntry {
                    id,
                    prefix,
                    tab,
                    full,
                });
            }
        }

        Self {
            fallback_tab,
            extra_prefix_labels,
            themes,
            theme_ids,
            by_id,
            by_prefix,
        }
    }

    pub fn tab_label(&self, theme_id: &str, lang: &str) -> &str {
        let up = theme_id.trim().to_ascii_uppercase();
        if let Some(&idx) = self.by_id.get(&up) {
            if let Some(lbl) = lookup_lang(&self.themes[idx].tab, lang) {
                return lbl;
            }
        }
        lookup_lang(&self.fallback_tab, lang).unwrap_or("OTHER")
    }

    pub fn full_label_for_prefix(&self, prefix: &str, lang: &str) -> Option<&str> {
        let low = prefix.trim().to_ascii_lowercase();
        if let Some(&idx) = self.by_prefix.get(&low) {
            return lookup_lang(&self.themes[idx].full, lang)
                .or_else(|| lookup_lang(&self.themes[idx].tab, lang));
        }
        self.extra_prefix_labels
            .get(&low)
            .and_then(|m| lookup_lang(m, lang))
    }

    /// Serializes `prefix -> localized full theme name` as JSON for web clients (`/api/content/themes?lang=...`).
    pub fn to_web_json(&self, lang: &str) -> String {
        let canon = canonical_lang(lang);
        let mut out = String::with_capacity(2048);
        out.push_str("{\"lang\":\"");
        out.push_str(&crate::models::escape_json(canon));
        out.push_str("\",\"themes\":{");
        let mut first = true;
        for t in &self.themes {
            if !first {
                out.push(',');
            }
            first = false;
            let lbl = lookup_lang(&t.full, canon)
                .or_else(|| lookup_lang(&t.tab, canon))
                .unwrap_or(&t.id);
            out.push('"');
            out.push_str(&crate::models::escape_json(&t.prefix));
            out.push_str("\":\"");
            out.push_str(&crate::models::escape_json(lbl));
            out.push('"');
        }
        for (pref, map) in &self.extra_prefix_labels {
            if let Some(lbl) = lookup_lang(map, canon) {
                if !first {
                    out.push(',');
                }
                first = false;
                out.push('"');
                out.push_str(&crate::models::escape_json(pref));
                out.push_str("\":\"");
                out.push_str(&crate::models::escape_json(lbl));
                out.push('"');
            }
        }
        out.push_str("}}");
        out
    }
}

pub fn theme_catalog() -> &'static ThemeCatalog {
    static CAT: OnceLock<ThemeCatalog> = OnceLock::new();
    CAT.get_or_init(ThemeCatalog::load)
}

// =============================================================================
// 4. Speedometer Layout Catalog (`content/catalog/speedometers.json`)
// =============================================================================

#[derive(Debug, Clone)]
pub struct SpecialSpeedometerLayout {
    pub id: String,
    pub bml_names: Vec<String>,
    pub asset: String,
    pub rect: [f32; 4],
    pub pivot: [f32; 2],
    pub tip_r: f32,
    pub min_deg: f32,
    pub max_deg: f32,
    pub max_val: f32,
    pub needle_col: [f32; 4],
    pub jewel_r: f32,
    pub jewel_col: [f32; 4],
    pub n2o_center: [f32; 2],
    pub n2o_r_in: f32,
    pub n2o_r_out: f32,
    pub n2o_start_deg: f32,
    pub n2o_end_deg: f32,
    pub n2o_badge_center: [f32; 2],
    pub n2o_badge_size: [f32; 2],
    pub n2o_col: [f32; 4],
    pub boxy: bool,
    pub heart_zero: bool,
    pub kmh_box: [f32; 4],
    pub kmh_digit_sz: [f32; 2],
    pub kmh_col: [f32; 4],
    pub kmh_boost_col: [f32; 4],
    pub kmh_core: Option<[f32; 4]>,
    pub lucci_box: [f32; 4],
    /// Optional piecewise-linear `(kmh, deg)` stops (e.g. `cotton` nonlinear gauge dial).
    pub needle_curve: Vec<[f32; 2]>,
}

impl SpecialSpeedometerLayout {
    /// Evaluates needle angle in degrees for `speed_kmh` using either `needle_curve`
    /// or linear interpolation across `[0, max_val] -> [min_deg, max_deg]`.
    pub fn needle_angle_deg(&self, speed_kmh: f32) -> f32 {
        let v = speed_kmh.clamp(0.0, self.max_val);
        if self.needle_curve.len() >= 2 {
            for win in self.needle_curve.windows(2) {
                let [v0, d0] = win[0];
                let [v1, d1] = win[1];
                if v <= v1 && v1 > v0 {
                    let t = ((v - v0) / (v1 - v0)).clamp(0.0, 1.0);
                    return d0 + t * (d1 - d0);
                }
            }
            return self.needle_curve.last().map(|p| p[1]).unwrap_or(self.max_deg);
        }
        let t = if self.max_val > 0.0 {
            (v / self.max_val).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.min_deg + t * (self.max_deg - self.min_deg)
    }
}

#[derive(Debug, Clone)]
pub struct SpeedometerCatalog {
    pub special: Vec<SpecialSpeedometerLayout>,
    by_id: HashMap<String, usize>,
}

impl SpeedometerCatalog {
    pub fn load() -> Self {
        let root = load_content_json("catalog/speedometers.json", EMBED_SPEEDOMETERS_JSON)
            .expect("valid content/catalog/speedometers.json");
        let mut special = Vec::new();
        let mut by_id = HashMap::new();

        if let Some(arr) = root.get_array("special") {
            for item in arr {
                let Some(id) = item.get_str("id").map(|s| s.to_ascii_lowercase()) else {
                    continue;
                };
                let bml_names = item
                    .get("bmlNames")
                    .map(JsonValue::as_string_vec)
                    .unwrap_or_else(|| vec![id.clone()]);
                let needle_curve = item
                    .get_array("needleCurve")
                    .map(|pts| {
                        pts.iter()
                            .filter_map(JsonValue::as_f32_array::<2>)
                            .collect()
                    })
                    .unwrap_or_default();

                let spec = SpecialSpeedometerLayout {
                    id: id.clone(),
                    bml_names: bml_names.clone(),
                    asset: item.get_str("asset").unwrap_or("").to_string(),
                    rect: item
                        .get("rect")
                        .and_then(JsonValue::as_f32_array::<4>)
                        .unwrap_or([550.0, 407.0, 793.0, 584.0]),
                    pivot: item
                        .get("pivot")
                        .and_then(JsonValue::as_f32_array::<2>)
                        .unwrap_or([136.0, 66.0]),
                    tip_r: item.get_f32("tipR").unwrap_or(49.0),
                    min_deg: item.get_f32("minDeg").unwrap_or(-15.0),
                    max_deg: item.get_f32("maxDeg").unwrap_or(195.0),
                    max_val: item.get_f32("maxVal").unwrap_or(375.0),
                    needle_col: item
                        .get("needleCol")
                        .and_then(JsonValue::as_f32_array::<4>)
                        .unwrap_or([1.0, 0.2, 0.1, 1.0]),
                    jewel_r: item.get_f32("jewelR").unwrap_or(8.0),
                    jewel_col: item
                        .get("jewelCol")
                        .and_then(JsonValue::as_f32_array::<4>)
                        .unwrap_or([1.0, 0.16, 0.12, 1.0]),
                    n2o_center: item
                        .get("n2oCenter")
                        .and_then(JsonValue::as_f32_array::<2>)
                        .unwrap_or([32.0, 98.0]),
                    n2o_r_in: item.get_f32("n2oRIn").unwrap_or(18.0),
                    n2o_r_out: item.get_f32("n2oROut").unwrap_or(22.0),
                    n2o_start_deg: item.get_f32("n2oStartDeg").unwrap_or(115.5),
                    n2o_end_deg: item.get_f32("n2oEndDeg").unwrap_or(-132.5),
                    n2o_badge_center: item
                        .get("n2oBadgeCenter")
                        .and_then(JsonValue::as_f32_array::<2>)
                        .unwrap_or([28.0, 98.0]),
                    n2o_badge_size: item
                        .get("n2oBadgeSize")
                        .and_then(JsonValue::as_f32_array::<2>)
                        .unwrap_or([30.0, 11.5]),
                    n2o_col: item
                        .get("n2oCol")
                        .and_then(JsonValue::as_f32_array::<4>)
                        .unwrap_or([0.22, 0.84, 1.0, 1.0]),
                    boxy: item.get_bool("boxy").unwrap_or(false),
                    heart_zero: item.get_bool("heartZero").unwrap_or(false),
                    kmh_box: item
                        .get("kmhBox")
                        .and_then(JsonValue::as_f32_array::<4>)
                        .unwrap_or([103.0, 88.0, 169.0, 109.0]),
                    kmh_digit_sz: item
                        .get("kmhDigitSz")
                        .and_then(JsonValue::as_f32_array::<2>)
                        .unwrap_or([21.5, 21.0]),
                    kmh_col: item
                        .get("kmhCol")
                        .and_then(JsonValue::as_f32_array::<4>)
                        .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                    kmh_boost_col: item
                        .get("kmhBoostCol")
                        .and_then(JsonValue::as_f32_array::<4>)
                        .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                    kmh_core: item.get("kmhCore").and_then(JsonValue::as_f32_array::<4>),
                    lucci_box: item
                        .get("lucciBox")
                        .and_then(JsonValue::as_f32_array::<4>)
                        .unwrap_or([111.0, 140.0, 208.0, 155.0]),
                    needle_curve,
                };
                let idx = special.len();
                by_id.insert(id, idx);
                for alias in bml_names {
                    by_id.insert(alias.to_ascii_lowercase(), idx);
                }
                special.push(spec);
            }
        }

        Self { special, by_id }
    }

    pub fn get_special(&self, id: &str) -> Option<&SpecialSpeedometerLayout> {
        let low = id.trim().to_ascii_lowercase();
        self.by_id.get(&low).and_then(|&i| self.special.get(i))
    }
}

pub fn speedometer_catalog() -> &'static SpeedometerCatalog {
    static CAT: OnceLock<SpeedometerCatalog> = OnceLock::new();
    CAT.get_or_init(SpeedometerCatalog::load)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_catalog_jsons_load_all_karts_chars_themes_and_speedometers() {
        let karts = kart_catalog_cfg();
        assert_eq!(karts.by_id_list.len(), 414);
        assert_eq!(karts.lookup_name_by_folder("cotton7", "zh-CN"), Some("棉花糖 SRX-9"));
        assert_eq!(karts.lookup_name_by_folder("cotton7", "en"), Some("Cotton SRX-9"));
        assert_eq!(karts.engine_gen_label(7), "Z7");

        let chars = character_catalog();
        assert_eq!(chars.core_ids().count(), 8);
        assert_eq!(chars.display_name("dao", "zh-CN"), "皮蛋");
        assert_eq!(chars.bml_id_to_name(12), "neo");

        let themes = theme_catalog();
        assert_eq!(themes.theme_ids.len(), 34);
        assert_eq!(themes.tab_label("ICE", "zh-CN"), "冰河");
        assert_eq!(themes.full_label_for_prefix("god", "zh-CN"), Some("神之国度"));

        let speedos = speedometer_catalog();
        assert_eq!(speedos.special.len(), 4);
        let cotton = speedos.get_special("cotton").expect("cotton layout");
        assert!((cotton.needle_angle_deg(0.0) - (-90.0)).abs() < 1e-4);
        assert!((cotton.needle_angle_deg(250.0) - 90.0).abs() < 1e-4);
    }
}
