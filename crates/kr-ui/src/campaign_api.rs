//! Server-side HTTP API & cached VFS asset stitcher for Story Mode (`故事模式`) and
//! Driver License (`驾照考试`), mounted cleanly inside `web_server.rs`.

use std::collections::HashMap;
use std::io::{self, Cursor, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use kr_game::{LicenseCatalog, StoryCatalog};
use kr_rho::Vfs;
use kr_store::{PlayerStore, json_bool, json_i64, json_str};

/// Cached Story & License catalogs plus in-memory cache of seamlessly stitched PNG panoramas
/// (cutscene backgrounds `750x360`, chapter banners, and panoramic overworld maps `1492x502`).
pub struct CampaignCache {
    pub license: LicenseCatalog,
    pub story: StoryCatalog,
    stitched: Mutex<HashMap<String, Vec<u8>>>,
}

impl CampaignCache {
    pub fn from_vfs(_vfs: Option<&Vfs>) -> Self {
        Self {
            license: LicenseCatalog::load_content(),
            story: StoryCatalog::load_content(),
            stitched: Mutex::new(HashMap::new()),
        }
    }

    fn get_or_stitch<F>(&self, key: &str, build: F) -> Option<Vec<u8>>
    where
        F: FnOnce() -> Option<Vec<u8>>,
    {
        if let Ok(guard) = self.stitched.lock() {
            if let Some(hit) = guard.get(key) {
                return Some(hit.clone());
            }
        }
        let built = build()?;
        if let Ok(mut guard) = self.stitched.lock() {
            if guard.len() < 160 {
                guard.insert(key.to_string(), built.clone());
            }
        }
        Some(built)
    }
}

/// Attempts to handle any Story Mode or Driver License API / campaign asset route.
/// Returns `Ok(true)` if the route was handled and a response was written, or `Ok(false)` to
/// fall through to the rest of `web_server.rs`.
#[allow(clippy::too_many_arguments)]
pub fn try_handle_campaign_route<W: Write>(
    writer: &mut W,
    method_is_post: bool,
    method_is_get_or_head: bool,
    head_only: bool,
    keep_alive: bool,
    path: &str,
    query: &str,
    body: &[u8],
    bearer_token: Option<&str>,
    vfs: Option<&Arc<Vfs>>,
    store: &Arc<dyn PlayerStore>,
    campaign: &CampaignCache,
    mut on_profile_updated: impl FnMut(&str, u32, u8, bool),
) -> io::Result<bool> {
    // 0a. GET /api/i18n/ui?lang=<code?>
    if path == "/api/i18n/ui" && method_is_get_or_head {
        let lang = query_param(query, "lang").unwrap_or_else(|| "zh-CN".to_string());
        let bundle = crate::ui_i18n::ui_locales().bundle_to_json(&lang);
        let themes = kr_store::theme_catalog().to_web_json(&lang);
        // Merge `themes` alongside `lang` + `strings` so web clients bootstrap in 1 request!
        // NOTE: use `strip_suffix('}')` (removes ONLY the outer closing brace, NOT the inner `}}`).
        let bundle_prefix = bundle.strip_suffix('}').unwrap_or(&bundle);
        let themes_obj = themes
            .split_once("\"themes\":")
            .and_then(|(_, rest)| rest.strip_suffix('}'))
            .unwrap_or("{}");
        let combined = format!("{bundle_prefix},\"themes\":{themes_obj}}}");
        write_json_resp(writer, 200, "OK", &combined, keep_alive, head_only)?;
        return Ok(true);
    }

    // 0b. GET /api/content/themes?lang=<code?>
    if path == "/api/content/themes" && method_is_get_or_head {
        let lang = query_param(query, "lang").unwrap_or_else(|| "zh-CN".to_string());
        let json = kr_store::theme_catalog().to_web_json(&lang);
        write_json_resp(writer, 200, "OK", &json, keep_alive, head_only)?;
        return Ok(true);
    }

    // 1. GET /api/license/catalog
    if path == "/api/license/catalog" && method_is_get_or_head {
        let mut license_level = 0u8;
        let mut unlock_all = false;
        let mut progress_map: HashMap<String, (bool, Option<u32>, u32)> = HashMap::new();
        if let Some(tok) = bearer_token {
            if let Ok(Some(profile)) = store.resolve_session(tok) {
                license_level = profile.license_level;
                unlock_all = profile.unlock_all;
            }
            if let Ok(rows) = store.list_license_progress(tok) {
                for r in rows {
                    progress_map.insert(r.exam_id, (r.passed, r.best_time_ms, r.attempts));
                }
            }
        }
        let lang = query_param(query, "lang").unwrap_or_else(|| "zh-CN".to_string());
        let json = campaign
            .license
            .to_catalog_json_for_lang(&lang, license_level, &progress_map, unlock_all);
        write_json_resp(writer, 200, "OK", &json, keep_alive, head_only)?;
        return Ok(true);
    }

    // 2. POST /api/license/complete
    if path == "/api/license/complete" && method_is_post {
        let Some(tok) = bearer_token else {
            write_err_json(writer, 401, "Unauthorized", "missing bearer token", keep_alive)?;
            return Ok(true);
        };
        let body_str = String::from_utf8_lossy(body);
        let Some(exam_id) = json_str(&body_str, "examId") else {
            write_err_json(writer, 400, "Bad Request", "examId is required", keep_alive)?;
            return Ok(true);
        };
        let Some(exam) = campaign.license.get(&exam_id) else {
            write_err_json(writer, 404, "Not Found", "unknown license exam", keep_alive)?;
            return Ok(true);
        };
        let profile = match store.resolve_session(tok) {
            Ok(Some(p)) => p,
            Ok(None) => {
                write_err_json(writer, 401, "Unauthorized", "unauthorized", keep_alive)?;
                return Ok(true);
            }
            Err(e) => {
                write_err_json(writer, 500, "Internal Server Error", &e, keep_alive)?;
                return Ok(true);
            }
        };
        if !profile.unlock_all {
            let passed_ids: Vec<String> = store
                .list_license_progress(tok)
                .unwrap_or_default()
                .into_iter()
                .filter(|r| r.passed)
                .map(|r| r.exam_id)
                .collect();
            if !campaign.license.is_unlocked(exam, &passed_ids) {
                write_err_json(
                    writer,
                    403,
                    "Forbidden",
                    "prerequisite license exam not yet passed",
                    keep_alive,
                )?;
                return Ok(true);
            }
        }
        let passed = json_bool(&body_str, "passed").unwrap_or(false);
        let time_ms = json_i64(&body_str, "timeMs").unwrap_or(0).max(0) as u32;
        match store.record_license_result(
            tok,
            &exam.id,
            passed,
            time_ms,
            exam.grant_license_level,
            exam.reward_lucci,
            exam.reward_rp,
            exam.reward_kart_id,
        ) {
            Ok(resp) => {
                on_profile_updated(
                    &resp.profile.username,
                    resp.profile.rp,
                    resp.profile.license_level,
                    resp.profile.unlock_all,
                );
                let lang = json_str(&body_str, "lang")
                    .or_else(|| query_param(query, "lang"))
                    .unwrap_or_else(|| "zh-CN".to_string());
                let json = resp.to_json(&exam.pass_msg_for_lang(&lang));
                write_json_resp(writer, 200, "OK", &json, keep_alive, false)?;
            }
            Err(e) => {
                let (code, status) = if e.contains("unauthorized") {
                    (401, "Unauthorized")
                } else {
                    (400, "Bad Request")
                };
                write_err_json(writer, code, status, &e, keep_alive)?;
            }
        }
        return Ok(true);
    }

    // 3. GET /api/story/catalog
    if path == "/api/story/catalog" && method_is_get_or_head {
        let mut unlock_all = false;
        let mut progress_map: HashMap<(u8, u8), (bool, Option<u32>, u32)> = HashMap::new();
        if let Some(tok) = bearer_token {
            if let Ok(Some(profile)) = store.resolve_session(tok) {
                unlock_all = profile.unlock_all;
            }
            if let Ok(rows) = store.list_story_progress(tok) {
                for r in rows {
                    progress_map.insert(
                        (r.chapter_id, r.step_id),
                        (r.cleared, r.best_time_ms, r.attempts),
                    );
                }
            }
        }
        let lang = query_param(query, "lang").unwrap_or_else(|| "zh-CN".to_string());
        let json = campaign
            .story
            .to_catalog_json_for_lang(&lang, &progress_map, unlock_all);
        write_json_resp(writer, 200, "OK", &json, keep_alive, head_only)?;
        return Ok(true);
    }

    // 4. GET /api/story/episode?chapter=<name>&step=<1..20>&lang=<code?>
    if path == "/api/story/episode" && method_is_get_or_head {
        let chapter_name = query_param(query, "chapter").unwrap_or_default();
        let step_id = query_param(query, "step")
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(1);
        let lang = query_param(query, "lang").unwrap_or_else(|| "zh-CN".to_string());
        let mut cleared = false;
        let mut best_ms = None;
        if let (Some(tok), Some(ch)) = (bearer_token, campaign.story.chapter_by_name(&chapter_name))
        {
            if let Ok(rows) = store.list_story_progress(tok) {
                if let Some(r) = rows
                    .iter()
                    .find(|r| r.chapter_id == ch.id && r.step_id == step_id)
                {
                    cleared = r.cleared;
                    best_ms = r.best_time_ms;
                }
            }
        }
        match campaign
            .story
            .episode_detail_json_for_lang(&lang, &chapter_name, step_id, cleared, best_ms)
        {
            Some(json) => write_json_resp(writer, 200, "OK", &json, keep_alive, head_only)?,
            None => write_err_json(writer, 404, "Not Found", "unknown story episode", keep_alive)?,
        }
        return Ok(true);
    }

    // 5. POST /api/story/complete
    if path == "/api/story/complete" && method_is_post {
        let Some(tok) = bearer_token else {
            write_err_json(writer, 401, "Unauthorized", "missing bearer token", keep_alive)?;
            return Ok(true);
        };
        let body_str = String::from_utf8_lossy(body);
        let chapter_id = json_i64(&body_str, "chapterId").unwrap_or(0).clamp(0, 255) as u8;
        let chapter_name = json_str(&body_str, "chapterName");
        let step_id = json_i64(&body_str, "stepId").unwrap_or(0).clamp(0, 255) as u8;
        let cleared = json_bool(&body_str, "cleared").unwrap_or(false);
        let time_ms = json_i64(&body_str, "timeMs").unwrap_or(0).max(0) as u32;

        let chapter_opt = if chapter_id > 0 {
            campaign.story.chapter_by_id(chapter_id)
        } else {
            chapter_name
                .as_deref()
                .and_then(|n| campaign.story.chapter_by_name(n))
        };
        let Some(ch) = chapter_opt else {
            write_err_json(writer, 404, "Not Found", "unknown story chapter", keep_alive)?;
            return Ok(true);
        };
        let Some(st) = ch.steps.iter().find(|s| s.step_id == step_id) else {
            write_err_json(writer, 404, "Not Found", "unknown story episode", keep_alive)?;
            return Ok(true);
        };
        match store.record_story_result(
            tok,
            ch.id,
            st.step_id,
            ch.steps.len().min(255) as u8,
            cleared,
            time_ms,
            st.reward_lucci,
            st.reward_rp,
        ) {
            Ok(resp) => {
                on_profile_updated(
                    &resp.profile.username,
                    resp.profile.rp,
                    resp.profile.license_level,
                    resp.profile.unlock_all,
                );
                write_json_resp(writer, 200, "OK", &resp.to_json(), keep_alive, false)?;
            }
            Err(e) => {
                let (code, status) = if e.contains("unauthorized") {
                    (401, "Unauthorized")
                } else {
                    (400, "Bad Request")
                };
                write_err_json(writer, code, status, &e, keep_alive)?;
            }
        }
        return Ok(true);
    }

    // 6. GET /api/campaign_asset/<kind>/<rest>
    if let Some(rest) = path.strip_prefix("/api/campaign_asset/") {
        if method_is_get_or_head {
            let Some(v) = vfs else {
                write_err_json(writer, 404, "Not Found", "vfs unavailable", keep_alive)?;
                return Ok(true);
            };
            let Some((kind, raw_sub)) = rest.split_once('/') else {
                write_err_json(writer, 400, "Bad Request", "malformed asset path", keep_alive)?;
                return Ok(true);
            };
            let Some(decoded_sub) = percent_decode_utf8(raw_sub) else {
                write_err_json(writer, 400, "Bad Request", "invalid utf8 encoding", keep_alive)?;
                return Ok(true);
            };
            if decoded_sub.contains("..") || decoded_sub.contains('\\') || decoded_sub.starts_with('/') {
                write_err_json(writer, 403, "Forbidden", "invalid path", keep_alive)?;
                return Ok(true);
            }

            if let Some((mime, bytes)) = resolve_campaign_asset(v, campaign, kind, &decoded_sub) {
                write_cached_bytes(writer, mime, &bytes, keep_alive, head_only)?;
            } else {
                write_err_json(writer, 404, "Not Found", "campaign asset not found", keep_alive)?;
            }
            return Ok(true);
        }
    }

    Ok(false)
}

fn campaign_hd_dir() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        if let Ok(env_dir) = std::env::var("KR_CAMPAIGN_HD_DIR") {
            let p = PathBuf::from(env_dir);
            if p.is_dir() {
                return Some(p);
            }
        }
        // Prefer `web/assets/campaign_hd` so CI web deploys (`dist-oci/web`) automatically ship
        // every remastered Story & License HD image, while still supporting legacy `assets/campaign_hd`.
        for cand in [
            PathBuf::from("web/assets/campaign_hd"),
            PathBuf::from("assets/campaign_hd"),
        ] {
            if cand.is_dir() {
                return Some(cand);
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for up in [
                    dir.join("web/assets/campaign_hd"),
                    dir.join("assets/campaign_hd"),
                    dir.join("../Resources/web/assets/campaign_hd"),
                    dir.join("../Resources/assets/campaign_hd"),
                    dir.join("../../web/assets/campaign_hd"),
                    dir.join("../../assets/campaign_hd"),
                    dir.join("../../../web/assets/campaign_hd"),
                    dir.join("../../../assets/campaign_hd"),
                ] {
                    if up.is_dir() {
                        return Some(up);
                    }
                }
            }
        }
        None
    })
    .as_ref()
}

fn read_campaign_hd(parts: &[&str]) -> Option<(&'static str, Vec<u8>)> {
    let root = campaign_hd_dir()?;
    let mut path = root.clone();
    for &seg in parts {
        if seg.is_empty() || seg.contains("..") || seg.contains('/') || seg.contains('\\') {
            return None;
        }
        path.push(seg);
    }
    let bytes = std::fs::read(&path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let lower = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mime = match lower.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "image/png",
    };
    Some((mime, bytes))
}

fn resolve_campaign_asset(
    vfs: &Vfs,
    campaign: &CampaignCache,
    kind: &str,
    sub: &str,
) -> Option<(&'static str, Vec<u8>)> {
    match kind {
        "license_badge" => {
            let level = sub.trim().parse::<u8>().ok()?;
            // Align `license_level` (`0|1` -> `license0@cn` Silver Novice, `2` -> `license1@cn` Rookie,
            // `3` -> `license2@cn` L3, `4` -> `license3@cn` L2, `5` -> `license4@cn` L1, `6` -> `license5@cn` L1 Master)
            // and auto-trim KartRider's 512x256 power-of-two transparent padding!
            let idx = level.saturating_sub(1).min(5);
            if let Some(hd) = read_campaign_hd(&["license_badge", &format!("{idx}.png")]) {
                return Some(hd);
            }
            let key = format!("licbadge:{idx}");
            let bytes = campaign.get_or_stitch(&key, || trim_license_badge(vfs, idx))?;
            Some(("image/png", bytes))
        }
        "challenge_img" => {
            let (code, file) = sub.split_once('/')?;
            if code.len() > 4 || file.is_empty() || file.contains('/') {
                return None;
            }
            // Map Korean slide filenames (both NFC & NFD) to pure-ASCII filenames under
            // `web/assets/campaign_hd/challenge_img` for macOS APFS/HFS+ DMG compatibility.
            let ascii_mapped = match (code, file) {
                ("26", s) if s.contains("1.") => Some("l3_flag_1"),
                ("26", s) if s.contains("2.") => Some("l3_flag_2"),
                ("31", s) if s.contains("1.") => Some("l2_missile_1"),
                ("31", s) if s.contains("2.") => Some("l2_missile_2"),
                _ => None,
            };
            if let Some(stem) = ascii_mapped {
                if let Some(hd) = read_campaign_hd(&["challenge_img", code, &format!("{stem}.jpg")])
                    .or_else(|| read_campaign_hd(&["challenge_img", code, &format!("{stem}.png")]))
                {
                    return Some(hd);
                }
            }
            if let Some(hd) = read_campaign_hd(&["challenge_img", code, file]) {
                return Some(hd);
            }
            if let Some((stem, _ext)) = file.rsplit_once('.') {
                if let Some(hd) = read_campaign_hd(&["challenge_img", code, &format!("{stem}.jpg")])
                    .or_else(|| read_campaign_hd(&["challenge_img", code, &format!("{stem}.png")]))
                {
                    return Some(hd);
                }
            }
            let bytes = vfs.read(&format!("stage/challengeReady/{code}/{file}")).ok()?;
            let mime = if file.to_ascii_lowercase().ends_with(".jpg")
                || file.to_ascii_lowercase().ends_with(".jpeg")
            {
                "image/jpeg"
            } else {
                "image/png"
            };
            Some((mime, bytes))
        }
        "tip_img" => {
            if sub.is_empty() || sub.contains('/') {
                return None;
            }
            if let Some(hd) = read_campaign_hd(&["tip_img", sub]) {
                return Some(hd);
            }
            let bytes = vfs.read(&format!("dialog/challengeTip/scene/{sub}")).ok()?;
            let mime = if sub.to_ascii_lowercase().ends_with(".jpg") {
                "image/jpeg"
            } else {
                "image/png"
            };
            Some((mime, bytes))
        }
        "story_banner" => {
            if sub.is_empty() || sub.contains('/') {
                return None;
            }
            if let Some(hd) = read_campaign_hd(&["story_banner", &format!("{sub}.png")]) {
                return Some(hd);
            }
            let key = format!("banner:{sub}");
            let bytes = campaign.get_or_stitch(&key, || stitch_story_banner(vfs, sub))?;
            Some(("image/png", bytes))
        }
        "story_map" => {
            if sub.is_empty() || sub.contains('/') {
                return None;
            }
            if let Some(hd) = read_campaign_hd(&["story_map", &format!("{sub}.jpg")])
                .or_else(|| read_campaign_hd(&["story_map", &format!("{sub}.png")]))
            {
                return Some(hd);
            }
            let key = format!("map:{sub}");
            let bytes = campaign.get_or_stitch(&key, || stitch_story_map(vfs, campaign, sub))?;
            Some(("image/png", bytes))
        }
        "story_img" => {
            let (chapter, file) = sub.split_once('/')?;
            if chapter.is_empty() || file.is_empty() || file.contains('/') {
                return None;
            }
            let hd_name = if file.to_ascii_lowercase().ends_with(".png") {
                file.to_string()
            } else {
                format!("{file}.png")
            };
            if let Some(hd) = read_campaign_hd(&["story_img", &hd_name]) {
                return Some(hd);
            }
            let bytes = vfs
                .read(&format!("zeta/cn/scenario/{chapter}/{file}"))
                .or_else(|_| vfs.read(&format!("zeta/cn/scenario/{chapter}/{file}.png")))
                .or_else(|_| vfs.read(&format!("zeta/cn/scenario/common/{file}")))
                .or_else(|_| vfs.read(&format!("zeta/cn/scenario/common/{file}.png")))
                .ok()?;
            Some(("image/png", bytes))
        }
        "scene_bg" => {
            if sub.is_empty() || sub.contains('/') {
                return None;
            }
            if let Some(hd) = read_campaign_hd(&["scene_bg", &format!("{sub}.jpg")])
                .or_else(|| read_campaign_hd(&["scene_bg", &format!("{sub}.png")]))
            {
                return Some(hd);
            }
            let key = format!("scenebg:{sub}");
            let bytes = campaign.get_or_stitch(&key, || stitch_scene_bg(vfs, sub))?;
            Some(("image/png", bytes))
        }
        "scene_char" => {
            if sub.is_empty() || sub.contains('/') {
                return None;
            }
            let fname = if sub.ends_with(".png") {
                sub.to_string()
            } else {
                format!("{sub}.png")
            };
            // Map Korean portrait names (NFC & NFD) to pure-ASCII filenames in `assets/campaign_hd`
            // so macOS HFS+/APFS DMG packaging never hits Unicode normalization codesign mismatches.
            let ascii_hd_name = match fname.as_str() {
                "\u{B2E4}\u{C624}_02.png" | "\u{1103}\u{1161}\u{110B}\u{1169}_02.png" => {
                    Some("dao_02.png")
                }
                _ => None,
            };
            if let Some(mapped) = ascii_hd_name {
                if let Some(hd) = read_campaign_hd(&["scene_char", mapped]) {
                    return Some(hd);
                }
            }
            if let Some(hd) = read_campaign_hd(&["scene_char", &fname]) {
                return Some(hd);
            }
            let bytes = vfs.read(&format!("stage/scene/{fname}")).ok()?;
            Some(("image/png", bytes))
        }
        "bgm_single" => {
            let n = sub.trim().parse::<u8>().ok()?.clamp(1, 3);
            let bytes = vfs.read(&format!("sound/bgm/single/single_0{n}.ogg")).ok()?;
            Some(("audio/ogg", bytes))
        }
        "bgm_theme" => {
            let (theme, file) = sub.split_once('/')?;
            if theme.is_empty() || file.is_empty() || file.contains('/') {
                return None;
            }
            let stem = file.trim_end_matches(".ogg");
            let bytes = vfs
                .read(&format!("sound/bgm/{theme}/{stem}.ogg"))
                .or_else(|_| vfs.read(&format!("sound/bgm/{theme}/{theme}_01.ogg")))
                .or_else(|_| vfs.read("sound/bgm/single/single_01.ogg"))
                .ok()?;
            Some(("audio/ogg", bytes))
        }
        "sfx_etc" => {
            if sub.is_empty() || sub.contains('/') {
                return None;
            }
            let stem = sub.trim_end_matches(".ogg").trim_end_matches(".flac");
            for (path, mime) in [
                (format!("sound/fx/etc/{stem}.ogg"), "audio/ogg"),
                (format!("sound/fx/etc/{stem}.flac"), "audio/flac"),
                (format!("sound/bgm/main/{stem}.ogg"), "audio/ogg"),
                (format!("sound/fx/interface/{stem}.flac"), "audio/flac"),
            ] {
                if let Ok(bytes) = vfs.read(&path) {
                    return Some((mime, bytes));
                }
            }
            None
        }
        _ => None,
    }
}

/// Seamlessly stitches `stage/scene/bg/{name}_1.jpg` (512x360) + `{name}_2.jpg` (238x360)
/// into one crisp `750x360` PNG panorama matching `stage/scene/stage_window.bml`.
fn stitch_scene_bg(vfs: &Vfs, name: &str) -> Option<Vec<u8>> {
    let b1 = vfs.read(&format!("stage/scene/bg/{name}_1.jpg")).ok()?;
    let img1 = image::load_from_memory(&b1).ok()?.to_rgba8();
    let b2_opt = vfs.read(&format!("stage/scene/bg/{name}_2.jpg")).ok();
    if let Some(b2) = b2_opt {
        if let Ok(img2_dyn) = image::load_from_memory(&b2) {
            let img2 = img2_dyn.to_rgba8();
            let h = img1.height().max(img2.height()).min(360);
            let w1 = img1.width().min(512);
            let w2 = img2.width().min(238);
            let total_w = (w1 + w2).max(1);
            let mut canvas = image::RgbaImage::new(total_w, h);
            image::imageops::overlay(&mut canvas, &image::imageops::crop_imm(&img1, 0, 0, w1, h).to_image(), 0, 0);
            image::imageops::overlay(
                &mut canvas,
                &image::imageops::crop_imm(&img2, 0, 0, w2, h).to_image(),
                w1 as i64,
                0,
            );
            return encode_rgba_png(&canvas);
        }
    }
    encode_rgba_png(&img1)
}

/// Extracts and trims the vibrant character artwork (`select/{selectImage}_2.png`) without
/// KartRider's blank white/grey `_1.png` textbox frame or power-of-two transparent padding.
fn stitch_story_banner(vfs: &Vfs, select_image: &str) -> Option<Vec<u8>> {
    let raw = vfs
        .read(&format!("zeta/cn/scenario/select/{select_image}_2.png"))
        .or_else(|_| vfs.read(&format!("zeta/cn/scenario/select/{select_image}_1.png")))
        .or_else(|_| vfs.read(&format!("zeta/cn/scenario/select/{select_image}.png")))
        .ok()?;
    let rgba = image::load_from_memory(&raw).ok()?.to_rgba8();
    let trimmed = trim_alpha_bounds(&rgba);
    encode_rgba_png(&trimmed)
}

/// Auto-crops transparent power-of-two padding around `etc/level/license{idx}@cn.png` (512x256 -> ~285x192).
fn trim_license_badge(vfs: &Vfs, idx: u8) -> Option<Vec<u8>> {
    let raw = vfs
        .read(&format!("etc/level/license{idx}@cn.png"))
        .or_else(|_| vfs.read(&format!("etc/level/license{idx}@zz.png")))
        .ok()?;
    let rgba = image::load_from_memory(&raw).ok()?.to_rgba8();
    let trimmed = trim_alpha_bounds(&rgba);
    encode_rgba_png(&trimmed)
}

/// Seamlessly stitches a chapter's panoramic overworld map (`map_field_01..04.png`) at exact
/// `scenarioSelect.bml` coordinates (`map_width x map_height`, typically `1492x502`).
fn stitch_story_map(vfs: &Vfs, campaign: &CampaignCache, chapter_name: &str) -> Option<Vec<u8>> {
    let ch = campaign.story.chapter_by_name(chapter_name)?;
    let w = ch.map_width.clamp(800, 2048);
    let h = ch.map_height.clamp(400, 1024);
    let mut canvas = image::RgbaImage::from_pixel(w, h, image::Rgba([28, 62, 112, 255]));
    let mut painted = false;
    for tile in &ch.map_tiles {
        let p = format!("zeta/cn/scenario/{}/{}.png", ch.name, tile.texture);
        if let Ok(bytes) = vfs.read(&p) {
            if let Ok(dyn_img) = image::load_from_memory(&bytes) {
                let rgba = dyn_img.to_rgba8();
                let cw = tile.src_w.min(rgba.width());
                let ch_px = tile.src_h.min(rgba.height());
                let cropped = image::imageops::crop_imm(&rgba, 0, 0, cw, ch_px).to_image();
                image::imageops::overlay(&mut canvas, &cropped, tile.dst_x as i64, tile.dst_y as i64);
                painted = true;
            }
        }
    }
    if !painted {
        return None;
    }
    encode_rgba_png(&canvas)
}

fn trim_alpha_bounds(img: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y)[3] > 8 {
                if x < min_x {
                    min_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if x > max_x {
                    max_x = x;
                }
                if y > max_y {
                    max_y = y;
                }
            }
        }
    }
    if min_x > max_x || min_y > max_y {
        return img.clone();
    }
    image::imageops::crop_imm(img, min_x, min_y, max_x - min_x + 1, max_y - min_y + 1).to_image()
}

fn encode_rgba_png(img: &image::RgbaImage) -> Option<Vec<u8>> {
    let mut out = Cursor::new(Vec::with_capacity(64 * 1024));
    image::DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return percent_decode_utf8(v);
            }
        }
    }
    None
}

fn percent_decode_utf8(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = hex_nibble(bytes[i + 1])?;
            let lo = hex_nibble(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn write_json_resp<W: Write>(
    writer: &mut W,
    status: u16,
    reason: &str,
    body: &str,
    keep_alive: bool,
    head_only: bool,
) -> io::Result<()> {
    let conn = if keep_alive { "keep-alive" } else { "close" };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: application/json; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Cross-Origin-Embedder-Policy: credentialless\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Connection: {conn}\r\n\r\n",
        body.len()
    );
    writer.write_all(head.as_bytes())?;
    if !head_only {
        writer.write_all(body.as_bytes())?;
    }
    writer.flush()
}

fn write_err_json<W: Write>(
    writer: &mut W,
    status: u16,
    reason: &str,
    msg: &str,
    keep_alive: bool,
) -> io::Result<()> {
    let body = format!("{{\"error\":\"{}\"}}", kr_store::escape_json(msg));
    write_json_resp(writer, status, reason, &body, keep_alive, false)
}

fn write_cached_bytes<W: Write>(
    writer: &mut W,
    mime: &str,
    bytes: &[u8],
    keep_alive: bool,
    head_only: bool,
) -> io::Result<()> {
    let conn = if keep_alive { "keep-alive" } else { "close" };
    let head = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: {mime}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: public, max-age=86400\r\n\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Cross-Origin-Embedder-Policy: credentialless\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Connection: {conn}\r\n\r\n",
        bytes.len()
    );
    writer.write_all(head.as_bytes())?;
    if !head_only {
        writer.write_all(bytes)?;
    }
    writer.flush()
}
