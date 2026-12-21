//! Native desktop online client for `https://play.popkart.top` (and custom `--server` hosts).
//!
//! Handles persistent session storage (`session.json`), background non-blocking HTTPS API calls
//! (`/api/auth/login`, `/api/profile`, `/api/profile/equip`, `/api/shop/buy`, `/api/runs`,
//! `/api/tracks/<id>/leaderboard`, `/api/auth/logout`, `/api/ws/bye`), and background `wss://`
//! WebSocket connections so the 60+ FPS native GPU render loop never stalls on network I/O.

use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use kr_net::http::{http_request, parse_url, server_url_to_ws_url, url_encode};
use kr_net::ws::WsConn;
use kr_store::{PlayerProfile, TrackLeaderboard};

pub const DEFAULT_SERVER_URL: &str = "https://play.popkart.top";

#[derive(Debug, Clone)]
pub struct SavedSession {
    pub server_url: String,
    pub token: String,
    pub username: String,
    pub lang: String,
    pub gfx_scale: String,
    pub gfx_fps: String,
    pub gfx_msaa: u8,
    pub gfx_aniso: u8,
    pub drift_key: String,
    pub item_key: String,
}

impl Default for SavedSession {
    fn default() -> Self {
        Self {
            server_url: DEFAULT_SERVER_URL.to_string(),
            token: String::new(),
            username: String::new(),
            lang: "zh-CN".to_string(),
            gfx_scale: "balanced".to_string(),
            gfx_fps: "auto".to_string(),
            gfx_msaa: 0,
            gfx_aniso: 0,
            drift_key: crate::menu_ui::DEFAULT_DRIFT_KEY.to_string(),
            item_key: crate::menu_ui::DEFAULT_ITEM_KEY.to_string(),
        }
    }
}

pub fn app_support_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("KartRider");
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("KartRider");
    }
    #[cfg(windows)]
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("KartRider");
    }
    PathBuf::from(".")
}

fn session_file_path() -> PathBuf {
    app_support_dir().join("session.json")
}

pub fn load_saved_session() -> SavedSession {
    let Ok(raw) = fs::read_to_string(session_file_path()) else {
        return SavedSession::default();
    };
    let lang = json_str(&raw, "lang").unwrap_or_else(|| {
        if json_bool(&raw, "langZh").unwrap_or(true) {
            "zh-CN".to_string()
        } else {
            "en".to_string()
        }
    });
    SavedSession {
        server_url: json_str(&raw, "serverUrl").unwrap_or_else(|| DEFAULT_SERVER_URL.to_string()),
        token: json_str(&raw, "token").unwrap_or_default(),
        username: json_str(&raw, "username").unwrap_or_default(),
        lang,
        gfx_scale: json_str(&raw, "gfxScale").unwrap_or_else(|| "balanced".to_string()),
        gfx_fps: json_str(&raw, "gfxFps").unwrap_or_else(|| "auto".to_string()),
        gfx_msaa: json_u8(&raw, "gfxMsaa").unwrap_or(0),
        gfx_aniso: json_u8(&raw, "gfxAniso").unwrap_or(0),
        drift_key: json_str(&raw, "driftKey")
            .map(|s| crate::menu_ui::normalize_bind_key(&s, crate::menu_ui::DEFAULT_DRIFT_KEY))
            .unwrap_or_else(|| crate::menu_ui::DEFAULT_DRIFT_KEY.to_string()),
        item_key: json_str(&raw, "itemKey")
            .map(|s| crate::menu_ui::normalize_bind_key(&s, crate::menu_ui::DEFAULT_ITEM_KEY))
            .unwrap_or_else(|| crate::menu_ui::DEFAULT_ITEM_KEY.to_string()),
    }
}

pub fn save_saved_session(sess: &SavedSession) {
    let dir = app_support_dir();
    let _ = fs::create_dir_all(&dir);
    let json = format!(
        "{{\"serverUrl\":\"{}\",\"token\":\"{}\",\"username\":\"{}\",\"lang\":\"{}\",\"gfxScale\":\"{}\",\"gfxFps\":\"{}\",\"gfxMsaa\":{},\"gfxAniso\":{},\"driftKey\":\"{}\",\"itemKey\":\"{}\"}}\n",
        escape_json(&sess.server_url),
        escape_json(&sess.token),
        escape_json(&sess.username),
        escape_json(&sess.lang),
        escape_json(&sess.gfx_scale),
        escape_json(&sess.gfx_fps),
        sess.gfx_msaa,
        sess.gfx_aniso,
        escape_json(&sess.drift_key),
        escape_json(&sess.item_key),
    );
    let _ = fs::write(session_file_path(), json);
}

pub fn generate_claim_id() -> String {
    let mut bytes = [0u8; 16];
    let _ = getrandom::getrandom(&mut bytes);
    let mut out = String::with_capacity(32);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn server_host_label(server_url: &str) -> String {
    parse_url(server_url)
        .map(|u| u.host_header)
        .unwrap_or_else(|_| {
            server_url
                .trim()
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_end_matches('/')
                .to_string()
        })
}

pub enum OnlineCmd {
    ResumeSession {
        token: String,
    },
    Login {
        username: String,
        password: String,
    },
    Equip {
        token: String,
        kart_id: Option<i16>,
        kart_folder: Option<String>,
        char_name: Option<String>,
    },
    Buy {
        token: String,
        item_kind: String,
        item_key: String,
        kart_folder: Option<String>,
    },
    SubmitRun {
        token: String,
        track_id: String,
        mode: String,
        speed_type: u8,
        kart_id: i16,
        kart_folder: String,
        char_name: String,
        finish_time_ms: u32,
        lap_splits_ms: Vec<u32>,
        rank: u8,
        ghost_b64: Option<String>,
    },
    FetchLeaderboard {
        token: Option<String>,
        track_id: String,
        speed_type: u8,
    },
    Logout {
        token: String,
    },
    ConnectWs {
        token: String,
    },
}

pub enum OnlineEvent {
    LoggedIn {
        token: String,
        profile: PlayerProfile,
    },
    LoginFailed {
        message: String,
        clear_token: bool,
    },
    ProfileUpdated {
        profile: PlayerProfile,
        notice: Option<String>,
    },
    ShopError(String),
    LeaderboardLoaded(TrackLeaderboard),
    WsConnected(WsConn),
    WsFailed(String),
}

pub struct NativeOnlineClient {
    pub server_url: String,
    pub claim_id: String,
    pub token: Option<String>,
    cmd_tx: Sender<OnlineCmd>,
    evt_rx: Receiver<OnlineEvent>,
}

impl NativeOnlineClient {
    pub fn new(server_url: impl Into<String>) -> Self {
        let server_url = server_url.into().trim().trim_end_matches('/').to_string();
        let claim_id = generate_claim_id();
        let (cmd_tx, cmd_rx) = mpsc::channel::<OnlineCmd>();
        let (evt_tx, evt_rx) = mpsc::channel::<OnlineEvent>();

        let srv = server_url.clone();
        let cid = claim_id.clone();
        thread::Builder::new()
            .name("kr-online-api".into())
            .spawn(move || worker_loop(srv, cid, cmd_rx, evt_tx))
            .expect("spawn online API worker");

        Self {
            server_url,
            claim_id,
            token: None,
            cmd_tx,
            evt_rx,
        }
    }

    pub fn send(&self, cmd: OnlineCmd) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn try_recv(&self) -> Option<OnlineEvent> {
        self.evt_rx.try_recv().ok()
    }

    pub fn ws_url_for_token(&self, token: &str) -> Result<String, String> {
        server_url_to_ws_url(&self.server_url, Some(token), Some(&self.claim_id))
            .map_err(|e| format!("{e}"))
    }

    /// Best-effort synchronous `/api/ws/bye` called on window exit so the server releases this
    /// client's session claim immediately without revoking the saved login token.
    pub fn send_bye_sync(&self) {
        let Some(ref tok) = self.token else {
            return;
        };
        let url = format!(
            "{}/api/ws/bye?claim={}",
            self.server_url,
            url_encode(&self.claim_id)
        );
        let _ = http_request("POST", &url, Some(tok), Some("{}"), Duration::from_millis(1200));
    }

    /// Fetches a level-matched compressed ghost replay (`pb` or `wr`) for `(track_id, speed_type)`.
    pub fn fetch_track_ghost_sync(
        &self,
        track_id: &str,
        speed_type: u8,
        target: &str,
    ) -> Option<kr_store::GhostTrack> {
        if track_id.is_empty() || track_id.eq_ignore_ascii_case("random") {
            return None;
        }
        let canon = kr_store::canonical_speed_type(speed_type);
        let url = format!(
            "{}/api/tracks/{}/ghost?speed={canon}&target={}",
            self.server_url,
            url_encode(track_id),
            url_encode(target)
        );
        let resp = http_request(
            "GET",
            &url,
            self.token.as_deref(),
            None,
            Duration::from_millis(1800),
        )
        .ok()?;
        if resp.status != 200 || resp.body_bytes.is_empty() {
            return None;
        }
        let gt = kr_store::GhostTrack::decode_compressed(&resp.body_bytes).ok()?;
        if gt.track_id.eq_ignore_ascii_case(track_id)
            && kr_store::canonical_speed_type(gt.speed_type) == canon
        {
            Some(gt)
        } else {
            None
        }
    }
}

fn worker_loop(
    server_url: String,
    claim_id: String,
    cmd_rx: Receiver<OnlineCmd>,
    evt_tx: Sender<OnlineEvent>,
) {
    let timeout = Duration::from_secs(10);
    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            OnlineCmd::ResumeSession { token } => {
                let url = format!(
                    "{server_url}/api/profile?claim={}",
                    url_encode(&claim_id)
                );
                match http_request("GET", &url, Some(&token), None, timeout) {
                    Ok(resp) if resp.status == 200 => {
                        if let Some(profile) = PlayerProfile::from_json(&resp.body) {
                            let _ = evt_tx.send(OnlineEvent::LoggedIn { token, profile });
                        } else {
                            let _ = evt_tx.send(OnlineEvent::LoginFailed {
                                message: "INVALID PROFILE RESPONSE".into(),
                                clear_token: false,
                            });
                        }
                    }
                    Ok(resp) => {
                        let msg = extract_api_error(&resp.body, resp.status);
                        let _ = evt_tx.send(OnlineEvent::LoginFailed {
                            message: msg,
                            clear_token: resp.status == 401,
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(OnlineEvent::LoginFailed {
                            message: format!("CONNECTION ERROR: {e}"),
                            clear_token: false,
                        });
                    }
                }
            }
            OnlineCmd::Login { username, password } => {
                let url = format!("{server_url}/api/auth/login");
                let body = if password.is_empty() {
                    format!(
                        "{{\"username\":\"{}\",\"claimId\":\"{}\"}}",
                        escape_json(&username),
                        escape_json(&claim_id)
                    )
                } else {
                    format!(
                        "{{\"username\":\"{}\",\"password\":\"{}\",\"claimId\":\"{}\"}}",
                        escape_json(&username),
                        escape_json(&password),
                        escape_json(&claim_id)
                    )
                };
                match http_request("POST", &url, None, Some(&body), timeout) {
                    Ok(resp) if resp.status == 200 => {
                        let tok = json_str(&resp.body, "token");
                        let prof_json = json_object_slice(&resp.body, "profile");
                        match (tok, prof_json.and_then(PlayerProfile::from_json)) {
                            (Some(token), Some(profile)) => {
                                let _ = evt_tx.send(OnlineEvent::LoggedIn { token, profile });
                            }
                            _ => {
                                let _ = evt_tx.send(OnlineEvent::LoginFailed {
                                    message: "INVALID LOGIN RESPONSE".into(),
                                    clear_token: false,
                                });
                            }
                        }
                    }
                    Ok(resp) => {
                        let msg = extract_api_error(&resp.body, resp.status);
                        let _ = evt_tx.send(OnlineEvent::LoginFailed {
                            message: msg,
                            clear_token: false,
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(OnlineEvent::LoginFailed {
                            message: format!("CONNECTION ERROR: {e}"),
                            clear_token: false,
                        });
                    }
                }
            }
            OnlineCmd::Equip {
                token,
                kart_id,
                kart_folder,
                char_name,
            } => {
                let url = format!("{server_url}/api/profile/equip");
                let mut parts = Vec::new();
                if let Some(id) = kart_id {
                    parts.push(format!("\"kartId\":{id}"));
                }
                if let Some(kf) = kart_folder {
                    parts.push(format!("\"kartFolder\":\"{}\"", escape_json(&kf)));
                }
                if let Some(ch) = char_name {
                    parts.push(format!("\"charName\":\"{}\"", escape_json(&ch)));
                }
                if parts.is_empty() {
                    continue;
                }
                let body = format!("{{{}}}", parts.join(","));
                if let Ok(resp) = http_request("POST", &url, Some(&token), Some(&body), timeout) {
                    if resp.status == 200 {
                        if let Some(profile) = PlayerProfile::from_json(&resp.body) {
                            let _ = evt_tx.send(OnlineEvent::ProfileUpdated {
                                profile,
                                notice: None,
                            });
                        }
                    }
                }
            }
            OnlineCmd::Buy {
                token,
                item_kind,
                item_key,
                kart_folder,
            } => {
                let url = format!("{server_url}/api/shop/buy");
                let mut body = format!(
                    "{{\"itemKind\":\"{}\",\"itemKey\":\"{}\"",
                    escape_json(&item_kind),
                    escape_json(&item_key)
                );
                if let Some(kf) = kart_folder {
                    body.push_str(&format!(",\"kartFolder\":\"{}\"", escape_json(&kf)));
                }
                body.push('}');
                match http_request("POST", &url, Some(&token), Some(&body), timeout) {
                    Ok(resp) if resp.status == 200 => {
                        if let Some(profile) = PlayerProfile::from_json(&resp.body) {
                            let _ = evt_tx.send(OnlineEvent::ProfileUpdated {
                                profile,
                                notice: Some("PURCHASED & EQUIPPED".into()),
                            });
                        }
                    }
                    Ok(resp) => {
                        let msg = extract_api_error(&resp.body, resp.status);
                        let _ = evt_tx.send(OnlineEvent::ShopError(msg));
                    }
                    Err(e) => {
                        let _ = evt_tx.send(OnlineEvent::ShopError(format!("SHOP ERROR: {e}")));
                    }
                }
            }
            OnlineCmd::SubmitRun {
                token,
                track_id,
                mode,
                speed_type,
                kart_id,
                kart_folder,
                char_name,
                finish_time_ms,
                lap_splits_ms,
                rank,
                ghost_b64,
            } => {
                let speed_type = kr_store::canonical_speed_type(speed_type);
                let url = format!("{server_url}/api/runs");
                let splits_str: Vec<String> = lap_splits_ms.iter().map(|v| v.to_string()).collect();
                let ghost_field = match ghost_b64 {
                    Some(ref b64) if !b64.is_empty() => format!(",\"ghostB64\":\"{}\"", escape_json(b64)),
                    _ => String::new(),
                };
                let body = format!(
                    "{{\"trackId\":\"{}\",\"mode\":\"{}\",\"speedType\":{},\"kartId\":{},\"kartFolder\":\"{}\",\"charName\":\"{}\",\"finishTimeMs\":{},\"lapSplitsMs\":[{}],\"rank\":{}{ghost_field}}}",
                    escape_json(&track_id),
                    escape_json(&mode),
                    speed_type,
                    kart_id,
                    escape_json(&kart_folder),
                    escape_json(&char_name),
                    finish_time_ms,
                    splits_str.join(","),
                    rank
                );
                if let Ok(resp) = http_request("POST", &url, Some(&token), Some(&body), timeout) {
                    if resp.status == 200 {
                        if let Some(prof_json) = json_object_slice(&resp.body, "profile") {
                            if let Some(profile) = PlayerProfile::from_json(prof_json) {
                                let _ = evt_tx.send(OnlineEvent::ProfileUpdated {
                                    profile,
                                    notice: None,
                                });
                            }
                        }
                    }
                }
            }
            OnlineCmd::FetchLeaderboard {
                token,
                track_id,
                speed_type,
            } => {
                if track_id.eq_ignore_ascii_case("random") || track_id.is_empty() {
                    continue;
                }
                let speed_type = kr_store::canonical_speed_type(speed_type);
                let url = format!(
                    "{server_url}/api/tracks/{}/leaderboard?speed={speed_type}",
                    url_encode(&track_id)
                );
                if let Ok(resp) = http_request("GET", &url, token.as_deref(), None, timeout) {
                    if resp.status == 200 {
                        if let Some(lb) = TrackLeaderboard::from_json(&resp.body) {
                            let _ = evt_tx.send(OnlineEvent::LeaderboardLoaded(lb));
                        }
                    }
                }
            }
            OnlineCmd::Logout { token } => {
                let url = format!("{server_url}/api/auth/logout");
                let _ = http_request("POST", &url, Some(&token), Some("{}"), Duration::from_secs(3));
            }
            OnlineCmd::ConnectWs { token } => {
                let ws_url = match server_url_to_ws_url(&server_url, Some(&token), Some(&claim_id)) {
                    Ok(u) => u,
                    Err(e) => {
                        let _ = evt_tx.send(OnlineEvent::WsFailed(format!("WS URL error: {e}")));
                        continue;
                    }
                };
                // Connect on a separate short-lived thread so slow handshakes never stall HTTP calls.
                let tx2 = evt_tx.clone();
                let _ = thread::Builder::new()
                    .name("kr-ws-dial".into())
                    .spawn(move || match WsConn::connect(&ws_url) {
                        Ok(conn) => {
                            let _ = tx2.send(OnlineEvent::WsConnected(conn));
                        }
                        Err(e) => {
                            let _ = tx2.send(OnlineEvent::WsFailed(format!("{e}")));
                        }
                    });
            }
        }
    }
}

fn extract_api_error(body: &str, status: u16) -> String {
    if let Some(msg) = json_str(body, "error") {
        if !msg.is_empty() {
            return msg;
        }
    }
    format!("HTTP {status}")
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

fn json_str(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let mut chars = rest[colon + 1..].trim_start().chars();
    if chars.next()? != '"' {
        return None;
    }
    let mut out = String::new();
    let mut esc = false;
    for ch in chars {
        if esc {
            match ch {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                other => out.push(other),
            }
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn json_bool(json: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\"");
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let val = rest[colon + 1..].trim_start();
    if val.starts_with("true") {
        Some(true)
    } else if val.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn json_u8(json: &str, key: &str) -> Option<u8> {
    let needle = format!("\"{key}\"");
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let val = rest[colon + 1..].trim_start();
    let digits: String = val.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u8>().ok()
}

/// Extracts a balanced top-level JSON `{ ... }` slice for `"key": { ... }`.
fn json_object_slice<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('{') {
        return None;
    }
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for (byte_idx, ch) in after.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&after[..=byte_idx]);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_object_slice_extracts_nested_profile_cleanly() {
        let sample = r#"{"token":"tok_abc","isNewAccount":false,"profile":{"username":"Dao","lucci":1200,"rp":50}}"#;
        assert_eq!(json_str(sample, "token").as_deref(), Some("tok_abc"));
        let prof = json_object_slice(sample, "profile").unwrap();
        assert!(prof.starts_with('{') && prof.ends_with('}'));
        assert_eq!(json_str(prof, "username").as_deref(), Some("Dao"));
    }

    #[test]
    #[ignore]
    fn live_play_popkart_top_https_and_wss_roundtrip() {
        // 1) Verify HTTPS TLS 1.3 handshake + JSON response against live https://play.popkart.top
        let prof_unauth = http_request(
            "GET",
            &format!("{DEFAULT_SERVER_URL}/api/profile"),
            None,
            None,
            Duration::from_secs(10),
        )
        .expect("HTTPS GET /api/profile");
        assert_eq!(prof_unauth.status, 401, "expected 401 unauthenticated: {}", prof_unauth.body);

        // 2) Verify WSS (TLS WebSocket) handshake + ListRooms roundtrip against wss://play.popkart.top/ws
        let ws_url = server_url_to_ws_url(DEFAULT_SERVER_URL, None, None).expect("ws url");
        let mut conn = WsConn::connect(&ws_url).expect("WSS connect to play.popkart.top");
        conn.send_text(&kr_net::RoomCmd::ListRooms.to_json())
            .expect("send ListRooms over WSS");
        let _ = conn.flush_tx();

        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut got_room_list = false;
        while std::time::Instant::now() < deadline {
            let mut inbox = Vec::new();
            match conn.try_read_messages(&mut inbox) {
                Ok(_) => {
                    for msg in inbox {
                        if let kr_net::ws::WsMessage::Text(txt) = msg {
                            if let Some(kr_net::RoomServerMsg::RoomList { rooms }) =
                                kr_net::RoomServerMsg::from_json(&txt)
                            {
                                eprintln!(
                                    "[live_wss] Connected to {ws_url} -> RoomList ({} active rooms)",
                                    rooms.len()
                                );
                                got_room_list = true;
                                break;
                            }
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => panic!("WSS read failed: {e}"),
            }
            if got_room_list {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = conn.send_close();
        assert!(got_room_list, "expected RoomList reply over live WSS from play.popkart.top");
    }
}
