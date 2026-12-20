//! Generic data-driven Story Mode engine loaded from external JSON configs under
//! `content/stories/*.json` and localized via `content/locales/campaign/<lang>.json`.
//!
//! Zero story chapters, dialogue lines, or chapter-specific rules are hardcoded in source:
//! adding a chapter or a new language requires only JSON files under `content/`.

use std::collections::HashMap;
use std::fmt::Write as _;

use kr_rho::Vfs;
use kr_store::{LocaleTable, escape_json};
#[cfg(not(target_arch = "wasm32"))]
use kr_store::{JsonValue, load_content_json};

use crate::campaign_i18n::campaign_locales;
#[cfg(not(target_arch = "wasm32"))]
use crate::mission::MissionKind;
use crate::mission::{MissionConfig, MissionRivalSpec};
use crate::stage::TeamId;

#[cfg(not(target_arch = "wasm32"))]
const EMBED_STORY_INDEX: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/stories/index.json"));

#[cfg(not(target_arch = "wasm32"))]
const EMBED_STORY_FILES: &[(&str, &str)] = &[
    (
        "chapter1.json",
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/stories/chapter1.json")),
    ),
    (
        "extra1.json",
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/stories/extra1.json")),
    ),
    (
        "chapter2.json",
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/stories/chapter2.json")),
    ),
    (
        "chapter_china.json",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../content/stories/chapter_china.json"
        )),
    ),
    (
        "chapter3.json",
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/stories/chapter3.json")),
    ),
    (
        "chapter_moonhill.json",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../content/stories/chapter_moonhill.json"
        )),
    ),
];

/// One stitched tile inside a chapter's panoramic overworld map.
#[derive(Debug, Clone)]
pub struct MapTileSpec {
    pub texture: String,
    pub dst_x: i32,
    pub dst_y: i32,
    pub src_w: u32,
    pub src_h: u32,
}

/// One road polyline connecting nodes on the overworld map.
#[derive(Debug, Clone)]
pub struct StoryRoadSegment {
    pub from_step: Option<u8>,
    pub to_step: u8,
    pub points: Vec<[i32; 2]>,
}

/// One character standing on stage during a cutscene frame.
#[derive(Debug, Clone)]
pub struct CutsceneChar {
    pub id: String,
    pub pos_x: f32,
    pub pos_y: f32,
    pub emotion: String,
    pub portrait_texture: Option<String>,
}

/// One visual-novel cutscene beat stored generically with locale keys.
#[derive(Debug, Clone)]
pub struct CutsceneFrameSpec {
    pub bg_texture: Option<String>,
    pub bgm_theme: Option<String>,
    pub bgm_file: Option<String>,
    pub fx_sound: Option<String>,
    pub shake_ms: u32,
    pub speaker_key: String,
    pub text_key: String,
    pub chars: Vec<CutsceneChar>,
}

/// One resolved visual-novel cutscene beat for a specific language.
#[derive(Debug, Clone)]
pub struct CutsceneFrame {
    pub bg_texture: Option<String>,
    pub bgm_theme: Option<String>,
    pub bgm_file: Option<String>,
    pub fx_sound: Option<String>,
    pub shake_ms: u32,
    pub speaker: String,
    pub text: String,
    pub chars: Vec<CutsceneChar>,
}

/// Rival template inside a Story episode config (name resolved via `name_key`).
#[derive(Debug, Clone)]
pub struct StoryRivalTemplate {
    pub name_key: String,
    pub char_name: String,
    pub kart_id: i16,
    pub difficulty_pt: u32,
    pub team: TeamId,
    pub start_lead_m: f32,
    pub is_target_dummy: bool,
    pub dummy_name: Option<String>,
}

/// One episode inside a Story Mode chapter.
#[derive(Debug, Clone)]
pub struct StoryStepSpec {
    pub chapter_id: u8,
    pub chapter_name: String,
    pub step_id: u8,
    pub pre_condition_ids: Vec<u8>,
    pub mode: String,
    pub step_type: u32,
    pub title_key: String,
    pub synopsis_key: String,
    pub howto_clear_key: String,
    pub prize_label_key: String,
    pub objective_key: String,
    /// Default-locale resolved display strings (kept populated for direct callers/tests).
    pub title: String,
    pub synopsis: String,
    pub howto_clear: String,
    pub prize_label: String,
    pub map_x: i32,
    pub map_y: i32,
    pub visual_scene: String,
    pub ready_stage: String,
    pub reward_lucci: u32,
    pub reward_rp: u32,
    pub mission: MissionConfig,
    pub rival_templates: Vec<StoryRivalTemplate>,
    pub cutscene: Vec<CutsceneFrameSpec>,
}

/// Complete specification of one Story Mode chapter.
#[derive(Debug, Clone)]
pub struct StoryChapterSpec {
    pub id: u8,
    pub name: String,
    pub title_key: String,
    pub sub_title_key: String,
    pub desc_key: String,
    /// Default-locale resolved display strings.
    pub title: String,
    pub sub_title: String,
    pub desc: String,
    pub select_image: String,
    pub bgm_theme: String,
    pub map_width: u32,
    pub map_height: u32,
    pub map_tiles: Vec<MapTileSpec>,
    pub start_pos: [i32; 2],
    pub roads: Vec<StoryRoadSegment>,
    pub steps: Vec<StoryStepSpec>,
}

/// Complete generic Story Mode catalog loaded from `content/stories/*.json`.
#[derive(Debug, Clone, Default)]
pub struct StoryCatalog {
    pub chapters: Vec<StoryChapterSpec>,
    portrait_aliases: HashMap<String, String>,
}

impl StoryCatalog {
    /// Loads the Story catalog from `content/stories/index.json` & `content/stories/*.json`.
    pub fn load_content() -> Self {
        Self::load_with_locales(campaign_locales())
    }

    /// Backwards-compatible entry point (now loads generically from `content/stories/*.json`
    /// rather than parsing hardcoded VFS chapter tables).
    pub fn load(_vfs: &Vfs) -> Self {
        Self::load_content()
    }

    /// Loads the Story catalog resolving default text fields from `locales`.
    pub fn load_with_locales(locales: &LocaleTable) -> Self {
        #[allow(unused_mut)]
        let mut chapters: Vec<StoryChapterSpec> = Vec::new();
        #[allow(unused_mut)]
        let mut portrait_aliases: HashMap<String, String> = HashMap::new();

        #[cfg(not(target_arch = "wasm32"))]
        {
            let Ok(index_val) = load_content_json("stories/index.json", EMBED_STORY_INDEX) else {
                return Self::default();
            };
            if let Some(aliases) = index_val.get_object("portraitAliases") {
                for (k, v) in aliases {
                    if let Some(target) = v.as_str() {
                        portrait_aliases.insert(k.to_ascii_lowercase(), target.to_ascii_lowercase());
                    }
                }
            }
            let chapter_files = index_val
                .get("chapters")
                .map(JsonValue::as_string_vec)
                .unwrap_or_default();

            for fname in chapter_files {
                let rel = format!("stories/{fname}");
                let embedded = EMBED_STORY_FILES
                    .iter()
                    .find(|(name, _)| *name == fname)
                    .map(|(_, src)| *src)
                    .unwrap_or("");
                let parsed = if !embedded.is_empty() {
                    load_content_json(&rel, embedded)
                } else {
                    load_external_only_json(&rel)
                };
                if let Ok(ch_val) = parsed {
                    if let Some(ch) = parse_chapter_json(&ch_val, locales) {
                        chapters.push(ch);
                    }
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = locales;

        chapters.sort_by_key(|c| c.id);
        Self {
            chapters,
            portrait_aliases,
        }
    }

    pub fn chapter_by_name(&self, name: &str) -> Option<&StoryChapterSpec> {
        self.chapters
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
    }

    pub fn chapter_by_id(&self, id: u8) -> Option<&StoryChapterSpec> {
        self.chapters.iter().find(|c| c.id == id)
    }

    pub fn step(&self, chapter_id: u8, step_id: u8) -> Option<&StoryStepSpec> {
        self.chapter_by_id(chapter_id)?
            .steps
            .iter()
            .find(|s| s.step_id == step_id)
    }

    pub fn step_by_name(&self, chapter_name: &str, step_id: u8) -> Option<&StoryStepSpec> {
        self.chapter_by_name(chapter_name)?
            .steps
            .iter()
            .find(|s| s.step_id == step_id)
    }

    /// Resolves portrait alias for custom authored scenes.
    pub fn portrait_alias(&self, char_id: &str) -> Option<&str> {
        self.portrait_aliases
            .get(&char_id.trim().to_ascii_lowercase())
            .map(String::as_str)
    }

    /// Resolves a chapter episode's cutscene frames for `lang` from external JSON + locale bundle.
    pub fn cutscene_for_lang(
        &self,
        chapter_name: &str,
        step_id: u8,
        lang: &str,
    ) -> Vec<CutsceneFrame> {
        let Some(st) = self.step_by_name(chapter_name, step_id) else {
            return Vec::new();
        };
        resolve_cutscene_frames(&st.cutscene, campaign_locales(), lang)
    }

    /// Backwards-compatible cutscene accessor (resolves default locale from `content/stories/*.json`).
    pub fn parse_cutscene(
        &self,
        _vfs: &Vfs,
        chapter_name: &str,
        visual_scene: &str,
    ) -> Vec<CutsceneFrame> {
        let Some(ch) = self.chapter_by_name(chapter_name) else {
            return Vec::new();
        };
        let target = visual_scene.trim().trim_end_matches(".bml");
        let Some(st) = ch
            .steps
            .iter()
            .find(|s| s.visual_scene.trim().trim_end_matches(".bml").eq_ignore_ascii_case(target))
        else {
            return Vec::new();
        };
        resolve_cutscene_frames(&st.cutscene, campaign_locales(), "zh-CN")
    }

    /// Check whether a Story episode is unlocked given cleared step IDs in that chapter.
    pub fn is_step_unlocked(step: &StoryStepSpec, cleared_steps: &[u8]) -> bool {
        if step.pre_condition_ids.is_empty() {
            return true;
        }
        step.pre_condition_ids
            .iter()
            .any(|req| cleared_steps.contains(req))
    }

    /// Builds a localized `MissionConfig` for a given episode and language.
    pub fn mission_for_lang(ch: &StoryChapterSpec, st: &StoryStepSpec, lang: &str) -> MissionConfig {
        let loc = campaign_locales();
        let mut mc = st.mission.clone();
        mc.title = loc.get_or(lang, &st.title_key, &st.title).to_string();
        let ch_title = loc.get_or(lang, &ch.title_key, &ch.title);
        mc.subtitle = if loc.normalize_lang(lang) == "zh-CN" {
            format!("{ch_title} · 第{}话", st.step_id)
        } else {
            format!("{ch_title} · Ep. {}", st.step_id)
        };
        mc.objective_text = loc
            .get_or(lang, &st.objective_key, &st.mission.objective_text)
            .to_string();
        if !st.rival_templates.is_empty() {
            mc.rivals = st
                .rival_templates
                .iter()
                .enumerate()
                .map(|(idx, rt)| {
                    let fallback = st
                        .mission
                        .rivals
                        .get(idx)
                        .map(|r| r.name.as_str())
                        .unwrap_or(&rt.char_name);
                    MissionRivalSpec {
                        name: loc.get_or(lang, &rt.name_key, fallback).to_string(),
                        char_name: rt.char_name.clone(),
                        kart_id: rt.kart_id,
                        difficulty_pt: rt.difficulty_pt,
                        team: rt.team,
                        start_lead_m: rt.start_lead_m,
                        is_target_dummy: rt.is_target_dummy,
                        dummy_name: rt.dummy_name.clone(),
                        explicit_speed_ms: None,
                    }
                })
                .collect();
        }
        mc
    }

    /// Serialize all chapters + overworld maps + episode summaries + player progress in default locale.
    pub fn to_catalog_json(
        &self,
        progress: &HashMap<(u8, u8), (bool, Option<u32>, u32)>,
        unlock_all: bool,
    ) -> String {
        self.to_catalog_json_for_lang("zh-CN", progress, unlock_all)
    }

    /// Serialize all chapters + overworld maps + episode summaries + player progress for `lang`.
    pub fn to_catalog_json_for_lang(
        &self,
        lang: &str,
        progress: &HashMap<(u8, u8), (bool, Option<u32>, u32)>,
        unlock_all: bool,
    ) -> String {
        let loc = campaign_locales();
        let canon_lang = loc.normalize_lang(lang);
        let total_steps: usize = self.chapters.iter().map(|c| c.steps.len()).sum();
        let total_cleared = progress.values().filter(|p| p.0).count();

        let mut s = String::with_capacity(48 * 1024);
        let _ = write!(
            s,
            "{{\"lang\":\"{}\",\"totalEpisodes\":{},\"clearedEpisodes\":{},\"chapters\":[",
            escape_json(canon_lang),
            total_steps,
            total_cleared
        );

        for (ci, ch) in self.chapters.iter().enumerate() {
            if ci > 0 {
                s.push(',');
            }
            let cleared_in_ch: Vec<u8> = ch
                .steps
                .iter()
                .filter(|st| progress.get(&(ch.id, st.step_id)).is_some_and(|p| p.0))
                .map(|st| st.step_id)
                .collect();

            let title = loc.get_or(canon_lang, &ch.title_key, &ch.title);
            let sub_title = loc.get_or(canon_lang, &ch.sub_title_key, &ch.sub_title);
            let desc = loc.get_or(canon_lang, &ch.desc_key, &ch.desc);

            let _ = write!(
                s,
                "{{\"id\":{},\"name\":\"{}\",\"title\":\"{}\",\"subTitle\":\"{}\",\"desc\":\"{}\",\"selectImage\":\"{}\",\"bgmTheme\":\"{}\",\"mapWidth\":{},\"mapHeight\":{},\"startPos\":[{},{}],\"totalSteps\":{},\"clearedCount\":{},\"completed\":{},",
                ch.id,
                escape_json(&ch.name),
                escape_json(title),
                escape_json(sub_title),
                escape_json(desc),
                escape_json(&ch.select_image),
                escape_json(&ch.bgm_theme),
                ch.map_width,
                ch.map_height,
                ch.start_pos[0],
                ch.start_pos[1],
                ch.steps.len(),
                cleared_in_ch.len(),
                !ch.steps.is_empty() && cleared_in_ch.len() >= ch.steps.len()
            );

            s.push_str("\"roads\":[");
            for (ri, r) in ch.roads.iter().enumerate() {
                if ri > 0 {
                    s.push(',');
                }
                let _ = write!(
                    s,
                    "{{\"from\":{},\"to\":{},\"points\":[",
                    match r.from_step {
                        Some(f) => f.to_string(),
                        None => "null".to_string(),
                    },
                    r.to_step
                );
                for (pi, pt) in r.points.iter().enumerate() {
                    if pi > 0 {
                        s.push(',');
                    }
                    let _ = write!(s, "[{},{}]", pt[0], pt[1]);
                }
                s.push_str("]}");
            }
            s.push_str("],\"steps\":[");

            for (si, st) in ch.steps.iter().enumerate() {
                if si > 0 {
                    s.push(',');
                }
                let (cleared, best_ms, attempts) = progress
                    .get(&(ch.id, st.step_id))
                    .copied()
                    .unwrap_or((false, None, 0));
                let unlocked =
                    unlock_all || cleared || Self::is_step_unlocked(st, &cleared_in_ch);

                let st_title = loc.get_or(canon_lang, &st.title_key, &st.title);
                let st_syn = loc.get_or(canon_lang, &st.synopsis_key, &st.synopsis);
                let st_how = loc.get_or(canon_lang, &st.howto_clear_key, &st.howto_clear);
                let st_prize = loc.get_or(canon_lang, &st.prize_label_key, &st.prize_label);
                let kind_key = format!("mission.kind.{}", st.mission.kind.as_str());
                let kind_label = loc.get_or(canon_lang, &kind_key, st.mission.kind.label_cn());

                let _ = write!(
                    s,
                    "{{\"stepId\":{},\"title\":\"{}\",\"synopsis\":\"{}\",\"howtoClear\":\"{}\",\"prizeLabel\":\"{}\",\"mode\":\"{}\",\"kind\":\"{}\",\"kindLabel\":\"{}\",\"trackId\":\"{}\",\"laps\":{},\"timeLimitMs\":{},\"mapX\":{},\"mapY\":{},\"hasCutscene\":{},\"rewardLucci\":{},\"rewardRp\":{},\"unlocked\":{},\"cleared\":{},\"attempts\":{},\"bestTimeMs\":{},\"preIds\":[",
                    st.step_id,
                    escape_json(st_title),
                    escape_json(st_syn),
                    escape_json(st_how),
                    escape_json(st_prize),
                    escape_json(&st.mode),
                    st.mission.kind.as_str(),
                    escape_json(kind_label),
                    escape_json(&st.mission.track_id),
                    st.mission.laps,
                    st.mission.time_limit_ms,
                    st.map_x,
                    st.map_y,
                    !st.cutscene.is_empty() || !st.visual_scene.is_empty(),
                    st.reward_lucci,
                    st.reward_rp,
                    unlocked,
                    cleared,
                    attempts,
                    match best_ms {
                        Some(ms) => ms.to_string(),
                        None => "null".to_string(),
                    }
                );
                for (pi, pid) in st.pre_condition_ids.iter().enumerate() {
                    if pi > 0 {
                        s.push(',');
                    }
                    let _ = write!(s, "{pid}");
                }
                s.push_str("]}");
            }
            s.push_str("]}");
        }
        s.push_str("]}");
        s
    }

    /// Backwards-compatible default-locale episode detail JSON.
    pub fn episode_detail_json(
        &self,
        _vfs: &Vfs,
        chapter_name: &str,
        step_id: u8,
        cleared: bool,
        best_time_ms: Option<u32>,
    ) -> Option<String> {
        self.episode_detail_json_for_lang("zh-CN", chapter_name, step_id, cleared, best_time_ms)
    }

    /// Serialize full episode briefing + localized cutscene frames + `MissionConfig` for `lang`.
    pub fn episode_detail_json_for_lang(
        &self,
        lang: &str,
        chapter_name: &str,
        step_id: u8,
        cleared: bool,
        best_time_ms: Option<u32>,
    ) -> Option<String> {
        let loc = campaign_locales();
        let canon_lang = loc.normalize_lang(lang);
        let ch = self.chapter_by_name(chapter_name)?;
        let st = ch.steps.iter().find(|s| s.step_id == step_id)?;
        let frames = resolve_cutscene_frames(&st.cutscene, loc, canon_lang);
        let mission = Self::mission_for_lang(ch, st, canon_lang);

        let ch_title = loc.get_or(canon_lang, &ch.title_key, &ch.title);
        let st_title = loc.get_or(canon_lang, &st.title_key, &st.title);
        let st_syn = loc.get_or(canon_lang, &st.synopsis_key, &st.synopsis);
        let st_how = loc.get_or(canon_lang, &st.howto_clear_key, &st.howto_clear);
        let st_prize = loc.get_or(canon_lang, &st.prize_label_key, &st.prize_label);
        let kind_key = format!("mission.kind.{}", st.mission.kind.as_str());
        let kind_label = loc.get_or(canon_lang, &kind_key, st.mission.kind.label_cn());

        let mut s = String::with_capacity(8192);
        let _ = write!(
            s,
            "{{\"lang\":\"{}\",\"chapterId\":{},\"chapterName\":\"{}\",\"chapterTitle\":\"{}\",\"stepId\":{},\"title\":\"{}\",\"synopsis\":\"{}\",\"howtoClear\":\"{}\",\"prizeLabel\":\"{}\",\"kind\":\"{}\",\"kindLabel\":\"{}\",\"rewardLucci\":{},\"rewardRp\":{},\"cleared\":{},\"bestTimeMs\":{},\"mission\":{},\"cutscene\":[",
            escape_json(canon_lang),
            ch.id,
            escape_json(&ch.name),
            escape_json(ch_title),
            st.step_id,
            escape_json(st_title),
            escape_json(st_syn),
            escape_json(st_how),
            escape_json(st_prize),
            st.mission.kind.as_str(),
            escape_json(kind_label),
            st.reward_lucci,
            st.reward_rp,
            cleared,
            match best_time_ms {
                Some(ms) => ms.to_string(),
                None => "null".to_string(),
            },
            mission.to_json()
        );

        for (fi, fr) in frames.iter().enumerate() {
            if fi > 0 {
                s.push(',');
            }
            let _ = write!(
                s,
                "{{\"bg\":{},\"bgmTheme\":{},\"bgmFile\":{},\"fxSound\":{},\"shakeMs\":{},\"speaker\":\"{}\",\"text\":\"{}\",\"chars\":[",
                opt_json_str(&fr.bg_texture),
                opt_json_str(&fr.bgm_theme),
                opt_json_str(&fr.bgm_file),
                opt_json_str(&fr.fx_sound),
                fr.shake_ms,
                escape_json(&fr.speaker),
                escape_json(&fr.text)
            );
            for (ci, c) in fr.chars.iter().enumerate() {
                if ci > 0 {
                    s.push(',');
                }
                let _ = write!(
                    s,
                    "{{\"id\":\"{}\",\"posX\":{:.2},\"posY\":{:.2},\"emotion\":\"{}\",\"portrait\":{}}}",
                    escape_json(&c.id),
                    c.pos_x,
                    c.pos_y,
                    escape_json(&c.emotion),
                    opt_json_str(&c.portrait_texture)
                );
            }
            s.push_str("]}");
        }

        s.push_str("]}");
        Some(s)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn load_external_only_json(rel_path: &str) -> Result<JsonValue, String> {
    let root = kr_store::json::external_content_root()
        .ok_or_else(|| format!("content root unavailable for {rel_path}"))?;
    let clean = rel_path.trim_start_matches('/');
    if clean.contains("..") {
        return Err("invalid path".into());
    }
    let txt = std::fs::read_to_string(root.join(clean)).map_err(|e| e.to_string())?;
    JsonValue::parse(&txt)
}

fn opt_json_str(v: &Option<String>) -> String {
    match v {
        Some(s) => format!("\"{}\"", escape_json(s)),
        None => "null".to_string(),
    }
}

fn resolve_cutscene_frames(
    specs: &[CutsceneFrameSpec],
    loc: &LocaleTable,
    lang: &str,
) -> Vec<CutsceneFrame> {
    specs
        .iter()
        .map(|fr| CutsceneFrame {
            bg_texture: fr.bg_texture.clone(),
            bgm_theme: fr.bgm_theme.clone(),
            bgm_file: fr.bgm_file.clone(),
            fx_sound: fr.fx_sound.clone(),
            shake_ms: fr.shake_ms,
            speaker: loc.try_get(lang, &fr.speaker_key).unwrap_or("").to_string(),
            text: loc.try_get(lang, &fr.text_key).unwrap_or("").to_string(),
            chars: fr.chars.clone(),
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_chapter_json(val: &JsonValue, loc: &LocaleTable) -> Option<StoryChapterSpec> {
    let id = val.get_u8("id")?;
    let name = val.get_str("name")?.to_string();
    let title_key = val
        .get_str("titleKey")
        .map(str::to_string)
        .unwrap_or_else(|| format!("story.{name}.title"));
    let sub_title_key = val
        .get_str("subTitleKey")
        .map(str::to_string)
        .unwrap_or_else(|| format!("story.{name}.subTitle"));
    let desc_key = val
        .get_str("descKey")
        .map(str::to_string)
        .unwrap_or_else(|| format!("story.{name}.desc"));

    let def = loc.default_code();
    let title = loc.get_or(def, &title_key, &name).to_string();
    let sub_title = loc.get_or(def, &sub_title_key, "").to_string();
    let desc = loc.get_or(def, &desc_key, "").to_string();

    let select_image = val.get_str("selectImage").unwrap_or("info1").to_string();
    let bgm_theme = val.get_str("bgmTheme").unwrap_or("village").to_string();
    let map_width = val.get_u32("mapWidth").unwrap_or(1492);
    let map_height = val.get_u32("mapHeight").unwrap_or(502);
    let start_pos = val
        .get("startPos")
        .and_then(JsonValue::as_i32_array::<2>)
        .unwrap_or([152, 189]);

    let map_tiles: Vec<MapTileSpec> = val
        .get_array("mapTiles")
        .map(|arr| {
            arr.iter()
                .filter_map(|t| {
                    Some(MapTileSpec {
                        texture: t.get_str("texture")?.to_string(),
                        dst_x: t.get_i32("dstX").unwrap_or(0),
                        dst_y: t.get_i32("dstY").unwrap_or(0),
                        src_w: t.get_u32("srcW").unwrap_or(512),
                        src_h: t.get_u32("srcH").unwrap_or(502),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let roads: Vec<StoryRoadSegment> = val
        .get_array("roads")
        .map(|arr| {
            arr.iter()
                .filter_map(|r| {
                    let to_step = r.get_u8("to")?;
                    let from_step = r.get("from").and_then(JsonValue::as_u8);
                    let points = r
                        .get_array("points")
                        .map(|pts| {
                            pts.iter()
                                .filter_map(JsonValue::as_i32_array::<2>)
                                .collect()
                        })
                        .unwrap_or_default();
                    Some(StoryRoadSegment {
                        from_step,
                        to_step,
                        points,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut steps: Vec<StoryStepSpec> = val
        .get_array("steps")
        .map(|arr| {
            arr.iter()
                .filter_map(|s| parse_step_json(s, id, &name, &title, loc))
                .collect()
        })
        .unwrap_or_default();
    steps.sort_by_key(|s| s.step_id);

    Some(StoryChapterSpec {
        id,
        name,
        title_key,
        sub_title_key,
        desc_key,
        title,
        sub_title,
        desc,
        select_image,
        bgm_theme,
        map_width,
        map_height,
        map_tiles,
        start_pos,
        roads,
        steps,
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_step_json(
    val: &JsonValue,
    chapter_id: u8,
    chapter_name: &str,
    chapter_title: &str,
    loc: &LocaleTable,
) -> Option<StoryStepSpec> {
    let step_id = val.get_u8("stepId")?;
    let def = loc.default_code();

    let title_key = val
        .get_str("titleKey")
        .map(str::to_string)
        .unwrap_or_else(|| format!("story.{chapter_name}.step.{step_id}.title"));
    let synopsis_key = val
        .get_str("synopsisKey")
        .map(str::to_string)
        .unwrap_or_else(|| format!("story.{chapter_name}.step.{step_id}.synopsis"));
    let howto_clear_key = val
        .get_str("howtoClearKey")
        .map(str::to_string)
        .unwrap_or_else(|| format!("story.{chapter_name}.step.{step_id}.howtoClear"));
    let prize_label_key = val
        .get_str("prizeLabelKey")
        .map(str::to_string)
        .unwrap_or_else(|| format!("story.{chapter_name}.step.{step_id}.prizeLabel"));

    let title = loc.get_or(def, &title_key, "").to_string();
    let synopsis = loc.get_or(def, &synopsis_key, "").to_string();
    let howto_clear = loc.get_or(def, &howto_clear_key, "").to_string();
    let prize_label = loc.get_or(def, &prize_label_key, "").to_string();

    let m = val.get("mission")?;
    let objective_key = m
        .get_str("objectiveKey")
        .map(str::to_string)
        .unwrap_or_else(|| format!("story.{chapter_name}.step.{step_id}.objective"));
    let objective_text = loc.get_or(def, &objective_key, &howto_clear).to_string();

    let rival_templates: Vec<StoryRivalTemplate> = m
        .get_array("rivals")
        .map(|arr| {
            arr.iter()
                .map(|r| StoryRivalTemplate {
                    name_key: r.get_str("nameKey").unwrap_or("").to_string(),
                    char_name: r.get_str("charName").unwrap_or("bazzi").to_string(),
                    kart_id: r.get_i16("kartId").unwrap_or(1),
                    difficulty_pt: r.get_u32("difficultyPt").unwrap_or(85),
                    team: TeamId::from_u8(r.get_u8("team").unwrap_or(1)),
                    start_lead_m: r.get_f32("startLeadM").unwrap_or(0.0),
                    is_target_dummy: r.get_bool("isTargetDummy").unwrap_or(false),
                    dummy_name: r.get_str("dummyName").map(str::to_string),
                })
                .collect()
        })
        .unwrap_or_default();

    let rivals: Vec<MissionRivalSpec> = rival_templates
        .iter()
        .map(|rt| MissionRivalSpec {
            name: loc.get_or(def, &rt.name_key, &rt.char_name).to_string(),
            char_name: rt.char_name.clone(),
            kart_id: rt.kart_id,
            difficulty_pt: rt.difficulty_pt,
            team: rt.team,
            start_lead_m: rt.start_lead_m,
            is_target_dummy: rt.is_target_dummy,
            dummy_name: rt.dummy_name.clone(),
            explicit_speed_ms: None,
        })
        .collect();

    let mission = MissionConfig {
        source_kind: "story".into(),
        mission_id: format!("{chapter_name}:{step_id}"),
        chapter_id,
        step_id,
        tier: 0,
        title: title.clone(),
        subtitle: format!("{chapter_title} · #{step_id}"),
        objective_text,
        kind: MissionKind::from_str(m.get_str("kind").unwrap_or("time_attack")),
        track_id: m.get_str("trackId").unwrap_or("village_I03").to_string(),
        laps: m.get_i32("laps").unwrap_or(2).max(1),
        game_type: m.get_str("gameType").unwrap_or("speed").to_string(),
        speed_type: m.get_u8("speedType").unwrap_or(1),
        time_limit_ms: m.get_u32("timeLimitMs").unwrap_or(0),
        checkpoint_bonuses_ms: m
            .get("checkpointBonusesMs")
            .map(JsonValue::as_u32_vec)
            .unwrap_or_default(),
        gate_progress: m
            .get("gateProgress")
            .map(JsonValue::as_f32_vec)
            .unwrap_or_default(),
        gate_count: m.get_u8("gateCount").unwrap_or(0),
        arrow_gate_limit: m.get_u8("disappearArrowIdx").unwrap_or(0),
        max_collisions: m.get_u32("maxCollisions").unwrap_or(0),
        distance_m: m.get_f32("distanceM").unwrap_or(25.0),
        start_offset_ms: m.get_i32("startOffsetMs").unwrap_or(0),
        fixed_kart_id: m.get("fixedKartId").and_then(JsonValue::as_i16),
        fixed_kart_folder: m.get_str("fixedKartFolder").map(str::to_string),
        itemslot0: m.get_str("itemslot0").map(str::to_string),
        itemslot1: m.get_str("itemslot1").map(str::to_string),
        cube_items: m
            .get("cubeItems")
            .map(JsonValue::as_string_vec)
            .unwrap_or_default(),
        item_slot_cnt: m.get_u8("itemSlotCnt").unwrap_or(2).clamp(1, 2),
        target_hits_needed: m.get_u8("targetHitsNeeded").unwrap_or(0),
        target_name: m.get_str("targetName").map(str::to_string),
        special_drill: m.get_str("specialDrill").unwrap_or("").to_string(),
        wrong_way_off: m.get_bool("wrongWayOff").unwrap_or(false),
        hide_minimap: m.get_bool("hideMinimap").unwrap_or(false),
        rivals,
    };

    let cutscene: Vec<CutsceneFrameSpec> = val
        .get_array("cutscene")
        .map(|arr| {
            arr.iter()
                .map(|fr| {
                    let chars = fr
                        .get_array("chars")
                        .map(|ca| {
                            ca.iter()
                                .map(|c| CutsceneChar {
                                    id: c.get_str("id").unwrap_or("").to_string(),
                                    pos_x: c.get_f32("posX").unwrap_or(7.5),
                                    pos_y: c.get_f32("posY").unwrap_or(0.0),
                                    emotion: c.get_str("emotion").unwrap_or("normal").to_string(),
                                    portrait_texture: c.get_str("portrait").map(str::to_string),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    CutsceneFrameSpec {
                        bg_texture: fr.get_str("bg").map(str::to_string),
                        bgm_theme: fr.get_str("bgmTheme").map(str::to_string),
                        bgm_file: fr.get_str("bgmFile").map(str::to_string),
                        fx_sound: fr.get_str("fxSound").map(str::to_string),
                        shake_ms: fr.get_u32("shakeMs").unwrap_or(0),
                        speaker_key: fr.get_str("speakerKey").unwrap_or("").to_string(),
                        text_key: fr.get_str("textKey").unwrap_or("").to_string(),
                        chars,
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    Some(StoryStepSpec {
        chapter_id,
        chapter_name: chapter_name.to_string(),
        step_id,
        pre_condition_ids: val
            .get("preConditionIds")
            .map(JsonValue::as_u8_vec)
            .unwrap_or_default(),
        mode: val.get_str("mode").unwrap_or("single").to_string(),
        step_type: val.get_u32("stepType").unwrap_or(0),
        title_key,
        synopsis_key,
        howto_clear_key,
        prize_label_key,
        objective_key,
        title,
        synopsis,
        howto_clear,
        prize_label,
        map_x: val.get_i32("mapX").unwrap_or(120),
        map_y: val.get_i32("mapY").unwrap_or(250),
        visual_scene: val.get_str("visualScene").unwrap_or("").to_string(),
        ready_stage: val.get_str("readyStage").unwrap_or("").to_string(),
        reward_lucci: val.get_u32("rewardLucci").unwrap_or(300),
        reward_rp: val.get_u32("rewardRp").unwrap_or(60),
        mission,
        rival_templates,
        cutscene,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::license::LicenseCatalog;

    #[test]
    fn story_and_license_json_configs_localize_both_zh_and_en() {
        let story = StoryCatalog::load_content();
        assert_eq!(story.chapters.len(), 6);
        let empty = HashMap::new();
        let zh_cat = story.to_catalog_json_for_lang("zh-CN", &empty, false);
        let en_cat = story.to_catalog_json_for_lang("en", &empty, false);
        assert!(zh_cat.contains("\"lang\":\"zh-CN\""));
        assert!(en_cat.contains("\"lang\":\"en\""));
        let zh_ep = story
            .episode_detail_json_for_lang("zh-CN", "chapter1", 1, false, None)
            .expect("ch1 ep1 zh");
        let en_ep = story
            .episode_detail_json_for_lang("en", "chapter1", 1, false, None)
            .expect("ch1 ep1 en");
        assert!(zh_ep.contains("初来乍到"));
        assert!(!en_ep.contains("初来乍到"));

        let lic = LicenseCatalog::load_content();
        assert_eq!(lic.tiers().len(), 6);
        assert_eq!(lic.exams.len(), 40);
        let pro_exams = lic.exams_for_tier(6);
        assert_eq!(pro_exams.len(), 6);
        let expected_tracks = [
            "tomb_R02",
            "ice_R01",
            "pirate_R02",
            "moonhill_R02",
            "sword_R01",
            "nemo_R01",
        ];
        let actual_tracks: Vec<&str> = pro_exams.iter().map(|e| e.track_id.as_str()).collect();
        assert_eq!(actual_tracks, expected_tracks);
        assert_eq!(lic.tiers()[5].badge_index, 6);
        let pro_final = lic.get("0x55").expect("PRO final exam 0x55");
        assert!(pro_final.is_license_grant);
        assert_eq!(pro_final.grant_license_level, 7);
        assert_eq!(pro_final.speed_type, 5);
        assert_eq!(pro_final.mission_kind, MissionKind::RivalDuel);
        for ex in lic.exams_for_tier(6) {
            assert!(
                matches!(ex.mission_kind, MissionKind::TimeAttack | MissionKind::RivalDuel),
                "PRO exam {} must be TA or 1v1 Duel (no basic drills)",
                ex.id
            );
            assert_eq!(ex.require_exam_id.is_some(), true);
        }
        let empty_lic = HashMap::new();
        let zh_lic = lic.to_catalog_json_for_lang("zh-CN", 2, &empty_lic, false);
        let en_lic = lic.to_catalog_json_for_lang("en", 2, &empty_lic, false);
        assert!(zh_lic.contains("初级驾照"));
        assert!(en_lic.contains("Rookie License"));
        assert!(en_lic.contains("Novice Driving Practice"));
    }
}
