//! Story Mode (`故事模式`) catalog & visual-novel cutscene parser loaded directly from VFS:
//! - `zeta/cn/scenario/scenario.bml` (all 6 chapters)
//! - `zeta/cn/scenario/{chapter}/scenarioSteps.bml` (all 120 episodes & branching DAG)
//! - `zeta/cn/scenario/{chapter}/scenarioSelect.bml` (overworld map tiles & node coordinates)
//! - `zeta/cn/scenario/{chapter}/scenarioRoad.bml` (overworld road polylines)
//! - `zeta/cn/scenario/{chapter}/{readyStage}/descript_stringBag.bml` + mission BML
//! - `zeta/cn/scenario/{chapter}/scene/{scene}.bml` + `stage/scene/emotion.bml` (cutscenes!)

use std::collections::HashMap;
use std::fmt::Write as _;

use kr_rho::{BinXmlNode, Vfs};
use kr_store::escape_json;

use crate::mission::{
    MissionConfig, MissionKind, MissionRivalSpec, char_name_from_bml_id, kart_folder_from_bml_id,
};
use crate::stage::TeamId;

/// One stitched tile inside a chapter's panoramic overworld map (`scenarioSelect.bml`).
#[derive(Debug, Clone)]
pub struct MapTileSpec {
    pub texture: String,
    pub dst_x: i32,
    pub dst_y: i32,
    pub src_w: u32,
    pub src_h: u32,
}

/// One road polyline connecting nodes on the overworld map (`scenarioRoad.bml`).
#[derive(Debug, Clone)]
pub struct StoryRoadSegment {
    pub from_step: Option<u8>,
    pub to_step: u8,
    pub points: Vec<[i32; 2]>,
}

/// One episode (`1..=20`) inside a Story Mode chapter.
#[derive(Debug, Clone)]
pub struct StoryStepSpec {
    pub chapter_id: u8,
    pub chapter_name: String,
    pub step_id: u8,
    pub pre_condition_ids: Vec<u8>,
    pub mode: String, // "single" | "multi"
    pub step_type: u32,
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
}

/// Complete specification of one Story Mode chapter (20 episodes each).
#[derive(Debug, Clone)]
pub struct StoryChapterSpec {
    pub id: u8,
    pub name: String,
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

/// One character standing on stage during a cutscene frame.
#[derive(Debug, Clone)]
pub struct CutsceneChar {
    pub id: String,
    pub pos_x: f32,
    pub pos_y: f32,
    pub emotion: String,
    pub portrait_texture: Option<String>,
}

/// One visual-novel cutscene beat (terminated by `<Enter/>`).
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

/// Complete Story Mode catalog (6 chapters, 120 episodes, 33 cutscene characters).
#[derive(Debug, Clone, Default)]
pub struct StoryCatalog {
    pub chapters: Vec<StoryChapterSpec>,
    /// `(char_id_lower, emotion_lower) -> texture_stem` from `stage/scene/emotion.bml`.
    emotion_map: HashMap<(String, String), String>,
    /// Fallback first portrait per character if a specific emotion key is absent.
    default_portrait: HashMap<String, String>,
}

impl StoryCatalog {
    pub fn load(vfs: &Vfs) -> Self {
        let (emotion_map, default_portrait) = parse_emotion_table(vfs);
        let mut chapters = Vec::new();

        if let Ok(bytes) = vfs.read("zeta/cn/scenario/scenario.bml") {
            if let Ok(root) = BinXmlNode::parse(&bytes) {
                for ch_node in root.children_named("Chapter") {
                    let id = ch_node.attr_u32("id").unwrap_or(0) as u8;
                    let name = ch_node.attr("name").unwrap_or("").to_string();
                    if id == 0 || name.is_empty() {
                        continue;
                    }
                    let title = ch_node.attr("title").unwrap_or(&name).to_string();
                    let sub_title = ch_node
                        .attr("subTitle")
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| default_chapter_subtitle(&name));
                    let desc = crate::license::polish_cn_text(
                        &ch_node.attr("desc").unwrap_or("").replace('|', " "),
                    );
                    let select_image = ch_node
                        .attr("selectImage")
                        .unwrap_or("info1")
                        .to_string();
                    let bgm_theme = ch_node
                        .attr("bgmTheme")
                        .unwrap_or_else(|| default_chapter_bgm_theme(&name))
                        .to_string();

                    let (map_width, map_height, map_tiles, start_pos, step_coords) =
                        parse_scenario_select(vfs, &name);
                    let roads = parse_scenario_roads(vfs, &name);
                    let steps = parse_scenario_steps(
                        vfs,
                        id,
                        &name,
                        &title,
                        &step_coords,
                    );

                    chapters.push(StoryChapterSpec {
                        id,
                        name,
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
                    });
                }
            }
        }

        // Order chapters chronologically: 1 (chapter1), 2 (extra1), 3 (chapter2), 4 (chapter_china), 5 (chapter3), 6 (chapter_moonhill).
        chapters.sort_by_key(|c| c.id);

        Self {
            chapters,
            emotion_map,
            default_portrait,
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

    /// Resolve `(char_id, emotion)` to a texture stem inside `stage/scene/{stem}.png`.
    pub fn resolve_portrait(&self, char_id: &str, emotion: &str) -> Option<String> {
        let cid = char_id.trim().to_ascii_lowercase();
        let emo = emotion.trim().to_ascii_lowercase();
        if let Some(tex) = self.emotion_map.get(&(cid.clone(), emo.clone())) {
            return Some(tex.clone());
        }
        // Handle slight alias variations across CN chapters (e.g. `dizni` vs `dizini`).
        let alias = match cid.as_str() {
            "dizni" => "dizini",
            "dizini" => "dizni",
            "ethi" => "etti",
            "marid" => "marid",
            _ => "",
        };
        if !alias.is_empty() {
            if let Some(tex) = self.emotion_map.get(&(alias.to_string(), emo)) {
                return Some(tex.clone());
            }
            if let Some(tex) = self.default_portrait.get(alias) {
                return Some(tex.clone());
            }
        }
        self.default_portrait.get(&cid).cloned()
    }

    /// Parse a chapter's visual-novel cutscene (`zeta/cn/scenario/{chapter}/scene/{scene}.bml`).
    pub fn parse_cutscene(
        &self,
        vfs: &Vfs,
        chapter_name: &str,
        visual_scene: &str,
    ) -> Vec<CutsceneFrame> {
        if visual_scene.trim().is_empty() {
            return Vec::new();
        }
        let scene_file = if visual_scene.ends_with(".bml") {
            visual_scene.to_string()
        } else {
            format!("{visual_scene}.bml")
        };
        let path = format!("zeta/cn/scenario/{chapter_name}/scene/{scene_file}");
        let Ok(bytes) = vfs.read(&path) else {
            return Vec::new();
        };
        let Ok(root) = BinXmlNode::parse(&bytes) else {
            return Vec::new();
        };

        let mut frames = Vec::new();
        let mut cur_bg: Option<String> = None;
        let mut cur_bgm_theme: Option<String> = None;
        let mut cur_bgm_file: Option<String> = None;
        let mut pending_fx: Option<String> = None;
        let mut pending_shake_ms: u32 = 0;
        let mut stage_chars: Vec<CutsceneChar> = Vec::new();
        let mut cur_speaker = String::new();
        let mut cur_text = String::new();

        for node in &root.children {
            match node.tag.as_str() {
                "BackGround" => {
                    if let Some(tex) = node.attr("texture") {
                        let t = tex.trim();
                        if !t.is_empty() {
                            cur_bg = Some(t.to_string());
                        }
                    }
                }
                "Bgm" => {
                    cur_bgm_theme = node.attr("theme").map(str::to_string);
                    cur_bgm_file = node.attr("file").map(str::to_string);
                }
                "fxSound" => {
                    if let Some(f) = node.attr("file") {
                        let clean = f.trim().trim_end_matches(".ogg");
                        if !clean.is_empty() {
                            pending_fx = Some(clean.to_string());
                        }
                    }
                }
                "Shake" => {
                    pending_shake_ms = node.attr_u32("time").unwrap_or(350);
                }
                "Char" => {
                    let cid = node.attr("id").unwrap_or("").trim().to_string();
                    let emotion = node.attr("emotion").unwrap_or("normal").trim().to_string();
                    let (px, py) = parse_pos_xy(node.attr("pos").unwrap_or("7.5 0"));
                    if !cid.is_empty() {
                        if emotion.eq_ignore_ascii_case("hide")
                            || emotion.eq_ignore_ascii_case("none")
                            || emotion.eq_ignore_ascii_case("out")
                        {
                            stage_chars.retain(|c| !c.id.eq_ignore_ascii_case(&cid));
                        } else {
                            let portrait_texture = self.resolve_portrait(&cid, &emotion);
                            if let Some(existing) = stage_chars
                                .iter_mut()
                                .find(|c| c.id.eq_ignore_ascii_case(&cid))
                            {
                                existing.pos_x = px;
                                existing.pos_y = py;
                                existing.emotion = emotion;
                                if portrait_texture.is_some() {
                                    existing.portrait_texture = portrait_texture;
                                }
                            } else {
                                // Keep stage clean (max 3 portraits visible; if same slot occupied, replace).
                                stage_chars.retain(|c| (c.pos_x - px).abs() > 0.8);
                                stage_chars.push(CutsceneChar {
                                    id: cid,
                                    pos_x: px,
                                    pos_y: py,
                                    emotion,
                                    portrait_texture,
                                });
                            }
                        }
                    }
                }
                "Msg" => {
                    cur_speaker = node.attr("name").unwrap_or("").trim().to_string();
                    cur_text = node
                        .attr("string")
                        .unwrap_or("")
                        .replace('|', "\n")
                        .trim()
                        .to_string();
                }
                "Enter" => {
                    if !cur_text.is_empty() || !cur_speaker.is_empty() {
                        frames.push(CutsceneFrame {
                            bg_texture: cur_bg.clone(),
                            bgm_theme: cur_bgm_theme.clone(),
                            bgm_file: cur_bgm_file.clone(),
                            fx_sound: pending_fx.take(),
                            shake_ms: std::mem::take(&mut pending_shake_ms),
                            speaker: std::mem::take(&mut cur_speaker),
                            text: std::mem::take(&mut cur_text),
                            chars: stage_chars.clone(),
                        });
                    }
                }
                _ => {}
            }
        }

        if !cur_text.is_empty() || !cur_speaker.is_empty() {
            frames.push(CutsceneFrame {
                bg_texture: cur_bg,
                bgm_theme: cur_bgm_theme,
                bgm_file: cur_bgm_file,
                fx_sound: pending_fx,
                shake_ms: pending_shake_ms,
                speaker: cur_speaker,
                text: cur_text,
                chars: stage_chars,
            });
        }

        frames
    }

    /// Check whether a Story episode is unlocked given cleared step IDs in that chapter.
    pub fn is_step_unlocked(step: &StoryStepSpec, cleared_steps: &[u8]) -> bool {
        if step.pre_condition_ids.is_empty() {
            return true;
        }
        // In KartRider Story DAGs, branching convergence (e.g. `10|11`) unlocks as soon as ANY
        // prerequisite branch is cleared!
        step.pre_condition_ids
            .iter()
            .any(|req| cleared_steps.contains(req))
    }

    /// Serialize all 6 chapters + overworld maps + episode summaries + player progress for `/api/story/catalog`.
    pub fn to_catalog_json(
        &self,
        progress: &HashMap<(u8, u8), (bool, Option<u32>, u32)>,
        unlock_all: bool,
    ) -> String {
        let total_steps: usize = self.chapters.iter().map(|c| c.steps.len()).sum();
        let total_cleared = progress.values().filter(|p| p.0).count();

        let mut s = String::with_capacity(48 * 1024);
        let _ = write!(
            s,
            "{{\"totalEpisodes\":{},\"clearedEpisodes\":{},\"chapters\":[",
            total_steps, total_cleared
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

            let _ = write!(
                s,
                "{{\"id\":{},\"name\":\"{}\",\"title\":\"{}\",\"subTitle\":\"{}\",\"desc\":\"{}\",\"selectImage\":\"{}\",\"bgmTheme\":\"{}\",\"mapWidth\":{},\"mapHeight\":{},\"startPos\":[{},{}],\"totalSteps\":{},\"clearedCount\":{},\"completed\":{},",
                ch.id,
                escape_json(&ch.name),
                escape_json(&ch.title),
                escape_json(&ch.sub_title),
                escape_json(&ch.desc),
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

            // Roads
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

            // Steps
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
                let _ = write!(
                    s,
                    "{{\"stepId\":{},\"title\":\"{}\",\"synopsis\":\"{}\",\"howtoClear\":\"{}\",\"prizeLabel\":\"{}\",\"mode\":\"{}\",\"kind\":\"{}\",\"kindLabel\":\"{}\",\"trackId\":\"{}\",\"laps\":{},\"timeLimitMs\":{},\"mapX\":{},\"mapY\":{},\"hasCutscene\":{},\"rewardLucci\":{},\"rewardRp\":{},\"unlocked\":{},\"cleared\":{},\"attempts\":{},\"bestTimeMs\":{},\"preIds\":[",
                    st.step_id,
                    escape_json(&st.title),
                    escape_json(&st.synopsis),
                    escape_json(&st.howto_clear),
                    escape_json(&st.prize_label),
                    escape_json(&st.mode),
                    st.mission.kind.as_str(),
                    st.mission.kind.label_cn(),
                    escape_json(&st.mission.track_id),
                    st.mission.laps,
                    st.mission.time_limit_ms,
                    st.map_x,
                    st.map_y,
                    !st.visual_scene.is_empty(),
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

    /// Serialize full episode briefing + parsed cutscene frames + `MissionConfig` for `/api/story/episode`.
    pub fn episode_detail_json(
        &self,
        vfs: &Vfs,
        chapter_name: &str,
        step_id: u8,
        cleared: bool,
        best_time_ms: Option<u32>,
    ) -> Option<String> {
        let ch = self.chapter_by_name(chapter_name)?;
        let st = ch.steps.iter().find(|s| s.step_id == step_id)?;
        let frames = self.parse_cutscene(vfs, &ch.name, &st.visual_scene);

        let mut s = String::with_capacity(8192);
        let _ = write!(
            s,
            "{{\"chapterId\":{},\"chapterName\":\"{}\",\"chapterTitle\":\"{}\",\"stepId\":{},\"title\":\"{}\",\"synopsis\":\"{}\",\"howtoClear\":\"{}\",\"prizeLabel\":\"{}\",\"kind\":\"{}\",\"kindLabel\":\"{}\",\"rewardLucci\":{},\"rewardRp\":{},\"cleared\":{},\"bestTimeMs\":{},\"mission\":{},\"cutscene\":[",
            ch.id,
            escape_json(&ch.name),
            escape_json(&ch.title),
            st.step_id,
            escape_json(&st.title),
            escape_json(&st.synopsis),
            escape_json(&st.howto_clear),
            escape_json(&st.prize_label),
            st.mission.kind.as_str(),
            st.mission.kind.label_cn(),
            st.reward_lucci,
            st.reward_rp,
            cleared,
            match best_time_ms {
                Some(ms) => ms.to_string(),
                None => "null".to_string(),
            },
            st.mission.to_json()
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

fn opt_json_str(v: &Option<String>) -> String {
    match v {
        Some(s) => format!("\"{}\"", escape_json(s)),
        None => "null".to_string(),
    }
}

fn parse_emotion_table(vfs: &Vfs) -> (HashMap<(String, String), String>, HashMap<String, String>) {
    let mut map = HashMap::new();
    let mut defaults = HashMap::new();
    let Ok(bytes) = vfs.read("stage/scene/emotion.bml") else {
        return (map, defaults);
    };
    let Ok(root) = BinXmlNode::parse(&bytes) else {
        return (map, defaults);
    };
    for char_node in &root.children {
        let cid = char_node.tag.trim().to_ascii_lowercase();
        for emo_node in &char_node.children {
            let emo = emo_node.tag.trim().to_ascii_lowercase();
            if let Some(tex) = emo_node.attr("texture") {
                let stem = tex.trim().to_string();
                if !stem.is_empty() {
                    defaults.entry(cid.clone()).or_insert_with(|| stem.clone());
                    map.insert((cid.clone(), emo), stem);
                }
            }
        }
    }
    (map, defaults)
}

fn parse_scenario_select(
    vfs: &Vfs,
    chapter_name: &str,
) -> (u32, u32, Vec<MapTileSpec>, [i32; 2], HashMap<u8, [i32; 2]>) {
    let mut map_w = 1492u32;
    let mut map_h = 502u32;
    let mut tiles = Vec::new();
    let mut start_pos = [152, 189];
    let mut step_coords = HashMap::new();

    let path = format!("zeta/cn/scenario/{chapter_name}/scenarioSelect.bml");
    let Ok(bytes) = vfs.read(&path) else {
        return (map_w, map_h, tiles, start_pos, step_coords);
    };
    let Ok(root) = BinXmlNode::parse(&bytes) else {
        return (map_w, map_h, tiles, start_pos, step_coords);
    };

    if let Some([x1, _y1, x2, _y2]) = root.attr("windowRect").and_then(parse_rect4) {
        let w = (x2 - x1).max(800) as u32;
        map_w = w;
    }

    for node in &root.children {
        let name = node.attr("name").unwrap_or("");
        if let Some(tex) = node.attr("texture") {
            if tex.starts_with("map_field") {
                if let Some([x1, y1, _x2, y2]) = node.attr("windowRect").and_then(parse_rect4) {
                    let uv = node
                        .attr("uvRect")
                        .and_then(parse_rect4)
                        .unwrap_or([0, 0, 512, 502]);
                    let sw = (uv[2] - uv[0]).max(1) as u32;
                    let sh = (uv[3] - uv[1]).max(1) as u32;
                    map_h = map_h.max(y2.max(sh as i32) as u32);
                    tiles.push(MapTileSpec {
                        texture: tex.to_string(),
                        dst_x: x1,
                        dst_y: y1,
                        src_w: sw,
                        src_h: sh,
                    });
                }
            }
        }
        if name == "start" {
            if let Some([x1, y1, x2, y2]) = node.attr("windowRect").and_then(parse_rect4) {
                start_pos = [(x1 + x2) / 2, (y1 + y2) / 2];
            }
        } else if let Some(rest) = name.strip_prefix("step_") {
            if let Ok(sid) = rest.parse::<u8>() {
                if let Some([x1, y1, x2, y2]) = node.attr("windowRect").and_then(parse_rect4) {
                    step_coords.insert(sid, [(x1 + x2) / 2, (y1 + y2) / 2]);
                }
            }
        }
    }

    (map_w, map_h, tiles, start_pos, step_coords)
}

fn parse_scenario_roads(vfs: &Vfs, chapter_name: &str) -> Vec<StoryRoadSegment> {
    let mut roads = Vec::new();
    let path = format!("zeta/cn/scenario/{chapter_name}/scenarioRoad.bml");
    let Ok(bytes) = vfs.read(&path) else {
        return roads;
    };
    let Ok(root) = BinXmlNode::parse(&bytes) else {
        return roads;
    };
    for node in root.children_named("Road") {
        let to_step = node.attr_u32("to").unwrap_or(0) as u8;
        if to_step == 0 {
            continue;
        }
        let from_step = node.attr_u32("from").map(|v| v as u8);
        let mut points = Vec::new();
        if let Some(pstr) = node.attr("path") {
            for seg in pstr.split('-') {
                let mut parts = seg.split(',');
                if let (Some(xs), Some(ys)) = (parts.next(), parts.next()) {
                    if let (Ok(x), Ok(y)) = (xs.trim().parse::<i32>(), ys.trim().parse::<i32>()) {
                        points.push([x, y]);
                    }
                }
            }
        }
        roads.push(StoryRoadSegment {
            from_step,
            to_step,
            points,
        });
    }
    roads
}

fn parse_scenario_steps(
    vfs: &Vfs,
    chapter_id: u8,
    chapter_name: &str,
    chapter_title: &str,
    step_coords: &HashMap<u8, [i32; 2]>,
) -> Vec<StoryStepSpec> {
    let mut steps = Vec::new();
    let path = format!("zeta/cn/scenario/{chapter_name}/scenarioSteps.bml");
    let Ok(bytes) = vfs.read(&path) else {
        return steps;
    };
    let Ok(root) = BinXmlNode::parse(&bytes) else {
        return steps;
    };

    for node in root.children_named("Step") {
        let step_id = node.attr_u32("id").unwrap_or(0) as u8;
        if step_id == 0 {
            continue;
        }
        let step_type = node.attr_u32("type").unwrap_or(0);
        let mode = node.attr("mode").unwrap_or("single").to_string();
        let pre_condition_ids: Vec<u8> = node
            .attr("preConditionId")
            .map(|s| {
                s.split(['|', ',', ';'])
                    .filter_map(|p| p.trim().parse::<u8>().ok())
                    .filter(|&v| v > 0)
                    .collect()
            })
            .unwrap_or_default();
        let base_title = node
            .attr("title")
            .unwrap_or("")
            .trim()
            .to_string();
        let visual_scene = node.attr("visualScene").unwrap_or("").trim().to_string();
        let ready_stage = node.attr("readyStage").unwrap_or("").trim().to_string();

        let prize_label = node
            .child("Level")
            .and_then(|l| l.attr("prize"))
            .unwrap_or("")
            .trim()
            .to_string();

        // Load localized episode briefing (`descript_stringBag.bml`).
        let (sb_title, sb_synopsis, sb_howto) = if !ready_stage.is_empty() {
            parse_step_stringbag(vfs, chapter_name, &ready_stage)
        } else {
            (String::new(), String::new(), String::new())
        };

        let title = if !sb_title.is_empty() {
            sb_title
        } else if !base_title.is_empty() {
            base_title
        } else {
            format!("第 {step_id} 话")
        };

        let synopsis = if !sb_synopsis.is_empty() {
            sb_synopsis
        } else if mode == "multi" {
            format!("来自「{chapter_title}」的实战对决考验！在赛道上击败全部对手，证明你的车手实力。")
        } else {
            format!("在「{chapter_title}」中完成第 {step_id} 话挑战！")
        };

        let howto_clear = if !sb_howto.is_empty() {
            sb_howto
        } else if mode == "multi" {
            "在实战对决中赢得第一名即可过关！".into()
        } else {
            "按照任务要求冲过终点线。".into()
        };

        let [map_x, map_y] = step_coords
            .get(&step_id)
            .copied()
            .unwrap_or([120 + (step_id as i32) * 65, 250]);

        let mission = if !ready_stage.is_empty() {
            parse_step_mission(
                vfs,
                chapter_id,
                chapter_name,
                chapter_title,
                step_id,
                &title,
                &howto_clear,
                &ready_stage,
            )
        } else {
            build_multi_showdown_mission(
                chapter_id,
                chapter_name,
                chapter_title,
                step_id,
                &title,
                &howto_clear,
            )
        };

        let is_finale = step_id == 20;
        let reward_lucci = if is_finale {
            1_200 + (chapter_id as u32) * 200
        } else {
            280 + (chapter_id as u32) * 40 + (step_id as u32) * 15
        };
        let reward_rp = if is_finale {
            220 + (chapter_id as u32) * 30
        } else {
            60 + (chapter_id as u32) * 10 + (step_id as u32) * 4
        };

        steps.push(StoryStepSpec {
            chapter_id,
            chapter_name: chapter_name.to_string(),
            step_id,
            pre_condition_ids,
            mode,
            step_type,
            title,
            synopsis,
            howto_clear,
            prize_label: if prize_label.is_empty() {
                format!("+{reward_lucci} 金币 · +{reward_rp} 经验")
            } else {
                prize_label
            },
            map_x,
            map_y,
            visual_scene,
            ready_stage,
            reward_lucci,
            reward_rp,
            mission,
        });
    }

    steps.sort_by_key(|s| s.step_id);
    steps
}

fn parse_step_stringbag(vfs: &Vfs, chapter_name: &str, ready_stage: &str) -> (String, String, String) {
    let path = format!("zeta/cn/scenario/{chapter_name}/{ready_stage}/descript_stringBag.bml");
    let Ok(bytes) = vfs.read(&path) else {
        return (String::new(), String::new(), String::new());
    };
    let Ok(root) = BinXmlNode::parse(&bytes) else {
        return (String::new(), String::new(), String::new());
    };
    let mut title = String::new();
    let mut synopsis = String::new();
    let mut howto = String::new();
    for k in root.children_named("k") {
        let key = k.attr("n").unwrap_or("");
        let cn = k
            .children_named("m")
            .find(|m| m.attr("c") == Some("cn"))
            .and_then(|m| m.attr("v"))
            .unwrap_or("")
            .replace('|', "\n")
            .trim()
            .to_string();
        match key {
            "scenarioTitle" => title = cn,
            "synopsis" => synopsis = cn,
            "howtoClear" => howto = cn,
            _ => {}
        }
    }
    (title, synopsis, howto)
}

#[allow(clippy::too_many_arguments)]
fn parse_step_mission(
    vfs: &Vfs,
    chapter_id: u8,
    chapter_name: &str,
    chapter_title: &str,
    step_id: u8,
    title: &str,
    howto: &str,
    ready_stage: &str,
) -> MissionConfig {
    let base_dir = format!("zeta/cn/scenario/{chapter_name}/{ready_stage}");
    let mission_id = format!("{chapter_name}:{step_id}");
    let subtitle = format!("{chapter_title} · 第{step_id}话");

    // 1. Check `aiKart.bml`
    if let Ok(bytes) = vfs.read(&format!("{base_dir}/aiKart.bml")) {
        if let Ok(root) = BinXmlNode::parse(&bytes) {
            if let Some(ai_node) = root.child("AiKart") {
                let speed_type = speed_type_from_base(&root);
                let track_id = ai_node.attr("track").unwrap_or("village_I03").to_string();
                let laps = ai_node
                    .attr_u32("laps")
                    .unwrap_or(3)
                    .clamp(1, 5) as i32;
                let game_type = ai_node.attr("gameType").unwrap_or("item").to_string();
                let fixed_kart_id = fixed_kart_from_node(ai_node);
                let fixed_kart_folder = fixed_kart_id.and_then(kart_folder_from_bml_id).map(str::to_string);

                let lc = ai_node.child("LevelContent");
                let cube_items: Vec<String> = lc
                    .and_then(|n| n.attr("item"))
                    .map(|s| {
                        s.split([';', ','])
                            .map(|x| x.trim().to_string())
                            .filter(|x| !x.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();

                let mut rivals = Vec::new();
                if let Some(lc_node) = lc {
                    for (idx, r_node) in lc_node.children_named("AiKart").enumerate() {
                        let cid = r_node.attr_u32("characterId").unwrap_or((idx as u32 % 8) + 2);
                        let kid = r_node.attr_u32("kartId").unwrap_or(1) as i16;
                        let speed_attr = r_node.attr_u32("speed").unwrap_or(45);
                        let rname = r_node
                            .attr("characterName")
                            .filter(|s| !s.trim().is_empty())
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("对手 #{}", idx + 1));
                        // Calibrate Story AI speed (40..60 in BML) to fair, exciting difficulty_pt (65..145).
                        let diff_pt = (speed_attr.saturating_mul(2)).clamp(55, 155);
                        rivals.push(MissionRivalSpec {
                            name: rname,
                            char_name: char_name_from_bml_id(cid).into(),
                            kart_id: kid,
                            difficulty_pt: diff_pt,
                            team: TeamId::Blue,
                            start_lead_m: 0.0,
                            is_target_dummy: false,
                            dummy_name: None,
                        });
                    }
                }
                if rivals.is_empty() {
                    rivals.push(MissionRivalSpec {
                        name: "剧情对手".into(),
                        char_name: "bazzi".into(),
                        kart_id: 1,
                        difficulty_pt: 85,
                        team: TeamId::Blue,
                        start_lead_m: 0.0,
                        is_target_dummy: false,
                        dummy_name: None,
                    });
                }

                return MissionConfig {
                    source_kind: "story".into(),
                    mission_id,
                    chapter_id,
                    step_id,
                    tier: 0,
                    title: title.into(),
                    subtitle,
                    objective_text: first_line_or(howto, "在车手对决中赢得第一名！"),
                    kind: MissionKind::RivalDuel,
                    track_id,
                    laps,
                    game_type,
                    speed_type,
                    time_limit_ms: 0,
                    checkpoint_bonuses_ms: Vec::new(),
                    max_collisions: 0,
                    distance_m: 25.0,
                    start_offset_ms: 0,
                    fixed_kart_id,
                    fixed_kart_folder,
                    itemslot0: None,
                    itemslot1: None,
                    cube_items,
                    item_slot_cnt: 2,
                    target_hits_needed: 0,
                    target_name: None,
                    special_drill: String::new(),
                    wrong_way_off: false,
                    hide_minimap: false,
                    rivals,
                };
            }
        }
    }

    // 2. Check `checkPoint.bml`
    if let Ok(bytes) = vfs.read(&format!("{base_dir}/checkPoint.bml")) {
        if let Ok(root) = BinXmlNode::parse(&bytes) {
            if let Some(ta) = root.child("TimeAttack") {
                let speed_type = speed_type_from_base(&root);
                let track_id = ta.attr("track").unwrap_or("village_I03").to_string();
                let laps = ta.attr_u32("laps").unwrap_or(2).clamp(1, 5) as i32;
                let fixed_kart_id = fixed_kart_from_node(ta);
                let fixed_kart_folder = fixed_kart_id.and_then(kart_folder_from_bml_id).map(str::to_string);
                let lc = ta.child("LevelContent");
                let time_limit_ms = lc.and_then(|n| n.attr_u32("timeLimit")).unwrap_or(20_000);
                let bonuses: Vec<u32> = lc
                    .and_then(|n| n.attr("timeValue"))
                    .map(|s| {
                        s.split([';', ','])
                            .filter_map(|x| x.trim().parse::<u32>().ok())
                            .filter(|&v| v > 0)
                            .collect()
                    })
                    .unwrap_or_default();

                return MissionConfig {
                    source_kind: "story".into(),
                    mission_id,
                    chapter_id,
                    step_id,
                    tier: 0,
                    title: title.into(),
                    subtitle,
                    objective_text: first_line_or(howto, "连续通过检查点补充时间并冲过终点！"),
                    kind: MissionKind::CheckPoint,
                    track_id,
                    laps,
                    game_type: "speed".into(),
                    speed_type,
                    time_limit_ms,
                    checkpoint_bonuses_ms: bonuses,
                    max_collisions: 0,
                    distance_m: 25.0,
                    start_offset_ms: 0,
                    fixed_kart_id,
                    fixed_kart_folder,
                    itemslot0: None,
                    itemslot1: None,
                    cube_items: Vec::new(),
                    item_slot_cnt: 2,
                    target_hits_needed: 0,
                    target_name: None,
                    special_drill: String::new(),
                    wrong_way_off: false,
                    hide_minimap: false,
                    rivals: Vec::new(),
                };
            }
        }
    }

    // 3. Check `knockout.bml`
    if let Ok(bytes) = vfs.read(&format!("{base_dir}/knockout.bml")) {
        if let Ok(root) = BinXmlNode::parse(&bytes) {
            if let Some(ko) = root.child("KnockOut") {
                let speed_type = speed_type_from_base(&root);
                let track_id = ko.attr("track").unwrap_or("village_I03").to_string();
                let laps = ko.attr_u32("laps").unwrap_or(2).clamp(1, 5) as i32;
                let fixed_kart_id = fixed_kart_from_node(ko);
                let fixed_kart_folder = fixed_kart_id.and_then(kart_folder_from_bml_id).map(str::to_string);
                let mut rivals = Vec::new();
                if let Some(lc) = ko.child("LevelContent") {
                    for (idx, sk) in lc.children_named("ShadowKart").enumerate() {
                        let cid = sk.attr_u32("characterId").unwrap_or(3);
                        let kid = sk.attr_u32("kartId").unwrap_or(10) as i16;
                        let rname = sk
                            .attr("characterName")
                            .filter(|s| !s.trim().is_empty())
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("强敌 #{}", idx + 1));
                        rivals.push(MissionRivalSpec {
                            name: rname,
                            char_name: char_name_from_bml_id(cid).into(),
                            kart_id: kid,
                            difficulty_pt: (80 + (chapter_id as u32) * 10 + (idx as u32) * 8).min(155),
                            team: TeamId::Blue,
                            start_lead_m: 0.0,
                            is_target_dummy: false,
                            dummy_name: None,
                        });
                    }
                }
                if rivals.is_empty() {
                    rivals.push(MissionRivalSpec {
                        name: "淘汰赛对手".into(),
                        char_name: "lodumani".into(),
                        kart_id: 20,
                        difficulty_pt: 95,
                        team: TeamId::Blue,
                        start_lead_m: 0.0,
                        is_target_dummy: false,
                        dummy_name: None,
                    });
                }

                return MissionConfig {
                    source_kind: "story".into(),
                    mission_id,
                    chapter_id,
                    step_id,
                    tier: 0,
                    title: title.into(),
                    subtitle,
                    objective_text: first_line_or(howto, "击败所有对手率先冲过终点！"),
                    kind: MissionKind::KnockOut,
                    track_id,
                    laps,
                    game_type: "speed".into(),
                    speed_type,
                    time_limit_ms: 0,
                    checkpoint_bonuses_ms: Vec::new(),
                    max_collisions: 0,
                    distance_m: 25.0,
                    start_offset_ms: 0,
                    fixed_kart_id,
                    fixed_kart_folder,
                    itemslot0: None,
                    itemslot1: None,
                    cube_items: Vec::new(),
                    item_slot_cnt: 2,
                    target_hits_needed: 0,
                    target_name: None,
                    special_drill: String::new(),
                    wrong_way_off: false,
                    hide_minimap: false,
                    rivals,
                };
            }
        }
    }

    // 4. Check `drive.bml` (`TimeAttack`, `Shadow`, `Delivery`, `Escape`, `Tracing`)
    if let Ok(bytes) = vfs.read(&format!("{base_dir}/drive.bml")) {
        if let Ok(root) = BinXmlNode::parse(&bytes) {
            let speed_type = speed_type_from_base(&root);
            for tag in ["TimeAttack", "Shadow", "Delivery", "Escape", "Tracing"] {
                if let Some(node) = root.child(tag) {
                    let lc = node.child("LevelContent");
                    let track_id = lc
                        .and_then(|n| n.attr("track"))
                        .or_else(|| node.attr("track"))
                        .unwrap_or("village_I03")
                        .to_string();
                    let laps = lc
                        .and_then(|n| n.attr_u32("laps"))
                        .or_else(|| node.attr_u32("laps"))
                        .unwrap_or(3)
                        .clamp(1, 5) as i32;
                    let time_limit_ms = lc
                        .and_then(|n| n.attr_u32("timeLimit"))
                        .unwrap_or(0);
                    let max_collisions = lc
                        .and_then(|n| n.attr_u32("collision"))
                        .unwrap_or(0);
                    let distance_m = lc
                        .and_then(|n| n.attr("distance"))
                        .and_then(|s| s.parse::<f32>().ok())
                        .unwrap_or(25.0);
                    let start_offset_ms = lc
                        .and_then(|n| n.attr("startOffset"))
                        .and_then(|s| s.parse::<i32>().ok())
                        .unwrap_or(0);
                    let fixed_kart_id = fixed_kart_from_node(node);
                    let fixed_kart_folder =
                        fixed_kart_id.and_then(kart_folder_from_bml_id).map(str::to_string);

                    let mut rivals = Vec::new();
                    if matches!(tag, "Shadow" | "Escape" | "Tracing") {
                        let cid = node.attr_u32("characterId").unwrap_or(3);
                        let kid = node.attr_u32("kartId").unwrap_or(8) as i16;
                        let rname = node
                            .attr("characterName")
                            .filter(|s| !s.trim().is_empty())
                            .map(str::to_string)
                            .unwrap_or_else(|| "宿敌车手".into());
                        let lead_m = match tag {
                            "Escape" => -14.0,
                            "Tracing" => 16.0,
                            _ => 0.0,
                        };
                        let diff_pt = match tag {
                            "Escape" => (75 + (chapter_id as u32) * 8).min(125),
                            "Tracing" => (72 + (chapter_id as u32) * 8).min(120),
                            _ => (82 + (chapter_id as u32) * 10).min(140),
                        };
                        rivals.push(MissionRivalSpec {
                            name: rname,
                            char_name: char_name_from_bml_id(cid).into(),
                            kart_id: kid,
                            difficulty_pt: diff_pt,
                            team: TeamId::Blue,
                            start_lead_m: lead_m,
                            is_target_dummy: false,
                            dummy_name: None,
                        });
                    }

                    let kind = match tag {
                        "Shadow" => MissionKind::RivalDuel,
                        "Delivery" => MissionKind::Delivery,
                        "Escape" => MissionKind::Escape,
                        "Tracing" => MissionKind::Tracing,
                        _ if time_limit_ms == 0 => MissionKind::DrivePractice,
                        _ => MissionKind::TimeAttack,
                    };

                    return MissionConfig {
                        source_kind: "story".into(),
                        mission_id,
                        chapter_id,
                        step_id,
                        tier: 0,
                        title: title.into(),
                        subtitle,
                        objective_text: first_line_or(howto, kind.label_cn()),
                        kind,
                        track_id,
                        laps,
                        game_type: "speed".into(),
                        speed_type,
                        time_limit_ms,
                        checkpoint_bonuses_ms: Vec::new(),
                        max_collisions,
                        distance_m,
                        start_offset_ms,
                        fixed_kart_id,
                        fixed_kart_folder,
                        itemslot0: None,
                        itemslot1: None,
                        cube_items: Vec::new(),
                        item_slot_cnt: 2,
                        target_hits_needed: 0,
                        target_name: None,
                        special_drill: String::new(),
                        wrong_way_off: false,
                        hide_minimap: false,
                        rivals,
                    };
                }
            }
        }
    }

    build_multi_showdown_mission(chapter_id, chapter_name, chapter_title, step_id, title, howto)
}

/// Solo-playable themed chapter showdown for the 12 `mode="multi"` episodes so solo players
/// are never soft-locked from completing any of the 6 Story chapters!
fn build_multi_showdown_mission(
    chapter_id: u8,
    chapter_name: &str,
    chapter_title: &str,
    step_id: u8,
    title: &str,
    howto: &str,
) -> MissionConfig {
    let (track_id, rival_char, rival_name) = match chapter_name {
        "chapter1" => ("village_I03", "bazzi", "宝宝"),
        "extra1" => ("gold_I01", "kaphae", "神秘遗迹守护者"),
        "chapter2" => ("forest_I01", "ethi", "葱头"),
        "chapter_china" => ("china_I01", "uni", "龙之车手"),
        "chapter3" => ("pirate_I01", "lodumani", "海盗船长"),
        "chapter_moonhill" => ("moonhill_I01", "neo", "尼欧"),
        _ => ("village_I03", "bazzi", "宝宝"),
    };
    MissionConfig {
        source_kind: "story".into(),
        mission_id: format!("{chapter_name}:{step_id}"),
        chapter_id,
        step_id,
        tier: 0,
        title: title.into(),
        subtitle: format!("{chapter_title} · 第{step_id}话"),
        objective_text: first_line_or(howto, "在实战对决中赢得第一名！"),
        kind: MissionKind::RivalDuel,
        track_id: track_id.into(),
        laps: 2,
        game_type: "speed".into(),
        speed_type: (chapter_id.saturating_sub(1) / 2).min(2),
        time_limit_ms: 0,
        checkpoint_bonuses_ms: Vec::new(),
        max_collisions: 0,
        distance_m: 25.0,
        start_offset_ms: 0,
        fixed_kart_id: None,
        fixed_kart_folder: None,
        itemslot0: None,
        itemslot1: None,
        cube_items: Vec::new(),
        item_slot_cnt: 2,
        target_hits_needed: 0,
        target_name: None,
        special_drill: String::new(),
        wrong_way_off: false,
        hide_minimap: false,
        rivals: vec![
            MissionRivalSpec {
                name: rival_name.into(),
                char_name: rival_char.into(),
                kart_id: 8,
                difficulty_pt: 78 + (chapter_id as u32) * 8,
                team: TeamId::Blue,
                start_lead_m: 0.0,
                is_target_dummy: false,
                dummy_name: None,
            },
            MissionRivalSpec {
                name: "黑妞".into(),
                char_name: "dizni".into(),
                kart_id: 2,
                difficulty_pt: 72 + (chapter_id as u32) * 6,
                team: TeamId::Blue,
                start_lead_m: 0.0,
                is_target_dummy: false,
                dummy_name: None,
            },
            MissionRivalSpec {
                name: "胖墩".into(),
                char_name: "mos".into(),
                kart_id: 3,
                difficulty_pt: 68 + (chapter_id as u32) * 5,
                team: TeamId::Blue,
                start_lead_m: 0.0,
                is_target_dummy: false,
                dummy_name: None,
            },
        ],
    }
}

fn speed_type_from_base(root: &BinXmlNode) -> u8 {
    let spec = root
        .child("BaseParam")
        .and_then(|n| n.attr_u32("levelSpec"))
        .unwrap_or(1);
    match spec {
        0 => 0,
        1 => 1,
        2 => 2,
        _ => 2,
    }
}

fn fixed_kart_from_node(node: &BinXmlNode) -> Option<i16> {
    let is_fixed = node
        .attr("isFixedKart")
        .is_some_and(|v| v.eq_ignore_ascii_case("true"));
    if !is_fixed {
        return None;
    }
    node.attr("fixedKartId")
        .and_then(|s| s.trim().parse::<i16>().ok())
}

fn parse_rect4(s: &str) -> Option<[i32; 4]> {
    let vals: Vec<i32> = s
        .split_whitespace()
        .filter_map(|t| t.parse::<i32>().ok())
        .collect();
    if vals.len() >= 4 {
        Some([vals[0], vals[1], vals[2], vals[3]])
    } else {
        None
    }
}

fn parse_pos_xy(s: &str) -> (f32, f32) {
    let vals: Vec<f32> = s
        .split_whitespace()
        .filter_map(|t| t.parse::<f32>().ok())
        .collect();
    (
        vals.first().copied().unwrap_or(7.5),
        vals.get(1).copied().unwrap_or(0.0),
    )
}

fn first_line_or(text: &str, fallback: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or(fallback);
    line.to_string()
}

fn default_chapter_subtitle(name: &str) -> String {
    match name {
        "chapter1" => "第一章".into(),
        "extra1" => "番外篇".into(),
        "chapter2" => "第二章".into(),
        "chapter_china" => "龙之章节".into(),
        "chapter3" => "第三章".into(),
        "chapter_moonhill" => "月光之城".into(),
        _ => "故事章节".into(),
    }
}

fn default_chapter_bgm_theme(name: &str) -> &'static str {
    match name {
        "chapter1" => "village",
        "extra1" => "gold",
        "chapter2" => "forest",
        "chapter_china" => "china",
        "chapter3" => "pirate",
        "chapter_moonhill" => "moonhill",
        _ => "village",
    }
}
