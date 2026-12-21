//! Authentic KartRider Lobby & Waiting Room UI (`800x600` classic 4:3 BML layout rendered at full
//! Retina clarity with original 2x/4x upscaled art + vector SDF fonts & KartRider chrome).
//!
//! Runs identically inside native macOS Metal (`kartrider`) and WebAssembly/WebGPU (`kr-web`),
//! talking directly to the centralized control/data-plane server over WebSocket/UDP.

use std::cell::{Cell, RefCell};

use kr_game::{GameMode, KartCatalog, KartEntry, RaceConfig, TeamId, TrackCatalog, TrackMeta};
use kr_net::room::{
    RoomListing, RoomPhase as NetRoomPhase, RoomSettings, RoomSnapshot, SPEED_CHANNEL_L1,
    SPEED_CHANNEL_L2, SPEED_CHANNEL_ROOKIE, SPEED_CHANNELS, can_enter_speed_channel,
    canonical_speed_type, clamp_speed_channel_for_license, default_speed_channel_for_license,
    normalize_room_code, normalize_room_name, normalize_room_password,
    required_license_for_speed_channel,
};
use kr_proto::protocol::RiderState;
use kr_render::overlay::UiQuad;
use kr_rho::Vfs;

use crate::hd_hud::{
    draw_hd_text, draw_hd_text_center, draw_hd_text_right, draw_nine_slice, measure_hd_text,
    measure_hd_text_for, measure_ui_font_text,
};
use crate::kart_names::{
    kart_engine_gen, kart_engine_gen_badge_color, kart_engine_gen_label, kart_engine_gen_sort_key,
};
use crate::overlay_builder::UiTextures;
use crate::ui_i18n::{
    char_display_name, char_store_desc, glove_rank_label, kart_display_name,
    kart_display_name_for_id, kart_store_desc,
    is_cjk_lang, license_short_label, normalize_lang, t, t_fmt, theme_tab_label, track_display_label,
};

pub const RANDOM_TRACK_ID: &str = "random";

#[inline]
pub fn is_random_track_id(id: &str) -> bool {
    id.trim().eq_ignore_ascii_case(RANDOM_TRACK_ID)
}

pub const MODES: [GameMode; 4] = [
    GameMode::SpeedIndi,
    GameMode::SpeedTeam,
    GameMode::ItemIndi,
    GameMode::ItemTeam,
];

const THEMES_PER_PAGE: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuScreen {
    Login,
    Lobby,
    Room,
    TimeAttack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomModal {
    None,
    TrackPicker,
    KartPicker,
    CharPicker,
    ChannelPicker,
    JoinCode,
    EditName,
    CreateRoom,
    EditRoom,
    EnterPassword,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShadowMode {
    /// Disable shadow racer.
    Off,
    /// Race against your own Personal Best shadow on this track & speed class.
    Pb,
    /// Race against a specific Top 10 leaderboard entry's recorded ghost (`run_id`).
    Rival {
        run_id: i64,
        rank: u32,
        username: String,
        best_time_ms: u32,
    },
}

impl ShadowMode {
    pub fn api_target(&self) -> Option<String> {
        match self {
            Self::Off => None,
            Self::Pb => Some("pb".to_string()),
            Self::Rival { run_id, .. } => Some(format!("run:{run_id}")),
        }
    }

    pub fn is_rival(&self) -> bool {
        matches!(self, Self::Rival { .. })
    }
}

pub const DEFAULT_DRIFT_KEY: &str = "ShiftLeft";
pub const DEFAULT_ITEM_KEY: &str = "ControlLeft";

/// Which customizable racing action is currently waiting for a keypress in the Settings popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebindTarget {
    Drift,
    Item,
}

/// Resolved racing action for a DOM/winit physical key code under the player's active bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RacingKeyAction {
    Drift(u8),
    Item(u8),
}

/// Accepts valid physical DOM/winit key codes for Drift / N2O bindings, falling back otherwise.
pub fn normalize_bind_key(code: &str, fallback: &str) -> String {
    let trimmed = code.trim();
    let ok = match trimmed {
        "ShiftLeft" | "ShiftRight" | "ControlLeft" | "ControlRight" | "MetaLeft" | "MetaRight"
        | "AltLeft" | "AltRight" | "Space" | "Tab" | "CapsLock" | "Backquote" | "Minus"
        | "Equal" | "BracketLeft" | "BracketRight" | "Backslash" | "Semicolon" | "Quote"
        | "Comma" | "Period" | "Slash" | "Enter" => true,
        s if s.len() == 4 && s.starts_with("Key") => {
            s.as_bytes()[3].is_ascii_uppercase()
        }
        s if s.len() == 6 && s.starts_with("Digit") => {
            s.as_bytes()[5].is_ascii_digit()
        }
        _ => false,
    };
    if ok {
        trimmed.to_string()
    } else {
        fallback.to_string()
    }
}

/// Pure-ASCII display label for a bound key code so every UI font atlas renders crisply.
pub fn key_display_label(code: &str) -> String {
    match code {
        "ShiftLeft" => "L-SHIFT".to_string(),
        "ShiftRight" => "R-SHIFT".to_string(),
        "ControlLeft" => "L-CTRL".to_string(),
        "ControlRight" => "R-CTRL".to_string(),
        "MetaLeft" => "L-CMD".to_string(),
        "MetaRight" => "R-CMD".to_string(),
        "AltLeft" => "L-ALT".to_string(),
        "AltRight" => "R-ALT".to_string(),
        "Space" => "SPACE".to_string(),
        "Tab" => "TAB".to_string(),
        "CapsLock" => "CAPS".to_string(),
        "Backquote" => "`".to_string(),
        "Minus" => "-".to_string(),
        "Equal" => "=".to_string(),
        "BracketLeft" => "[".to_string(),
        "BracketRight" => "]".to_string(),
        "Backslash" => "\\".to_string(),
        "Semicolon" => ";".to_string(),
        "Quote" => "'".to_string(),
        "Comma" => ",".to_string(),
        "Period" => ".".to_string(),
        "Slash" => "/".to_string(),
        "Enter" => "ENTER".to_string(),
        s if s.len() == 4 && s.starts_with("Key") => s[3..].to_string(),
        s if s.len() == 6 && s.starts_with("Digit") => s[5..].to_string(),
        other => other.to_ascii_uppercase(),
    }
}

/// Maps a physical DOM/winit key code to Drift or N2O/Item using the player's active bindings.
/// Preserves dual-Shift / dual-Ctrl on defaults and `Space` as secondary N2O unless bound to Drift.
pub fn match_racing_key(code: &str, drift_key: &str, item_key: &str) -> Option<RacingKeyAction> {
    if code == drift_key {
        return Some(RacingKeyAction::Drift(1));
    }
    if code == item_key {
        return Some(RacingKeyAction::Item(2));
    }
    if drift_key == DEFAULT_DRIFT_KEY && code == "ShiftRight" {
        return Some(RacingKeyAction::Drift(2));
    }
    if item_key == DEFAULT_ITEM_KEY && code == "ControlRight" {
        return Some(RacingKeyAction::Item(4));
    }
    if code == "Space" {
        return Some(RacingKeyAction::Item(1));
    }
    None
}

/// User-configurable graphics & performance settings shared between Web (`kr-web`) and Native Desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphicsSettings {
    /// Resolution / render scale: `"fast"` | `"balanced"` | `"crisp"` | `"native"`.
    pub scale: String,
    /// Frame rate pacing: `"auto"` | `"vsync"` | `"cap120"` | `"cap60"` | `"cap30"` | `"unlocked"`.
    pub fps_mode: String,
    /// Anti-aliasing MSAA: `0` (Auto), `1` (Off / 1x), `4` (4x MSAA).
    pub msaa: u8,
    /// Anisotropic texture filtering: `0` (Auto), `1` (Off / 1x), `4` (4x), `8` (8x).
    pub aniso: u8,
    /// Graphics engine (Web): `"auto"` | `"webgpu"` | `"webgl2"`.
    pub gpu_backend: String,
    /// Render execution thread (Web): `"auto"` | `"worker"` | `"main"`.
    pub worker_mode: String,
    /// Performance & GPU telemetry overlay (`?diag=1` on Web).
    pub diag_overlay: bool,
    /// Primary Drift key code (DOM/winit physical code, default `"ShiftLeft"`).
    pub drift_key: String,
    /// Primary N2O / Item key code (DOM/winit physical code, default `"ControlLeft"`).
    pub item_key: String,
    /// True in browser builds (shows WebGPU/WebGL2, Worker thread, Perf HUD, and Apply & Reload controls).
    pub is_web: bool,
    /// True when a reload/restart-required option (`msaa`, `aniso`, `gpu_backend`, `worker_mode`, `diag_overlay`)
    /// differs from the currently active GPU session.
    pub needs_reload: bool,
    /// Live active hardware readout (e.g. `"WebGPU · 2400x1800 · 4xAA · 8xAF"`).
    pub active_summary: String,
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self {
            scale: "balanced".to_string(),
            fps_mode: "auto".to_string(),
            msaa: 0,
            aniso: 0,
            gpu_backend: "auto".to_string(),
            worker_mode: "auto".to_string(),
            diag_overlay: false,
            drift_key: DEFAULT_DRIFT_KEY.to_string(),
            item_key: DEFAULT_ITEM_KEY.to_string(),
            is_web: false,
            needs_reload: false,
            active_summary: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GraphicsBootSnapshot {
    msaa: u8,
    aniso: u8,
    gpu_backend: String,
    worker_mode: String,
    diag_overlay: bool,
}

impl Default for GraphicsBootSnapshot {
    fn default() -> Self {
        Self {
            msaa: 0,
            aniso: 0,
            gpu_backend: "auto".to_string(),
            worker_mode: "auto".to_string(),
            diag_overlay: false,
        }
    }
}

/// Platform-agnostic action emitted by in-canvas Lobby / Room UI clicks or keystrokes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuAction {
    CreateRoom {
        room_name: Option<String>,
        password: Option<String>,
    },
    JoinRoom {
        room_code: String,
        password: Option<String>,
    },
    LeaveRoom,
    RefreshRooms,
    QuickSolo,
    OpenTimeAttack,
    OpenStoryMode,
    OpenLicenseExam,
    UpdateSettings(RoomSettings),
    UpdateRoomMeta {
        room_name: Option<String>,
        /// `None` keeps existing password; `Some("")` removes password; `Some(pw)` sets password.
        password: Option<String>,
    },
    UpdateMember {
        name: Option<String>,
        kart_id: Option<i16>,
        kart_folder: Option<String>,
        char_name: Option<String>,
        ready: Option<bool>,
        team: Option<u8>,
    },
    BuyKart {
        kart_id: i16,
        kart_folder: String,
    },
    BuyChar {
        char_name: String,
    },
    KickMember(u8),
    StartRace,
    WatchReplay {
        run_id: i64,
        rank: u32,
        username: String,
        best_time_ms: u32,
    },
    ResumeRace,
    RaceRetry,
    RaceReturnToRoom,
    RaceForfeitToLobby,
    SendChat(String),
    RequestDomChatSubmit,
    SignOut,
    ReconnectServer,
    SubmitLogin {
        username: String,
        password: String,
    },
    ContinueOffline,
    SetLang(String),
    SetAudio {
        master_pct: u8,
        bgm_pct: u8,
        sfx_pct: u8,
        audio_enabled: bool,
        bgm_muted: bool,
        sfx_muted: bool,
    },
    SetGraphics(GraphicsSettings),
    ApplyGraphicsReload(GraphicsSettings),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MenuHitAction {
    // Native Login screen actions
    LoginFocusUser,
    LoginFocusPass,
    LoginSetLang(String),
    LoginSubmit,
    LoginOffline,
    // Lobby actions
    CreateRoom,
    OpenJoinCode,
    OpenTimeAttack,
    OpenStoryMode,
    OpenLicenseExam,
    RefreshRooms,
    ReconnectServer,
    SignOut,
    JoinListedRoom(String),
    // Room / Time Attack rail & bottom bar
    StartOrReady,
    StartTimeAttack,
    RefreshLeaderboard,
    SelectShadowRival {
        run_id: i64,
        rank: u32,
        username: String,
        best_time_ms: u32,
    },
    WatchShadowRival {
        run_id: i64,
        rank: u32,
        username: String,
        best_time_ms: u32,
    },
    OpenTrackPicker,
    OpenKartPicker,
    OpenCharPicker,
    OpenChannelPicker,
    OpenEditName,
    OpenEditRoom,
    CycleMode,
    ToggleTeam,
    ToggleAiSlot(u8),
    LeaveToLobby,
    ResumeRace,
    FocusChatInput,
    SendChatButton,
    ToggleAudioPopup,
    ToggleGraphicsPopup,
    ConsumeGraphicsPopup,
    SetGraphicsScale(&'static str),
    SetGraphicsFps(&'static str),
    SetGraphicsMsaa(u8),
    SetGraphicsAniso(u8),
    SetGraphicsBackend(&'static str),
    SetGraphicsWorker(&'static str),
    SetGraphicsDiag(bool),
    StartRebind(RebindTarget),
    SetDriftKeyPreset(&'static str),
    SetItemKeyPreset(&'static str),
    ResetGraphicsDefaults,
    ApplyGraphicsReload,
    ToggleMasterMute,
    ToggleBgmMute,
    ToggleSfxMute,
    AudioSliderTrack(u8),
    KickSlot(u8),
    // Modal actions
    CloseModal,
    ConsumeModal,
    SelectTheme(usize),
    PrevThemePage,
    NextThemePage,
    PickTrack(String),
    SelectKartGen(Option<u8>),
    PickKart(usize),
    BuyKartBtn(usize),
    PickChar(usize),
    PickSpeedChannel(u8),
    PrevPage,
    NextPage,
    ConfirmTextModal,
    RoomModalFocusName,
    RoomModalFocusPassword,
    RoomModalToggleShowPassword,
    RoomModalToggleClearPassword,
    ConfirmCreateRoom,
    ConfirmEditRoom,
    ConfirmEnterPassword,
    // In-race Esc confirmation popup (Solo Retry/To Room OR Multiplayer Resume/Leave Race)
    CloseRacePausePopup,
    RacePauseRetry,
    RacePauseReturnToRoom,
    RacePauseForfeit,
}

#[derive(Debug, Clone)]
struct UiHitBox {
    rect: [f32; 4], // [x, y, w, h] in actual canvas pixels
    action: MenuHitAction,
}

/// Active speech bubble floating above a speaking character in the Waiting Room.
#[derive(Debug, Clone)]
pub struct RoomChatBubble {
    pub id: u64,
    pub slot: u8,
    pub text: String,
    pub elapsed_s: f32,
    pub duration_s: f32,
    /// Original KartRider `character/common/fXX.1s` clip index (`21` = default talking hand wave,
    /// `1..=6` / `49` = classic `emotionPatterns` smile/surprised/cry/angry/love/cheer gestures).
    pub anim_idx: u8,
}

/// Screen-space (`800x600` virtual coords) anchor for a full-Unicode DOM text label on web
/// (Lobby custom room names, Waiting Room header custom room name, EnterPassword room banner).
#[derive(Debug, Clone, PartialEq)]
pub struct RoomUnicodeLabel {
    pub id: String,
    pub style: &'static str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub font_px: f32,
    pub text: String,
}

/// Screen-space (`800x600` virtual coords) state for native IME-capable DOM inputs overlaid on
/// `CreateRoom`, `EditRoom`, and `EnterPassword` modals in browser builds.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomModalDomState {
    pub kind: &'static str,
    pub open_seq: u32,
    pub pass_clear_seq: u32,
    pub name_rect: Option<[f32; 4]>,
    pub pass_rect: [f32; 4],
    pub name_val: String,
    pub pass_val: String,
    pub name_placeholder: String,
    pub pass_placeholder: String,
    pub focus_password: bool,
    pub show_password: bool,
}

const LOBBY_SLOT_W: f32 = 253.0;
const LOBBY_SLOT_H: f32 = 78.0;
const LOBBY_GAP_X: f32 = 10.0;
const LOBBY_GAP_Y: f32 = 10.0;

#[derive(Debug, Clone, Copy)]
struct RoomMetaModalLayout {
    mx: f32,
    my: f32,
    mw: f32,
    mh: f32,
    fx: f32,
    fw: f32,
    name_lbl_y: f32,
    name_box_y: f32,
    pass_lbl_y: f32,
    pass_box_y: f32,
    show_btn_w: f32,
    pass_w: f32,
}

fn room_meta_modal_layout(currently_locked: bool) -> RoomMetaModalLayout {
    let mw = 448.0;
    let mh = if currently_locked { 306.0 } else { 274.0 };
    let mx = (800.0 - mw) * 0.5;
    let my = (600.0 - mh) * 0.5 - 6.0;
    let fx = mx + 32.0;
    let fw = mw - 64.0;
    let name_lbl_y = my + 56.0;
    let name_box_y = name_lbl_y + 19.0;
    let pass_lbl_y = name_box_y + 49.0;
    let pass_box_y = pass_lbl_y + 19.0;
    let show_btn_w = 56.0;
    let pass_w = fw - show_btn_w - 8.0;
    RoomMetaModalLayout {
        mx,
        my,
        mw,
        mh,
        fx,
        fw,
        name_lbl_y,
        name_box_y,
        pass_lbl_y,
        pass_box_y,
        show_btn_w,
        pass_w,
    }
}

#[derive(Debug, Clone, Copy)]
struct EnterPasswordModalLayout {
    mx: f32,
    my: f32,
    mw: f32,
    mh: f32,
    fx: f32,
    show_btn_w: f32,
    pass_w: f32,
    pass_box_y: f32,
}

fn enter_password_modal_layout(has_error: bool) -> EnterPasswordModalLayout {
    let mw = 440.0;
    let mh = if has_error { 236.0 } else { 216.0 };
    let mx = (800.0 - mw) * 0.5;
    let my = (600.0 - mh) * 0.5 - 6.0;
    let fx = mx + 32.0;
    let fw = mw - 64.0;
    let show_btn_w = 56.0;
    let pass_w = fw - show_btn_w - 8.0;
    let pass_box_y = my + 98.0;
    EnterPasswordModalLayout {
        mx,
        my,
        mw,
        mh,
        fx,
        show_btn_w,
        pass_w,
        pass_box_y,
    }
}

struct RoomHeaderLayout {
    has_custom_name: bool,
    has_password: bool,
    can_edit_room: bool,
    raw_code_title: String,
    code_title: String,
    code_fh: f32,
    tag_fh: f32,
    lock_w: f32,
    code_w: f32,
    max_title_w: f32,
    mode_txt: &'static str,
    speed_txt: &'static str,
    edit_txt: &'static str,
    mode_w: f32,
    speed_w: f32,
    edit_w: f32,
    cluster_x: f32,
}

fn trunc_str_ui_font_to_width(height_px: f32, s: &str, max_w: f32) -> String {
    if measure_ui_font_text(height_px, s) <= max_w {
        return s.to_string();
    }
    let dots = "..";
    let dots_w = measure_ui_font_text(height_px, dots);
    let mut out = String::new();
    for ch in s.chars() {
        let mut next = out.clone();
        next.push(ch);
        if measure_ui_font_text(height_px, &next) + dots_w > max_w {
            break;
        }
        out = next;
    }
    out.push_str(dots);
    out
}

fn room_header_layout(menu: &MenuState) -> RoomHeaderLayout {
    let lang = menu.lang.as_str();
    let is_owner = menu.is_room_owner();
    let has_password = menu
        .room_snapshot
        .as_ref()
        .is_some_and(|s| s.has_password);
    let can_edit_room = is_owner && menu.room_snapshot.is_some();
    let has_custom_name = menu
        .room_snapshot
        .as_ref()
        .is_some_and(|s| !s.room_name.trim().is_empty());
    let raw_code_title = if let Some(ref snap) = menu.room_snapshot {
        if !snap.room_name.trim().is_empty() {
            format!("[{}] {}", snap.room_code, snap.room_name.trim())
        } else {
            format!("{} [{}]", t(lang, "menu.room"), snap.room_code)
        }
    } else {
        t(lang, "menu.solo_room").to_string()
    };
    let mode_txt = mode_label(menu.current_mode_str(), lang);
    let speed_txt = speed_label(menu.speed_type, lang);
    let edit_txt = t(lang, "menu.edit_room");
    let code_fh = 13.0;
    let tag_fh = 9.5;
    let mode_w = (measure_ui_font_text(tag_fh, mode_txt) + if is_owner { 26.0 } else { 18.0 })
        .max(if is_owner { 74.0 } else { 66.0 });
    let speed_w = (measure_ui_font_text(tag_fh, speed_txt) + if is_owner { 26.0 } else { 16.0 })
        .max(if is_owner { 64.0 } else { 52.0 });
    let edit_w = if can_edit_room {
        (measure_ui_font_text(tag_fh, edit_txt) + 18.0).max(46.0)
    } else {
        0.0
    };
    let edit_w_total = if can_edit_room { edit_w + 6.0 } else { 0.0 };
    let lock_w = if has_password { 19.0 } else { 0.0 };
    let max_right = 564.0;
    let max_title_w = (max_right - 52.0 - lock_w - 10.0 - mode_w - 6.0 - speed_w - edit_w_total)
        .max(84.0);
    let code_title = trunc_str_ui_font_to_width(code_fh, &raw_code_title, max_title_w);
    let code_w = measure_ui_font_text(code_fh, &code_title);
    let cluster_w = lock_w + code_w + 10.0 + mode_w + 6.0 + speed_w + edit_w_total;
    let cluster_x = (360.0 - cluster_w * 0.5)
        .min(max_right - cluster_w)
        .max(52.0);
    RoomHeaderLayout {
        has_custom_name,
        has_password,
        can_edit_room,
        raw_code_title,
        code_title,
        code_fh,
        tag_fh,
        lock_w,
        code_w,
        max_title_w,
        mode_txt,
        speed_txt,
        edit_txt,
        mode_w,
        speed_w,
        edit_w,
        cluster_x,
    }
}

#[derive(Debug, Clone)]
pub struct MenuState {
    pub open: bool,
    pub screen: MenuScreen,
    pub modal: RoomModal,
    pub cursor: usize,
    pub track_ids: Vec<String>,
    /// Parallel to `track_ids`: `true` when the track's `gameType` is `"item"`, `false` for `"speed"`.
    track_is_item: Vec<bool>,
    pub track_idx: usize,
    /// When `true`, `"random"` (`随机赛道`) is selected; resolved to a fresh mode-appropriate track on start.
    pub random_track_selected: bool,
    last_random_track: RefCell<Option<String>>,
    random_roll_seq: Cell<u64>,
    pub mode_idx: usize,
    pub player_team: TeamId,
    pub speed_type: u8,
    pub ai_count: usize,
    /// Per-slot AI occupancy matching the 7 Waiting Room slots (`idx 0..7`).
    pub ai_slots: [bool; 7],
    /// Synchronized playable karts from `itemTable.xml` + VFS `kart/<folder>/model.1s`.
    pub karts: Vec<KartEntry>,
    pub kart_idx: usize,
    /// Playable character folders (`dao`, `bazzi`, `dizni`, ...).
    pub characters: Vec<String>,
    pub char_idx: usize,
    pub rider_name: String,
    pub lucci: u32,
    pub rp: u32,
    pub chat_input: String,
    pub chat_focused: bool,
    pub chat_caret_s: f32,
    pub chat_bubbles: Vec<RoomChatBubble>,
    next_chat_bubble_id: u64,
    /// When `true` (browser WASM build), Waiting Room chat input and floating speech bubbles are
    /// rendered by a pixel-aligned DOM overlay so OS Chinese IMEs (Doubao, Apple Pinyin, Sogou)
    /// and arbitrary Unicode/CJK/emoji characters work natively.
    pub web_dom_chat: bool,
    pub status_error: Option<String>,
    pub status_notice: Option<String>,
    pub audio_enabled: bool,
    pub audio_popup_open: bool,
    pub graphics_popup_open: bool,
    pub graphics: GraphicsSettings,
    pub rebinding: Option<RebindTarget>,
    boot_graphics: GraphicsBootSnapshot,
    pub master_volume: f32,
    pub bgm_volume: f32,
    pub sfx_volume: f32,
    pub bgm_muted: bool,
    pub sfx_muted: bool,
    dragging_audio_channel: Option<u8>,
    pub race_loaded: bool,
    pub race_pause_open: bool,
    pub race_pause_is_mp: bool,
    /// Global UI language: `true` = Simplified Chinese (default), `false` = English.
    pub lang: String,

    // Control-plane network & stateful account data (populated by native or WASM client)
    pub server_connected: bool,
    pub lobby_rooms: Vec<RoomListing>,
    pub room_snapshot: Option<RoomSnapshot>,
    pub profile: Option<kr_store::PlayerProfile>,
    pub active_leaderboard: Option<kr_store::TrackLeaderboard>,
    pub shadow_mode: ShadowMode,
    /// True when the active/most recent race was launched from Time Attack (`计时赛`).
    pub return_to_time_attack: bool,
    /// Local timezone offset in seconds east of UTC (e.g. `-18000` for EST, `+28800` for CST)
    /// used to display record creation timestamps cleanly in local time.
    pub tz_offset_secs: i32,

    // Modal pagination / filtering / text input
    pub track_theme_idx: usize,
    pub track_theme_page: usize,
    pub track_page: usize,
    pub kart_gen_filter: Option<u8>,
    pub kart_page: usize,
    pub text_buf: String,

    // Create Room / Edit Room / Enter Room Password modal state
    pub room_modal_name: String,
    pub room_modal_password: String,
    pub room_modal_focus_password: bool,
    pub room_modal_show_password: bool,
    pub room_modal_clear_password: bool,
    pub room_modal_error: Option<String>,
    pub pending_join_room_code: Option<String>,
    room_modal_open_seq: u32,
    room_modal_pass_clear_seq: u32,

    // Native desktop Login screen state (`MenuScreen::Login`)
    pub login_username: String,
    pub login_password: String,
    pub login_focus_password: bool,
    pub login_busy: bool,
    pub login_error: Option<String>,
    pub login_server_label: String,

    // Interactive pointer hit-testing cache (refreshed every frame by `build_menu_quads`)
    hit_boxes: RefCell<Vec<UiHitBox>>,
    hover_action: Option<MenuHitAction>,
    hover_pos: Option<(f32, f32)>,
}

impl MenuState {
    pub fn from_catalog(
        catalog: &TrackCatalog,
        kart_catalog: &KartCatalog,
        rider: Option<&RiderState>,
    ) -> Self {
        Self::from_catalog_vfs(catalog, kart_catalog, rider, None)
    }

    pub fn from_catalog_vfs(
        catalog: &TrackCatalog,
        kart_catalog: &KartCatalog,
        rider: Option<&RiderState>,
        vfs: Option<&Vfs>,
    ) -> Self {
        let mut preferred = catalog.picker_track_ids(vfs, cfg!(target_arch = "wasm32"));
        if preferred.is_empty() {
            preferred.push("village_R01".to_string());
        }
        let track_is_item: Vec<bool> = preferred
            .iter()
            .map(|id| {
                catalog
                    .get(id)
                    .is_some_and(|m| m.game_type.eq_ignore_ascii_case("item"))
            })
            .collect();

        let karts = kart_catalog.playable().to_vec();
        let kart_idx = karts
            .iter()
            .position(|k| k.kart_id == 0 || k.folder.eq_ignore_ascii_case("practice0"))
            .unwrap_or(0);

        let char_cat = kr_store::character_catalog();
        let mut characters: Vec<String> = char_cat.core_ids().map(str::to_string).collect();
        if let Some(v) = vfs {
            for ch in &char_cat.characters {
                if !ch.core
                    && ch.preload_face
                    && v.read(&format!("KartRider/character/{}/model.1s", ch.id))
                        .is_ok()
                    && !characters.iter().any(|c| c.eq_ignore_ascii_case(&ch.id))
                {
                    characters.push(ch.id.clone());
                }
            }
        }

        let (rider_name, lucci) = match rider {
            Some(r) => (r.nickname.clone(), r.lucci),
            None => ("Racer".to_string(), 0),
        };

        Self {
            open: false,
            screen: MenuScreen::Room,
            modal: RoomModal::None,
            cursor: 0,
            track_ids: preferred,
            track_is_item,
            track_idx: 0,
            random_track_selected: false,
            last_random_track: RefCell::new(None),
            random_roll_seq: Cell::new(1),
            mode_idx: 0,
            player_team: TeamId::Red,
            speed_type: SPEED_CHANNEL_ROOKIE,
            ai_count: 0,
            ai_slots: [false; 7],
            karts,
            kart_idx,
            characters,
            char_idx: 0,
            rider_name,
            lucci,
            rp: 0,
            chat_input: String::new(),
            chat_focused: false,
            chat_caret_s: 0.0,
            chat_bubbles: Vec::new(),
            next_chat_bubble_id: 1,
            web_dom_chat: false,
            status_error: None,
            status_notice: None,
            audio_enabled: true,
            audio_popup_open: false,
            graphics_popup_open: false,
            graphics: GraphicsSettings::default(),
            rebinding: None,
            boot_graphics: GraphicsBootSnapshot::default(),
            master_volume: 1.0,
            bgm_volume: 0.65,
            sfx_volume: 0.85,
            bgm_muted: false,
            sfx_muted: false,
            dragging_audio_channel: None,
            race_loaded: true,
            race_pause_open: false,
            race_pause_is_mp: false,
            lang: "zh-CN".to_string(),
            server_connected: false,
            lobby_rooms: Vec::new(),
            room_snapshot: None,
            profile: None,
            active_leaderboard: None,
            shadow_mode: ShadowMode::Pb,
            return_to_time_attack: false,
            tz_offset_secs: 0,
            track_theme_idx: 0,
            track_theme_page: 0,
            track_page: 0,
            kart_gen_filter: None,
            kart_page: 0,
            text_buf: String::new(),
            room_modal_name: String::new(),
            room_modal_password: String::new(),
            room_modal_focus_password: false,
            room_modal_show_password: false,
            room_modal_clear_password: false,
            room_modal_error: None,
            pending_join_room_code: None,
            room_modal_open_seq: 0,
            room_modal_pass_clear_seq: 0,
            login_username: String::new(),
            login_password: String::new(),
            login_focus_password: false,
            login_busy: false,
            login_error: None,
            login_server_label: "play.popkart.top".to_string(),
            hit_boxes: RefCell::new(Vec::with_capacity(64)),
            hover_action: None,
            hover_pos: None,
        }
    }

    pub fn select_track_id(&mut self, track_id: &str) {
        if is_random_track_id(track_id) {
            self.random_track_selected = true;
            return;
        }
        if let Some(pos) = self
            .track_ids
            .iter()
            .position(|t| t.eq_ignore_ascii_case(track_id))
        {
            self.random_track_selected = false;
            self.track_idx = pos;
        }
    }

    pub fn apply_profile(&mut self, profile: kr_store::PlayerProfile) {
        let first_profile = self.profile.is_none();
        self.rider_name = profile.username.clone();
        self.lucci = profile.lucci;
        self.rp = profile.rp;
        if !profile.equipped_kart_folder.is_empty() {
            self.select_kart_folder(&profile.equipped_kart_folder);
        } else {
            self.select_kart_id(profile.equipped_kart_id);
        }
        if !profile.equipped_char.is_empty() {
            self.select_char_name(&profile.equipped_char);
        }
        let lic = profile.license_level;
        let unlock_all = profile.unlock_all;
        self.profile = Some(profile);
        if self.room_snapshot.is_none() {
            self.speed_type = if first_profile {
                default_speed_channel_for_license(lic, unlock_all)
            } else {
                clamp_speed_channel_for_license(self.speed_type, lic, unlock_all)
            };
        }
    }

    pub fn local_license_level(&self) -> u8 {
        self.profile.as_ref().map(|p| p.license_level).unwrap_or(0)
    }

    pub fn local_unlock_all(&self) -> bool {
        self.profile.as_ref().map(|p| p.unlock_all).unwrap_or(false)
    }

    pub fn can_enter_speed_channel(&self, speed_type: u8) -> bool {
        can_enter_speed_channel(self.local_license_level(), self.local_unlock_all(), speed_type)
    }

    pub fn default_speed_channel(&self) -> u8 {
        default_speed_channel_for_license(self.local_license_level(), self.local_unlock_all())
    }

    pub fn room_unlicensed_members_for_channel(&self, speed_type: u8) -> Vec<String> {
        let Some(ref snap) = self.room_snapshot else {
            return Vec::new();
        };
        let req = required_license_for_speed_channel(speed_type);
        if req == 0 {
            return Vec::new();
        }
        snap.members
            .iter()
            .filter_map(|m| {
                let allowed = if m.slot == snap.you_slot {
                    self.can_enter_speed_channel(speed_type)
                } else {
                    m.license_level >= req
                };
                (!allowed).then(|| m.name.clone())
            })
            .collect()
    }

    pub fn channel_blocked_reason(&self, speed_type: u8, for_join: bool) -> Option<String> {
        let canon = canonical_speed_type(speed_type);
        let req = required_license_for_speed_channel(canon);
        if req == 0 {
            return None;
        }
        let lang = self.lang.as_str();
        if !self.can_enter_speed_channel(canon) {
            return Some(match (canon, for_join) {
                (SPEED_CHANNEL_L2, true) => t(lang, "menu.l2_license_required_to_join_l2_fast_channe")
                .to_string(),
                (SPEED_CHANNEL_L2, false) => t(lang, "menu.l2_license_required_to_switch_to_l2_fast_c")
                .to_string(),
                (_, true) => t(lang, "menu.l1_license_required_to_join_l1_pro_channel")
                .to_string(),
                (_, false) => t(lang, "menu.l1_license_required_to_switch_to_l1_pro_ch")
                .to_string(),
            });
        }
        if !for_join && !self.room_unlicensed_members_for_channel(canon).is_empty() {
            return Some(if canon == SPEED_CHANNEL_L2 {
                t(lang, "menu.room_member_s_lack_l2_license_for_l2_fast")
                .to_string()
            } else {
                t(lang, "menu.room_member_s_lack_l1_license_for_l1_pro_c")
                .to_string()
            });
        }
        None
    }

    pub fn owns_kart(&self, kart_id: i16) -> bool {
        self.profile
            .as_ref()
            .map(|p| p.owns_kart(kart_id))
            .unwrap_or(true)
    }

    pub fn owns_char(&self, char_name: &str) -> bool {
        self.profile
            .as_ref()
            .map(|p| p.owns_char(char_name))
            .unwrap_or(true)
    }

    /// Ensures a concrete (non-random, non-item) speed track is selected for Time Attack.
    pub fn ensure_speed_track_for_time_attack(&mut self) {
        self.random_track_selected = false;
        if self.track_idx >= self.track_ids.len() || self.is_track_item(self.track_idx) {
            if let Some(pos) = (0..self.track_ids.len()).find(|&i| !self.is_track_item(i)) {
                self.track_idx = pos;
            } else {
                self.track_idx = 0;
            }
        }
    }

    /// Clears any track/level-specific leaderboard rival shadow selection, reverting to own PB.
    pub fn clear_rival_shadow_if_needed(&mut self) {
        if matches!(self.shadow_mode, ShadowMode::Rival { .. }) {
            self.shadow_mode = ShadowMode::Pb;
        }
    }

    /// Initializes the Graphics Settings panel state from the active boot configuration.
    #[allow(clippy::too_many_arguments)]
    pub fn sync_graphics_boot(
        &mut self,
        is_web: bool,
        scale: &str,
        fps_mode: &str,
        msaa: u8,
        aniso: u8,
        gpu_backend: &str,
        worker_mode: &str,
        diag_overlay: bool,
        active_summary: String,
    ) {
        let norm_scale = match scale.trim().to_ascii_lowercase().as_str() {
            "fast" | "720p" | "perf" => "fast",
            "crisp" | "1440p" | "high" => "crisp",
            "native" | "4k" | "retina" | "ultra" => "native",
            _ => "balanced",
        };
        let norm_fps = match fps_mode.trim().to_ascii_lowercase().as_str() {
            "vsync" | "lowlat" | "low-lat" => "vsync",
            "120" | "120hz" | "cap120" => "cap120",
            "60" | "60hz" | "cap60" => "cap60",
            "30" | "30hz" | "cap30" => "cap30",
            "unlocked" | "uncapped" | "max" => "unlocked",
            _ => "auto",
        };
        let norm_msaa = match msaa {
            1 => 1,
            2.. => 4,
            0 => 0,
        };
        let norm_aniso = match aniso {
            1 => 1,
            2..=4 => 4,
            5.. => 8,
            0 => 0,
        };
        let norm_gpu = match gpu_backend.trim().to_ascii_lowercase().as_str() {
            "webgpu" => "webgpu",
            "webgl2" | "webgl" | "gl" => "webgl2",
            _ => "auto",
        };
        let norm_worker = match worker_mode.trim().to_ascii_lowercase().as_str() {
            "worker" | "1" | "on" | "true" => "worker",
            "main" | "0" | "off" | "false" => "main",
            _ => "auto",
        };
        self.graphics = GraphicsSettings {
            scale: norm_scale.to_string(),
            fps_mode: norm_fps.to_string(),
            msaa: norm_msaa,
            aniso: norm_aniso,
            gpu_backend: norm_gpu.to_string(),
            worker_mode: norm_worker.to_string(),
            diag_overlay,
            drift_key: self.graphics.drift_key.clone(),
            item_key: self.graphics.item_key.clone(),
            is_web,
            needs_reload: false,
            active_summary,
        };
        self.boot_graphics = GraphicsBootSnapshot {
            msaa: norm_msaa,
            aniso: norm_aniso,
            gpu_backend: norm_gpu.to_string(),
            worker_mode: norm_worker.to_string(),
            diag_overlay,
        };
    }

    pub fn update_graphics_active_summary(&mut self, summary: String) {
        self.graphics.active_summary = summary;
    }

    /// Initializes customizable racing key bindings from saved platform preferences.
    pub fn sync_controls_boot(&mut self, drift_key: &str, item_key: &str) {
        let mut d = normalize_bind_key(drift_key, DEFAULT_DRIFT_KEY);
        let mut i = normalize_bind_key(item_key, DEFAULT_ITEM_KEY);
        if d == i {
            d = DEFAULT_DRIFT_KEY.to_string();
            i = DEFAULT_ITEM_KEY.to_string();
        }
        self.graphics.drift_key = d;
        self.graphics.item_key = i;
        self.rebinding = None;
    }

    pub fn is_rebinding(&self) -> bool {
        self.rebinding.is_some()
    }

    fn apply_key_binding(&mut self, target: RebindTarget, dom_code: &str) -> Option<MenuAction> {
        let norm = normalize_bind_key(dom_code, "");
        if norm.is_empty() {
            return None;
        }
        match target {
            RebindTarget::Drift => {
                if self.graphics.item_key == norm {
                    self.graphics.item_key = self.graphics.drift_key.clone();
                }
                self.graphics.drift_key = norm;
            }
            RebindTarget::Item => {
                if self.graphics.drift_key == norm {
                    self.graphics.drift_key = self.graphics.item_key.clone();
                }
                self.graphics.item_key = norm;
            }
        }
        self.rebinding = None;
        Some(MenuAction::SetGraphics(self.graphics.clone()))
    }

    /// Captures a keypress while the Settings popup is awaiting a new Drift / N2O binding.
    pub fn handle_key_rebind(&mut self, dom_code: &str) -> Option<MenuAction> {
        let target = self.rebinding?;
        if dom_code == "Escape" {
            self.rebinding = None;
            return None;
        }
        self.apply_key_binding(target, dom_code)
    }

    fn refresh_graphics_needs_reload(&mut self) {
        let g = &self.graphics;
        let b = &self.boot_graphics;
        let mut dirty = g.msaa != b.msaa || g.aniso != b.aniso;
        if g.is_web {
            dirty |= g.gpu_backend != b.gpu_backend
                || g.worker_mode != b.worker_mode
                || g.diag_overlay != b.diag_overlay;
        }
        self.graphics.needs_reload = dirty;
    }

    pub fn current_track_pb_ms(&self) -> Option<u32> {
        let tid = self.current_track_id();
        if is_random_track_id(tid) {
            return None;
        }
        let canon = canonical_speed_type(self.speed_type);
        if let Some(ref lb) = self.active_leaderboard {
            if lb.track_id.eq_ignore_ascii_case(tid)
                && canonical_speed_type(lb.speed_type) == canon
            {
                if let Some(ref pb) = lb.personal_best {
                    return Some(pb.best_time_ms);
                }
            }
        }
        self.profile
            .as_ref()
            .and_then(|p| p.best_for_track(tid, canon))
            .map(|r| r.best_time_ms)
    }

    pub fn select_kart_id(&mut self, kart_id: i16) {
        if let Some(pos) = self.karts.iter().position(|k| k.kart_id == kart_id) {
            self.kart_idx = pos;
        }
    }

    pub fn select_kart_folder(&mut self, folder: &str) {
        if let Some(pos) = self
            .karts
            .iter()
            .position(|k| k.folder.eq_ignore_ascii_case(folder))
        {
            self.kart_idx = pos;
        }
    }

    pub fn select_char_name(&mut self, char_name: &str) {
        if let Some(pos) = self
            .characters
            .iter()
            .position(|c| c.eq_ignore_ascii_case(char_name))
        {
            self.char_idx = pos;
        }
    }

    pub fn current_track_id(&self) -> &str {
        if self.random_track_selected {
            return RANDOM_TRACK_ID;
        }
        self.track_ids
            .get(self.track_idx)
            .map(String::as_str)
            .unwrap_or("village_R01")
    }

    /// Resolves the concrete track ID to race. When `"random"` (`随机赛道`) is selected, picks a
    /// fresh valid track matching the current room mode (`Speed` vs `Item`) without immediate repeat.
    pub fn resolve_race_track_id(&self) -> String {
        if !self.random_track_selected {
            return self.current_track_id().to_string();
        }
        let want_item = self.current_mode().is_item_mode();
        let mut pool: Vec<&str> = self
            .track_ids
            .iter()
            .enumerate()
            .filter(|&(i, _)| self.is_track_item(i) == want_item)
            .map(|(_, id)| id.as_str())
            .collect();
        if pool.is_empty() {
            pool = self.track_ids.iter().map(String::as_str).collect();
        }
        if pool.is_empty() {
            return if want_item {
                "village_I01".to_string()
            } else {
                "village_R01".to_string()
            };
        }
        if pool.len() > 1 {
            if let Some(prev) = self.last_random_track.borrow().as_deref() {
                pool.retain(|id| !id.eq_ignore_ascii_case(prev));
            }
        }
        let seq = self.random_roll_seq.get().wrapping_add(1);
        self.random_roll_seq.set(seq);
        let time_ns = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        // SplitMix64 avalanche for uniform non-patterned selection across every race start.
        let mut z = time_ns
            .wrapping_add(seq.wrapping_mul(0x9E37_79B9_7F4A_7C15))
            .wrapping_add((pool.len() as u64) << 17);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let picked = pool[(z as usize) % pool.len()].to_string();
        *self.last_random_track.borrow_mut() = Some(picked.clone());
        picked
    }

    pub fn current_kart(&self) -> Option<&KartEntry> {
        self.karts.get(self.kart_idx)
    }

    pub fn current_kart_dir(&self) -> &str {
        self.current_kart()
            .map(|k| k.folder.as_str())
            .unwrap_or("practice0")
    }

    pub fn current_kart_id(&self) -> i16 {
        self.current_kart().map(|k| k.kart_id).unwrap_or(0)
    }

    pub fn current_char_name(&self) -> &str {
        self.characters
            .get(self.char_idx)
            .map(String::as_str)
            .unwrap_or("dao")
    }

    pub fn current_mode(&self) -> GameMode {
        if self.screen == MenuScreen::TimeAttack {
            GameMode::TimeAttack
        } else {
            MODES[self.mode_idx % MODES.len()]
        }
    }

    pub fn current_mode_str(&self) -> &'static str {
        match self.current_mode() {
            GameMode::SpeedIndi | GameMode::TimeAttack => "speed",
            GameMode::SpeedTeam => "speedteam",
            GameMode::ItemIndi => "item",
            GameMode::ItemTeam => "itemteam",
        }
    }

    pub fn set_mode_str(&mut self, s: &str) {
        self.mode_idx = match s.trim().to_ascii_lowercase().as_str() {
            "speedteam" | "speed_team" => 1,
            "item" | "itemindi" | "item_indi" => 2,
            "itemteam" | "item_team" => 3,
            _ => 0,
        };
    }

    pub fn is_room_owner(&self) -> bool {
        self.room_snapshot
            .as_ref()
            .map(|s| s.you_slot == s.owner_slot)
            .unwrap_or(true)
    }

    pub fn is_waiting_for_match(&self) -> bool {
        self.room_snapshot
            .as_ref()
            .is_some_and(RoomSnapshot::is_waiting_for_match)
    }

    pub fn local_is_ready(&self) -> bool {
        self.room_snapshot
            .as_ref()
            .and_then(|s| s.members.iter().find(|m| m.slot == s.you_slot))
            .map(|m| m.ready)
            .unwrap_or(true)
    }

    /// Returns `(ready_guests, total_guests)` for non-owner human players in the current room.
    pub fn ready_guest_counts(&self) -> (usize, usize) {
        let Some(ref snap) = self.room_snapshot else {
            return (0, 0);
        };
        let mut ready = 0usize;
        let mut total = 0usize;
        for m in &snap.members {
            if m.slot != snap.owner_slot {
                total += 1;
                if m.ready {
                    ready += 1;
                }
            }
        }
        (ready, total)
    }

    /// True when every non-owner human player in the room has pressed READY (always true solo/offline).
    pub fn all_guests_ready(&self) -> bool {
        let (ready, total) = self.ready_guest_counts();
        ready >= total
    }

    pub fn room_settings(&self) -> RoomSettings {
        RoomSettings {
            track_id: self.current_track_id().to_string(),
            mode: self.current_mode_str().to_string(),
            speed_type: self.speed_type,
            ai_count: self.ai_count,
        }
    }

    /// Returns the 7-slot AI occupancy mask, keeping exact user-clicked slot placements whenever
    /// the total count matches `self.ai_count`, and gracefully reconciling any external change.
    pub fn effective_ai_slots(&self, remote_len: usize) -> [bool; 7] {
        let mut slots = self.ai_slots;
        for s in slots.iter_mut().take(remote_len.min(7)) {
            *s = false;
        }
        let target = self.ai_count.min(7usize.saturating_sub(remote_len));
        let mut cur = slots.iter().skip(remote_len).filter(|&&b| b).count();
        if cur < target {
            for s in slots.iter_mut().skip(remote_len) {
                if !*s {
                    *s = true;
                    cur += 1;
                    if cur >= target {
                        break;
                    }
                }
            }
        } else if cur > target {
            for s in slots.iter_mut().skip(remote_len).rev() {
                if *s {
                    *s = false;
                    cur -= 1;
                    if cur <= target {
                        break;
                    }
                }
            }
        }
        slots
    }

    /// Synchronizes local UI state when a fresh `RoomSnapshot` arrives from the server.
    pub fn apply_room_snapshot(&mut self, snap: RoomSnapshot) {
        self.select_track_id(&snap.settings.track_id);
        self.set_mode_str(&snap.settings.mode);
        self.speed_type = snap.settings.speed_type;
        self.ai_count = snap.settings.ai_count.min(7);
        let remote_len = snap.members.len().saturating_sub(1);
        self.ai_slots = self.effective_ai_slots(remote_len);
        if let Some(me) = snap.members.iter().find(|m| m.slot == snap.you_slot) {
            if !me.name.is_empty() {
                self.rider_name = me.name.clone();
            }
            self.player_team = TeamId::from_u8(me.team);
            self.select_kart_folder(&me.kart_folder);
            self.select_char_name(&me.char_name);
        }
        if let Some(ref notice) = snap.notice {
            self.status_notice = Some(notice.clone());
        }
        self.status_error = None;
        self.pending_join_room_code = None;
        self.room_modal_error = None;
        self.room_modal_password.clear();
        if matches!(
            self.modal,
            RoomModal::CreateRoom | RoomModal::EnterPassword | RoomModal::JoinCode
        ) {
            self.modal = RoomModal::None;
        }
        self.screen = MenuScreen::Room;
        self.room_snapshot = Some(snap);
    }

    /// Handles a server-side room error (`RoomServerMsg::Error`). If a join attempt failed due to
    /// a missing or incorrect room password while on the Lobby screen, opens/retains the
    /// `EnterPassword` modal with a localized inline error instead of leaving the player stranded.
    pub fn apply_room_error(&mut self, msg: String) {
        let low = msg.to_ascii_lowercase();
        let is_pw_req = low.contains("password required");
        let is_pw_wrong = low.contains("incorrect room password")
            || low.contains("wrong password")
            || low.contains("invalid password");
        if (is_pw_req || is_pw_wrong)
            && self.screen == MenuScreen::Lobby
            && self.pending_join_room_code.is_some()
        {
            self.modal = RoomModal::EnterPassword;
            self.room_modal_password.clear();
            self.room_modal_focus_password = true;
            self.room_modal_show_password = false;
            self.room_modal_open_seq = self.room_modal_open_seq.wrapping_add(1);
            self.room_modal_pass_clear_seq = self.room_modal_pass_clear_seq.wrapping_add(1);
            self.room_modal_error = Some(
                t(
                    &self.lang,
                    if is_pw_wrong {
                        "menu.err_wrong_room_password"
                    } else {
                        "menu.err_room_password_required"
                    },
                )
                .into(),
            );
            self.status_error = None;
            return;
        }
        self.status_error = Some(msg);
    }

    pub fn open_create_room_modal(&mut self) {
        self.room_modal_name.clear();
        self.room_modal_password.clear();
        self.room_modal_focus_password = false;
        self.room_modal_show_password = false;
        self.room_modal_clear_password = false;
        self.room_modal_error = None;
        self.audio_popup_open = false;
        self.chat_focused = false;
        self.chat_caret_s = 0.0;
        self.room_modal_open_seq = self.room_modal_open_seq.wrapping_add(1);
        self.modal = RoomModal::CreateRoom;
    }

    pub fn open_edit_room_modal(&mut self) {
        let Some(ref snap) = self.room_snapshot else {
            return;
        };
        if !self.is_room_owner() {
            self.status_error = Some(t(&self.lang, "menu.only_room_owner_can_edit_room").into());
            return;
        }
        self.room_modal_name = snap.room_name.clone();
        self.room_modal_password.clear();
        self.room_modal_focus_password = false;
        self.room_modal_show_password = false;
        self.room_modal_clear_password = false;
        self.room_modal_error = None;
        self.audio_popup_open = false;
        self.chat_focused = false;
        self.chat_caret_s = 0.0;
        self.room_modal_open_seq = self.room_modal_open_seq.wrapping_add(1);
        self.modal = RoomModal::EditRoom;
    }

    pub fn open_enter_password_modal(&mut self, room_code: String) {
        self.pending_join_room_code = Some(room_code);
        self.room_modal_password.clear();
        self.room_modal_focus_password = true;
        self.room_modal_show_password = false;
        self.room_modal_error = None;
        self.audio_popup_open = false;
        self.chat_focused = false;
        self.chat_caret_s = 0.0;
        self.room_modal_open_seq = self.room_modal_open_seq.wrapping_add(1);
        self.modal = RoomModal::EnterPassword;
    }

    /// Synchronizes arbitrary UTF-8 / IME text entered via web DOM modal `<input>` fields directly
    /// into `MenuState`, preserving spaces while typing (final trimming happens on submit).
    pub fn set_room_modal_fields(
        &mut self,
        name: Option<String>,
        password: Option<String>,
        focus_password: Option<bool>,
    ) {
        if matches!(self.modal, RoomModal::CreateRoom | RoomModal::EditRoom) {
            if let Some(n) = name {
                self.room_modal_name = n.chars().filter(|c| !c.is_control()).take(32).collect();
                self.room_modal_error = None;
                self.chat_caret_s = 0.0;
            }
            if let Some(fp) = focus_password {
                self.room_modal_focus_password = fp;
            }
        }
        if matches!(
            self.modal,
            RoomModal::CreateRoom | RoomModal::EditRoom | RoomModal::EnterPassword
        ) {
            if let Some(p) = password {
                let clean: String = p.chars().filter(|c| !c.is_control()).take(24).collect();
                if !clean.is_empty() {
                    self.room_modal_clear_password = false;
                }
                self.room_modal_password = clean;
                self.room_modal_error = None;
                self.chat_caret_s = 0.0;
            }
        }
    }

    /// True whenever an interactive text input field (room name, password, chat, login) is active,
    /// allowing native `winit` windows to toggle OS IME composition (`set_ime_allowed`).
    pub fn is_text_input_focused(&self) -> bool {
        self.open
            && (self.chat_focused
                || (self.screen == MenuScreen::Login && self.modal == RoomModal::None)
                || matches!(
                    self.modal,
                    RoomModal::CreateRoom
                        | RoomModal::EditRoom
                        | RoomModal::EnterPassword
                        | RoomModal::JoinCode
                        | RoomModal::EditName
                ))
    }

    /// Returns exact `800x600` virtual DOM input geometry and metadata when `CreateRoom`,
    /// `EditRoom`, or `EnterPassword` is open so web builds overlay native IME-capable `<input>`s.
    pub fn room_modal_dom_state(&self) -> Option<RoomModalDomState> {
        if !self.open {
            return None;
        }
        let lang = self.lang.as_str();
        match self.modal {
            RoomModal::CreateRoom | RoomModal::EditRoom => {
                let is_edit = self.modal == RoomModal::EditRoom;
                let currently_locked = is_edit
                    && self
                        .room_snapshot
                        .as_ref()
                        .is_some_and(|s| s.has_password);
                let lay = room_meta_modal_layout(currently_locked);
                let pass_ph = if currently_locked && !self.room_modal_clear_password {
                    t(lang, "menu.room_password_keep_hint")
                } else {
                    t(lang, "menu.room_password_public_hint")
                };
                Some(RoomModalDomState {
                    kind: if is_edit { "edit" } else { "create" },
                    open_seq: self.room_modal_open_seq,
                    pass_clear_seq: self.room_modal_pass_clear_seq,
                    name_rect: Some([lay.fx + 2.0, lay.name_box_y + 2.0, lay.fw - 4.0, 31.0]),
                    pass_rect: [lay.fx + 2.0, lay.pass_box_y + 2.0, lay.pass_w - 4.0, 31.0],
                    name_val: self.room_modal_name.clone(),
                    pass_val: self.room_modal_password.clone(),
                    name_placeholder: t(lang, "menu.room_name_placeholder").to_string(),
                    pass_placeholder: pass_ph.to_string(),
                    focus_password: self.room_modal_focus_password,
                    show_password: self.room_modal_show_password,
                })
            }
            RoomModal::EnterPassword => {
                let lay = enter_password_modal_layout(self.room_modal_error.is_some());
                Some(RoomModalDomState {
                    kind: "enter_password",
                    open_seq: self.room_modal_open_seq,
                    pass_clear_seq: self.room_modal_pass_clear_seq,
                    name_rect: None,
                    pass_rect: [lay.fx + 2.0, lay.pass_box_y + 2.0, lay.pass_w - 4.0, 32.0],
                    name_val: String::new(),
                    pass_val: self.room_modal_password.clone(),
                    name_placeholder: String::new(),
                    pass_placeholder: t(lang, "menu.enter_room_password").to_string(),
                    focus_password: true,
                    show_password: self.room_modal_show_password,
                })
            }
            _ => None,
        }
    }

    /// Returns pixel-aligned `800x600` virtual anchors for custom room names that should render
    /// through the browser DOM Unicode text layer (supporting arbitrary Chinese, Japanese, Korean,
    /// emoji, and symbols without static bitmap-atlas limits).
    pub fn active_room_unicode_labels(&self) -> Vec<RoomUnicodeLabel> {
        let mut out = Vec::new();
        if !self.open {
            return out;
        }
        match self.modal {
            RoomModal::None => match self.screen {
                MenuScreen::Lobby => {
                    if self.server_connected || !self.lobby_rooms.is_empty() {
                        for (i, room) in self.lobby_rooms.iter().take(8).enumerate() {
                            let rn = room.room_name.trim();
                            if rn.is_empty() {
                                continue;
                            }
                            let col = i % 2;
                            let row = i / 2;
                            let sx = 25.0 + col as f32 * (LOBBY_SLOT_W + LOBBY_GAP_X);
                            let sy = 132.0 + row as f32 * (LOBBY_SLOT_H + LOBBY_GAP_Y);
                            let header_title_max_w = LOBBY_SLOT_W
                                - 14.0
                                - if room.has_password { 76.0 } else { 56.0 };
                            out.push(RoomUnicodeLabel {
                                id: format!("lobby:{i}:{}", room.room_code),
                                style: "lobby_card",
                                x: sx + 14.0,
                                y: sy + 11.5,
                                w: header_title_max_w,
                                h: 19.0,
                                font_px: 12.2,
                                text: format!("[{}] {}", room.room_code, rn),
                            });
                        }
                    }
                }
                MenuScreen::Room => {
                    let hdr = room_header_layout(self);
                    if hdr.has_custom_name {
                        let code = self
                            .room_snapshot
                            .as_ref()
                            .map(|s| s.room_code.as_str())
                            .unwrap_or("ROOM");
                        out.push(RoomUnicodeLabel {
                            id: format!("room_hdr:{code}"),
                            style: "room_header",
                            x: hdr.cluster_x + hdr.lock_w,
                            y: 16.0,
                            w: (hdr.code_w + 6.0).min(hdr.max_title_w),
                            h: 22.0,
                            font_px: hdr.code_fh,
                            text: hdr.raw_code_title,
                        });
                    }
                }
                MenuScreen::Login | MenuScreen::TimeAttack => {}
            },
            RoomModal::EnterPassword => {
                let target_code = self.pending_join_room_code.as_deref().unwrap_or("");
                if let Some(room) = self
                    .lobby_rooms
                    .iter()
                    .find(|r| r.room_code.eq_ignore_ascii_case(target_code))
                {
                    let rn = room.room_name.trim();
                    if !rn.is_empty() {
                        let lay = enter_password_modal_layout(self.room_modal_error.is_some());
                        out.push(RoomUnicodeLabel {
                            id: format!("pw_banner:{}", room.room_code),
                            style: "modal_banner",
                            x: lay.mx + 24.0,
                            y: lay.my + 51.0,
                            w: lay.mw - 48.0,
                            h: 22.0,
                            font_px: 12.5,
                            text: format!("[{}] {}", room.room_code, rn),
                        });
                    }
                }
            }
            _ => {}
        }
        out
    }

    /// Synchronizes the Lobby directory from a server `RoomList` message.
    pub fn apply_room_list(&mut self, rooms: Vec<RoomListing>) {
        self.server_connected = true;
        self.lobby_rooms = rooms;
    }

    pub fn local_team(&self) -> TeamId {
        if let Some(ref snap) = self.room_snapshot {
            if let Some(me) = snap.members.iter().find(|m| m.slot == snap.you_slot) {
                return TeamId::from_u8(me.team);
            }
        }
        self.player_team
    }

    pub fn is_team_mode(&self) -> bool {
        self.current_mode().is_team_mode()
    }

    pub fn to_race_config(&self) -> RaceConfig {
        let effective_speed = if self.room_snapshot.is_some() {
            canonical_speed_type(self.speed_type)
        } else {
            clamp_speed_channel_for_license(
                self.speed_type,
                self.local_license_level(),
                self.local_unlock_all(),
            )
        };
        let is_time_attack = self.screen == MenuScreen::TimeAttack;
        let resolved_track_id = if is_time_attack && self.random_track_selected {
            self.track_ids
                .iter()
                .enumerate()
                .find(|&(i, _)| !self.is_track_item(i))
                .map(|(_, id)| id.clone())
                .unwrap_or_else(|| "village_R01".to_string())
        } else {
            self.resolve_race_track_id()
        };
        let best_ms = self
            .profile
            .as_ref()
            .and_then(|p| p.best_for_track(&resolved_track_id, effective_speed))
            .map(|r| r.best_time_ms)
            .or_else(|| {
                self.active_leaderboard
                    .as_ref()
                    .filter(|lb| {
                        lb.track_id.eq_ignore_ascii_case(&resolved_track_id)
                            && canonical_speed_type(lb.speed_type) == effective_speed
                    })
                    .and_then(|lb| lb.personal_best.as_ref())
                    .map(|pb| pb.best_time_ms)
            });
        RaceConfig {
            track_id: resolved_track_id,
            mode: self.current_mode(),
            speed_type: effective_speed,
            kart_id: self.current_kart_id(),
            kart_folder: Some(self.current_kart_dir().to_string()),
            kart_override: None,
            ai_count: if is_time_attack { 0 } else { self.ai_count },
            ai_difficulty_pt: 75,
            laps_override: None,
            skip_countdown: false,
            local_slot: 0,
            player_team: self.local_team(),
            player_name: self.rider_name.clone(),
            char_name: self.current_char_name().to_string(),
            remote_racers: Vec::new(),
            db_best_time_ms: best_ms,
            ..Default::default()
        }
    }

    #[inline]
    pub fn is_track_item(&self, idx: usize) -> bool {
        self.track_is_item.get(idx).copied().unwrap_or(false)
    }

    /// Number of selectable tracks matching the current room mode (`Speed`/`TimeAttack` vs `Item`).
    pub fn mode_track_count(&self) -> usize {
        let want_item = self.current_mode().is_item_mode();
        let n = self
            .track_ids
            .iter()
            .enumerate()
            .filter(|&(i, _)| self.is_track_item(i) == want_item)
            .count();
        if n > 0 { n } else { self.track_ids.len() }
    }

    /// Theme filter tabs available for the current room mode (`"ALL"` plus every theme in
    /// `content/catalog/themes.json` that has at least one track matching Speed vs Item mode).
    pub fn active_track_themes(&self) -> Vec<&'static str> {
        let want_item = self.current_mode().is_item_mode();
        let has_mode_tracks = self
            .track_ids
            .iter()
            .enumerate()
            .any(|(i, _)| self.is_track_item(i) == want_item);
        let theme_ids = &kr_store::theme_catalog().theme_ids;
        let first = theme_ids.first().map(String::as_str).unwrap_or("ALL");
        let mut out = vec![first];
        for theme in theme_ids.iter().skip(1) {
            let prefix = format!("{}_", theme.to_ascii_lowercase());
            let any = self.track_ids.iter().enumerate().any(|(i, id)| {
                (!has_mode_tracks || self.is_track_item(i) == want_item)
                    && id.to_ascii_lowercase().starts_with(&prefix)
            });
            if any {
                out.push(theme.as_str());
            }
        }
        out
    }

    /// Ensures the active track matches the current room mode (`Speed` vs `Item`), preferring the
    /// same theme first (e.g. `china_R01` <-> `china_I01`, `village_R01` <-> `village_I01`).
    /// Preserves Random Map (`"random"`) across mode switches so players stay on Random!
    pub fn ensure_track_matches_mode(&mut self) {
        if self.random_track_selected {
            return;
        }
        let want_item = self.current_mode().is_item_mode();
        if self.is_track_item(self.track_idx) == want_item {
            return;
        }
        let cur_prefix = self
            .current_track_id()
            .split('_')
            .next()
            .map(|p| format!("{}_", p.to_ascii_lowercase()));
        if let Some(pref) = cur_prefix {
            if let Some(pos) = self.track_ids.iter().enumerate().position(|(i, id)| {
                self.is_track_item(i) == want_item && id.to_ascii_lowercase().starts_with(&pref)
            }) {
                self.track_idx = pos;
                self.track_theme_idx = 0;
                self.track_theme_page = 0;
                self.track_page = 0;
                return;
            }
        }
        if let Some(pos) = self
            .track_ids
            .iter()
            .enumerate()
            .position(|(i, _)| self.is_track_item(i) == want_item)
        {
            self.track_idx = pos;
            self.track_theme_idx = 0;
            self.track_theme_page = 0;
            self.track_page = 0;
        }
    }

    pub fn filtered_track_ids(&self) -> Vec<&str> {
        let want_item = self.current_mode().is_item_mode();
        let has_mode_tracks = self
            .track_ids
            .iter()
            .enumerate()
            .any(|(i, _)| self.is_track_item(i) == want_item);
        let themes = self.active_track_themes();
        let theme = themes.get(self.track_theme_idx).copied().unwrap_or("ALL");
        if theme == "ALL" {
            let mut out = Vec::with_capacity(self.track_ids.len() + 1);
            out.push(RANDOM_TRACK_ID);
            out.extend(
                self.track_ids
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| !has_mode_tracks || self.is_track_item(i) == want_item)
                    .map(|(_, id)| id.as_str()),
            );
            out
        } else {
            let prefix = format!("{}_", theme.to_ascii_lowercase());
            self.track_ids
                .iter()
                .enumerate()
                .filter(|&(i, id)| {
                    (!has_mode_tracks || self.is_track_item(i) == want_item)
                        && id.to_ascii_lowercase().starts_with(&prefix)
                })
                .map(|(_, id)| id.as_str())
                .collect()
        }
    }

    /// Returns the track IDs currently visible on screen (active room track + any visible TrackPicker page)
    /// so `stage_flow.rs` can ensure their `xt_trackCard.png` preview textures are uploaded on demand.
    pub fn visible_preview_track_ids(&self) -> Vec<String> {
        if self.screen == MenuScreen::Login {
            return Vec::new();
        }
        let mut out = vec![self.current_track_id().to_string()];
        if self.modal == RoomModal::TrackPicker {
            let list = self.filtered_track_ids();
            let total_pages = (list.len().max(1) + 8) / 9;
            let cur_page = self.track_page.min(total_pages - 1);
            let start = cur_page * 9;
            for tid in list.iter().skip(start).take(9) {
                if !out.iter().any(|x| x.eq_ignore_ascii_case(tid)) {
                    out.push((*tid).to_string());
                }
            }
        }
        out
    }

    /// Resolves the canonical engine generation (`1=C1, 2=E2, 3=G3, 4=R4, 5=PRO, 6=SR, 7=Z7, 8+=HT...`)
    /// for `self.karts[idx]`.
    #[inline]
    pub fn kart_gen_of(&self, idx: usize) -> u8 {
        self.karts
            .get(idx)
            .map(|k| kart_engine_gen(k.kart_id, &k.folder, k.grade))
            .unwrap_or(0)
    }

    /// Returns all non-zero engine generations present in `self.karts`, sorted chronologically
    /// (`C1`, `E2`, `G3`, `R4`, `PRO`, `SR`, `Z7`, `HT`, ...).
    pub fn available_kart_gens(&self) -> Vec<u8> {
        let mut gens: Vec<u8> = self
            .karts
            .iter()
            .map(|k| kart_engine_gen(k.kart_id, &k.folder, k.grade))
            .filter(|&g| g > 0)
            .collect();
        gens.sort_unstable();
        gens.dedup();
        gens
    }

    /// Returns `self.karts` indices sorted for the Garage / Kart Picker modal:
    /// 1. Currently equipped kart first (slot 0 on Page 1),
    /// 2. All other owned karts next, sorted by engine generation (`C1 → E2 → G3 → R4 → PRO → SR → Z7+`),
    /// 3. All unowned karts pushed to later pages, sorted by engine generation (`C1 → E2 → G3 → R4 → PRO → SR → Z7+`).
    pub fn sorted_kart_indices(&self) -> Vec<usize> {
        let mut owned_other = Vec::with_capacity(self.karts.len());
        let mut unowned = Vec::with_capacity(self.karts.len());
        let mut out = Vec::with_capacity(self.karts.len());
        if self.kart_idx < self.karts.len() {
            out.push(self.kart_idx);
        }
        for (i, k) in self.karts.iter().enumerate() {
            if i == self.kart_idx {
                continue;
            }
            if self.owns_kart(k.kart_id) {
                owned_other.push(i);
            } else {
                unowned.push(i);
            }
        }
        let sort_key = |i: usize| -> (u8, usize, i16) {
            let k = &self.karts[i];
            let gk = kart_engine_gen_sort_key(self.kart_gen_of(i));
            const ICONIC: &[&str] = &[
                "cotton7",
                "saber7",
                "cotton6",
                "saber6",
                "couple2",
                "couple1",
                "loveme_z7",
                "brutus_z7",
                "storm_z7",
                "cotton11",
                "cotton12",
                "saber9",
                "saber_z7gt",
                "burst10",
                "lovelove10",
                "lovelove1",
            ];
            let pref = ICONIC
                .iter()
                .position(|p| k.folder.eq_ignore_ascii_case(p))
                .unwrap_or(usize::MAX);
            (gk, pref, k.kart_id)
        };
        owned_other.sort_by_key(|&i| sort_key(i));
        unowned.sort_by_key(|&i| sort_key(i));
        out.extend(owned_other);
        out.extend(unowned);
        out
    }

    /// Returns `sorted_kart_indices()` optionally filtered by `self.kart_gen_filter`
    /// (`None` = all generations; `Some(gen)` = strictly that engine generation, still owned-first).
    pub fn filtered_kart_indices(&self) -> Vec<usize> {
        let sorted = self.sorted_kart_indices();
        match self.kart_gen_filter {
            None => sorted,
            Some(target_gen) => sorted
                .into_iter()
                .filter(|&i| self.kart_gen_of(i) == target_gen)
                .collect(),
        }
    }

    /// Returns all owned kart indices in stable chronological engine-generation order
    /// (`C1 → E2 → G3 → R4 → PRO → SR → Z7+`), without re-hoisting `self.kart_idx`,
    /// so sequential Left/Right keyboard cycling walks every owned kart smoothly without bouncing.
    fn owned_kart_indices_by_gen(&self) -> Vec<usize> {
        let mut owned: Vec<usize> = self
            .karts
            .iter()
            .enumerate()
            .filter(|(_, k)| self.owns_kart(k.kart_id))
            .map(|(i, _)| i)
            .collect();
        owned.sort_by_key(|&i| {
            let k = &self.karts[i];
            (kart_engine_gen_sort_key(self.kart_gen_of(i)), k.kart_id)
        });
        owned
    }

    /// Returns `self.characters` indices sorted for `CharPicker`:
    /// equipped character first, then all other owned characters, then unowned characters last.
    pub fn sorted_char_indices(&self) -> Vec<usize> {
        let mut owned_other = Vec::with_capacity(self.characters.len());
        let mut unowned = Vec::with_capacity(self.characters.len());
        let mut out = Vec::with_capacity(self.characters.len());
        if self.char_idx < self.characters.len() {
            out.push(self.char_idx);
        }
        for (i, ch) in self.characters.iter().enumerate() {
            if i == self.char_idx {
                continue;
            }
            if self.owns_char(ch) {
                owned_other.push(i);
            } else {
                unowned.push(i);
            }
        }
        out.extend(owned_other);
        out.extend(unowned);
        out
    }

    /// Returns the kart folders needing standalone 3D previews (`KartPicker` 3x3 page).
    pub fn visible_preview_kart_dirs(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.modal == RoomModal::KartPicker {
            let sorted = self.filtered_kart_indices();
            let total_pages = (sorted.len().max(1) + 8) / 9;
            let cur_page = self.kart_page.min(total_pages - 1);
            let start = cur_page * 9;
            for &idx in sorted.iter().skip(start).take(9) {
                if let Some(k) = self.karts.get(idx) {
                    if !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&k.folder)) {
                        out.push(k.folder.clone());
                    }
                }
            }
        }
        out
    }

    /// Returns `(char_name, kart_folder, straight_front)` combos visible in Waiting Room slots or
    /// `CharPicker` modal (`false` = slight 3/4 showcase angle for Hero/CharPicker, `true` = straight-forward
    /// camera for the 7 room slots).
    pub fn visible_preview_rider_combos_oriented(&self) -> Vec<(String, String, bool)> {
        if self.screen == MenuScreen::Login {
            return Vec::new();
        }
        let mut out: Vec<(String, String, bool)> = Vec::new();
        let mut push_unique = |ch: &str, kf: &str, straight: bool| {
            let c = ch.to_ascii_lowercase();
            let k = kf.to_ascii_lowercase();
            if !c.is_empty()
                && !k.is_empty()
                && !out
                    .iter()
                    .any(|(ec, ek, es)| ec == &c && ek == &k && *es == straight)
            {
                out.push((c, k, straight));
            }
        };
        let my_kart = self.current_kart_dir().to_string();
        let my_char = self.current_char_name().to_string();
        push_unique(&my_char, &my_kart, false);
        let you_slot = self.room_snapshot.as_ref().map(|s| s.you_slot);
        if let Some(ref snap) = self.room_snapshot {
            for m in &snap.members {
                if Some(m.slot) != you_slot {
                    push_unique(&m.char_name, &m.kart_folder, true);
                }
            }
        }
        let ai_chars = ["bazzi", "dizni", "marid", "mos", "ethi", "uni", "kaphae"];
        let remote_len = self
            .room_snapshot
            .as_ref()
            .map(|s| s.members.len().saturating_sub(1))
            .unwrap_or(0);
        let ai_slots = self.effective_ai_slots(remote_len);
        for (idx, has_ai) in ai_slots.into_iter().enumerate() {
            if has_ai && idx >= remote_len {
                let ch = ai_chars[idx % ai_chars.len()];
                let kf = self
                    .karts
                    .get((idx + 1) % self.karts.len().max(1))
                    .map(|k| k.folder.as_str())
                    .unwrap_or("practice0");
                push_unique(ch, kf, true);
            }
        }
        if self.modal == RoomModal::CharPicker {
            for idx in self.sorted_char_indices().into_iter().take(8) {
                if let Some(ch) = self.characters.get(idx) {
                    push_unique(ch, &my_kart, false);
                }
            }
        }
        out
    }

    /// Returns `(char_name, kart_folder)` combos visible in Waiting Room slots or `CharPicker` modal
    /// so each slot renders the genuine 3D character riding that kart.
    pub fn visible_preview_rider_combos(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for (c, k, _) in self.visible_preview_rider_combos_oriented() {
            if !out.iter().any(|(ec, ek)| ec == &c && ek == &k) {
                out.push((c, k));
            }
        }
        out
    }

    pub fn step_row(&mut self, delta_row: isize) {
        let rows = 6isize;
        self.cursor = (self.cursor as isize + delta_row).rem_euclid(rows) as usize;
    }

    pub fn step_value(&mut self, delta: isize) {
        self.status_error = None;
        if self.modal == RoomModal::TrackPicker {
            let total_pages = (self.filtered_track_ids().len().max(1) + 8) / 9;
            self.track_page =
                (self.track_page as isize + delta).rem_euclid(total_pages as isize) as usize;
            return;
        }
        if self.modal == RoomModal::KartPicker {
            let total_pages = (self.filtered_kart_indices().len().max(1) + 8) / 9;
            self.kart_page =
                (self.kart_page as isize + delta).rem_euclid(total_pages as isize) as usize;
            return;
        }
        match self.cursor {
            0 => {
                let want_item = self.current_mode().is_item_mode();
                let indices: Vec<usize> = self
                    .track_ids
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| self.is_track_item(i) == want_item)
                    .map(|(i, _)| i)
                    .collect();
                if !indices.is_empty() {
                    if self.random_track_selected {
                        self.random_track_selected = false;
                        self.track_idx = if delta >= 0 {
                            indices[0]
                        } else {
                            *indices.last().unwrap()
                        };
                    } else {
                        let cur_pos = indices.iter().position(|&i| i == self.track_idx).unwrap_or(0);
                        let next_pos = cur_pos as isize + delta;
                        if next_pos < 0 || next_pos >= indices.len() as isize {
                            self.random_track_selected = true;
                        } else {
                            self.track_idx = indices[next_pos as usize];
                        }
                    }
                } else if !self.track_ids.is_empty() {
                    self.track_idx = (self.track_idx as isize + delta)
                        .rem_euclid(self.track_ids.len() as isize)
                        as usize;
                }
            }
            1 => {
                self.mode_idx =
                    (self.mode_idx as isize + delta).rem_euclid(MODES.len() as isize) as usize;
                self.ensure_track_matches_mode();
            }
            2 => {
                let allowed: Vec<u8> = SPEED_CHANNELS
                    .into_iter()
                    .filter(|&ch| self.channel_blocked_reason(ch, false).is_none())
                    .collect();
                if allowed.len() <= 1 {
                    self.speed_type = allowed.first().copied().unwrap_or(SPEED_CHANNEL_ROOKIE);
                    self.status_error = self.channel_blocked_reason(SPEED_CHANNEL_L2, false);
                } else {
                    let cur = canonical_speed_type(self.speed_type);
                    let pos = allowed.iter().position(|&c| c == cur).unwrap_or(0);
                    let next_pos = (pos as isize + delta).rem_euclid(allowed.len() as isize) as usize;
                    self.speed_type = allowed[next_pos];
                }
            }
            3 => {
                // Keyboard kart cycling switches strictly among owned karts in chronological
                // engine-generation order (`C1 → E2 → G3 → R4 → PRO → SR → Z7+`) so every owned
                // kart is reachable cleanly without mixing unowned shop karts or oscillating.
                let owned_indices = self.owned_kart_indices_by_gen();
                if !owned_indices.is_empty() {
                    let cur_pos = owned_indices
                        .iter()
                        .position(|&i| i == self.kart_idx)
                        .unwrap_or(0);
                    let next_pos =
                        (cur_pos as isize + delta).rem_euclid(owned_indices.len() as isize) as usize;
                    self.kart_idx = owned_indices[next_pos];
                }
            }
            4 => {
                self.ai_count = (self.ai_count as isize + delta).rem_euclid(8) as usize;
                let remote_len = self
                    .room_snapshot
                    .as_ref()
                    .map(|s| s.members.len().saturating_sub(1))
                    .unwrap_or(0);
                self.ai_slots = self.effective_ai_slots(remote_len);
            }
            5 => {
                if !self.characters.is_empty() {
                    self.char_idx = (self.char_idx as isize + delta)
                        .rem_euclid(self.characters.len() as isize)
                        as usize;
                }
            }
            _ => {}
        }
    }

    pub fn local_glove(&self) -> kr_store::GloveRank {
        kr_store::glove_rank_for_rp(self.rp)
    }

    pub fn local_slot_id(&self) -> u8 {
        self.room_snapshot.as_ref().map(|s| s.you_slot).unwrap_or(0)
    }

    /// Returns all original KartRider glove asset stems (`etc/level/{stem}.png`) currently needed
    /// for the top bar and visible Waiting Room player slots.
    pub fn visible_glove_assets(&self) -> Vec<&'static str> {
        let mut out = vec![self.local_glove().glove_asset];
        if let Some(ref snap) = self.room_snapshot {
            for m in &snap.members {
                let asset = kr_store::glove_rank_for_rp(m.rp).glove_asset;
                if !out.contains(&asset) {
                    out.push(asset);
                }
            }
        }
        out
    }

    /// Spawns (or refreshes) a floating speech bubble + character hand-gesture animation on `slot`.
    pub fn push_chat_bubble(&mut self, slot: u8, text: String) {
        let clean: String = text
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect();
        if clean.is_empty() {
            return;
        }
        let anim_idx = classify_chat_anim(&clean);
        let id = self.next_chat_bubble_id;
        self.next_chat_bubble_id = self.next_chat_bubble_id.wrapping_add(1).max(1);
        self.chat_bubbles.retain(|b| b.slot != slot);
        self.chat_bubbles.push(RoomChatBubble {
            id,
            slot,
            text: clean,
            elapsed_s: 0.0,
            duration_s: 4.5,
            anim_idx,
        });
    }

    /// Returns `(bubble_id, slot, anchor_x_800, anchor_y_600, text)` for every active Waiting Room
    /// speech bubble so the web DOM bubble layer anchors to the exact 800x600 rider card positions.
    pub fn active_chat_bubble_anchors(&self) -> Vec<(u64, u8, f32, f32, String)> {
        if self.chat_bubbles.is_empty() {
            return Vec::new();
        }
        let local_slot = self.local_slot_id();
        let remote_slots: Vec<u8> = self
            .room_snapshot
            .as_ref()
            .map(|s| {
                s.members
                    .iter()
                    .filter(|m| m.slot != s.you_slot)
                    .map(|m| m.slot)
                    .collect()
            })
            .unwrap_or_default();
        let other_slots: [(f32, f32); 7] = [
            (270.0, 50.0),
            (397.0, 50.0),
            (524.0, 50.0),
            (651.0, 50.0),
            (397.0, 279.0),
            (524.0, 279.0),
            (651.0, 279.0),
        ];
        let mut out = Vec::with_capacity(self.chat_bubbles.len());
        for b in &self.chat_bubbles {
            if b.slot == local_slot {
                out.push((b.id, b.slot, 94.0 + 172.0 * 0.5, 50.0 + 74.0, b.text.clone()));
            } else if let Some(pos) = remote_slots.iter().position(|&s| s == b.slot) {
                if let Some(&(rx, ry)) = other_slots.get(pos) {
                    out.push((b.id, b.slot, rx + 61.5, ry + 34.0, b.text.clone()));
                }
            }
        }
        out
    }

    /// Advances active Waiting Room speech bubbles and caret blink timer.
    pub fn step_chat_bubbles(&mut self, dt_s: f32) {
        let dt = dt_s.clamp(0.0, 0.1);
        self.chat_caret_s += dt;
        for b in &mut self.chat_bubbles {
            b.elapsed_s += dt;
        }
        self.chat_bubbles.retain(|b| b.elapsed_s < b.duration_s);
    }

    /// Returns `(anim_idx, elapsed_s, duration_s)` when the rider matching `(char_name, straight_front)`
    /// is actively speaking in the Waiting Room, driving the 24-bone skeletal hand gesture!
    pub fn active_chat_anim_for_rider(
        &self,
        char_name: &str,
        straight_front: bool,
    ) -> Option<(u8, f32, f32)> {
        if self.chat_bubbles.is_empty() {
            return None;
        }
        let local_slot = self.local_slot_id();
        if !straight_front {
            if self.current_char_name().eq_ignore_ascii_case(char_name) {
                return self
                    .chat_bubbles
                    .iter()
                    .find(|b| b.slot == local_slot)
                    .map(|b| (b.anim_idx, b.elapsed_s, b.duration_s));
            }
            return None;
        }
        let snap = self.room_snapshot.as_ref()?;
        for m in &snap.members {
            if m.slot != local_slot && m.char_name.eq_ignore_ascii_case(char_name) {
                if let Some(b) = self.chat_bubbles.iter().find(|b| b.slot == m.slot) {
                    return Some((b.anim_idx, b.elapsed_s, b.duration_s));
                }
            }
        }
        None
    }

    /// Submits an arbitrary UTF-8 chat message (from DOM IME input or native buffer), spawns the
    /// local speech bubble + 3D emotion gesture, and emits `MenuAction::SendChat`.
    pub fn send_chat_text(&mut self, raw: &str) -> Option<MenuAction> {
        let clean: String = raw
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect();
        self.chat_input.clear();
        if clean.is_empty() {
            return None;
        }
        let slot = self.local_slot_id();
        self.push_chat_bubble(slot, clean.clone());
        Some(MenuAction::SendChat(clean))
    }

    /// Submits the current chat input buffer (emits `MenuAction::SendChat` and shows local bubble).
    pub fn submit_chat_input(&mut self) -> Option<MenuAction> {
        let raw = std::mem::take(&mut self.chat_input);
        self.send_chat_text(&raw)
    }

    pub fn handle_key_tab(&mut self) -> bool {
        if self.open && self.screen == MenuScreen::Login && self.modal == RoomModal::None {
            self.login_focus_password = !self.login_focus_password;
            self.chat_caret_s = 0.0;
            return true;
        }
        if self.open && matches!(self.modal, RoomModal::CreateRoom | RoomModal::EditRoom) {
            self.room_modal_focus_password = !self.room_modal_focus_password;
            self.chat_caret_s = 0.0;
            return true;
        }
        false
    }

    pub fn handle_key_char(&mut self, ch: char) -> bool {
        if self.open && self.screen == MenuScreen::Login && self.modal == RoomModal::None {
            if self.login_busy || ch.is_control() {
                return false;
            }
            if self.login_focus_password {
                if self.login_password.chars().count() < 64 {
                    self.login_password.push(ch);
                    self.login_error = None;
                    self.chat_caret_s = 0.0;
                    return true;
                }
            } else if self.login_username.chars().count() < 16 {
                self.login_username.push(ch);
                self.login_error = None;
                self.chat_caret_s = 0.0;
                return true;
            }
            return false;
        }
        if matches!(self.modal, RoomModal::CreateRoom | RoomModal::EditRoom) {
            if ch.is_control() {
                return false;
            }
            if self.room_modal_focus_password {
                if self.room_modal_password.chars().count() < 24 {
                    self.room_modal_password.push(ch);
                    self.room_modal_clear_password = false;
                    self.room_modal_error = None;
                    self.chat_caret_s = 0.0;
                    return true;
                }
            } else if self.room_modal_name.chars().count() < 32 {
                self.room_modal_name.push(ch);
                self.room_modal_error = None;
                self.chat_caret_s = 0.0;
                return true;
            }
            return false;
        }
        if self.modal == RoomModal::EnterPassword {
            if ch.is_control() {
                return false;
            }
            if self.room_modal_password.chars().count() < 24 {
                self.room_modal_password.push(ch);
                self.room_modal_error = None;
                self.chat_caret_s = 0.0;
                return true;
            }
            return false;
        }
        if matches!(self.modal, RoomModal::JoinCode | RoomModal::EditName) {
            let is_join_code = self.modal == RoomModal::JoinCode;
            let max_len = if is_join_code { 10 } else { 14 };
            // Rider nicknames accept any Unicode letter/digit (中文/한글/かな/…); room codes
            // stay ASCII-uppercase.
            let ch_ok = if is_join_code {
                ch.is_ascii_alphanumeric()
            } else {
                ch.is_alphanumeric() || ch == '-' || ch == '_' || ch == ' '
            };
            if self.text_buf.chars().count() < max_len && ch_ok {
                let c = if is_join_code { ch.to_ascii_uppercase() } else { ch };
                self.text_buf.push(c);
                return true;
            }
            return false;
        }
        if self.open
            && self.screen == MenuScreen::Room
            && self.modal == RoomModal::None
            && self.chat_focused
            && self.chat_input.chars().count() < 64
            && !ch.is_control()
        {
            self.chat_input.push(ch);
            self.chat_caret_s = 0.0;
            return true;
        }
        false
    }

    pub fn handle_key_backspace(&mut self) -> bool {
        if self.open && self.screen == MenuScreen::Login && self.modal == RoomModal::None {
            if self.login_busy {
                return false;
            }
            if self.login_focus_password {
                self.login_password.pop();
            } else {
                self.login_username.pop();
            }
            self.login_error = None;
            self.chat_caret_s = 0.0;
            return true;
        }
        if matches!(self.modal, RoomModal::CreateRoom | RoomModal::EditRoom) {
            if self.room_modal_focus_password {
                self.room_modal_password.pop();
            } else {
                self.room_modal_name.pop();
            }
            self.room_modal_error = None;
            self.chat_caret_s = 0.0;
            return true;
        }
        if self.modal == RoomModal::EnterPassword {
            self.room_modal_password.pop();
            self.room_modal_error = None;
            self.chat_caret_s = 0.0;
            return true;
        }
        if matches!(self.modal, RoomModal::JoinCode | RoomModal::EditName) {
            self.text_buf.pop();
            return true;
        }
        if self.open
            && self.screen == MenuScreen::Room
            && self.modal == RoomModal::None
            && self.chat_focused
        {
            self.chat_input.pop();
            self.chat_caret_s = 0.0;
            return true;
        }
        false
    }

    pub fn handle_key_escape(&mut self) -> Option<MenuAction> {
        if !self.open {
            if self.race_pause_open {
                self.race_pause_open = false;
                return Some(MenuAction::ResumeRace);
            }
            return None;
        }
        if self.modal != RoomModal::None {
            self.modal = RoomModal::None;
            self.room_modal_error = None;
            self.room_modal_password.clear();
            return None;
        }
        if self.chat_focused {
            self.chat_focused = false;
            return None;
        }
        if self.audio_popup_open {
            self.audio_popup_open = false;
            self.dragging_audio_channel = None;
            return None;
        }
        if self.rebinding.is_some() {
            self.rebinding = None;
            return None;
        }
        if self.graphics_popup_open {
            self.graphics_popup_open = false;
            return None;
        }
        None
    }

    /// True whenever pointer move/click events should route to menu or in-race modal hitboxes.
    pub fn is_pointer_active(&self) -> bool {
        self.open || self.race_pause_open
    }

    pub fn handle_key_enter(&mut self) -> Option<MenuAction> {
        match self.modal {
            RoomModal::JoinCode | RoomModal::EditName => self.dispatch_hit(MenuHitAction::ConfirmTextModal),
            RoomModal::CreateRoom => self.dispatch_hit(MenuHitAction::ConfirmCreateRoom),
            RoomModal::EditRoom => self.dispatch_hit(MenuHitAction::ConfirmEditRoom),
            RoomModal::EnterPassword => self.dispatch_hit(MenuHitAction::ConfirmEnterPassword),
            RoomModal::TrackPicker
            | RoomModal::KartPicker
            | RoomModal::CharPicker
            | RoomModal::ChannelPicker => {
                self.modal = RoomModal::None;
                None
            }
            RoomModal::None => match self.screen {
                MenuScreen::Login => self.dispatch_hit(MenuHitAction::LoginSubmit),
                MenuScreen::Lobby => self.dispatch_hit(MenuHitAction::CreateRoom),
                MenuScreen::TimeAttack => self.dispatch_hit(MenuHitAction::StartTimeAttack),
                MenuScreen::Room => {
                    if self.chat_focused {
                        if self.chat_input.trim().is_empty() {
                            self.chat_focused = false;
                            None
                        } else {
                            self.submit_chat_input()
                        }
                    } else {
                        self.dispatch_hit(MenuHitAction::StartOrReady)
                    }
                }
            },
        }
    }

    pub fn current_audio_action(&self) -> MenuAction {
        MenuAction::SetAudio {
            master_pct: (self.master_volume.clamp(0.0, 1.0) * 100.0).round() as u8,
            bgm_pct: (self.bgm_volume.clamp(0.0, 1.0) * 100.0).round() as u8,
            sfx_pct: (self.sfx_volume.clamp(0.0, 1.0) * 100.0).round() as u8,
            audio_enabled: self.audio_enabled,
            bgm_muted: self.bgm_muted,
            sfx_muted: self.sfx_muted,
        }
    }

    fn apply_audio_slider_px(&mut self, channel: u8, px: f32) -> Option<MenuAction> {
        let ratio = {
            let boxes = self.hit_boxes.borrow();
            let hb = boxes
                .iter()
                .rev()
                .find(|hb| hb.action == MenuHitAction::AudioSliderTrack(channel))?;
            if hb.rect[2] <= 1.0 {
                return None;
            }
            ((px - hb.rect[0]) / hb.rect[2]).clamp(0.0, 1.0)
        };
        match channel {
            0 => {
                self.master_volume = ratio;
                self.audio_enabled = ratio > 0.005;
            }
            1 => {
                self.bgm_volume = ratio;
                if ratio > 0.005 {
                    self.bgm_muted = false;
                }
            }
            _ => {
                self.sfx_volume = ratio;
                if ratio > 0.005 {
                    self.sfx_muted = false;
                }
            }
        }
        Some(self.current_audio_action())
    }

    pub fn handle_mouse_move(&mut self, px: f32, py: f32) {
        self.hover_pos = Some((px, py));
        self.hover_action = self
            .hit_boxes
            .borrow()
            .iter()
            .rev()
            .find(|hb| {
                px >= hb.rect[0]
                    && px <= hb.rect[0] + hb.rect[2]
                    && py >= hb.rect[1]
                    && py <= hb.rect[1] + hb.rect[3]
            })
            .map(|hb| hb.action.clone());
    }

    /// Returns true strictly when the pointer lies inside `rect` and no modal is blocking background hover.
    #[inline]
    fn is_rect_hovered(&self, rect: [f32; 4]) -> bool {
        let Some((px, py)) = self.hover_pos else {
            return false;
        };
        px >= rect[0] && px <= rect[0] + rect[2] && py >= rect[1] && py <= rect[1] + rect[3]
    }

    /// Updates any actively dragged volume slider bar when the pointer moves with LMB pressed.
    pub fn handle_mouse_drag(&mut self, px: f32, _py: f32) -> Option<MenuAction> {
        let ch = self.dragging_audio_channel?;
        self.apply_audio_slider_px(ch, px)
    }

    pub fn handle_mouse_release(&mut self) {
        self.dragging_audio_channel = None;
    }

    pub fn handle_mouse_click(&mut self, px: f32, py: f32) -> Option<MenuAction> {
        self.dragging_audio_channel = None;
        let hit = self
            .hit_boxes
            .borrow()
            .iter()
            .rev()
            .find(|hb| {
                px >= hb.rect[0]
                    && px <= hb.rect[0] + hb.rect[2]
                    && py >= hb.rect[1]
                    && py <= hb.rect[1] + hb.rect[3]
            })
            .map(|hb| hb.action.clone());
        let Some(hit) = hit else {
            self.chat_focused = false;
            // Clicking outside the bottom-right audio or graphics popup dismisses it cleanly.
            if self.modal == RoomModal::None {
                self.audio_popup_open = false;
                self.graphics_popup_open = false;
                self.rebinding = None;
            }
            return None;
        };
        let is_gfx_hit = matches!(
            hit,
            MenuHitAction::ToggleGraphicsPopup
                | MenuHitAction::ConsumeGraphicsPopup
                | MenuHitAction::SetGraphicsScale(_)
                | MenuHitAction::SetGraphicsFps(_)
                | MenuHitAction::SetGraphicsMsaa(_)
                | MenuHitAction::SetGraphicsAniso(_)
                | MenuHitAction::SetGraphicsBackend(_)
                | MenuHitAction::SetGraphicsWorker(_)
                | MenuHitAction::SetGraphicsDiag(_)
                | MenuHitAction::StartRebind(_)
                | MenuHitAction::SetDriftKeyPreset(_)
                | MenuHitAction::SetItemKeyPreset(_)
                | MenuHitAction::ResetGraphicsDefaults
                | MenuHitAction::ApplyGraphicsReload
        );
        if self.graphics_popup_open && !is_gfx_hit {
            self.graphics_popup_open = false;
            self.rebinding = None;
        }
        let is_audio_hit = matches!(
            hit,
            MenuHitAction::ToggleAudioPopup
                | MenuHitAction::ToggleMasterMute
                | MenuHitAction::ToggleBgmMute
                | MenuHitAction::ToggleSfxMute
                | MenuHitAction::AudioSliderTrack(_)
        );
        if self.audio_popup_open && !is_audio_hit {
            self.audio_popup_open = false;
        }
        if !matches!(
            hit,
            MenuHitAction::FocusChatInput | MenuHitAction::SendChatButton
        ) {
            self.chat_focused = false;
        }
        if let MenuHitAction::AudioSliderTrack(ch) = hit {
            self.dragging_audio_channel = Some(ch);
            return self.apply_audio_slider_px(ch, px);
        }
        self.dispatch_hit(hit)
    }

    fn dispatch_hit(&mut self, hit: MenuHitAction) -> Option<MenuAction> {
        self.status_error = None;
        match hit {
            MenuHitAction::LoginFocusUser => {
                self.login_focus_password = false;
                self.chat_caret_s = 0.0;
                None
            }
            MenuHitAction::LoginFocusPass => {
                self.login_focus_password = true;
                self.chat_caret_s = 0.0;
                None
            }
            MenuHitAction::LoginSetLang(lang) => {
                let canon = normalize_lang(&lang).to_string();
                self.lang = canon.clone();
                Some(MenuAction::SetLang(canon))
            }
            MenuHitAction::LoginSubmit => {
                if self.login_busy {
                    return None;
                }
                let username = self.login_username.trim().to_string();
                if username.is_empty() {
                    self.login_focus_password = false;
                    self.login_error = Some(
                        t(&self.lang, "menu.please_enter_a_driver_name").into(),
                    );
                    return None;
                }
                self.login_busy = true;
                self.login_error = None;
                Some(MenuAction::SubmitLogin {
                    username,
                    password: self.login_password.clone(),
                })
            }
            MenuHitAction::LoginOffline => {
                if self.login_busy {
                    return None;
                }
                self.login_error = None;
                self.screen = MenuScreen::Lobby;
                Some(MenuAction::ContinueOffline)
            }
            MenuHitAction::CreateRoom => {
                if self.server_connected {
                    self.open_create_room_modal();
                    None
                } else {
                    self.modal = RoomModal::None;
                    self.screen = MenuScreen::Room;
                    Some(MenuAction::QuickSolo)
                }
            }
            MenuHitAction::OpenJoinCode => {
                self.text_buf.clear();
                self.modal = RoomModal::JoinCode;
                None
            }
            MenuHitAction::OpenTimeAttack => {
                self.modal = RoomModal::None;
                self.room_snapshot = None;
                self.chat_focused = false;
                self.chat_bubbles.clear();
                self.status_error = None;
                self.speed_type = clamp_speed_channel_for_license(
                    self.speed_type,
                    self.local_license_level(),
                    self.local_unlock_all(),
                );
                self.ensure_speed_track_for_time_attack();
                self.shadow_mode = ShadowMode::Pb;
                self.screen = MenuScreen::TimeAttack;
                Some(MenuAction::OpenTimeAttack)
            }
            MenuHitAction::OpenStoryMode => {
                self.modal = RoomModal::None;
                Some(MenuAction::OpenStoryMode)
            }
            MenuHitAction::OpenLicenseExam => {
                self.modal = RoomModal::None;
                Some(MenuAction::OpenLicenseExam)
            }
            MenuHitAction::RefreshRooms => Some(MenuAction::RefreshRooms),
            MenuHitAction::ReconnectServer => {
                self.status_error = None;
                self.status_notice = Some(t(&self.lang, "menu.reconnecting_to_server").into());
                Some(MenuAction::ReconnectServer)
            }
            MenuHitAction::SignOut => {
                self.modal = RoomModal::None;
                self.audio_popup_open = false;
                self.chat_focused = false;
                Some(MenuAction::SignOut)
            }
            MenuHitAction::JoinListedRoom(code) => {
                let mut requires_password = false;
                if let Some(room) = self
                    .lobby_rooms
                    .iter()
                    .find(|r| r.room_code.eq_ignore_ascii_case(&code))
                {
                    if let Some(reason) = self.channel_blocked_reason(room.speed_type, true) {
                        self.status_error = Some(reason);
                        return None;
                    }
                    if room.player_count >= room.max_players {
                        let cur_s = room.player_count.to_string();
                        let max_s = room.max_players.to_string();
                        self.status_error = Some(t_fmt(
                            &self.lang,
                            "menu.fmt.room_full",
                            &[("code", &room.room_code), ("cur", &cur_s), ("max", &max_s)],
                        ));
                        return None;
                    }
                    requires_password = room.has_password;
                }
                if requires_password {
                    self.open_enter_password_modal(code);
                    return None;
                }
                self.pending_join_room_code = Some(code.clone());
                self.modal = RoomModal::None;
                Some(MenuAction::JoinRoom {
                    room_code: code,
                    password: None,
                })
            }
            MenuHitAction::StartOrReady => {
                if self.is_room_owner() {
                    if self
                        .room_snapshot
                        .as_ref()
                        .is_some_and(|s| s.phase != NetRoomPhase::Lobby)
                    {
                        self.status_error = Some(
                            t(&self.lang, "menu.match_already_in_progress").into(),
                        );
                        return None;
                    }
                    let (ready, total) = self.ready_guest_counts();
                    if ready < total {
                        let r_s = ready.to_string();
                        let t_s = total.to_string();
                        self.status_error = Some(t_fmt(
                            &self.lang,
                            "menu.fmt.wait_ready",
                            &[("ready", &r_s), ("total", &t_s)],
                        ));
                        None
                    } else {
                        self.return_to_time_attack = false;
                        Some(MenuAction::StartRace)
                    }
                } else {
                    let next_ready = !self.local_is_ready();
                    Some(MenuAction::UpdateMember {
                        name: None,
                        kart_id: None,
                        kart_folder: None,
                        char_name: None,
                        ready: Some(next_ready),
                        team: None,
                    })
                }
            }
            MenuHitAction::StartTimeAttack => {
                self.modal = RoomModal::None;
                self.audio_popup_open = false;
                self.graphics_popup_open = false;
                self.status_error = None;
                self.ensure_speed_track_for_time_attack();
                self.speed_type = clamp_speed_channel_for_license(
                    self.speed_type,
                    self.local_license_level(),
                    self.local_unlock_all(),
                );
                self.return_to_time_attack = true;
                Some(MenuAction::StartRace)
            }
            MenuHitAction::RefreshLeaderboard => {
                self.status_error = None;
                Some(MenuAction::UpdateSettings(self.room_settings()))
            }
            MenuHitAction::SelectShadowRival {
                run_id,
                rank,
                username,
                best_time_ms,
            } => {
                if matches!(self.shadow_mode, ShadowMode::Rival { run_id: cur, .. } if cur == run_id) {
                    self.shadow_mode = ShadowMode::Pb;
                } else {
                    self.shadow_mode = ShadowMode::Rival {
                        run_id,
                        rank,
                        username,
                        best_time_ms,
                    };
                }
                None
            }
            MenuHitAction::WatchShadowRival {
                run_id,
                rank,
                username,
                best_time_ms,
            } => {
                self.modal = RoomModal::None;
                self.audio_popup_open = false;
                self.graphics_popup_open = false;
                self.status_error = None;
                self.ensure_speed_track_for_time_attack();
                self.return_to_time_attack = true;
                Some(MenuAction::WatchReplay {
                    run_id,
                    rank,
                    username,
                    best_time_ms,
                })
            }
            MenuHitAction::OpenTrackPicker => {
                if !self.is_room_owner() {
                    self.status_error = Some(
                        t(&self.lang, "menu.only_room_owner_can_change_track").into(),
                    );
                    return None;
                }
                if self.screen != MenuScreen::TimeAttack {
                    self.screen = MenuScreen::Room;
                }
                let themes_len = self.active_track_themes().len().max(1);
                if self.track_theme_idx >= themes_len {
                    self.track_theme_idx = 0;
                    self.track_theme_page = 0;
                }
                self.track_page = 0;
                self.audio_popup_open = false;
                self.modal = RoomModal::TrackPicker;
                None
            }
            MenuHitAction::OpenKartPicker => {
                self.kart_gen_filter = None;
                let sorted = self.filtered_kart_indices();
                let pos = sorted.iter().position(|&i| i == self.kart_idx).unwrap_or(0);
                self.kart_page = pos / 9;
                self.status_error = None;
                self.status_notice = None;
                self.audio_popup_open = false;
                self.modal = RoomModal::KartPicker;
                None
            }
            MenuHitAction::OpenCharPicker => {
                self.audio_popup_open = false;
                self.modal = RoomModal::CharPicker;
                None
            }
            MenuHitAction::OpenChannelPicker => {
                if !self.is_room_owner() {
                    self.status_error = Some(
                        t(&self.lang, "menu.only_room_owner_can_change_channel")
                        .into(),
                    );
                    return None;
                }
                self.audio_popup_open = false;
                self.modal = RoomModal::ChannelPicker;
                None
            }
            MenuHitAction::OpenEditName => {
                self.text_buf = self.rider_name.clone();
                self.audio_popup_open = false;
                self.modal = RoomModal::EditName;
                None
            }
            MenuHitAction::OpenEditRoom => {
                self.open_edit_room_modal();
                None
            }
            MenuHitAction::CycleMode => {
                if !self.is_room_owner() {
                    return None;
                }
                self.mode_idx = (self.mode_idx + 1) % MODES.len();
                self.ensure_track_matches_mode();
                // Entering SpeedTeam / ItemIndi / ItemTeam in a solo room with 0 bots auto-fills
                // 3 AI rivals so you immediately have opponents to battle with items or as teams!
                let remote_len = self
                    .room_snapshot
                    .as_ref()
                    .map(|s| s.members.len().saturating_sub(1))
                    .unwrap_or(0);
                if (self.current_mode().is_team_mode() || self.current_mode().is_item_mode())
                    && remote_len == 0
                    && self.ai_count == 0
                {
                    self.ai_slots = [true, true, true, false, false, false, false];
                    self.ai_count = 3;
                }
                let settings = self.room_settings();
                if let Some(ref mut snap) = self.room_snapshot {
                    snap.settings = settings.clone();
                }
                Some(MenuAction::UpdateSettings(settings))
            }
            MenuHitAction::ToggleTeam => {
                let next_team = self.local_team().other();
                self.player_team = next_team;
                Some(MenuAction::UpdateMember {
                    name: None,
                    kart_id: None,
                    kart_folder: None,
                    char_name: None,
                    ready: None,
                    team: Some(next_team.as_u8()),
                })
            }
            MenuHitAction::ToggleAiSlot(slot_idx) => {
                if !self.is_room_owner() {
                    return None;
                }
                let remote_len = self
                    .room_snapshot
                    .as_ref()
                    .map(|s| s.members.len().saturating_sub(1))
                    .unwrap_or(0);
                let idx = slot_idx as usize;
                if idx < remote_len || idx >= 7 {
                    return None;
                }
                let mut slots = self.effective_ai_slots(remote_len);
                slots[idx] = !slots[idx];
                self.ai_slots = slots;
                self.ai_count = slots.iter().skip(remote_len).filter(|&&b| b).count();
                let settings = self.room_settings();
                if let Some(ref mut snap) = self.room_snapshot {
                    snap.settings = settings.clone();
                }
                Some(MenuAction::UpdateSettings(settings))
            }
            MenuHitAction::LeaveToLobby => {
                self.modal = RoomModal::None;
                self.screen = MenuScreen::Lobby;
                self.room_snapshot = None;
                self.chat_bubbles.clear();
                self.chat_focused = false;
                Some(MenuAction::LeaveRoom)
            }
            MenuHitAction::ResumeRace => {
                self.modal = RoomModal::None;
                self.open = false;
                Some(MenuAction::ResumeRace)
            }
            MenuHitAction::FocusChatInput => {
                self.chat_focused = true;
                self.chat_caret_s = 0.0;
                None
            }
            MenuHitAction::SendChatButton => {
                if self.web_dom_chat {
                    return Some(MenuAction::RequestDomChatSubmit);
                }
                self.chat_focused = true;
                self.chat_caret_s = 0.0;
                self.submit_chat_input()
            }
            MenuHitAction::ToggleAudioPopup => {
                self.audio_popup_open = !self.audio_popup_open;
                if self.audio_popup_open {
                    self.graphics_popup_open = false;
                }
                None
            }
            MenuHitAction::ToggleGraphicsPopup => {
                self.graphics_popup_open = !self.graphics_popup_open;
                if self.graphics_popup_open {
                    self.audio_popup_open = false;
                } else {
                    self.rebinding = None;
                }
                None
            }
            MenuHitAction::ConsumeGraphicsPopup => None,
            MenuHitAction::SetGraphicsScale(s) => {
                self.graphics.scale = s.to_string();
                self.refresh_graphics_needs_reload();
                Some(MenuAction::SetGraphics(self.graphics.clone()))
            }
            MenuHitAction::SetGraphicsFps(f) => {
                self.graphics.fps_mode = f.to_string();
                self.refresh_graphics_needs_reload();
                Some(MenuAction::SetGraphics(self.graphics.clone()))
            }
            MenuHitAction::SetGraphicsMsaa(m) => {
                self.graphics.msaa = m;
                self.refresh_graphics_needs_reload();
                Some(MenuAction::SetGraphics(self.graphics.clone()))
            }
            MenuHitAction::SetGraphicsAniso(a) => {
                self.graphics.aniso = a;
                self.refresh_graphics_needs_reload();
                Some(MenuAction::SetGraphics(self.graphics.clone()))
            }
            MenuHitAction::SetGraphicsBackend(b) => {
                self.graphics.gpu_backend = b.to_string();
                self.refresh_graphics_needs_reload();
                Some(MenuAction::SetGraphics(self.graphics.clone()))
            }
            MenuHitAction::SetGraphicsWorker(w) => {
                self.graphics.worker_mode = w.to_string();
                self.refresh_graphics_needs_reload();
                Some(MenuAction::SetGraphics(self.graphics.clone()))
            }
            MenuHitAction::SetGraphicsDiag(on) => {
                self.graphics.diag_overlay = on;
                self.refresh_graphics_needs_reload();
                Some(MenuAction::SetGraphics(self.graphics.clone()))
            }
            MenuHitAction::StartRebind(target) => {
                self.rebinding = if self.rebinding == Some(target) {
                    None
                } else {
                    Some(target)
                };
                None
            }
            MenuHitAction::SetDriftKeyPreset(code) => {
                self.apply_key_binding(RebindTarget::Drift, code)
            }
            MenuHitAction::SetItemKeyPreset(code) => {
                self.apply_key_binding(RebindTarget::Item, code)
            }
            MenuHitAction::ResetGraphicsDefaults => {
                self.graphics.scale = "balanced".to_string();
                self.graphics.fps_mode = "auto".to_string();
                self.graphics.msaa = 0;
                self.graphics.aniso = 0;
                self.graphics.gpu_backend = "auto".to_string();
                self.graphics.worker_mode = "auto".to_string();
                self.graphics.diag_overlay = false;
                self.graphics.drift_key = DEFAULT_DRIFT_KEY.to_string();
                self.graphics.item_key = DEFAULT_ITEM_KEY.to_string();
                self.rebinding = None;
                self.refresh_graphics_needs_reload();
                Some(MenuAction::SetGraphics(self.graphics.clone()))
            }
            MenuHitAction::ApplyGraphicsReload => {
                Some(MenuAction::ApplyGraphicsReload(self.graphics.clone()))
            }
            MenuHitAction::ToggleMasterMute => {
                self.audio_enabled = !self.audio_enabled;
                if self.audio_enabled && self.master_volume <= 0.01 {
                    self.master_volume = 0.85;
                }
                Some(self.current_audio_action())
            }
            MenuHitAction::ToggleBgmMute => {
                self.bgm_muted = !self.bgm_muted;
                Some(self.current_audio_action())
            }
            MenuHitAction::ToggleSfxMute => {
                self.sfx_muted = !self.sfx_muted;
                Some(self.current_audio_action())
            }
            MenuHitAction::AudioSliderTrack(ch) => self.apply_audio_slider_px(ch, 0.0),
            MenuHitAction::KickSlot(slot) => Some(MenuAction::KickMember(slot)),
            MenuHitAction::CloseModal => {
                self.modal = RoomModal::None;
                self.room_modal_error = None;
                self.room_modal_password.clear();
                None
            }
            MenuHitAction::ConsumeModal => None,
            MenuHitAction::SelectTheme(idx) => {
                let themes_len = self.active_track_themes().len().max(1);
                self.track_theme_idx = idx % themes_len;
                self.track_page = 0;
                None
            }
            MenuHitAction::PrevThemePage => {
                let themes_len = self.active_track_themes().len();
                let theme_pages = ((themes_len.saturating_sub(1) + THEMES_PER_PAGE - 1) / THEMES_PER_PAGE).max(1);
                self.track_theme_page = (self.track_theme_page + theme_pages - 1) % theme_pages;
                None
            }
            MenuHitAction::NextThemePage => {
                let themes_len = self.active_track_themes().len();
                let theme_pages = ((themes_len.saturating_sub(1) + THEMES_PER_PAGE - 1) / THEMES_PER_PAGE).max(1);
                self.track_theme_page = (self.track_theme_page + 1) % theme_pages;
                None
            }
            MenuHitAction::PickTrack(tid) => {
                if self.screen == MenuScreen::TimeAttack && is_random_track_id(&tid) {
                    return None;
                }
                let prev_tid = self.current_track_id().to_string();
                self.select_track_id(&tid);
                if !prev_tid.eq_ignore_ascii_case(self.current_track_id()) {
                    self.clear_rival_shadow_if_needed();
                    if self
                        .active_leaderboard
                        .as_ref()
                        .is_some_and(|lb| !lb.track_id.eq_ignore_ascii_case(self.current_track_id()))
                    {
                        self.active_leaderboard = None;
                    }
                }
                self.modal = RoomModal::None;
                let settings = self.room_settings();
                if let Some(ref mut snap) = self.room_snapshot {
                    snap.settings = settings.clone();
                }
                Some(MenuAction::UpdateSettings(settings))
            }
            MenuHitAction::SelectKartGen(gen_opt) => {
                self.kart_gen_filter = gen_opt;
                self.kart_page = 0;
                self.status_error = None;
                None
            }
            MenuHitAction::PickKart(idx) => {
                if let Some(k) = self.karts.get(idx).cloned() {
                    if !self.owns_kart(k.kart_id) {
                        self.status_error = Some(
                            t(&self.lang, "menu.not_owned_click_buy_to_unlock")
                            .into(),
                        );
                        return None;
                    }
                    self.kart_idx = idx;
                }
                self.modal = RoomModal::None;
                Some(MenuAction::UpdateMember {
                    name: None,
                    kart_id: Some(self.current_kart_id()),
                    kart_folder: Some(self.current_kart_dir().to_string()),
                    char_name: None,
                    ready: None,
                    team: None,
                })
            }
            MenuHitAction::BuyKartBtn(idx) => {
                if let Some(k) = self.karts.get(idx).cloned() {
                    if !self.owns_kart(k.kart_id) {
                        self.status_error = None;
                        return Some(MenuAction::BuyKart {
                            kart_id: k.kart_id,
                            kart_folder: k.folder,
                        });
                    }
                    // Already owned (e.g. just purchased): equip immediately
                    self.kart_idx = idx;
                    self.modal = RoomModal::None;
                    return Some(MenuAction::UpdateMember {
                        name: None,
                        kart_id: Some(self.current_kart_id()),
                        kart_folder: Some(self.current_kart_dir().to_string()),
                        char_name: None,
                        ready: None,
                        team: None,
                    });
                }
                None
            }
            MenuHitAction::PickChar(idx) => {
                if let Some(ch) = self.characters.get(idx).cloned() {
                    if !self.owns_char(&ch) {
                        return Some(MenuAction::BuyChar { char_name: ch });
                    }
                    self.char_idx = idx;
                }
                self.modal = RoomModal::None;
                Some(MenuAction::UpdateMember {
                    name: None,
                    kart_id: None,
                    kart_folder: None,
                    char_name: Some(self.current_char_name().to_string()),
                    ready: None,
                    team: None,
                })
            }
            MenuHitAction::PickSpeedChannel(speed_type) => {
                if !self.is_room_owner() {
                    self.status_error = Some(
                        t(&self.lang, "menu.only_room_owner_can_change_channel")
                        .into(),
                    );
                    return None;
                }
                let canon = canonical_speed_type(speed_type);
                if let Some(reason) = self.channel_blocked_reason(canon, false) {
                    self.status_error = Some(reason);
                    return None;
                }
                let prev_speed = canonical_speed_type(self.speed_type);
                self.speed_type = canon;
                if prev_speed != canon {
                    self.clear_rival_shadow_if_needed();
                }
                if self
                    .active_leaderboard
                    .as_ref()
                    .is_some_and(|lb| canonical_speed_type(lb.speed_type) != canon)
                {
                    self.active_leaderboard = None;
                }
                self.status_error = None;
                self.modal = RoomModal::None;
                let settings = self.room_settings();
                if let Some(ref mut snap) = self.room_snapshot {
                    snap.settings = settings.clone();
                }
                Some(MenuAction::UpdateSettings(settings))
            }
            MenuHitAction::PrevPage => {
                match self.modal {
                    RoomModal::TrackPicker => {
                        let pages = (self.filtered_track_ids().len().max(1) + 8) / 9;
                        self.track_page = (self.track_page + pages - 1) % pages;
                    }
                    RoomModal::KartPicker => {
                        let pages = (self.filtered_kart_indices().len().max(1) + 8) / 9;
                        self.kart_page = (self.kart_page + pages - 1) % pages;
                    }
                    _ => {}
                }
                None
            }
            MenuHitAction::NextPage => {
                match self.modal {
                    RoomModal::TrackPicker => {
                        let pages = (self.filtered_track_ids().len().max(1) + 8) / 9;
                        self.track_page = (self.track_page + 1) % pages;
                    }
                    RoomModal::KartPicker => {
                        let pages = (self.filtered_kart_indices().len().max(1) + 8) / 9;
                        self.kart_page = (self.kart_page + 1) % pages;
                    }
                    _ => {}
                }
                None
            }
            MenuHitAction::ConfirmTextModal => {
                let txt = self.text_buf.trim().to_string();
                let modal = self.modal;
                self.modal = RoomModal::None;
                match modal {
                    RoomModal::JoinCode if !txt.is_empty() => {
                        let code = normalize_room_code(&txt);
                        if code.is_empty() {
                            return None;
                        }
                        if let Some(room) = self
                            .lobby_rooms
                            .iter()
                            .find(|r| r.room_code.eq_ignore_ascii_case(&code))
                        {
                            if let Some(reason) = self.channel_blocked_reason(room.speed_type, true) {
                                self.status_error = Some(reason);
                                return None;
                            }
                            if room.player_count >= room.max_players {
                                let cur_s = room.player_count.to_string();
                                let max_s = room.max_players.to_string();
                                self.status_error = Some(t_fmt(
                                    &self.lang,
                                    "menu.fmt.room_full",
                                    &[("code", &room.room_code), ("cur", &cur_s), ("max", &max_s)],
                                ));
                                return None;
                            }
                            if room.has_password {
                                self.open_enter_password_modal(room.room_code.clone());
                                return None;
                            }
                        }
                        self.pending_join_room_code = Some(code.clone());
                        Some(MenuAction::JoinRoom {
                            room_code: code,
                            password: None,
                        })
                    }
                    RoomModal::EditName if !txt.is_empty() => {
                        self.rider_name = txt.clone();
                        Some(MenuAction::UpdateMember {
                            name: Some(txt),
                            kart_id: None,
                            kart_folder: None,
                            char_name: None,
                            ready: None,
                            team: None,
                        })
                    }
                    _ => None,
                }
            }
            MenuHitAction::RoomModalFocusName => {
                self.room_modal_focus_password = false;
                self.chat_caret_s = 0.0;
                None
            }
            MenuHitAction::RoomModalFocusPassword => {
                self.room_modal_focus_password = true;
                self.chat_caret_s = 0.0;
                None
            }
            MenuHitAction::RoomModalToggleShowPassword => {
                self.room_modal_show_password = !self.room_modal_show_password;
                None
            }
            MenuHitAction::RoomModalToggleClearPassword => {
                self.room_modal_clear_password = !self.room_modal_clear_password;
                if self.room_modal_clear_password {
                    self.room_modal_password.clear();
                    self.room_modal_pass_clear_seq = self.room_modal_pass_clear_seq.wrapping_add(1);
                }
                self.room_modal_error = None;
                None
            }
            MenuHitAction::ConfirmCreateRoom => {
                let rn = normalize_room_name(&self.room_modal_name);
                let pw = normalize_room_password(&self.room_modal_password);
                self.modal = RoomModal::None;
                self.room_modal_password.clear();
                self.room_modal_error = None;
                Some(MenuAction::CreateRoom {
                    room_name: if rn.is_empty() { None } else { Some(rn) },
                    password: pw,
                })
            }
            MenuHitAction::ConfirmEditRoom => {
                if !self.is_room_owner() || self.room_snapshot.is_none() {
                    self.modal = RoomModal::None;
                    return None;
                }
                let rn = normalize_room_name(&self.room_modal_name);
                let pw_opt = if self.room_modal_clear_password {
                    Some(String::new())
                } else {
                    normalize_room_password(&self.room_modal_password)
                };
                if let Some(ref mut snap) = self.room_snapshot {
                    snap.room_name = rn.clone();
                    if let Some(ref p) = pw_opt {
                        snap.has_password = !p.is_empty();
                    }
                }
                self.modal = RoomModal::None;
                self.room_modal_password.clear();
                self.room_modal_clear_password = false;
                self.room_modal_error = None;
                Some(MenuAction::UpdateRoomMeta {
                    room_name: Some(rn),
                    password: pw_opt,
                })
            }
            MenuHitAction::ConfirmEnterPassword => {
                let pw = normalize_room_password(&self.room_modal_password);
                if pw.is_none() {
                    self.room_modal_error =
                        Some(t(&self.lang, "menu.err_room_password_required").into());
                    return None;
                }
                let Some(code) = self.pending_join_room_code.clone() else {
                    self.modal = RoomModal::None;
                    return None;
                };
                self.room_modal_error = None;
                self.modal = RoomModal::None;
                Some(MenuAction::JoinRoom {
                    room_code: code,
                    password: pw,
                })
            }
            MenuHitAction::CloseRacePausePopup => {
                self.race_pause_open = false;
                Some(MenuAction::ResumeRace)
            }
            MenuHitAction::RacePauseRetry => {
                self.race_pause_open = false;
                Some(MenuAction::RaceRetry)
            }
            MenuHitAction::RacePauseReturnToRoom => {
                self.race_pause_open = false;
                Some(MenuAction::RaceReturnToRoom)
            }
            MenuHitAction::RacePauseForfeit => {
                self.race_pause_open = false;
                Some(MenuAction::RaceForfeitToLobby)
            }
        }
    }
}

fn classify_chat_anim(text: &str) -> u8 {
    let low = text.to_ascii_lowercase();
    if low.contains("^^")
        || low.contains("^_^")
        || low.contains("lol")
        || low.contains("haha")
        || low.contains(":)")
        || low.contains(":-)")
        || text.contains("哈哈")
        || text.contains("嘻嘻")
        || text.contains("开心")
        || text.contains("笑")
    {
        return 1; // f01.1s laugh / happy double-hand bounce
    }
    if low.contains("o_o")
        || low.contains("omg")
        || low.contains("!?")
        || text.contains("！？")
        || text.contains("哇")
        || text.contains("天哪")
        || text.contains("震惊")
    {
        return 2; // f02.1s surprised hands up
    }
    if low.contains("t_t")
        || low.contains("t.t")
        || low.contains("cry")
        || low.contains(":(")
        || text.contains("哭")
        || text.contains("呜")
        || text.contains("难过")
        || text.contains("泪")
    {
        return 3; // f03.1s cry
    }
    if low.contains(">.<")
        || low.contains("angry")
        || text.contains("生气")
        || text.contains("怒")
        || text.contains("哼")
    {
        return 4; // f04.1s angry fist shake
    }
    if low.contains("luv")
        || low.contains("<3")
        || low.contains("love")
        || text.contains("爱")
        || text.contains("喜欢")
        || text.contains("么么")
        || text.contains("❤")
    {
        return 6; // f06.1s love
    }
    if low == "gg"
        || low == "go"
        || low == "go!"
        || low.contains("win")
        || low.contains("nice")
        || low.contains("yay")
        || low.contains("lets go")
        || low.contains("let's go")
        || text.contains("666")
        || text.contains("加油")
        || text.contains("厉害")
        || text.contains("牛")
        || text.contains("赞")
        || text.contains("棒")
        || text.contains("冲")
    {
        return 49; // f49.1s iconic double fist-pump cheer
    }
    21 // f21.1s authentic Waiting Room seated right-hand wave gesture
}

fn draw_glove_icon(
    q: &mut Vec<UiQuad>,
    tex: &UiTextures,
    vp: &Vp,
    x: f32,
    y: f32,
    sz: f32,
    glove_asset: &str,
) {
    if let Some(&meta) = tex.gloves.get(glove_asset) {
        q.push(UiQuad::sprite(
            meta.id,
            vp.x(x),
            vp.y(y),
            vp.l(sz),
            vp.l(sz),
            [0.0, 0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 1.0],
        ));
    } else {
        // Subtle yellow-glove fallback badge if texture hasn't hydrated yet
        q.push(UiQuad::rect(
            vp.x(x + 2.0),
            vp.y(y + 2.0),
            vp.l(sz - 4.0),
            vp.l(sz - 4.0),
            [0.98, 0.78, 0.14, 1.0],
        ));
    }
}

fn draw_speech_bubble(
    q: &mut Vec<UiQuad>,
    tex: &UiTextures,
    vp: &Vp,
    anchor_cx: f32,
    anchor_tip_y: f32,
    text: &str,
    alpha: f32,
) {
    let font_h = 11.0;
    let display = trunc_str(text, 44);
    // Split into up to 2 lines if long so bubbles stay compact over narrow 123px cards.
    let (line1, line2): (&str, Option<&str>) = if display.chars().count() > 22 {
        let cut_byte = display
            .char_indices()
            .nth(22)
            .map(|(i, _)| i)
            .unwrap_or(display.len());
        let split_at = display[..cut_byte]
            .rfind(' ')
            .filter(|&i| i >= 8)
            .unwrap_or(cut_byte);
        let a = display[..split_at].trim();
        let b = display[split_at..].trim();
        if b.is_empty() { (a, None) } else { (a, Some(b)) }
    } else {
        (&display, None)
    };
    let w1 = measure_hd_text_for(tex.hd.ui_font_clean, font_h, line1);
    let w2 = line2
        .map(|l| measure_hd_text_for(tex.hd.ui_font_clean, font_h, l))
        .unwrap_or(0.0);
    let bw = (w1.max(w2) + 20.0).clamp(64.0, 196.0);
    let bh = if line2.is_some() { 38.0 } else { 24.0 };
    let tail_h = 7.0;
    let bx = (anchor_cx - bw * 0.5).clamp(16.0, 784.0 - bw);
    let by = (anchor_tip_y - tail_h - bh).max(40.0);
    let tip_x = anchor_cx.clamp(bx + 12.0, bx + bw - 12.0);

    // Soft drop shadow
    q.push(UiQuad::rect(
        vp.x(bx + 2.0),
        vp.y(by + 2.5),
        vp.l(bw),
        vp.l(bh),
        [0.04, 0.08, 0.16, 0.28 * alpha],
    ));
    // Crisp dark navy outline
    q.push(UiQuad::rect(
        vp.x(bx),
        vp.y(by),
        vp.l(bw),
        vp.l(bh),
        [0.12, 0.22, 0.38, 0.96 * alpha],
    ));
    // Pure white bubble interior
    q.push(UiQuad::rect(
        vp.x(bx + 1.5),
        vp.y(by + 1.5),
        vp.l(bw - 3.0),
        vp.l(bh - 3.0),
        [0.99, 0.995, 1.0, 0.97 * alpha],
    ));
    // Stepped speech tail pointing down at the character
    let steps = [(10.0, 0.0), (7.0, 2.0), (4.0, 4.0), (2.0, 5.5)];
    for (sw, dy) in steps {
        q.push(UiQuad::rect(
            vp.x(tip_x - sw * 0.5 - 1.2),
            vp.y(by + bh - 1.5 + dy),
            vp.l(sw + 2.4),
            vp.l(2.2),
            [0.12, 0.22, 0.38, 0.96 * alpha],
        ));
        q.push(UiQuad::rect(
            vp.x(tip_x - sw * 0.5),
            vp.y(by + bh - 2.0 + dy),
            vp.l(sw),
            vp.l(2.0),
            [0.99, 0.995, 1.0, 0.97 * alpha],
        ));
    }
    let txt_col = [0.06, 0.12, 0.24, alpha];
    if let Some(l2) = line2 {
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(bx + bw * 0.5),
            vp.y(by + 5.5),
            vp.l(font_h),
            line1,
            txt_col,
        );
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(bx + bw * 0.5),
            vp.y(by + 19.5),
            vp.l(font_h),
            l2,
            txt_col,
        );
    } else {
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(bx + bw * 0.5),
            vp.y(by + 6.5),
            vp.l(font_h),
            line1,
            txt_col,
        );
    }
}

fn char_sig_color(char_name: &str) -> [f32; 4] {
    kr_store::character_catalog().signature_color(char_name)
}

fn speed_label(speed_type: u8, lang: &str) -> &'static str {
    match canonical_speed_type(speed_type) {
        SPEED_CHANNEL_ROOKIE => t(lang, "menu.s1_rookie"),
        SPEED_CHANNEL_L2 => t(lang, "menu.l2_fast"),
        _ => t(lang, "menu.l1_pro"),
    }
}

fn mode_label(mode: &str, lang: &str) -> &'static str {
    match mode.trim().to_ascii_lowercase().as_str() {
        "speedteam" | "speed_team" => t(lang, "menu.speed_team"),
        "item" | "itemindi" | "item_indi" => t(lang, "menu.item_solo"),
        "itemteam" | "item_team" => t(lang, "menu.item_team"),
        _ => t(lang, "menu.speed_solo"),
    }
}

fn trunc_str(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max_chars {
            break;
        }
        out.push(ch);
    }
    out
}

/// Truncates `s` cleanly so its rendered width in `font` at height `fh` never exceeds `max_w`.
/// Appends `…` when truncated and space allows.
fn trunc_str_to_width(
    font: kr_render::overlay::UiTexMeta,
    fh: f32,
    s: &str,
    max_w: f32,
) -> String {
    if measure_hd_text_for(font, fh, s) <= max_w {
        return s.to_string();
    }
    let ell = "…";
    let ell_w = measure_hd_text_for(font, fh, ell);
    let budget = (max_w - ell_w).max(0.0);
    let mut out = String::new();
    for ch in s.chars() {
        let mut cand = out.clone();
        cand.push(ch);
        if measure_hd_text_for(font, fh, &cand) > budget {
            break;
        }
        out = cand;
    }
    if out.is_empty() {
        return trunc_str(s, 1);
    }
    out.push_str(ell);
    out
}

fn format_record_ms(ms: u32) -> String {
    let mins = ms / 60_000;
    let secs = (ms / 1_000) % 60;
    let centis = (ms % 1_000) / 10;
    format!("{mins:02}:{secs:02}:{centis:02}")
}

/// Virtual 800x600 -> viewport pixel mapper.
struct Vp {
    ox: f32,
    oy: f32,
    s: f32,
}

impl Vp {
    fn new(vw: f32, vh: f32) -> Self {
        let s = (vw / 800.0).min(vh / 600.0);
        let ox = (vw - 800.0 * s) * 0.5;
        let oy = (vh - 600.0 * s) * 0.5;
        Self { ox, oy, s }
    }

    #[inline]
    fn x(&self, vx: f32) -> f32 {
        self.ox + vx * self.s
    }

    #[inline]
    fn y(&self, vy: f32) -> f32 {
        self.oy + vy * self.s
    }

    #[inline]
    fn l(&self, vl: f32) -> f32 {
        vl * self.s
    }

    #[inline]
    fn rect(&self, vx: f32, vy: f32, vw: f32, vh: f32) -> [f32; 4] {
        [self.x(vx), self.y(vy), self.l(vw), self.l(vh)]
    }
}

/// Renders the complete original-KartRider Retina Lobby / Waiting Room UI into `UiQuad`s and
/// refreshes `menu.hit_boxes` for zero-latency mouse hover & click dispatch.
pub fn build_menu_quads(
    menu: &MenuState,
    catalog: &TrackCatalog,
    tex: &UiTextures,
    vw: f32,
    vh: f32,
) -> Vec<UiQuad> {
    let mut hits = Vec::with_capacity(64);
    let mut q = Vec::with_capacity(512);
    let vp = Vp::new(vw, vh);

    // Full-screen subtle dark letterbox fill outside 4:3 (only visible on non-4:3 windows)
    q.push(UiQuad::rect(0.0, 0.0, vw, vh, [0.04, 0.10, 0.22, 1.0]));

    // Native desktop Login Gate (`MenuScreen::Login`) — full-bleed Boom Hill art + sleek steel-gold box
    if menu.screen == MenuScreen::Login {
        build_login_screen(&mut q, &mut hits, menu, tex, &vp);
        *menu.hit_boxes.borrow_mut() = hits;
        return q;
    }

    // 1) Sunlit Boom Hill Retina procedural sky, clouds & emerald hills backdrop
    q.push(UiQuad::sprite(
        tex.hd.backdrop_sky.id,
        vp.x(0.0),
        vp.y(0.0),
        vp.l(800.0),
        vp.l(600.0),
        [0.0, 0.0, 1.0, 1.0],
        [1.0, 1.0, 1.0, 1.0],
    ));

    // 2) Luminous pearl-alabaster Sapphire-Mist main window shell (`x=8..792, y=8..552`)
    q.push(UiQuad::rect(
        vp.x(12.0),
        vp.y(12.0),
        vp.l(780.0),
        vp.l(544.0),
        [0.02, 0.06, 0.16, 0.24],
    ));
    draw_nine_slice(
        &mut q,
        tex.hd.panel_chrome,
        vp.x(8.0),
        vp.y(8.0),
        vp.l(784.0),
        vp.l(544.0),
        vp.l(20.0),
        vp.l(20.0),
        [1.0, 1.0, 1.0, 1.0],
    );

    // 3) Deep Royal-Sapphire top header bar (`x=13..787, y=12..42`)
    draw_nine_slice(
        &mut q,
        tex.hd.title_bar,
        vp.x(13.0),
        vp.y(12.0),
        vp.l(774.0),
        vp.l(30.0),
        vp.l(14.0),
        vp.l(10.0),
        [1.0, 1.0, 1.0, 1.0],
    );

    match menu.screen {
        MenuScreen::Login => {}
        MenuScreen::Lobby => build_lobby_screen(&mut q, &mut hits, menu, catalog, tex, &vp),
        MenuScreen::Room => build_room_screen(&mut q, &mut hits, menu, catalog, tex, &vp),
        MenuScreen::TimeAttack => {
            build_time_attack_screen(&mut q, &mut hits, menu, catalog, tex, &vp)
        }
    }

    // Classic slim metallic silver-grey KartRider bottom toolbar (`y=564..596`) with compact Leave + Speaker icons
    build_bottom_taskbar(&mut q, &mut hits, menu, tex, &vp);

    // Floating bottom-right Audio Adjusting Bar or Graphics Settings popup
    if menu.modal == RoomModal::None && menu.audio_popup_open {
        build_audio_popup(&mut q, &mut hits, menu, tex, &vp);
    } else if menu.modal == RoomModal::None && menu.graphics_popup_open {
        build_graphics_popup(&mut q, &mut hits, menu, tex, &vp);
    }

    // Active modal overlay (Track Picker, Kart Picker, Character Picker, Join Code, Edit Name)
    if menu.modal != RoomModal::None {
        // Clear underlying hitboxes so clicks outside the modal dismiss it (`CloseModal`)
        // instead of hitting Waiting Room buttons beneath the backdrop!
        hits.clear();
        hits.push(UiHitBox {
            rect: vp.rect(0.0, 0.0, 800.0, 600.0),
            action: MenuHitAction::CloseModal,
        });
        q.push(UiQuad::rect(
            vp.x(0.0),
            vp.y(0.0),
            vp.l(800.0),
            vp.l(600.0),
            [0.02, 0.05, 0.12, 0.62],
        ));
        match menu.modal {
            RoomModal::TrackPicker => {
                build_track_picker_modal(&mut q, &mut hits, menu, catalog, tex, &vp)
            }
            RoomModal::KartPicker => build_kart_picker_modal(&mut q, &mut hits, menu, tex, &vp),
            RoomModal::CharPicker => build_char_picker_modal(&mut q, &mut hits, menu, tex, &vp),
            RoomModal::ChannelPicker => {
                build_channel_picker_modal(&mut q, &mut hits, menu, tex, &vp)
            }
            RoomModal::JoinCode | RoomModal::EditName => {
                build_text_input_modal(&mut q, &mut hits, menu, tex, &vp)
            }
            RoomModal::CreateRoom | RoomModal::EditRoom => {
                build_room_meta_modal(&mut q, &mut hits, menu, tex, &vp)
            }
            RoomModal::EnterPassword => {
                build_enter_password_modal(&mut q, &mut hits, menu, tex, &vp)
            }
            RoomModal::None => {}
        }
    }

    *menu.hit_boxes.borrow_mut() = hits;
    q
}

/// Appends the centered PopKart solo `MENU` Esc confirmation popup (`RETRY` / `TO ROOM`) directly
/// over the live 3D race & HUD, refreshing `menu.hit_boxes` for mouse hover & click handling.
pub fn append_race_pause_popup_quads(
    menu: &MenuState,
    tex: &UiTextures,
    vw: f32,
    vh: f32,
    q: &mut Vec<UiQuad>,
) {
    let vp = Vp::new(vw, vh);
    let mut hits = Vec::with_capacity(8);

    // Subtle full-screen dismiss layer so clicking outside resumes driving immediately.
    q.push(UiQuad::rect(0.0, 0.0, vw, vh, [0.0, 0.0, 0.0, 0.08]));
    hits.push(UiHitBox {
        rect: [0.0, 0.0, vw, vh],
        action: MenuHitAction::CloseRacePausePopup,
    });

    let pw = 228.0;
    let ph = 158.0;
    let px = (800.0 - pw) * 0.5;
    let py = (600.0 - ph) * 0.5 - 6.0;
    hits.push(UiHitBox {
        rect: vp.rect(px, py, pw, ph),
        action: MenuHitAction::ConsumeModal,
    });

    // Drop shadow + classic silver-chrome rounded KartRider dialog panel
    q.push(UiQuad::rect(
        vp.x(px + 2.0),
        vp.y(py + 3.0),
        vp.l(pw),
        vp.l(ph),
        [0.02, 0.04, 0.10, 0.35],
    ));
    draw_nine_slice(
        q,
        tex.hd.panel_chrome,
        vp.x(px),
        vp.y(py),
        vp.l(pw),
        vp.l(ph),
        vp.l(16.0),
        vp.l(16.0),
        [1.0, 1.0, 1.0, 1.0],
    );

    // Glossy dark charcoal header pill (`MENU` / `RACE MENU`) + close `[X]`
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(px + 11.0),
        vp.y(py + 10.0),
        vp.l(pw - 22.0),
        vp.l(22.0),
        vp.l(12.0),
        vp.l(8.0),
        [0.78, 0.78, 0.80, 1.0],
    );
    let lang = menu.lang.as_str();
    let dlg_title = if menu.race_pause_is_mp {
        t(lang, "menu.race_menu")
    } else {
        t(lang, "menu.menu")
    };
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(px + pw * 0.5),
        vp.y(py + 15.0),
        vp.l(11.5),
        dlg_title,
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_pill_button(
        q,
        &mut hits,
        menu,
        tex,
        &vp,
        px + pw - 33.0,
        py + 11.5,
        20.0,
        19.0,
        tex.hd.pill_silver,
        "X",
        9.5,
        None,
        MenuHitAction::CloseRacePausePopup,
    );

    if menu.race_pause_is_mp {
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(px + pw * 0.5),
            vp.y(py + 44.0),
            vp.l(10.5),
            t(lang, "menu.race_continues_live"),
            [0.24, 0.30, 0.42, 1.0],
        );
        draw_pill_button(
            q,
            &mut hits,
            menu,
            tex,
            &vp,
            px + 22.0,
            py + 66.0,
            pw - 44.0,
            32.0,
            tex.hd.pill_blue,
            t(lang, "menu.resume_race"),
            12.0,
            None,
            MenuHitAction::CloseRacePausePopup,
        );
        draw_pill_button(
            q,
            &mut hits,
            menu,
            tex,
            &vp,
            px + 22.0,
            py + 108.0,
            pw - 44.0,
            32.0,
            tex.hd.pill_red,
            t(lang, "menu.leave_race"),
            12.0,
            None,
            MenuHitAction::RacePauseForfeit,
        );
        *menu.hit_boxes.borrow_mut() = hits;
        return;
    }

    // Two iconic PopKart dialog options: RETRY (`重新挑战`) & TO ROOM (`返回房间`)
    let items = [
        (
            px + 20.0,
            tex.hd.icon_retry,
            t(lang, "menu.retry"),
            MenuHitAction::RacePauseRetry,
        ),
        (
            px + 120.0,
            tex.hd.icon_return_room,
            t(lang, "menu.to_room"),
            MenuHitAction::RacePauseReturnToRoom,
        ),
    ];
    for (bx, icon, label, action) in items {
        let by = py + 44.0;
        let bw = 88.0;
        let bh = 96.0;
        let hovered = menu.hover_action.as_ref() == Some(&action);
        if hovered {
            q.push(UiQuad::rect(
                vp.x(bx),
                vp.y(by),
                vp.l(bw),
                vp.l(bh),
                [0.24, 0.56, 0.96, 0.16],
            ));
            q.push(UiQuad::rect(
                vp.x(bx),
                vp.y(by),
                vp.l(bw),
                vp.l(1.5),
                [0.24, 0.58, 0.96, 0.85],
            ));
            q.push(UiQuad::rect(
                vp.x(bx),
                vp.y(by + bh - 1.5),
                vp.l(bw),
                vp.l(1.5),
                [0.24, 0.58, 0.96, 0.85],
            ));
        }
        let icon_sz = 58.0;
        let tint = if hovered {
            [1.10, 1.10, 1.10, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        };
        q.push(UiQuad::sprite(
            icon.id,
            vp.x(bx + (bw - icon_sz) * 0.5),
            vp.y(by + 8.0),
            vp.l(icon_sz),
            vp.l(icon_sz),
            [0.0, 0.0, 1.0, 1.0],
            tint,
        ));
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(bx + bw * 0.5),
            vp.y(by + 74.0),
            vp.l(11.0),
            label,
            if hovered {
                [0.04, 0.24, 0.62, 1.0]
            } else {
                [0.10, 0.16, 0.26, 1.0]
            },
        );
        hits.push(UiHitBox {
            rect: vp.rect(bx, by, bw, bh),
            action,
        });
    }

    *menu.hit_boxes.borrow_mut() = hits;
}

/// Renders the native desktop Login Gate (`MenuScreen::Login`) matching the Boom Hill web login
/// scene (`login_bg.jpg` + steel-navy/gold card, `中文`/`EN` switch, nickname & optional password,
/// and offline solo fallback).
fn build_login_screen(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
) {
    let lang = menu.lang.as_str();

    // 1) Full-bleed aspect-cover Boom Hill login artwork (slight right-weighted crop keeps Dao
    //    unobstructed on the left while framing the right login-panel backdrop cleanly!)
    if let Some(bg) = tex.login_bg {
        let src_ar = bg.width as f32 / (bg.height.max(1) as f32);
        let dst_ar = 800.0 / 600.0;
        let uv = if src_ar > dst_ar {
            let keep = dst_ar / src_ar;
            let u0 = (1.0 - keep) * 0.72;
            [u0, 0.0, u0 + keep, 1.0]
        } else {
            let keep = src_ar / dst_ar;
            let pad = (1.0 - keep) * 0.5;
            [0.0, pad, 1.0, 1.0 - pad]
        };
        q.push(UiQuad::sprite(
            bg.id,
            vp.x(0.0),
            vp.y(0.0),
            vp.l(800.0),
            vp.l(600.0),
            uv,
            [1.0, 1.0, 1.0, 1.0],
        ));
        q.push(UiQuad::rect(
            vp.x(0.0),
            vp.y(0.0),
            vp.l(800.0),
            vp.l(600.0),
            [0.03, 0.07, 0.16, 0.14],
        ));
    } else {
        q.push(UiQuad::sprite(
            tex.hd.backdrop_sky.id,
            vp.x(0.0),
            vp.y(0.0),
            vp.l(800.0),
            vp.l(600.0),
            [0.0, 0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 1.0],
        ));
    }

    // 2) Right-aligned steel-chrome Login Card (`x=444..770, y=148..474`, matching web login-box)
    let cx = 444.0;
    let cy = 148.0;
    let cw = 326.0;
    let ch = 326.0;
    q.push(UiQuad::rect(
        vp.x(cx + 5.0),
        vp.y(cy + 7.0),
        vp.l(cw),
        vp.l(ch),
        [0.01, 0.04, 0.10, 0.45],
    ));
    draw_nine_slice(
        q,
        tex.hd.panel_chrome,
        vp.x(cx),
        vp.y(cy),
        vp.l(cw),
        vp.l(ch),
        vp.l(18.0),
        vp.l(18.0),
        [1.0, 1.0, 1.0, 0.98],
    );

    // 3) Steel-navy header bar with `中文` / `EN` language switch + server badge
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(cx + 6.0),
        vp.y(cy + 6.0),
        vp.l(cw - 12.0),
        vp.l(36.0),
        vp.l(12.0),
        vp.l(10.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    // Language toggle pills (driven by `content/locales/index.json`)
    for (idx, meta) in crate::ui_i18n::ui_locales().locales().iter().enumerate() {
        let lx = cx + 16.0 + (idx as f32) * 48.0;
        let lbl = if meta.code == "zh-CN" {
            "中文"
        } else if meta.code == "en" {
            "EN"
        } else {
            meta.code.as_str()
        };
        let active = normalize_lang(&menu.lang) == meta.code;
        let rect = vp.rect(lx, cy + 12.0, 42.0, 24.0);
        let hov = menu.is_rect_hovered(rect);
        let fill = if active {
            [0.92, 0.74, 0.22, 1.0]
        } else if hov {
            [0.24, 0.42, 0.68, 0.92]
        } else {
            [0.12, 0.22, 0.38, 0.85]
        };
        q.push(UiQuad::rect(rect[0], rect[1], rect[2], rect[3], fill));
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(lx + 21.0),
            vp.y(cy + 18.0),
            vp.l(11.5),
            lbl,
            if active {
                [0.08, 0.10, 0.16, 1.0]
            } else {
                [0.92, 0.96, 1.0, 1.0]
            },
        );
        hits.push(UiHitBox {
            rect,
            action: MenuHitAction::LoginSetLang(meta.code.clone()),
        });
    }
    // Right-aligned server host label
    let srv_lbl = if menu.login_server_label.is_empty() {
        "play.popkart.top"
    } else {
        menu.login_server_label.as_str()
    };
    let srv_w = measure_hd_text_for(tex.hd.ui_font_clean, vp.l(10.5), srv_lbl);
    draw_hd_text(
        q,
        tex.hd.ui_font_clean,
        vp.x(cx + cw - 18.0) - srv_w,
        vp.y(cy + 19.0),
        vp.l(10.5),
        srv_lbl,
        [0.74, 0.88, 1.0, 0.94],
    );

    let blink_on = ((menu.chat_caret_s * 2.0) as u32) % 2 == 0;
    let fx = cx + 26.0;
    let fw = cw - 52.0;

    // 4) Driver Name field
    draw_hd_text(
        q,
        tex.hd.ui_font_clean,
        vp.x(fx),
        vp.y(cy + 58.0),
        vp.l(12.0),
        t(lang, "menu.driver_name"),
        [0.08, 0.16, 0.30, 1.0],
    );
    let user_rect = vp.rect(fx, cy + 78.0, fw, 36.0);
    let user_focused = !menu.login_focus_password && !menu.login_busy;
    q.push(UiQuad::rect(
        user_rect[0],
        user_rect[1],
        user_rect[2],
        user_rect[3],
        if user_focused {
            [0.16, 0.48, 0.96, 1.0]
        } else {
            [0.52, 0.62, 0.76, 1.0]
        },
    ));
    q.push(UiQuad::rect(
        vp.x(fx + 2.0),
        vp.y(cy + 80.0),
        vp.l(fw - 4.0),
        vp.l(32.0),
        [1.0, 1.0, 1.0, 1.0],
    ));
    if menu.login_username.is_empty() {
        let ph = if user_focused && blink_on {
            t(lang, "menu.enter_nickname")
        } else {
            t(lang, "menu.enter_nickname_2")
        };
        draw_hd_text(
            q,
            tex.hd.ui_font_clean,
            vp.x(fx + 10.0),
            vp.y(cy + 88.5),
            vp.l(13.5),
            ph,
            [0.56, 0.62, 0.70, 1.0],
        );
    } else {
        let shown = if user_focused && blink_on {
            format!("{}|", menu.login_username)
        } else {
            menu.login_username.clone()
        };
        draw_hd_text(
            q,
            tex.hd.ui_font_clean,
            vp.x(fx + 10.0),
            vp.y(cy + 88.5),
            vp.l(14.0),
            &shown,
            [0.05, 0.11, 0.24, 1.0],
        );
    }
    hits.push(UiHitBox {
        rect: user_rect,
        action: MenuHitAction::LoginFocusUser,
    });

    // 5) Optional Password field
    draw_hd_text(
        q,
        tex.hd.ui_font_clean,
        vp.x(fx),
        vp.y(cy + 128.0),
        vp.l(12.0),
        t(lang, "menu.password_optional"),
        [0.08, 0.16, 0.30, 1.0],
    );
    let pass_rect = vp.rect(fx, cy + 148.0, fw, 36.0);
    let pass_focused = menu.login_focus_password && !menu.login_busy;
    q.push(UiQuad::rect(
        pass_rect[0],
        pass_rect[1],
        pass_rect[2],
        pass_rect[3],
        if pass_focused {
            [0.16, 0.48, 0.96, 1.0]
        } else {
            [0.52, 0.62, 0.76, 1.0]
        },
    ));
    q.push(UiQuad::rect(
        vp.x(fx + 2.0),
        vp.y(cy + 150.0),
        vp.l(fw - 4.0),
        vp.l(32.0),
        [1.0, 1.0, 1.0, 1.0],
    ));
    if menu.login_password.is_empty() {
        let ph = if pass_focused && blink_on {
            t(lang, "menu.optional")
        } else {
            t(lang, "menu.optional_2")
        };
        draw_hd_text(
            q,
            tex.hd.ui_font_clean,
            vp.x(fx + 10.0),
            vp.y(cy + 158.5),
            vp.l(13.5),
            ph,
            [0.56, 0.62, 0.70, 1.0],
        );
    } else {
        let dots: String = std::iter::repeat('•')
            .take(menu.login_password.chars().count().min(28))
            .collect();
        let shown = if pass_focused && blink_on {
            format!("{dots}|")
        } else {
            dots
        };
        draw_hd_text(
            q,
            tex.hd.ui_font_clean,
            vp.x(fx + 10.0),
            vp.y(cy + 158.5),
            vp.l(14.0),
            &shown,
            [0.05, 0.11, 0.24, 1.0],
        );
    }
    hits.push(UiHitBox {
        rect: pass_rect,
        action: MenuHitAction::LoginFocusPass,
    });

    // 6) Inline status / error message
    if let Some(ref err) = menu.login_error {
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(cx + cw * 0.5),
            vp.y(cy + 195.0),
            vp.l(11.0),
            err,
            [0.78, 0.12, 0.12, 1.0],
        );
    } else if menu.login_busy {
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(cx + cw * 0.5),
            vp.y(cy + 195.0),
            vp.l(11.5),
            t(lang, "menu.connecting_to_server"),
            [0.10, 0.34, 0.72, 1.0],
        );
    }

    // 7) Primary Gold `进入游戏` button + Secondary Silver `离线单人` button
    let submit_lbl = if menu.login_busy {
        t(lang, "menu.connecting")
    } else {
        t(lang, "menu.enter_game")
    };
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        fx,
        cy + 220.0,
        fw,
        38.0,
        tex.hd.pill_gold,
        submit_lbl,
        15.0,
        None,
        MenuHitAction::LoginSubmit,
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        fx,
        cy + 268.0,
        fw,
        32.0,
        tex.hd.pill_silver,
        t(lang, "menu.offline_solo"),
        12.5,
        None,
        MenuHitAction::LoginOffline,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_pill_button(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
    vx: f32,
    vy: f32,
    vw: f32,
    vh: f32,
    pill: kr_render::overlay::UiTexMeta,
    label: &str,
    font_h: f32,
    icon: Option<kr_render::overlay::UiTexMeta>,
    action: MenuHitAction,
) {
    let rect = vp.rect(vx, vy, vw, vh);
    let hovered = menu.hover_action.as_ref() == Some(&action);
    let tint = if hovered {
        [1.14, 1.14, 1.14, 1.0]
    } else {
        [1.0, 1.0, 1.0, 1.0]
    };
    let bx = (vw * 0.36).min(14.0);
    let by = (vh * 0.40).min(12.0);
    draw_nine_slice(
        q,
        pill,
        rect[0],
        rect[1],
        rect[2],
        rect[3],
        vp.l(bx),
        vp.l(by),
        tint,
    );
    let text_color = if pill.id == tex.hd.pill_silver.id {
        [0.08, 0.16, 0.34, 1.0]
    } else {
        [1.0, 1.0, 1.0, 1.0]
    };
    let font = if pill.id == tex.hd.pill_silver.id {
        tex.hd.ui_font_clean
    } else {
        tex.hd.ui_font
    };
    if let Some(ic) = icon {
        let isz = (vh * 0.56).clamp(13.0, 21.0);
        if label.is_empty() {
            q.push(UiQuad::sprite(
                ic.id,
                vp.x(vx + (vw - isz) * 0.5),
                vp.y(vy + (vh - isz) * 0.5),
                vp.l(isz),
                vp.l(isz),
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 1.0],
            ));
        } else {
            let gap = 5.0;
            let lbl_w = measure_hd_text_for(font, font_h, label);
            let group_w = isz + gap + lbl_w;
            let start_x = vx + ((vw - group_w) * 0.5).max(8.0);
            q.push(UiQuad::sprite(
                ic.id,
                vp.x(start_x),
                vp.y(vy + (vh - isz) * 0.5 - 0.5),
                vp.l(isz),
                vp.l(isz),
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 1.0],
            ));
            draw_hd_text(
                q,
                font,
                vp.x(start_x + isz + gap),
                vp.y(vy + (vh - font_h) * 0.5 - 1.5),
                vp.l(font_h),
                label,
                text_color,
            );
        }
    } else {
        draw_hd_text_center(
            q,
            font,
            vp.x(vx + vw * 0.5),
            vp.y(vy + (vh - font_h) * 0.5 - 1.5),
            vp.l(font_h),
            label,
            text_color,
        );
    }
    hits.push(UiHitBox { rect, action });
}

/// Renders translucent royal-sapphire glass `LUCCI` (with gold coin) and `RP` chips on the right of the top header bar.
fn draw_header_currency_chips(
    q: &mut Vec<UiQuad>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
) {
    let chip_h = 22.0;
    let chip_y = 16.0;
    let font_h = 10.5;

    let lang = menu.lang.as_str();
    let rp_txt = format!("{} {}", t(lang, "menu.rp"), menu.rp);
    let rp_tw = measure_hd_text_for(tex.hd.ui_font, font_h, &rp_txt);
    let rp_w = (rp_tw + 20.0).max(50.0);
    let rp_x = 779.0 - rp_w;

    draw_nine_slice(
        q,
        tex.hd.pill_glass,
        vp.x(rp_x),
        vp.y(chip_y),
        vp.l(rp_w),
        vp.l(chip_h),
        vp.l(10.0),
        vp.l(9.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(rp_x + rp_w * 0.5),
        vp.y(chip_y + (chip_h - font_h) * 0.5 - 0.5),
        vp.l(font_h),
        &rp_txt,
        [0.95, 0.98, 1.0, 1.0],
    );

    let lucci_txt = format!("{} {}", t(lang, "menu.lucci"), menu.lucci);
    let lucci_tw = measure_hd_text_for(tex.hd.ui_font, font_h, &lucci_txt);
    let coin_sz = 13.5;
    let lucci_w = (lucci_tw + coin_sz + 24.0).max(74.0);
    let lucci_x = rp_x - 6.0 - lucci_w;

    draw_nine_slice(
        q,
        tex.hd.pill_glass,
        vp.x(lucci_x),
        vp.y(chip_y),
        vp.l(lucci_w),
        vp.l(chip_h),
        vp.l(10.0),
        vp.l(9.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    let inner_w = lucci_tw + 4.0 + coin_sz;
    let start_x = lucci_x + (lucci_w - inner_w) * 0.5;
    draw_hd_text(
        q,
        tex.hd.ui_font,
        vp.x(start_x),
        vp.y(chip_y + (chip_h - font_h) * 0.5 - 0.5),
        vp.l(font_h),
        &lucci_txt,
        [0.98, 0.99, 1.0, 1.0],
    );
    q.push(UiQuad::sprite(
        tex.hd.icon_coin.id,
        vp.x(start_x + lucci_tw + 4.0),
        vp.y(chip_y + (chip_h - coin_sz) * 0.5),
        vp.l(coin_sz),
        vp.l(coin_sz),
        [0.0, 0.0, 1.0, 1.0],
        [1.0, 1.0, 1.0, 1.0],
    ));
}

#[allow(clippy::too_many_arguments)]
fn draw_icon_pill_button(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    vp: &Vp,
    vx: f32,
    vy: f32,
    vw: f32,
    vh: f32,
    pill: kr_render::overlay::UiTexMeta,
    icon: Option<kr_render::overlay::UiTexMeta>,
    action: MenuHitAction,
) {
    let rect = vp.rect(vx, vy, vw, vh);
    let hovered = menu.hover_action.as_ref() == Some(&action);
    let tint = if hovered {
        [1.14, 1.14, 1.14, 1.0]
    } else {
        [1.0, 1.0, 1.0, 1.0]
    };
    draw_nine_slice(
        q,
        pill,
        rect[0],
        rect[1],
        rect[2],
        rect[3],
        vp.l(12.0),
        vp.l(11.0),
        tint,
    );
    if let Some(ic) = icon {
        let isz = (vw.min(vh) * 0.68).clamp(18.0, 26.0);
        q.push(UiQuad::sprite(
            ic.id,
            vp.x(vx + (vw - isz) * 0.5),
            vp.y(vy + (vh - isz) * 0.5),
            vp.l(isz),
            vp.l(isz),
            [0.0, 0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 1.0],
        ));
    }
    hits.push(UiHitBox { rect, action });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RailPillStyle {
    Gold,
    Blue,
    LockedSilver,
}

#[allow(clippy::too_many_arguments)]
fn draw_rail_button(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
    vy: f32,
    label: &str,
    icon: Option<kr_render::overlay::UiTexMeta>,
    style: RailPillStyle,
    action: MenuHitAction,
) {
    let vx = 16.0;
    let vw = 64.0;
    let vh = 66.0;
    let rect = vp.rect(vx, vy, vw, vh);
    let hovered = menu.hover_action.as_ref() == Some(&action);
    let pill = match style {
        RailPillStyle::Gold => tex.hd.pill_gold,
        RailPillStyle::Blue => tex.hd.pill_blue,
        RailPillStyle::LockedSilver => tex.hd.pill_silver,
    };
    let tint = match style {
        RailPillStyle::LockedSilver => {
            if hovered {
                [0.92, 0.94, 0.98, 0.96]
            } else {
                [0.82, 0.85, 0.90, 0.92]
            }
        }
        _ => {
            if hovered {
                [1.15, 1.15, 1.15, 1.0]
            } else {
                [1.0, 1.0, 1.0, 1.0]
            }
        }
    };
    draw_nine_slice(
        q,
        pill,
        rect[0],
        rect[1],
        rect[2],
        rect[3],
        vp.l(12.0),
        vp.l(12.0),
        tint,
    );
    if let Some(ic) = icon {
        let isz = 34.0;
        let ic_tint = if style == RailPillStyle::LockedSilver {
            [0.74, 0.78, 0.86, 0.80]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        };
        q.push(UiQuad::sprite(
            ic.id,
            vp.x(vx + (vw - isz) * 0.5),
            vp.y(vy + 6.0),
            vp.l(isz),
            vp.l(isz),
            [0.0, 0.0, 1.0, 1.0],
            ic_tint,
        ));
        let (lbl_font, lbl_col) = if style == RailPillStyle::LockedSilver {
            (tex.hd.ui_font_clean, [0.22, 0.30, 0.44, 0.92])
        } else {
            (tex.hd.ui_font, [1.0, 1.0, 1.0, 1.0])
        };
        draw_hd_text_center(
            q,
            lbl_font,
            vp.x(vx + vw * 0.5),
            vp.y(vy + 44.5),
            vp.l(10.0),
            label,
            lbl_col,
        );
    } else {
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(vx + vw * 0.5),
            vp.y(vy + 26.0),
            vp.l(12.5),
            label,
            [1.0, 1.0, 1.0, 1.0],
        );
    }
    hits.push(UiHitBox { rect, action });
}

fn draw_hover_highlight_frame(
    q: &mut Vec<UiQuad>,
    vp: &Vp,
    vx: f32,
    vy: f32,
    vw: f32,
    vh: f32,
    col: [f32; 4],
) {
    let t = 2.6;
    q.push(UiQuad::rect(vp.x(vx), vp.y(vy), vp.l(vw), vp.l(t), col));
    q.push(UiQuad::rect(vp.x(vx), vp.y(vy + vh - t), vp.l(vw), vp.l(t), col));
    q.push(UiQuad::rect(vp.x(vx), vp.y(vy), vp.l(t), vp.l(vh), col));
    q.push(UiQuad::rect(vp.x(vx + vw - t), vp.y(vy), vp.l(t), vp.l(vh), col));
}

#[allow(clippy::too_many_arguments)]
fn draw_rider_kart_portrait(
    q: &mut Vec<UiQuad>,
    tex: &UiTextures,
    vp: &Vp,
    cx: f32,
    cy: f32,
    box_w: f32,
    box_h: f32,
    char_name: &str,
    kart_folder: &str,
    straight_front: bool,
) {
    draw_rider_kart_portrait_tinted(
        q,
        tex,
        vp,
        cx,
        cy,
        box_w,
        box_h,
        char_name,
        kart_folder,
        straight_front,
        [1.0, 1.0, 1.0, 1.0],
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_rider_kart_portrait_tinted(
    q: &mut Vec<UiQuad>,
    tex: &UiTextures,
    vp: &Vp,
    cx: f32,
    cy: f32,
    box_w: f32,
    box_h: f32,
    char_name: &str,
    kart_folder: &str,
    straight_front: bool,
    tint: [f32; 4],
) {
    let prefix = if straight_front { "rider_front" } else { "rider" };
    let key = format!(
        "{prefix}:{}:{}",
        char_name.to_ascii_lowercase(),
        kart_folder.to_ascii_lowercase()
    );
    let fallback_key = format!(
        "rider:{}:{}",
        char_name.to_ascii_lowercase(),
        kart_folder.to_ascii_lowercase()
    );
    if let Some(&preview) = tex.previews.get(&key).or_else(|| tex.previews.get(&fallback_key)) {
        // Preserve native 3D render aspect ratio (`448x512` = 0.875) so characters never stretch horizontally!
        let tex_ar = (preview.width.max(1) as f32) / (preview.height.max(1) as f32);
        let box_ar = box_w / box_h.max(1.0);
        let (draw_w, draw_h) = if box_ar > tex_ar {
            (box_h * tex_ar, box_h)
        } else {
            (box_w, box_w / tex_ar)
        };
        q.push(UiQuad::sprite(
            preview.id,
            vp.x(cx - draw_w * 0.5),
            vp.y(cy - draw_h * 0.5),
            vp.l(draw_w),
            vp.l(draw_h),
            [0.0, 0.0, 1.0, 1.0],
            tint,
        ));
        return;
    }

    // Fallback badge while a character `.rho` pack is downloading on WASM.
    let side = box_w.min(box_h) * 0.62;
    let sig = if tint[3] < 0.0 {
        [0.62, 0.65, 0.70, 0.78]
    } else {
        char_sig_color(char_name)
    };
    q.push(UiQuad::rect(
        vp.x(cx - side * 0.5),
        vp.y(cy - side * 0.5),
        vp.l(side),
        vp.l(side),
        sig,
    ));
    if let Some(&face) = tex.char_faces.get(&char_name.to_ascii_lowercase()) {
        let face_ar = (face.width.max(1) as f32) / (face.height.max(1) as f32);
        let max_w = side * 0.80;
        let max_h = side * 0.72;
        let (fw, fh) = if (max_w / max_h) > face_ar {
            (max_h * face_ar, max_h)
        } else {
            (max_w, max_w / face_ar)
        };
        q.push(UiQuad::sprite(
            face.id,
            vp.x(cx - fw * 0.5),
            vp.y(cy - fh * 0.44),
            vp.l(fw),
            vp.l(fh),
            [0.0, 0.0, 1.0, 1.0],
            tint,
        ));
    } else {
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(cx),
            vp.y(cy - 8.0),
            vp.l(14.0),
            &char_name.to_ascii_uppercase(),
            [1.0, 1.0, 1.0, 1.0],
        );
    }
}

fn build_lobby_screen(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    catalog: &TrackCatalog,
    tex: &UiTextures,
    vp: &Vp,
) {
    // 1) Top Royal-Sapphire Header Bar (`y=12..42`) with centered title & glass LUCCI/RP chips
    let lang = menu.lang.as_str();
    let my_glove = menu.local_glove();

    let title = if menu.server_connected {
        t(lang, "menu.multiplayer_lobby")
    } else {
        t(lang, "menu.multiplayer_lobby_offline")
    };
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(400.0),
        vp.y(19.5),
        vp.l(14.5),
        title,
        if menu.server_connected {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            [1.0, 0.86, 0.44, 1.0]
        },
    );
    draw_header_currency_chips(q, menu, tex, vp);

    // 2) LEFT ZONE: Modern Architectural Lobby Action Toolbar (`x=18..548, y=50..82`)
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        18.0,
        50.0,
        96.0,
        32.0,
        tex.hd.pill_gold,
        t(lang, "menu.create"),
        10.4,
        None,
        MenuHitAction::CreateRoom,
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        119.0,
        50.0,
        68.0,
        32.0,
        tex.hd.pill_blue,
        t(lang, "menu.join"),
        10.4,
        None,
        MenuHitAction::OpenJoinCode,
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        192.0,
        50.0,
        100.0,
        32.0,
        tex.hd.pill_blue,
        t(lang, "menu.solo"),
        10.4,
        Some(tex.hd.icon_timer),
        MenuHitAction::OpenTimeAttack,
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        297.0,
        50.0,
        104.0,
        32.0,
        tex.hd.pill_blue,
        t(lang, "menu.story"),
        10.6,
        Some(tex.hd.icon_flag),
        MenuHitAction::OpenStoryMode,
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        406.0,
        50.0,
        104.0,
        32.0,
        tex.hd.pill_gold,
        t(lang, "menu.license"),
        10.6,
        Some(tex.hd.icon_key),
        MenuHitAction::OpenLicenseExam,
    );
    if menu.server_connected {
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            515.0,
            50.0,
            33.0,
            32.0,
            tex.hd.pill_silver,
            "",
            10.0,
            Some(tex.hd.icon_refresh),
            MenuHitAction::RefreshRooms,
        );
    } else {
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            515.0,
            50.0,
            33.0,
            32.0,
            tex.hd.pill_amber_tag,
            "!",
            12.0,
            None,
            MenuHitAction::ReconnectServer,
        );
    }

    // 3) LEFT ZONE: Airy Cool-Alabaster Room Directory Panel (`x=18..548, y=90..504`)
    draw_nine_slice(
        q,
        tex.hd.panel_well_light,
        vp.x(18.0),
        vp.y(90.0),
        vp.l(530.0),
        vp.l(414.0),
        vp.l(16.0),
        vp.l(16.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(25.0),
        vp.y(97.0),
        vp.l(516.0),
        vp.l(27.0),
        vp.l(12.0),
        vp.l(9.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    let room_hdr = format!("{} ({})", t(lang, "menu.active_rooms"), menu.lobby_rooms.len());
    draw_hd_text(
        q,
        tex.hd.ui_font,
        vp.x(37.0),
        vp.y(104.0),
        vp.l(12.0),
        &room_hdr,
        [1.0, 0.96, 0.70, 1.0],
    );
    let dir_hint = if menu.server_connected {
        t(lang, "menu.click_a_room_to_join")
    } else {
        t(lang, "menu.server_disconnected")
    };
    draw_hd_text_right(
        q,
        tex.hd.ui_font,
        vp.x(529.0),
        vp.y(105.0),
        vp.l(10.0),
        dir_hint,
        if menu.server_connected {
            [0.86, 0.94, 1.0, 0.96]
        } else {
            [1.0, 0.78, 0.44, 0.98]
        },
    );

    // 2x4 grid of elevated snow-white room cards & pale periwinkle empty slots (`x=25..541, y=132..496`)
    let slot_w = LOBBY_SLOT_W;
    let slot_h = LOBBY_SLOT_H;
    let gap_x = LOBBY_GAP_X;
    let gap_y = LOBBY_GAP_Y;
    if !menu.server_connected && menu.lobby_rooms.is_empty() {
        for i in 0..8usize {
            let col = i % 2;
            let row = i / 2;
            let sx = 25.0 + col as f32 * (slot_w + gap_x);
            let sy = 132.0 + row as f32 * (slot_h + gap_y);
            draw_nine_slice(
                q,
                tex.hd.slot_empty,
                vp.x(sx),
                vp.y(sy),
                vp.l(slot_w),
                vp.l(slot_h),
                vp.l(14.0),
                vp.l(14.0),
                [1.0, 1.0, 1.0, 0.85],
            );
        }
        // Prominent Reconnect card so a disconnected or previously blocked player is never stranded.
        draw_nine_slice(
            q,
            tex.hd.panel_sapphire,
            vp.x(58.0),
            vp.y(196.0),
            vp.l(450.0),
            vp.l(196.0),
            vp.l(18.0),
            vp.l(18.0),
            [1.0, 1.0, 1.0, 0.98],
        );
        draw_hover_highlight_frame(q, vp, 60.0, 198.0, 446.0, 192.0, [0.98, 0.64, 0.20, 0.80]);
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(283.0),
            vp.y(224.0),
            vp.l(14.5),
            t(lang, "menu.multiplayer_connection_offline"),
            [1.0, 0.88, 0.46, 1.0],
        );
        let sub = menu
            .status_error
            .as_deref()
            .unwrap_or(t(lang, "menu.click_reconnect_to_rejoin_multiplayer_or_p"));
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(283.0),
            vp.y(254.0),
            vp.l(10.5),
            &trunc_str(&sub.to_ascii_uppercase(), 48),
            [0.88, 0.94, 1.0, 0.96],
        );
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            136.0,
            296.0,
            140.0,
            34.0,
            tex.hd.pill_gold,
            t(lang, "menu.reconnect"),
            12.0,
            None,
            MenuHitAction::ReconnectServer,
        );
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            290.0,
            296.0,
            140.0,
            34.0,
            tex.hd.pill_blue,
            t(lang, "menu.solo_race"),
            12.0,
            Some(tex.hd.icon_flag),
            MenuHitAction::OpenTimeAttack,
        );
    } else if menu.lobby_rooms.is_empty() {
        for i in 0..8usize {
            let col = i % 2;
            let row = i / 2;
            let sx = 25.0 + col as f32 * (slot_w + gap_x);
            let sy = 132.0 + row as f32 * (slot_h + gap_y);
            draw_nine_slice(
                q,
                tex.hd.slot_empty,
                vp.x(sx),
                vp.y(sy),
                vp.l(slot_w),
                vp.l(slot_h),
                vp.l(14.0),
                vp.l(14.0),
                [1.0, 1.0, 1.0, 1.0],
            );
        }
        draw_nine_slice(
            q,
            tex.hd.panel_sapphire,
            vp.x(76.0),
            vp.y(214.0),
            vp.l(414.0),
            vp.l(158.0),
            vp.l(18.0),
            vp.l(18.0),
            [1.0, 1.0, 1.0, 0.98],
        );
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(283.0),
            vp.y(236.0),
            vp.l(15.0),
            t(lang, "menu.no_open_rooms_right_now"),
            [1.0, 1.0, 1.0, 1.0],
        );
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(283.0),
            vp.y(264.0),
            vp.l(10.5),
            t(lang, "menu.host_a_room_to_invite_friends_or_practice"),
            [0.82, 0.93, 1.0, 0.96],
        );
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            195.0,
            298.0,
            176.0,
            36.0,
            tex.hd.pill_gold,
            t(lang, "menu.create_new_room"),
            12.0,
            None,
            MenuHitAction::CreateRoom,
        );
    } else {
        for i in 0..8usize {
            let col = i % 2;
            let row = i / 2;
            let sx = 25.0 + col as f32 * (slot_w + gap_x);
            let sy = 132.0 + row as f32 * (slot_h + gap_y);

            if let Some(room) = menu.lobby_rooms.get(i).cloned() {
                let is_item = room.mode.to_ascii_lowercase().contains("item");
                let can_enter_ch = menu.can_enter_speed_channel(room.speed_type);
                let action = MenuHitAction::JoinListedRoom(room.room_code.clone());
                let hovered = menu.hover_action.as_ref() == Some(&action);
                let tint = if !can_enter_ch {
                    if hovered {
                        [0.92, 0.90, 0.94, 0.96]
                    } else {
                        [0.86, 0.88, 0.94, 0.92]
                    }
                } else if hovered {
                    [1.06, 1.07, 1.09, 1.0]
                } else {
                    [1.0, 1.0, 1.0, 1.0]
                };
                let slot_tex = if is_item {
                    tex.hd.lobby_slot_item
                } else {
                    tex.hd.lobby_slot_speed
                };
                q.push(UiQuad::sprite(
                    slot_tex.id,
                    vp.x(sx),
                    vp.y(sy),
                    vp.l(slot_w),
                    vp.l(slot_h),
                    [0.0, 0.0, 1.0, 1.0],
                    tint,
                ));
                if hovered {
                    draw_hover_highlight_frame(
                        q,
                        vp,
                        sx + 1.5,
                        sy + 1.5,
                        slot_w - 3.0,
                        slot_h - 3.0,
                        if !can_enter_ch {
                            [0.96, 0.36, 0.28, 0.92]
                        } else if is_item {
                            [1.0, 0.72, 0.16, 0.92]
                        } else {
                            [0.18, 0.72, 1.0, 0.92]
                        },
                    );
                }
                let track_cn = catalog
                    .get(&room.track_id)
                    .map(|m| m.display_name.as_str())
                    .unwrap_or("");
                let track_lbl = track_display_label(&room.track_id, track_cn, lang);
                let has_custom_name = !room.room_name.trim().is_empty();
                let header_title_max_w =
                    slot_w - 14.0 - if room.has_password { 76.0 } else { 56.0 };
                let dom_draws_title =
                    menu.web_dom_chat && has_custom_name && menu.modal == RoomModal::None;
                if !dom_draws_title {
                    let top_raw = if has_custom_name {
                        if menu.web_dom_chat {
                            format!("[{}]", room.room_code)
                        } else {
                            format!("[{}] {}", room.room_code, room.room_name.trim())
                        }
                    } else {
                        format!("[{}] {}", room.room_code, track_lbl)
                    };
                    let top_line =
                        trunc_str_to_width(tex.hd.ui_font, 12.2, &top_raw, header_title_max_w);
                    draw_hd_text(
                        q,
                        tex.hd.ui_font,
                        vp.x(sx + 14.0),
                        vp.y(sy + 14.5),
                        vp.l(12.2),
                        &top_line,
                        [1.0, 1.0, 1.0, 1.0],
                    );
                }
                if room.has_password {
                    q.push(UiQuad::sprite(
                        tex.hd.kart_lock_badge.id,
                        vp.x(sx + slot_w - 71.0),
                        vp.y(sy + 12.8),
                        vp.l(16.0),
                        vp.l(16.0),
                        [0.0, 0.0, 1.0, 1.0],
                        [1.0, 1.0, 1.0, 1.0],
                    ));
                }
                // Crisp glossy emerald `WAIT` or amber `RACE` pill badge on right of header strip
                let (phase_txt, phase_pill) = match room.phase {
                    NetRoomPhase::Lobby => (t(lang, "menu.wait"), tex.hd.pill_emerald),
                    NetRoomPhase::Loading => (t(lang, "menu.load"), tex.hd.pill_amber_tag),
                    NetRoomPhase::Racing => (t(lang, "menu.race"), tex.hd.pill_amber_tag),
                };
                draw_nine_slice(
                    q,
                    phase_pill,
                    vp.x(sx + slot_w - 52.0),
                    vp.y(sy + 11.5),
                    vp.l(40.0),
                    vp.l(19.0),
                    vp.l(8.0),
                    vp.l(7.0),
                    [1.0, 1.0, 1.0, 1.0],
                );
                draw_hd_text_center(
                    q,
                    tex.hd.ui_font,
                    vp.x(sx + slot_w - 32.0),
                    vp.y(sy + 14.8),
                    vp.l(9.5),
                    phase_txt,
                    [1.0, 1.0, 1.0, 1.0],
                );

                let right_badge_w = if !can_enter_ch {
                    let req_badge = if canonical_speed_type(room.speed_type) == SPEED_CHANNEL_L2 {
                        t(lang, "menu.need_l2")
                    } else {
                        t(lang, "menu.need_l1")
                    };
                    (measure_hd_text_for(tex.hd.ui_font, 8.6, req_badge) + 12.0).max(52.0) + 8.0
                } else if room.player_count >= room.max_players {
                    let full_badge = t(lang, "menu.full");
                    (measure_hd_text_for(tex.hd.ui_font, 8.6, full_badge) + 12.0).max(38.0) + 8.0
                } else {
                    0.0
                };
                // Clean crisp dark-navy metadata on pure snow-white card body
                let bot_fh = if can_enter_ch { 10.6 } else { 10.0 };
                let bot_suffix = format!(
                    " | {} | {}/{}",
                    speed_label(room.speed_type, lang),
                    room.player_count,
                    room.max_players
                );
                let suffix_w = measure_hd_text_for(tex.hd.ui_font_clean, bot_fh, &bot_suffix);
                let bot_max_w = (slot_w - 24.0 - right_badge_w).max(80.0);
                let lead_budget = (bot_max_w - suffix_w).max(38.0);
                let bot_lead_raw = if has_custom_name {
                    track_lbl.as_str()
                } else {
                    room.owner_name.as_str()
                };
                let bot_lead = if has_custom_name {
                    trunc_str_to_width(tex.hd.ui_font_clean, bot_fh, bot_lead_raw, lead_budget)
                } else {
                    trunc_str_to_width(
                        tex.hd.ui_font_clean,
                        bot_fh,
                        &bot_lead_raw.to_ascii_uppercase(),
                        lead_budget,
                    )
                };
                let bot_line = format!("{bot_lead}{bot_suffix}");
                draw_hd_text(
                    q,
                    tex.hd.ui_font_clean,
                    vp.x(sx + 14.0),
                    vp.y(sy + 50.0),
                    vp.l(bot_fh),
                    &bot_line,
                    if can_enter_ch {
                        [0.09, 0.17, 0.34, 1.0]
                    } else {
                        [0.34, 0.38, 0.48, 1.0]
                    },
                );
                if !can_enter_ch {
                    let req_badge = if canonical_speed_type(room.speed_type) == SPEED_CHANNEL_L2 {
                        t(lang, "menu.need_l2")
                    } else {
                        t(lang, "menu.need_l1")
                    };
                    let bw = (measure_hd_text_for(tex.hd.ui_font, 8.6, req_badge) + 12.0).max(52.0);
                    let bx = sx + slot_w - bw - 10.0;
                    let by = sy + 47.0;
                    draw_nine_slice(
                        q,
                        tex.hd.pill_red,
                        vp.x(bx),
                        vp.y(by),
                        vp.l(bw),
                        vp.l(18.0),
                        vp.l(7.0),
                        vp.l(7.0),
                        [1.0, 1.0, 1.0, 0.96],
                    );
                    draw_hd_text_center(
                        q,
                        tex.hd.ui_font,
                        vp.x(bx + bw * 0.5),
                        vp.y(by + 3.6),
                        vp.l(8.6),
                        req_badge,
                        [1.0, 1.0, 1.0, 1.0],
                    );
                } else if room.player_count >= room.max_players {
                    let full_badge = t(lang, "menu.full");
                    let bw = (measure_hd_text_for(tex.hd.ui_font, 8.6, full_badge) + 12.0).max(38.0);
                    let bx = sx + slot_w - bw - 10.0;
                    let by = sy + 47.0;
                    draw_nine_slice(
                        q,
                        tex.hd.pill_red,
                        vp.x(bx),
                        vp.y(by),
                        vp.l(bw),
                        vp.l(18.0),
                        vp.l(7.0),
                        vp.l(7.0),
                        [1.0, 1.0, 1.0, 0.94],
                    );
                    draw_hd_text_center(
                        q,
                        tex.hd.ui_font,
                        vp.x(bx + bw * 0.5),
                        vp.y(by + 3.6),
                        vp.l(8.6),
                        full_badge,
                        [1.0, 1.0, 1.0, 1.0],
                    );
                }
                hits.push(UiHitBox {
                    rect: vp.rect(sx, sy, slot_w, slot_h),
                    action,
                });
            } else {
                draw_nine_slice(
                    q,
                    tex.hd.slot_empty,
                    vp.x(sx),
                    vp.y(sy),
                    vp.l(slot_w),
                    vp.l(slot_h),
                    vp.l(14.0),
                    vp.l(14.0),
                    [1.0, 1.0, 1.0, 1.0],
                );
            }
        }
    }

    // 4) RIGHT ZONE: Deep Royal-Sapphire Rider Profile & Garage Showcase Bay (`x=558..782, y=50..504`)
    let rx = 558.0;
    let ry = 50.0;
    let rw = 224.0;
    let rh = 454.0;
    draw_nine_slice(
        q,
        tex.hd.panel_sapphire,
        vp.x(rx),
        vp.y(ry),
        vp.l(rw),
        vp.l(rh),
        vp.l(18.0),
        vp.l(18.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(rx + rw * 0.5),
        vp.y(ry + 12.0),
        vp.l(12.2),
        t(lang, "menu.my_rider_garage"),
        [0.98, 0.99, 1.0, 1.0],
    );

    // Live 3D seated rider sunburst + glowing cyan turntable showcase inside Lobby garage card
    let pv_x = rx + 10.0;
    let pv_y = ry + 34.0;
    let pv_w = rw - 20.0; // 204
    let pv_h = 198.0;
    let pv_rect = vp.rect(pv_x, pv_y, pv_w, pv_h);
    let pv_hovered = menu.modal == RoomModal::None && menu.is_rect_hovered(pv_rect);
    q.push(UiQuad::sprite(
        tex.hd.hero_showcase.id,
        vp.x(pv_x),
        vp.y(pv_y),
        vp.l(pv_w),
        vp.l(pv_h),
        [0.0, 0.0, 1.0, 1.0],
        if pv_hovered {
            [1.05, 1.07, 1.10, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        },
    ));
    if pv_hovered {
        draw_hover_highlight_frame(q, vp, pv_x, pv_y, pv_w, pv_h, [0.24, 0.84, 1.0, 0.94]);
    }
    let my_char = menu.current_char_name().to_string();
    let my_kart = menu.current_kart_dir().to_string();
    draw_rider_kart_portrait(
        q,
        tex,
        vp,
        pv_x + pv_w * 0.5,
        pv_y + pv_h * 0.495,
        166.0,
        178.0,
        &my_char,
        &my_kart,
        false,
    );
    hits.push(UiHitBox {
        rect: pv_rect,
        action: MenuHitAction::OpenCharPicker,
    });

    // Glove Rank + Glowing Luminous Cyan RP Progression Bar + Lucci block (`y=288..378`)
    let st_x = rx + 10.0;
    let st_y = ry + 238.0;
    let st_w = rw - 20.0;
    let st_h = 92.0;
    q.push(UiQuad::rect(
        vp.x(st_x - 1.0),
        vp.y(st_y - 1.0),
        vp.l(st_w + 2.0),
        vp.l(st_h + 2.0),
        [0.32, 0.58, 0.92, 0.42],
    ));
    q.push(UiQuad::rect(
        vp.x(st_x),
        vp.y(st_y),
        vp.l(st_w),
        vp.l(st_h),
        [0.07, 0.15, 0.34, 0.92],
    ));
    draw_glove_icon(q, tex, vp, st_x + 9.0, st_y + 8.0, 24.0, my_glove.glove_asset);
    draw_hd_text(
        q,
        tex.hd.ui_font,
        vp.x(st_x + 39.0),
        vp.y(st_y + 7.5),
        vp.l(11.8),
        &trunc_str(&menu.rider_name.to_ascii_uppercase(), 12),
        [1.0, 1.0, 1.0, 1.0],
    );
    let lic_lvl = menu.profile.as_ref().map(|p| p.license_level).unwrap_or(0);
    let lic_short = license_short_label(lic_lvl, lang);
    let glove_lbl = glove_rank_label(my_glove.label, lang);
    let rank_line = format!("LV.{} {} | {}", my_glove.level, trunc_str(&glove_lbl, 8), lic_short);
    draw_hd_text(
        q,
        tex.hd.ui_font,
        vp.x(st_x + 39.0),
        vp.y(st_y + 22.0),
        vp.l(8.8),
        &rank_line,
        [1.0, 0.88, 0.44, 1.0],
    );

    // Luminous glowing cyan RP progress bar toward next glove tier
    let bar_x = st_x + 9.0;
    let bar_y = st_y + 40.0;
    let bar_w = st_w - 18.0;
    let bar_h = 9.0;
    let rp_ratio = match my_glove.next_rp {
        Some(next) if next > my_glove.prev_rp => {
            ((menu.rp.saturating_sub(my_glove.prev_rp)) as f32
                / (next - my_glove.prev_rp) as f32)
                .clamp(0.0, 1.0)
        }
        _ => 1.0,
    };
    // Subtle outer cyan glow halo + bright neon cyan outline + deep sapphire inner trough
    q.push(UiQuad::rect(
        vp.x(bar_x - 1.2),
        vp.y(bar_y - 1.2),
        vp.l(bar_w + 2.4),
        vp.l(bar_h + 2.4),
        [0.14, 0.78, 1.0, 0.32],
    ));
    q.push(UiQuad::rect(
        vp.x(bar_x),
        vp.y(bar_y),
        vp.l(bar_w),
        vp.l(bar_h),
        [0.24, 0.86, 1.0, 0.92],
    ));
    q.push(UiQuad::rect(
        vp.x(bar_x + 1.3),
        vp.y(bar_y + 1.3),
        vp.l(bar_w - 2.6),
        vp.l(bar_h - 2.6),
        [0.05, 0.13, 0.30, 0.98],
    ));
    if rp_ratio > 0.005 {
        q.push(UiQuad::rect(
            vp.x(bar_x + 1.6),
            vp.y(bar_y + 1.6),
            vp.l((bar_w - 3.2) * rp_ratio),
            vp.l(bar_h - 3.2),
            [0.24, 0.90, 1.0, 1.0],
        ));
    }
    let rp_lbl = match my_glove.next_rp {
        Some(next) => format!("{} {}/{}", t(lang, "menu.rp"), menu.rp, next),
        None => format!("{} {} MAX", t(lang, "menu.rp"), menu.rp),
    };
    draw_hd_text(
        q,
        tex.hd.ui_font,
        vp.x(st_x + 9.0),
        vp.y(st_y + 54.5),
        vp.l(9.5),
        &rp_lbl,
        [0.80, 0.94, 1.0, 0.98],
    );
    draw_hd_text_right(
        q,
        tex.hd.ui_font,
        vp.x(st_x + st_w - 9.0),
        vp.y(st_y + 54.5),
        vp.l(9.5),
        &format!("{} {}", t(lang, "menu.lucci"), menu.lucci),
        [1.0, 0.88, 0.38, 1.0],
    );
    let loadout_line = format!(
        "{}  |  {}",
        trunc_str(&char_display_name(&my_char, lang), 9),
        trunc_str(&kart_display_name(&my_kart, lang), 12)
    );
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(st_x + st_w * 0.5),
        vp.y(st_y + 72.5),
        vp.l(9.5),
        &loadout_line,
        [0.86, 0.93, 1.0, 0.94],
    );

    // Clear, labeled glossy Garage customization buttons
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        rx + 10.0,
        ry + 338.0,
        rw - 20.0,
        32.0,
        tex.hd.pill_blue,
        t(lang, "menu.change_kart"),
        11.0,
        tex.icon_kart,
        MenuHitAction::OpenKartPicker,
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        rx + 10.0,
        ry + 376.0,
        rw - 20.0,
        32.0,
        tex.hd.pill_blue,
        t(lang, "menu.change_rider"),
        11.0,
        tex.icon_char,
        MenuHitAction::OpenCharPicker,
    );
    if menu.race_loaded {
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            rx + 10.0,
            ry + 414.0,
            rw - 20.0,
            32.0,
            tex.hd.pill_gold,
            t(lang, "menu.resume_race"),
            11.0,
            None,
            MenuHitAction::ResumeRace,
        );
    } else if menu.profile.is_none() {
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            rx + 10.0,
            ry + 414.0,
            rw - 20.0,
            32.0,
            tex.hd.pill_silver,
            t(lang, "menu.edit_callsign"),
            10.5,
            None,
            MenuHitAction::OpenEditName,
        );
    } else {
        let status_bg = if menu.server_connected {
            [0.06, 0.28, 0.22, 0.90]
        } else {
            [0.30, 0.16, 0.08, 0.90]
        };
        q.push(UiQuad::rect(
            vp.x(rx + 10.0),
            vp.y(ry + 416.0),
            vp.l(rw - 20.0),
            vp.l(28.0),
            status_bg,
        ));
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(rx + rw * 0.5),
            vp.y(ry + 424.0),
            vp.l(10.0),
            if menu.server_connected {
                t(lang, "menu.online_ready_to_race")
            } else {
                t(lang, "menu.offline_click_reconnect")
            },
            if menu.server_connected {
                [0.54, 1.0, 0.72, 1.0]
            } else {
                [1.0, 0.82, 0.44, 1.0]
            },
        );
    }

    // 5) Bottom snow-white rounded info bar (`x=88..778, y=515..540`)
    draw_nine_slice(
        q,
        tex.hd.panel_well_light,
        vp.x(88.0),
        vp.y(515.0),
        vp.l(690.0),
        vp.l(25.0),
        vp.l(10.0),
        vp.l(10.0),
        [1.03, 1.03, 1.03, 1.0],
    );
    let info_line = if let Some(ref err) = menu.status_error {
        err.clone()
    } else if let Some(ref note) = menu.status_notice {
        note.clone()
    } else {
        t(lang, "menu.host_a_room_play_story_mode_or_earn_driver")
        .to_string()
    };
    let info_col = if menu.status_error.is_some() {
        [0.78, 0.10, 0.14, 1.0]
    } else {
        [0.10, 0.20, 0.38, 1.0]
    };
    draw_hd_text(
        q,
        tex.hd.ui_font_clean,
        vp.x(98.0),
        vp.y(522.0),
        vp.l(10.5),
        &trunc_str(&info_line, 76),
        info_col,
    );
}

fn build_room_screen(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    catalog: &TrackCatalog,
    tex: &UiTextures,
    vp: &Vp,
) {
    let lang = menu.lang.as_str();
    let is_owner = menu.is_room_owner();
    let is_ready = menu.local_is_ready();

    // 1) Top Header Bar (`y=12..42`) with Back button, Room Code + Mode/Speed pills, & glass LUCCI/RP chips
    let my_glove = menu.local_glove();

    // Sleek Back arrow on top-left of header bar
    draw_icon_pill_button(
        q,
        hits,
        menu,
        vp,
        20.0,
        15.5,
        24.0,
        23.0,
        tex.hd.pill_blue,
        tex.icon_back,
        MenuHitAction::LeaveToLobby,
    );

    // Always display live `menu.current_mode_str()` and `menu.speed_type` (synced automatically on
    // every incoming `apply_room_snapshot` and updated immediately on frame 0 when the owner clicks
    // `CycleMode` / `PickSpeedChannel`, preventing any stale pill label desync!).
    let hdr = room_header_layout(menu);
    let has_room_password = hdr.has_password;
    let can_edit_room = hdr.can_edit_room;
    let mode_txt = hdr.mode_txt;
    let speed_txt = hdr.speed_txt;
    let edit_txt = hdr.edit_txt;
    let code_fh = hdr.code_fh;
    let tag_fh = hdr.tag_fh;
    let mode_w = hdr.mode_w;
    let speed_w = hdr.speed_w;
    let edit_w = hdr.edit_w;
    let lock_w = hdr.lock_w;
    let code_w = hdr.code_w;
    let cluster_x = hdr.cluster_x;

    let edit_hovered = can_edit_room
        && menu.modal == RoomModal::None
        && menu.hover_action.as_ref() == Some(&MenuHitAction::OpenEditRoom);
    if has_room_password {
        q.push(UiQuad::sprite(
            tex.hd.kart_lock_badge.id,
            vp.x(cluster_x),
            vp.y(18.5),
            vp.l(16.0),
            vp.l(16.0),
            [0.0, 0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 1.0],
        ));
    }
    let dom_draws_hdr = menu.web_dom_chat && hdr.has_custom_name && menu.modal == RoomModal::None;
    if !dom_draws_hdr {
        let fallback_title;
        let shown_title = if menu.web_dom_chat && hdr.has_custom_name {
            fallback_title = menu
                .room_snapshot
                .as_ref()
                .map(|s| format!("[{}]", s.room_code))
                .unwrap_or_default();
            fallback_title.as_str()
        } else {
            hdr.code_title.as_str()
        };
        draw_hd_text(
            q,
            tex.hd.ui_font,
            vp.x(cluster_x + lock_w),
            vp.y(19.8),
            vp.l(code_fh),
            shown_title,
            if edit_hovered {
                [1.0, 0.96, 0.72, 1.0]
            } else {
                [1.0, 1.0, 1.0, 1.0]
            },
        );
    }
    if can_edit_room {
        hits.push(UiHitBox {
            rect: vp.rect(cluster_x - 2.0, 15.0, lock_w + code_w + 6.0, 24.0),
            action: MenuHitAction::OpenEditRoom,
        });
    }
    let mode_x = cluster_x + lock_w + code_w + 10.0;
    let mode_rect = vp.rect(mode_x, 16.5, mode_w, 21.0);
    let mode_hovered = is_owner
        && menu.modal == RoomModal::None
        && menu.hover_action.as_ref() == Some(&MenuHitAction::CycleMode);
    draw_nine_slice(
        q,
        tex.hd.pill_cyan,
        mode_rect[0],
        mode_rect[1],
        mode_rect[2],
        mode_rect[3],
        vp.l(9.0),
        vp.l(8.0),
        if mode_hovered {
            [1.14, 1.14, 1.14, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        },
    );
    if mode_hovered {
        draw_hover_highlight_frame(q, vp, mode_x, 16.5, mode_w, 21.0, [0.58, 0.94, 1.0, 0.95]);
    }
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(mode_x + (mode_w - if is_owner { 9.0 } else { 0.0 }) * 0.5),
        vp.y(20.6),
        vp.l(tag_fh),
        mode_txt,
        [1.0, 1.0, 1.0, 1.0],
    );
    if is_owner {
        // Crisp cycle chevron indicating clickable mode switcher pill (`SpeedIndi -> SpeedTeam -> ItemIndi -> ItemTeam`)
        let cx = mode_x + mode_w - 11.0;
        let cy = 24.8;
        for (row, w) in [(0.0, 6.0), (1.3, 4.0), (2.6, 2.0)] {
            q.push(UiQuad::rect(
                vp.x(cx - w * 0.5),
                vp.y(cy + row),
                vp.l(w),
                vp.l(1.3),
                [0.92, 0.98, 1.0, 0.96],
            ));
        }
        hits.push(UiHitBox {
            rect: mode_rect,
            action: MenuHitAction::CycleMode,
        });
    }
    let speed_x = mode_x + mode_w + 6.0;
    let speed_rect = vp.rect(speed_x, 16.5, speed_w, 21.0);
    let speed_hovered = menu.modal == RoomModal::None
        && menu.hover_action.as_ref() == Some(&MenuHitAction::OpenChannelPicker);
    draw_nine_slice(
        q,
        tex.hd.pill_amber_tag,
        speed_rect[0],
        speed_rect[1],
        speed_rect[2],
        speed_rect[3],
        vp.l(9.0),
        vp.l(8.0),
        if speed_hovered {
            [1.14, 1.14, 1.14, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        },
    );
    if speed_hovered {
        draw_hover_highlight_frame(q, vp, speed_x, 16.5, speed_w, 21.0, [1.0, 0.94, 0.56, 0.95]);
    }
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(speed_x + (speed_w - if is_owner { 9.0 } else { 0.0 }) * 0.5),
        vp.y(20.6),
        vp.l(tag_fh),
        speed_txt,
        [1.0, 1.0, 1.0, 1.0],
    );
    if is_owner {
        // Crisp downward dropdown chevron indicating clickable speed channel selector
        let cx = speed_x + speed_w - 11.0;
        let cy = 24.8;
        for (row, w) in [(0.0, 6.0), (1.3, 4.0), (2.6, 2.0)] {
            q.push(UiQuad::rect(
                vp.x(cx - w * 0.5),
                vp.y(cy + row),
                vp.l(w),
                vp.l(1.3),
                [1.0, 0.98, 0.88, 0.96],
            ));
        }
    }
    hits.push(UiHitBox {
        rect: speed_rect,
        action: MenuHitAction::OpenChannelPicker,
    });
    if can_edit_room {
        let edit_x = speed_x + speed_w + 6.0;
        let edit_rect = vp.rect(edit_x, 16.5, edit_w, 21.0);
        draw_nine_slice(
            q,
            tex.hd.pill_blue,
            edit_rect[0],
            edit_rect[1],
            edit_rect[2],
            edit_rect[3],
            vp.l(9.0),
            vp.l(8.0),
            if edit_hovered {
                [1.14, 1.14, 1.14, 1.0]
            } else {
                [1.0, 1.0, 1.0, 1.0]
            },
        );
        if edit_hovered {
            draw_hover_highlight_frame(q, vp, edit_x, 16.5, edit_w, 21.0, [0.68, 0.88, 1.0, 0.95]);
        }
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(edit_x + edit_w * 0.5),
            vp.y(20.6),
            vp.l(tag_fh),
            edit_txt,
            [1.0, 1.0, 1.0, 1.0],
        );
        hits.push(UiHitBox {
            rect: edit_rect,
            action: MenuHitAction::OpenEditRoom,
        });
    }

    draw_header_currency_chips(q, menu, tex, vp);

    // 2) Left vertical KartRider labeled tool rail (`x=16..80`)
    let start_label = if is_owner {
        t(lang, "menu.start")
    } else if is_ready {
        t(lang, "menu.cancel")
    } else {
        t(lang, "menu.ready")
    };
    let start_icon = if is_owner {
        tex.icon_start
    } else {
        tex.icon_ready
    };
    let all_guests_ready = menu.all_guests_ready();
    let start_style = if is_owner {
        if all_guests_ready {
            RailPillStyle::Gold
        } else {
            RailPillStyle::LockedSilver
        }
    } else if is_ready {
        RailPillStyle::Gold
    } else {
        RailPillStyle::Blue
    };
    draw_rail_button(
        q,
        hits,
        menu,
        tex,
        vp,
        50.0,
        start_label,
        start_icon,
        start_style,
        MenuHitAction::StartOrReady,
    );
    draw_rail_button(
        q,
        hits,
        menu,
        tex,
        vp,
        124.0,
        t(lang, "menu.track"),
        tex.icon_track,
        RailPillStyle::Blue,
        MenuHitAction::OpenTrackPicker,
    );
    draw_rail_button(
        q,
        hits,
        menu,
        tex,
        vp,
        198.0,
        t(lang, "menu.kart"),
        tex.icon_kart,
        RailPillStyle::Blue,
        MenuHitAction::OpenKartPicker,
    );
    draw_rail_button(
        q,
        hits,
        menu,
        tex,
        vp,
        272.0,
        t(lang, "menu.rider"),
        tex.icon_char,
        RailPillStyle::Blue,
        MenuHitAction::OpenCharPicker,
    );
    draw_rail_button(
        q,
        hits,
        menu,
        tex,
        vp,
        346.0,
        t(lang, "menu.mode"),
        tex.icon_mode,
        RailPillStyle::Blue,
        MenuHitAction::CycleMode,
    );
    let is_team_mode = menu.is_team_mode();
    let local_team = menu.local_team();
    if is_team_mode {
        // Dedicated Red / Blue Team Switcher on the left rail (`y=422..488`)!
        let vx = 16.0;
        let vy = 422.0;
        let vw = 64.0;
        let vh = 66.0;
        let trect = vp.rect(vx, vy, vw, vh);
        let hovered = menu.hover_action.as_ref() == Some(&MenuHitAction::ToggleTeam);
        let pill = if local_team == TeamId::Red {
            tex.hd.pill_red
        } else {
            tex.hd.pill_blue
        };
        let tint = if hovered {
            [1.16, 1.16, 1.16, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        };
        draw_nine_slice(
            q,
            pill,
            trect[0],
            trect[1],
            trect[2],
            trect[3],
            vp.l(12.0),
            vp.l(12.0),
            tint,
        );
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(vx + vw * 0.5),
            vp.y(vy + 16.0),
            vp.l(13.0),
            if local_team == TeamId::Red {
                t(lang, "menu.red")
            } else {
                t(lang, "menu.blue")
            },
            [1.0, 1.0, 1.0, 1.0],
        );
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(vx + vw * 0.5),
            vp.y(vy + 35.0),
            vp.l(9.5),
            t(lang, "menu.team"),
            [1.0, 0.96, 0.78, 0.96],
        );
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(vx + vw * 0.5),
            vp.y(vy + 48.0),
            vp.l(8.0),
            t(lang, "menu.switch"),
            [0.92, 0.96, 1.0, 0.88],
        );
        hits.push(UiHitBox {
            rect: trect,
            action: MenuHitAction::ToggleTeam,
        });
    }

    // 3) HERO LOCAL RIDER SHOWCASE (`내라이더`, larger clean sunburst box `x=94..266, y=50..275` with full vertical space!)
    let hero_x = 94.0;
    let hero_y = 50.0;
    let hero_w = 172.0;
    let hero_h = 225.0;
    let no_modal = menu.modal == RoomModal::None;
    let hero_rect = vp.rect(hero_x, hero_y, hero_w, hero_h);
    let hero_hovered = no_modal && menu.is_rect_hovered(hero_rect);
    q.push(UiQuad::sprite(
        tex.hd.hero_showcase.id,
        vp.x(hero_x),
        vp.y(hero_y),
        vp.l(hero_w),
        vp.l(hero_h),
        [0.0, 0.0, 1.0, 1.0],
        if hero_hovered {
            [1.04, 1.06, 1.08, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        },
    ));
    if hero_hovered {
        draw_hover_highlight_frame(q, vp, hero_x, hero_y, hero_w, hero_h, [0.24, 0.78, 1.0, 0.95]);
    }

    // Large 3D seated character riding kart inside the Hero Card, resting cleanly on the glowing cyan turntable bay!
    let my_char = menu.current_char_name().to_string();
    let my_kart = menu.current_kart_dir().to_string();
    draw_rider_kart_portrait(
        q,
        tex,
        vp,
        hero_x + hero_w * 0.5,
        hero_y + hero_h * 0.530,
        156.0,
        186.0,
        &my_char,
        &my_kart,
        false,
    );
    hits.push(UiHitBox {
        rect: hero_rect,
        action: MenuHitAction::OpenCharPicker,
    });

    // Sleek Royal-Sapphire Hero Card top header bar (`[crown/glove] RIDERNAME`) matching Slots 2..8
    q.push(UiQuad::rect(
        vp.x(hero_x + 2.5),
        vp.y(hero_y + 2.5),
        vp.l(hero_w - 5.0),
        vp.l(24.5),
        [0.11, 0.23, 0.48, 0.94],
    ));
    q.push(UiQuad::rect(
        vp.x(hero_x + 2.5),
        vp.y(hero_y + 26.2),
        vp.l(hero_w - 5.0),
        vp.l(1.2),
        [0.42, 0.78, 1.0, 0.76],
    ));
    {
        let hero_name_up = trunc_str(&menu.rider_name.to_ascii_uppercase(), 12);
        let hero_name_sz = if hero_name_up.len() > 10 {
            9.5
        } else if hero_name_up.len() > 8 {
            10.5
        } else {
            11.5
        };
        let hero_nw = measure_hd_text_for(tex.hd.ui_font, hero_name_sz, &hero_name_up);
        let badge_sz = if is_owner { 14.5 } else if hero_name_up.len() > 10 { 15.0 } else { 16.0 };
        let tot_w = badge_sz + 4.5 + hero_nw;
        let zone_x0 = if is_owner { hero_x + 35.0 } else { hero_x + 6.0 };
        let zone_w = (hero_x + hero_w - 6.0) - zone_x0;
        let gx = zone_x0 + ((zone_w - tot_w) * 0.5).max(0.0);
        if is_owner {
            q.push(UiQuad::sprite(
                tex.hd.icon_crown.id,
                vp.x(gx),
                vp.y(hero_y + 7.0),
                vp.l(badge_sz),
                vp.l(badge_sz),
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 1.0],
            ));
        } else {
            draw_glove_icon(q, tex, vp, gx, hero_y + 6.5, badge_sz, my_glove.glove_asset);
        }
        draw_hd_text(
            q,
            tex.hd.ui_font,
            vp.x(gx + badge_sz + 4.5),
            vp.y(hero_y + 15.0 - hero_name_sz * 0.52),
            vp.l(hero_name_sz),
            &hero_name_up,
            [1.0, 0.99, 0.90, 1.0],
        );
    }

    // Crisp glossy emerald-green Host checkmark badge (`bossTag` Sapphire-Mist redraw) OR golden READY pill
    if is_owner {
        q.push(UiQuad::sprite(
            tex.hd.host_badge.id,
            vp.x(hero_x + 2.0),
            vp.y(hero_y - 3.0),
            vp.l(33.0),
            vp.l(29.0),
            [0.0, 0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 1.0],
        ));
    } else if is_ready {
        draw_nine_slice(
            q,
            tex.hd.ready_badge,
            vp.x(hero_x + 33.0),
            vp.y(hero_y + 194.0),
            vp.l(106.0),
            vp.l(24.0),
            vp.l(11.0),
            vp.l(10.0),
            [1.0, 1.0, 1.0, 1.0],
        );
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(hero_x + hero_w * 0.5),
            vp.y(hero_y + 199.5),
            vp.l(12.5),
            t(lang, "menu.badge.ready"),
            [1.0, 1.0, 1.0, 1.0],
        );
    }

    if is_team_mode {
        draw_team_card_accent(q, tex, vp, hero_x, hero_y, hero_w, hero_h, local_team, true);
    }

    // 4) 7 OTHER RIDER CARDS (`라이더1..4` top row, `라이더5..7` bottom-right on exact 4px aligned grid!)
    let other_slots: [(f32, f32); 7] = [
        (270.0, 50.0),
        (397.0, 50.0),
        (524.0, 50.0),
        (651.0, 50.0),
        (397.0, 279.0),
        (524.0, 279.0),
        (651.0, 279.0),
    ];
    let remote_members: Vec<_> = menu
        .room_snapshot
        .as_ref()
        .map(|s| {
            s.members
                .iter()
                .filter(|m| m.slot != s.you_slot)
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let mut team_counts = [0usize; 2];
    team_counts[local_team.index()] += 1;
    for rm in &remote_members {
        team_counts[TeamId::from_u8(rm.team).index()] += 1;
    }

    let ai_chars = ["bazzi", "dizni", "marid", "mos", "ethi", "uni", "kaphae"];
    let ai_slots = menu.effective_ai_slots(remote_members.len());
    for (idx, &(rx, ry)) in other_slots.iter().enumerate() {
        let rw = 123.0;
        let rh = 225.0;
        let slot_rect = vp.rect(rx, ry, rw, rh);
        let slot_hovered = no_modal && menu.is_rect_hovered(slot_rect);
        if let Some(peer) = remote_members.get(idx) {
            q.push(UiQuad::sprite(
                tex.hd.rider_card.id,
                vp.x(rx),
                vp.y(ry),
                vp.l(rw),
                vp.l(rh),
                [0.0, 0.0, 1.0, 1.0],
                if slot_hovered {
                    [1.04, 1.06, 1.08, 1.0]
                } else {
                    [1.0, 1.0, 1.0, 1.0]
                },
            ));
            if slot_hovered {
                draw_hover_highlight_frame(q, vp, rx, ry, rw, rh, [0.24, 0.78, 1.0, 0.92]);
            }
            let peer_name_up = trunc_str(&peer.name.to_ascii_uppercase(), 11);
            let peer_name_sz = if peer_name_up.len() > 9 {
                10.0
            } else if peer_name_up.len() > 8 {
                10.8
            } else {
                12.0
            };
            let peer_glove = kr_store::glove_rank_for_rp(peer.rp);
            let name_w = measure_hd_text_for(tex.hd.ui_font_clean, peer_name_sz, &peer_name_up);
            let g_sz = 15.0;
            let total_w = g_sz + 3.0 + name_w;
            let gx = rx + (rw - total_w) * 0.5;
            draw_glove_icon(q, tex, vp, gx, ry + 32.5, g_sz, peer_glove.glove_asset);
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(gx + g_sz + 3.0),
                vp.y(ry + 34.5),
                vp.l(peer_name_sz),
                &peer_name_up,
                [0.06, 0.14, 0.30, 1.0],
            );
            draw_rider_kart_portrait(
                q,
                tex,
                vp,
                rx + rw * 0.5,
                ry + 118.0,
                116.0,
                132.0,
                &peer.char_name,
                &peer.kart_folder,
                true,
            );
            let peer_kart_lbl = kart_display_name(&peer.kart_folder, lang);
            draw_hd_text_center(
                q,
                tex.hd.ui_font_clean,
                vp.x(rx + rw * 0.5),
                vp.y(ry + 181.5),
                vp.l(10.8),
                &trunc_str(&peer_kart_lbl, 10),
                [0.10, 0.28, 0.62, 1.0],
            );
            if peer.is_owner {
                q.push(UiQuad::sprite(
                    tex.hd.host_badge.id,
                    vp.x(rx + 6.0),
                    vp.y(ry + 2.0),
                    vp.l(26.0),
                    vp.l(23.0),
                    [0.0, 0.0, 1.0, 1.0],
                    [1.0, 1.0, 1.0, 1.0],
                ));
            }
            if peer.in_race {
                draw_nine_slice(
                    q,
                    tex.hd.pill_amber_tag,
                    vp.x(rx + 21.0),
                    vp.y(ry + 196.0),
                    vp.l(81.0),
                    vp.l(21.0),
                    vp.l(9.0),
                    vp.l(8.0),
                    [1.0, 1.0, 1.0, 1.0],
                );
                draw_hd_text_center(
                    q,
                    tex.hd.ui_font,
                    vp.x(rx + rw * 0.5),
                    vp.y(ry + 201.0),
                    vp.l(10.0),
                    t(lang, "menu.racing"),
                    [1.0, 1.0, 1.0, 1.0],
                );
            } else if !peer.is_owner {
                if peer.ready {
                    draw_nine_slice(
                        q,
                        tex.hd.ready_badge,
                        vp.x(rx + 22.0),
                        vp.y(ry + 196.0),
                        vp.l(79.0),
                        vp.l(21.0),
                        vp.l(9.0),
                        vp.l(8.0),
                        [1.0, 1.0, 1.0, 1.0],
                    );
                    draw_hd_text_center(
                        q,
                        tex.hd.ui_font,
                        vp.x(rx + rw * 0.5),
                        vp.y(ry + 201.0),
                        vp.l(10.2),
                        t(lang, "menu.ready_2"),
                        [1.0, 1.0, 1.0, 1.0],
                    );
                } else {
                    draw_nine_slice(
                        q,
                        tex.hd.pill_silver,
                        vp.x(rx + 21.0),
                        vp.y(ry + 196.0),
                        vp.l(81.0),
                        vp.l(21.0),
                        vp.l(9.0),
                        vp.l(8.0),
                        [0.92, 0.95, 0.99, 0.96],
                    );
                    draw_hd_text_center(
                        q,
                        tex.hd.ui_font_clean,
                        vp.x(rx + rw * 0.5),
                        vp.y(ry + 201.0),
                        vp.l(9.5),
                        t(lang, "menu.waiting"),
                        [0.24, 0.34, 0.50, 0.96],
                    );
                }
            }
            if is_team_mode {
                draw_team_card_accent(q, tex, vp, rx, ry, rw, rh, TeamId::from_u8(peer.team), false);
            }
            if is_owner {
                draw_pill_button(
                    q,
                    hits,
                    menu,
                    tex,
                    vp,
                    rx + rw - 23.0,
                    ry + 4.5,
                    19.0,
                    18.0,
                    tex.hd.pill_red,
                    "X",
                    9.8,
                    None,
                    MenuHitAction::KickSlot(peer.slot),
                );
            }
        } else if idx < 7 && ai_slots[idx] {
            let ai_team = if team_counts[0] < team_counts[1] {
                TeamId::Red
            } else if team_counts[1] < team_counts[0] {
                TeamId::Blue
            } else {
                local_team.other()
            };
            team_counts[ai_team.index()] += 1;
            let ai_seq = ai_slots[remote_members.len()..idx]
                .iter()
                .filter(|&&b| b)
                .count();
            let ai_ch = ai_chars[idx % ai_chars.len()];
            let ai_kart = menu
                .karts
                .get((idx + 1) % menu.karts.len().max(1))
                .map(|k| k.folder.as_str())
                .unwrap_or("practice0");
            q.push(UiQuad::sprite(
                tex.hd.rider_card.id,
                vp.x(rx),
                vp.y(ry),
                vp.l(rw),
                vp.l(rh),
                [0.0, 0.0, 1.0, 1.0],
                if slot_hovered && is_owner {
                    [1.04, 1.06, 1.08, 1.0]
                } else {
                    [1.0, 1.0, 1.0, 1.0]
                },
            ));
            if is_owner && slot_hovered {
                draw_hover_highlight_frame(q, vp, rx, ry, rw, rh, [0.24, 0.78, 1.0, 0.92]);
            }
            let bot_name = format!("{} {}", t(lang, "menu.ai_bot"), ai_seq + 1);
            let bot_nw = measure_hd_text_for(tex.hd.ui_font_clean, 11.2, &bot_name);
            let badge_w = 27.0;
            let total_w = bot_nw + 5.0 + badge_w;
            let bx0 = rx + (rw - total_w) * 0.5;
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(bx0),
                vp.y(ry + 34.5),
                vp.l(11.2),
                &bot_name,
                [0.08, 0.16, 0.32, 1.0],
            );
            // Crisp sky-azure `BOT` pill tag right inside the name plate
            draw_nine_slice(
                q,
                tex.hd.pill_cyan,
                vp.x(bx0 + bot_nw + 5.0),
                vp.y(ry + 32.5),
                vp.l(badge_w),
                vp.l(15.5),
                vp.l(6.0),
                vp.l(6.0),
                [1.0, 1.0, 1.0, 1.0],
            );
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vp.x(bx0 + bot_nw + 5.0 + badge_w * 0.5),
                vp.y(ry + 35.0),
                vp.l(8.5),
                "AI",
                [1.0, 1.0, 1.0, 1.0],
            );
            draw_rider_kart_portrait(
                q,
                tex,
                vp,
                rx + rw * 0.5,
                ry + 124.0,
                116.0,
                144.0,
                ai_ch,
                ai_kart,
                true,
            );
            if is_team_mode {
                draw_team_card_accent(q, tex, vp, rx, ry, rw, rh, ai_team, false);
            }
            if is_owner {
                hits.push(UiHitBox {
                    rect: slot_rect,
                    action: MenuHitAction::ToggleAiSlot(idx as u8),
                });
            }
        } else {
            // Open slot: crisp snow-white & sapphire card with metallic circular pit-ring emblem & glossy `+ ADD AI` pill!
            let hovered = is_owner && slot_hovered;
            q.push(UiQuad::sprite(
                tex.hd.rider_card.id,
                vp.x(rx),
                vp.y(ry),
                vp.l(rw),
                vp.l(rh),
                [0.0, 0.0, 1.0, 1.0],
                if hovered {
                    [1.04, 1.06, 1.09, 1.0]
                } else {
                    [1.0, 1.0, 1.0, 1.0]
                },
            ));
            if hovered {
                draw_hover_highlight_frame(q, vp, rx, ry, rw, rh, [0.22, 0.78, 1.0, 0.94]);
            }
            q.push(UiQuad::sprite(
                tex.hd.open_silhouette.id,
                vp.x(rx + 27.5),
                vp.y(ry + 85.0),
                vp.l(68.0),
                vp.l(68.0),
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, if hovered { 1.0 } else { 0.92 }],
            ));
            draw_hd_text_center(
                q,
                tex.hd.ui_font_clean,
                vp.x(rx + rw * 0.5),
                vp.y(ry + 34.0),
                vp.l(11.8),
                t(lang, "menu.open"),
                [0.16, 0.28, 0.48, 1.0],
            );
            if is_owner {
                let btn_w = 96.0;
                let btn_h = 22.0;
                let btn_x = rx + (rw - btn_w) * 0.5;
                let btn_y = ry + 192.0;
                draw_nine_slice(
                    q,
                    tex.hd.pill_blue,
                    vp.x(btn_x),
                    vp.y(btn_y),
                    vp.l(btn_w),
                    vp.l(btn_h),
                    vp.l(10.0),
                    vp.l(9.0),
                    if hovered {
                        [1.14, 1.14, 1.14, 1.0]
                    } else {
                        [1.0, 1.0, 1.0, 1.0]
                    },
                );
                draw_hd_text_center(
                    q,
                    tex.hd.ui_font,
                    vp.x(rx + rw * 0.5),
                    vp.y(btn_y + 4.4),
                    vp.l(10.2),
                    t(lang, "menu.add_ai"),
                    [1.0, 1.0, 1.0, 1.0],
                );
                hits.push(UiHitBox {
                    rect: slot_rect,
                    action: MenuHitAction::ToggleAiSlot(idx as u8),
                });
            }
        }
    }

    // 5) BOTTOM-LEFT DEEP ROYAL-SAPPHIRE TRACK CARD (`트랙카드`, `x=94..393, y=279..504`, `299x225`!)
    let tx = 94.0;
    let ty = 279.0;
    let tw = 299.0;
    let th = 225.0;
    let track_hovered = no_modal && menu.is_rect_hovered(vp.rect(tx, ty, tw, th));
    q.push(UiQuad::sprite(
        tex.hd.track_card.id,
        vp.x(tx),
        vp.y(ty),
        vp.l(tw),
        vp.l(th),
        [0.0, 0.0, 1.0, 1.0],
        if track_hovered {
            [1.04, 1.06, 1.10, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        },
    ));
    let cur_tid = menu.current_track_id();
    let is_random = is_random_track_id(cur_tid);
    let meta: Option<&TrackMeta> = if is_random { None } else { catalog.get(cur_tid) };
    let track_folder = meta.map(|m| m.folder.as_str()).unwrap_or(cur_tid);
    let track_label = track_display_label(
        cur_tid,
        meta.map(|m| m.display_name.as_str()).unwrap_or(""),
        lang,
    );
    let track_hdr = if is_random {
        format!(
            "{}  |  {}",
            track_label,
            if menu.current_mode().is_item_mode() {
                t(lang, "menu.all_item_tracks")
            } else {
                t(lang, "menu.all_speed_tracks")
            }
        )
    } else {
        let laps = meta.map(|m| m.laps).unwrap_or(2);
        let diff = meta.map(|m| m.difficulty).unwrap_or(2).clamp(1, 5);
        let stars = "*".repeat(diff as usize);
        format!(
            "{}  |  {}{} {}",
            track_label,
            laps,
            t(lang, "menu.l"),
            stars
        )
    };
    let hdr_base = 13.0f32;
    let hdr_w = measure_hd_text_for(tex.hd.ui_font, vp.l(hdr_base), &track_hdr);
    let hdr_max = vp.l(tw - 14.0);
    let hdr_sz = if hdr_w > hdr_max && hdr_w > 1.0 {
        (hdr_base * (hdr_max / hdr_w)).max(9.0)
    } else {
        hdr_base
    };
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(tx + tw * 0.5),
        vp.y(ty + 14.0 + (hdr_base - hdr_sz) * 0.35),
        vp.l(hdr_sz),
        &track_hdr,
        [1.0, 1.0, 1.0, 1.0],
    );
    let map_px = tx + 8.0;
    let map_py = ty + 40.0;
    let map_pw = tw - 16.0; // 283.0
    let map_ph = th - 48.0; // 177.0
    if let Some(&thumb) = tex
        .thumbs
        .get(&cur_tid.to_ascii_lowercase())
        .or_else(|| tex.thumbs.get(&track_folder.to_ascii_lowercase()))
    {
        q.push(UiQuad::rect(
            vp.x(map_px),
            vp.y(map_py),
            vp.l(map_pw),
            vp.l(map_ph),
            [0.04, 0.09, 0.18, 0.96],
        ));
        let tar = (thumb.width.max(1) as f32) / (thumb.height.max(1) as f32);
        let (dw, dh) = if (map_pw / map_ph) > tar {
            (map_ph * tar, map_ph)
        } else {
            (map_pw, map_pw / tar)
        };
        q.push(UiQuad::sprite(
            thumb.id,
            vp.x(map_px + (map_pw - dw) * 0.5),
            vp.y(map_py + (map_ph - dh) * 0.5),
            vp.l(dw),
            vp.l(dh),
            [0.0, 0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 1.0],
        ));
    } else {
        q.push(UiQuad::rect(
            vp.x(map_px),
            vp.y(map_py),
            vp.l(map_pw),
            vp.l(map_ph),
            [0.08, 0.14, 0.26, 0.90],
        ));
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(tx + tw * 0.5),
            vp.y(map_py + map_ph * 0.45),
            vp.l(14.0),
            t(lang, "menu.click_to_select_track"),
            [0.85, 0.94, 1.0, 1.0],
        );
    }
    // Persistent Track PB & #1 Server Record overlay strip at top of Track Card preview (strictly level-aware!)
    if !is_random {
        let canon_speed = canonical_speed_type(menu.speed_type);
        let lvl_tag = match canon_speed {
            SPEED_CHANNEL_ROOKIE => {
                if lang.starts_with("zh") { "[初级]" } else { "[S1]" }
            }
            SPEED_CHANNEL_L2 => "[L2]",
            _ => "[L1]",
        };
        let pb_opt = menu.current_track_pb_ms();
        let top_opt = menu
            .active_leaderboard
            .as_ref()
            .filter(|lb| {
                lb.track_id.eq_ignore_ascii_case(menu.current_track_id())
                    && canonical_speed_type(lb.speed_type) == canon_speed
            })
            .and_then(|lb| lb.top_records.first());
        let rec_line = match (pb_opt, top_opt) {
            (Some(pb), Some(top)) => format!(
                "{lvl_tag} {} {} | #1 {} {}",
                t(lang, "menu.pb"),
                format_record_ms(pb),
                format_record_ms(top.best_time_ms),
                trunc_str(&top.username.to_ascii_uppercase(), 7)
            ),
            (Some(pb), None) => {
                format!("{lvl_tag} {}: {}", t(lang, "menu.my_best"), format_record_ms(pb))
            }
            (None, Some(top)) => format!(
                "{lvl_tag} {}: {} ({})",
                t(lang, "menu.1_record"),
                format_record_ms(top.best_time_ms),
                trunc_str(&top.username.to_ascii_uppercase(), 8)
            ),
            (None, None) => String::new(),
        };
        if !rec_line.is_empty() {
            q.push(UiQuad::rect(
                vp.x(map_px),
                vp.y(map_py),
                vp.l(map_pw),
                vp.l(20.0),
                [0.03, 0.10, 0.24, 0.80],
            ));
            let base_sz = 9.8f32;
            let est_w = measure_hd_text_for(tex.hd.ui_font, vp.l(base_sz), &rec_line);
            let max_w = vp.l(map_pw - 10.0);
            let sz = if est_w > max_w && est_w > 1.0 {
                (base_sz * (max_w / est_w)).max(7.6)
            } else {
                base_sz
            };
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vp.x(tx + tw * 0.5),
                vp.y(map_py + (20.0 - sz) * 0.5),
                vp.l(sz),
                &rec_line,
                [0.62, 0.96, 1.0, 1.0],
            );
        }
    }
    if menu.is_waiting_for_match() {
        let ban_h = 24.0;
        let ban_y = map_py + map_ph - ban_h;
        q.push(UiQuad::rect(
            vp.x(map_px),
            vp.y(ban_y),
            vp.l(map_pw),
            vp.l(ban_h),
            [0.20, 0.11, 0.02, 0.90],
        ));
        q.push(UiQuad::rect(
            vp.x(map_px),
            vp.y(ban_y),
            vp.l(map_pw),
            vp.l(1.4),
            [1.0, 0.78, 0.24, 0.94],
        ));
        let wait_msg = t(lang, "menu.match_in_progress_waiting_for_next_round");
        let base_sz = 9.8f32;
        let est_w = measure_hd_text_for(tex.hd.ui_font, vp.l(base_sz), wait_msg);
        let max_w = vp.l(map_pw - 12.0);
        let sz = if est_w > max_w && est_w > 1.0 {
            (base_sz * (max_w / est_w)).max(7.6)
        } else {
            base_sz
        };
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(tx + tw * 0.5),
            vp.y(ban_y + (ban_h - sz) * 0.5),
            vp.l(sz),
            wait_msg,
            [1.0, 0.94, 0.72, 1.0],
        );
    } else {
        if is_owner {
            let ct_w = 114.0;
            let ct_h = 23.0;
            let ct_x = tx + tw - ct_w - 11.0;
            let ct_y = ty + th - ct_h - 11.0;
            draw_nine_slice(
                q,
                tex.hd.pill_blue,
                vp.x(ct_x),
                vp.y(ct_y),
                vp.l(ct_w),
                vp.l(ct_h),
                vp.l(10.0),
                vp.l(9.0),
                if track_hovered {
                    [1.14, 1.14, 1.14, 1.0]
                } else {
                    [1.0, 1.0, 1.0, 1.0]
                },
            );
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vp.x(ct_x + ct_w * 0.5),
                vp.y(ct_y + 5.0),
                vp.l(10.2),
                t(lang, "menu.change_track"),
                [1.0, 1.0, 1.0, 1.0],
            );
            hits.push(UiHitBox {
                rect: vp.rect(tx, ty, tw, th),
                action: MenuHitAction::OpenTrackPicker,
            });
        }
    }

    // 6) MODERN ROUNDED SNOW-WHITE CHAT INPUT BAR + GLOSSY SAPPHIRE `SEND` PILL (`y=515..540`)
    let trough_y = 515.0;
    let trough_h = 25.0;
    let input_x = 88.0;
    let input_w = 620.0; // x=88..708
    draw_nine_slice(
        q,
        tex.hd.panel_well_light,
        vp.x(input_x),
        vp.y(trough_y),
        vp.l(input_w),
        vp.l(trough_h),
        vp.l(10.0),
        vp.l(10.0),
        if menu.chat_focused {
            [1.00, 1.03, 1.06, 1.0]
        } else {
            [1.04, 1.04, 1.04, 1.0]
        },
    );
    if menu.chat_focused {
        q.push(UiQuad::rect(
            vp.x(input_x + 8.0),
            vp.y(trough_y + trough_h - 2.2),
            vp.l(input_w - 16.0),
            vp.l(1.6),
            [0.14, 0.56, 0.98, 0.92],
        ));
    }
    hits.push(UiHitBox {
        rect: vp.rect(input_x, trough_y, input_w, trough_h),
        action: MenuHitAction::FocusChatInput,
    });

    if !menu.web_dom_chat {
        let text_x = input_x + 11.0;
        let text_h = 10.5;
        let text_y = trough_y + (trough_h - text_h) * 0.5;
        if !menu.chat_input.is_empty() || menu.chat_focused {
            let display_txt = trunc_str(&menu.chat_input, 50);
            if !display_txt.is_empty() {
                draw_hd_text(
                    q,
                    tex.hd.ui_font_clean,
                    vp.x(text_x),
                    vp.y(text_y),
                    vp.l(text_h),
                    &display_txt,
                    [0.06, 0.14, 0.30, 1.0],
                );
            }
            if menu.chat_focused && ((menu.chat_caret_s * 2.0) as u32) % 2 == 0 {
                let caret_off = if display_txt.is_empty() {
                    0.0
                } else {
                    measure_hd_text_for(tex.hd.ui_font_clean, text_h, &display_txt) + 1.5
                };
                q.push(UiQuad::rect(
                    vp.x(text_x + caret_off),
                    vp.y(trough_y + 5.0),
                    vp.l(1.4),
                    vp.l(trough_h - 10.0),
                    [0.10, 0.44, 0.90, 0.96],
                ));
            }
        } else {
            let placeholder = if let Some(ref err) = menu.status_error {
                err.as_str()
            } else {
                t(lang, "menu.type_a_message_and_press_enter")
            };
            let ph_col = if menu.status_error.is_some() {
                [0.78, 0.10, 0.14, 1.0]
            } else {
                [0.42, 0.50, 0.64, 0.92]
            };
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(text_x),
                vp.y(text_y),
                vp.l(10.5),
                &trunc_str(placeholder, 60),
                ph_col,
            );
        }
    }

    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        714.0,
        515.5,
        64.0,
        24.0,
        tex.hd.pill_blue,
        t(lang, "menu.send"),
        10.5,
        None,
        MenuHitAction::SendChatButton,
    );

    // 7) FLOATING CHARACTER SPEECH BUBBLES (drawn on canvas for native desktop; browser uses full-Unicode DOM bubbles)
    if !menu.web_dom_chat {
        let local_slot = menu.local_slot_id();
        for bubble in &menu.chat_bubbles {
            let alpha = if bubble.elapsed_s > bubble.duration_s - 0.45 {
                ((bubble.duration_s - bubble.elapsed_s) / 0.45).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if bubble.slot == local_slot {
                // Anchor cleanly below Hero's top `[glove] NAME` bar (`y=53..76`) pointing at rider's head!
                draw_speech_bubble(q, tex, vp, hero_x + hero_w * 0.5, hero_y + 74.0, &bubble.text, alpha);
            } else if let Some(pos) = remote_members.iter().position(|m| m.slot == bubble.slot) {
                if let Some(&(rx, ry)) = other_slots.get(pos) {
                    draw_speech_bubble(q, tex, vp, rx + 61.5, ry + 34.0, &bubble.text, alpha);
                }
            }
        }
    }
}

/// Draws crisp Red / Blue Team frame borders & bottom team badge on Waiting Room cards in Team mode.
fn draw_team_card_accent(
    q: &mut Vec<UiQuad>,
    tex: &UiTextures,
    vp: &Vp,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    team: TeamId,
    is_hero: bool,
) {
    let (rim, badge_bg) = match team {
        TeamId::Red => ([0.94, 0.18, 0.22, 0.96], [0.80, 0.12, 0.16, 0.94]),
        TeamId::Blue => ([0.14, 0.56, 1.0, 0.96], [0.08, 0.36, 0.86, 0.94]),
    };
    let bw = 2.5;
    q.push(UiQuad::rect(vp.x(x), vp.y(y), vp.l(w), vp.l(bw), rim));
    q.push(UiQuad::rect(vp.x(x), vp.y(y + h - bw), vp.l(w), vp.l(bw), rim));
    q.push(UiQuad::rect(vp.x(x), vp.y(y), vp.l(bw), vp.l(h), rim));
    q.push(UiQuad::rect(vp.x(x + w - bw), vp.y(y), vp.l(bw), vp.l(h), rim));

    let bh = if is_hero { 19.0 } else { 17.0 };
    let by = y + h - bh - bw;
    q.push(UiQuad::rect(
        vp.x(x + bw),
        vp.y(by),
        vp.l(w - bw * 2.0),
        vp.l(bh),
        badge_bg,
    ));
    q.push(UiQuad::rect(
        vp.x(x + bw),
        vp.y(by),
        vp.l(w - bw * 2.0),
        vp.l(1.2),
        [1.0, 1.0, 1.0, 0.45],
    ));
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(x + w * 0.5),
        vp.y(by + if is_hero { 4.0 } else { 3.5 }),
        vp.l(if is_hero { 11.0 } else { 9.5 }),
        if is_hero {
            team.label()
        } else {
            team.short_label()
        },
        [1.0, 1.0, 1.0, 1.0],
    );
}

/// Formats a Unix epoch timestamp (seconds) into `"YYYY-MM-DD HH:MM"` in the player's local
/// timezone (`tz_offset_secs` seconds east of UTC). Returns `"--"` if unset.
pub fn format_record_created_at(unix_secs: i64, tz_offset_secs: i32) -> String {
    if unix_secs <= 0 {
        return "--".to_string();
    }
    let local = unix_secs.saturating_add(tz_offset_secs as i64);
    let days = local.div_euclid(86_400);
    let secs_of_day = local.rem_euclid(86_400);
    let hour = secs_of_day / 3600;
    let min = (secs_of_day % 3600) / 60;
    // Howard Hinnant's exact civil-from-days proleptic Gregorian calendar conversion.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02} {hour:02}:{min:02}")
}

fn build_time_attack_screen(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    catalog: &TrackCatalog,
    tex: &UiTextures,
    vp: &Vp,
) {
    let lang = menu.lang.as_str();
    let no_modal =
        menu.modal == RoomModal::None && !menu.audio_popup_open && !menu.graphics_popup_open;
    let canon_speed = canonical_speed_type(menu.speed_type);
    let lvl_tag = match canon_speed {
        SPEED_CHANNEL_ROOKIE => {
            if lang.starts_with("zh") {
                "[初级]"
            } else {
                "[S1]"
            }
        }
        SPEED_CHANNEL_L2 => "[L2]",
        _ => "[L1]",
    };

    // 1) Top Royal-Sapphire Header Bar (`y=12..42`)
    let header_title = format!("{} · {lvl_tag}", t(lang, "menu.ta.title"));
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(400.0),
        vp.y(19.5),
        vp.l(14.5),
        &header_title,
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_header_currency_chips(q, menu, tex, vp);

    let cur_tid = menu.current_track_id();
    let meta = catalog.get(cur_tid);
    let track_folder = meta.map(|m| m.folder.as_str()).unwrap_or(cur_tid);
    let track_label = track_display_label(
        cur_tid,
        meta.map(|m| m.display_name.as_str()).unwrap_or(""),
        lang,
    );

    // 2) Top Action Strip (`y=48..78`): Track Picker + Level Tabs (S1 / L2 / L1) + Refresh + Garage
    let track_btn_label = trunc_str(&track_label, 18);
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        18.0,
        48.0,
        236.0,
        30.0,
        tex.hd.pill_blue,
        &track_btn_label,
        10.5,
        Some(tex.hd.icon_track),
        MenuHitAction::OpenTrackPicker,
    );

    let lic_lvl = menu.local_license_level();
    let unlock_all = menu.local_unlock_all();
    for (idx, &ch_speed) in SPEED_CHANNELS.iter().enumerate() {
        let bx = 260.0 + idx as f32 * 71.0;
        let bw = 66.0;
        let bh = 30.0;
        let active = canon_speed == ch_speed;
        let allowed = can_enter_speed_channel(lic_lvl, unlock_all, ch_speed);
        let pill = if active {
            tex.hd.pill_gold
        } else if allowed {
            tex.hd.pill_blue
        } else {
            tex.hd.pill_disabled
        };
        let tab_lbl = match ch_speed {
            SPEED_CHANNEL_ROOKIE => {
                if lang.starts_with("zh") {
                    "初级"
                } else {
                    "ROOKIE"
                }
            }
            SPEED_CHANNEL_L2 => "L2",
            _ => "L1",
        };
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            bx,
            48.0,
            bw,
            bh,
            pill,
            tab_lbl,
            10.2,
            if allowed {
                None
            } else {
                Some(tex.hd.kart_lock_badge)
            },
            MenuHitAction::PickSpeedChannel(ch_speed),
        );
    }

    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        474.0,
        48.0,
        36.0,
        30.0,
        tex.hd.pill_silver,
        "",
        10.0,
        Some(tex.hd.icon_refresh),
        MenuHitAction::RefreshLeaderboard,
    );

    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        518.0,
        48.0,
        129.0,
        30.0,
        tex.hd.pill_blue,
        t(lang, "menu.change_kart"),
        10.4,
        Some(tex.hd.icon_kart),
        MenuHitAction::OpenKartPicker,
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        653.0,
        48.0,
        129.0,
        30.0,
        tex.hd.pill_blue,
        t(lang, "menu.change_rider"),
        10.4,
        Some(tex.hd.icon_char),
        MenuHitAction::OpenCharPicker,
    );

    // 3) LEFT ZONE (`x=18..510, y=86..540`): Level-Aware Top 10 Leaderboard (12px inside panel_chrome)
    draw_nine_slice(
        q,
        tex.hd.panel_well_light,
        vp.x(18.0),
        vp.y(86.0),
        vp.l(492.0),
        vp.l(454.0),
        vp.l(16.0),
        vp.l(16.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(25.0),
        vp.y(93.0),
        vp.l(478.0),
        vp.l(25.0),
        vp.l(12.0),
        vp.l(9.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    let lb_hdr = format!("{lvl_tag} {}", t(lang, "menu.ta.top10"));
    draw_hd_text(
        q,
        tex.hd.ui_font,
        vp.x(35.0),
        vp.y(99.5),
        vp.l(11.4),
        &lb_hdr,
        [1.0, 0.96, 0.72, 1.0],
    );
    let pb_ms = menu.current_track_pb_ms();
    let (hdr_shadow_txt, hdr_shadow_col) = match &menu.shadow_mode {
        ShadowMode::Rival {
            rank,
            username,
            best_time_ms,
            ..
        } => (
            format!(
                "{}: #{} {} {}",
                t(lang, "menu.ta.shadow_current"),
                rank,
                trunc_str(&username.to_ascii_uppercase(), 10),
                format_record_ms(*best_time_ms)
            ),
            [1.0, 0.90, 0.40, 1.0],
        ),
        ShadowMode::Pb => {
            let pb_txt = match pb_ms {
                Some(ms) => format!("{} {}", t(lang, "menu.ta.shadow_my_pb"), format_record_ms(ms)),
                None => t(lang, "menu.ta.shadow_my_pb").to_string(),
            };
            (
                format!("{}: {pb_txt}", t(lang, "menu.ta.shadow_current")),
                [0.64, 0.96, 1.0, 1.0],
            )
        }
        ShadowMode::Off => (
            format!("{}: {}", t(lang, "menu.ta.shadow_current"), t(lang, "menu.ta.shadow_off")),
            [0.82, 0.90, 1.0, 0.92],
        ),
    };
    draw_hd_text_right(
        q,
        tex.hd.ui_font,
        vp.x(494.0),
        vp.y(100.5),
        vp.l(9.2),
        &hdr_shadow_txt,
        hdr_shadow_col,
    );

    // Column Header Strip (`x=25..503, y=121..141`)
    q.push(UiQuad::rect(
        vp.x(25.0),
        vp.y(121.0),
        vp.l(478.0),
        vp.l(20.0),
        [0.10, 0.21, 0.42, 0.94],
    ));
    let hdr_col = [0.86, 0.94, 1.0, 0.98];
    let hdr_y = 126.0;
    let hdr_sz = 9.0;
    draw_hd_text(q, tex.hd.ui_font, vp.x(30.0), vp.y(hdr_y), vp.l(hdr_sz), t(lang, "menu.ta.col_rank"), hdr_col);
    draw_hd_text(q, tex.hd.ui_font, vp.x(54.0), vp.y(hdr_y), vp.l(hdr_sz), t(lang, "menu.ta.col_rider"), hdr_col);
    draw_hd_text(q, tex.hd.ui_font, vp.x(132.0), vp.y(hdr_y), vp.l(hdr_sz), t(lang, "menu.ta.col_kart"), hdr_col);
    draw_hd_text(q, tex.hd.ui_font, vp.x(220.0), vp.y(hdr_y), vp.l(hdr_sz), t(lang, "menu.ta.col_time"), hdr_col);
    draw_hd_text(q, tex.hd.ui_font, vp.x(278.0), vp.y(hdr_y), vp.l(hdr_sz), t(lang, "menu.ta.col_created"), hdr_col);
    draw_hd_text_right(q, tex.hd.ui_font, vp.x(495.0), vp.y(hdr_y), vp.l(hdr_sz), t(lang, "menu.ta.col_shadow"), hdr_col);

    // Active matching level-aware leaderboard
    let matching_lb = menu.active_leaderboard.as_ref().filter(|lb| {
        lb.track_id.eq_ignore_ascii_case(cur_tid) && canonical_speed_type(lb.speed_type) == canon_speed
    });
    let top_records: &[kr_store::TrackLeaderboardEntry] = matching_lb
        .map(|lb| lb.top_records.as_slice())
        .unwrap_or(&[]);

    // 10 Top Record Rows (`y=144..529`, each 35px tall + 3.5px gap -> comfortably inside `y=540`)
    let row_x = 25.0;
    let row_w = 478.0;
    let row_h = 35.0;
    let row_step = 38.5;
    for i in 0..10usize {
        let ry = 144.0 + i as f32 * row_step;
        let row_rect = vp.rect(row_x, ry, row_w, row_h);
        if let Some(entry) = top_records.get(i) {
            let is_selected = matches!(
                &menu.shadow_mode,
                ShadowMode::Rival { run_id, .. } if *run_id == entry.run_id
            );
            let is_me = entry.username.eq_ignore_ascii_case(&menu.rider_name);
            let race_act = MenuHitAction::SelectShadowRival {
                run_id: entry.run_id,
                rank: entry.rank,
                username: entry.username.clone(),
                best_time_ms: entry.best_time_ms,
            };
            let watch_act = MenuHitAction::WatchShadowRival {
                run_id: entry.run_id,
                rank: entry.rank,
                username: entry.username.clone(),
                best_time_ms: entry.best_time_ms,
            };
            let race_hovered = entry.has_ghost
                && no_modal
                && menu.hover_action.as_ref() == Some(&race_act);
            let watch_hovered = entry.has_ghost
                && no_modal
                && menu.hover_action.as_ref() == Some(&watch_act);

            let row_bg = if is_selected {
                [1.00, 0.93, 0.68, 0.98]
            } else if race_hovered || watch_hovered {
                [0.86, 0.95, 1.00, 0.98]
            } else if i % 2 == 0 {
                [0.98, 0.99, 1.00, 0.96]
            } else {
                [0.91, 0.95, 0.99, 0.96]
            };
            q.push(UiQuad::rect(row_rect[0], row_rect[1], row_rect[2], row_rect[3], row_bg));

            if is_selected {
                let b = 1.6;
                let rim = [0.92, 0.60, 0.06, 1.0];
                q.push(UiQuad::rect(vp.x(row_x), vp.y(ry), vp.l(row_w), vp.l(b), rim));
                q.push(UiQuad::rect(vp.x(row_x), vp.y(ry + row_h - b), vp.l(row_w), vp.l(b), rim));
                q.push(UiQuad::rect(vp.x(row_x), vp.y(ry), vp.l(b), vp.l(row_h), rim));
                q.push(UiQuad::rect(vp.x(row_x + row_w - b), vp.y(ry), vp.l(b), vp.l(row_h), rim));
            } else if race_hovered || watch_hovered {
                let b = 1.3;
                let rim = [0.16, 0.68, 0.98, 0.92];
                q.push(UiQuad::rect(vp.x(row_x), vp.y(ry), vp.l(row_w), vp.l(b), rim));
                q.push(UiQuad::rect(vp.x(row_x), vp.y(ry + row_h - b), vp.l(row_w), vp.l(b), rim));
            } else if is_me {
                q.push(UiQuad::rect(
                    vp.x(row_x),
                    vp.y(ry),
                    vp.l(3.0),
                    vp.l(row_h),
                    [0.12, 0.62, 0.96, 0.96],
                ));
            }

            // Rank (#1 gold, #2 silver, #3 bronze, #4..#10 slate)
            let rank_str = format!("#{}", entry.rank);
            let rank_col = match entry.rank {
                1 => [0.85, 0.54, 0.02, 1.0],
                2 => [0.42, 0.48, 0.58, 1.0],
                3 => [0.72, 0.40, 0.14, 1.0],
                _ => [0.22, 0.30, 0.46, 0.94],
            };
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(30.0),
                vp.y(ry + 11.5),
                vp.l(10.6),
                &rank_str,
                rank_col,
            );

            // Rider name (fit cleanly inside 74px)
            let rider_disp = trunc_str(&entry.username, 10);
            let rider_base = 10.0f32;
            let rider_w = measure_hd_text_for(tex.hd.ui_font_clean, vp.l(rider_base), &rider_disp);
            let rider_sz = if rider_w > vp.l(74.0) && rider_w > 1.0 {
                (rider_base * (vp.l(74.0) / rider_w)).max(7.6)
            } else {
                rider_base
            };
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(54.0),
                vp.y(ry + (row_h - rider_sz) * 0.5),
                vp.l(rider_sz),
                &rider_disp,
                if is_me {
                    [0.04, 0.34, 0.78, 1.0]
                } else {
                    [0.06, 0.14, 0.28, 1.0]
                },
            );

            // Kart display name (localized, fit cleanly inside 84px)
            let kart_lbl = kart_display_name(&entry.kart_folder, lang);
            let kart_disp = trunc_str(&kart_lbl, 9);
            let kart_base = 9.5f32;
            let kart_w = measure_hd_text_for(tex.hd.ui_font_clean, vp.l(kart_base), &kart_disp);
            let kart_sz = if kart_w > vp.l(84.0) && kart_w > 1.0 {
                (kart_base * (vp.l(84.0) / kart_w)).max(7.2)
            } else {
                kart_base
            };
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(132.0),
                vp.y(ry + (row_h - kart_sz) * 0.5),
                vp.l(kart_sz),
                &kart_disp,
                [0.14, 0.28, 0.52, 0.96],
            );

            // Record Time (`MM:SS.cc`)
            let time_str = format_record_ms(entry.best_time_ms);
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(220.0),
                vp.y(ry + 11.8),
                vp.l(9.8),
                &time_str,
                if entry.rank == 1 {
                    [0.74, 0.42, 0.02, 1.0]
                } else {
                    [0.06, 0.16, 0.34, 1.0]
                },
            );

            // Created Timestamp (`YYYY-MM-DD HH:MM` in player local timezone)
            let created_str = format_record_created_at(entry.updated_at, menu.tz_offset_secs);
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(278.0),
                vp.y(ry + 13.0),
                vp.l(8.0),
                &created_str,
                [0.26, 0.35, 0.50, 0.92],
            );

            if entry.has_ghost {
                // Row background clicks toggle Challenge (`挑战`)
                hits.push(UiHitBox {
                    rect: row_rect,
                    action: race_act.clone(),
                });

                // Challenge pill (`x=388..441, w=53, h=22`)
                let rx_b = 388.0;
                let by = ry + (row_h - 22.0) * 0.5;
                let rw_b = 53.0;
                let bh = 22.0;
                let (r_bg, r_fg, r_lbl) = if is_selected {
                    ([0.88, 0.54, 0.04, 1.0], [1.0, 1.0, 1.0, 1.0], t(lang, "menu.ta.shadow_active"))
                } else {
                    (
                        if race_hovered {
                            [0.08, 0.58, 0.94, 1.0]
                        } else {
                            [0.14, 0.44, 0.78, 0.96]
                        },
                        [0.98, 0.99, 1.0, 1.0],
                        t(lang, "menu.ta.shadow_ready"),
                    )
                };
                q.push(UiQuad::rect(vp.x(rx_b), vp.y(by), vp.l(rw_b), vp.l(bh), r_bg));
                draw_hd_text_center(
                    q,
                    tex.hd.ui_font,
                    vp.x(rx_b + rw_b * 0.5),
                    vp.y(by + 6.0),
                    vp.l(8.6),
                    r_lbl,
                    r_fg,
                );

                // First-person Watch Replay pill (`x=445..498, w=53, h=22`)
                let wx_b = 445.0;
                let ww_b = 53.0;
                let w_rect = vp.rect(wx_b, by, ww_b, bh);
                let w_bg = if watch_hovered {
                    [0.10, 0.68, 0.50, 1.0]
                } else {
                    [0.12, 0.54, 0.40, 0.96]
                };
                q.push(UiQuad::rect(w_rect[0], w_rect[1], w_rect[2], w_rect[3], w_bg));
                draw_hd_text_center(
                    q,
                    tex.hd.ui_font,
                    vp.x(wx_b + ww_b * 0.5),
                    vp.y(by + 6.0),
                    vp.l(8.6),
                    t(lang, "menu.ta.watch"),
                    [0.98, 1.0, 0.99, 1.0],
                );
                // Pushed AFTER `row_rect` so clicks on `观看` win hit-test priority!
                hits.push(UiHitBox {
                    rect: w_rect,
                    action: watch_act,
                });
            } else {
                let bx = 434.0;
                let by = ry + (row_h - 22.0) * 0.5;
                let bw = 64.0;
                let bh = 22.0;
                q.push(UiQuad::rect(
                    vp.x(bx),
                    vp.y(by),
                    vp.l(bw),
                    vp.l(bh),
                    [0.78, 0.83, 0.90, 0.88],
                ));
                draw_hd_text_center(
                    q,
                    tex.hd.ui_font,
                    vp.x(bx + bw * 0.5),
                    vp.y(by + 6.0),
                    vp.l(8.6),
                    t(lang, "menu.ta.shadow_none"),
                    [0.36, 0.42, 0.52, 0.92],
                );
            }
        } else {
            // Subtle empty leaderboard slot
            q.push(UiQuad::rect(
                row_rect[0],
                row_rect[1],
                row_rect[2],
                row_rect[3],
                if i % 2 == 0 {
                    [0.92, 0.95, 0.98, 0.62]
                } else {
                    [0.88, 0.92, 0.97, 0.54]
                },
            ));
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(30.0),
                vp.y(ry + 12.0),
                vp.l(9.6),
                &format!("#{}", i + 1),
                [0.48, 0.56, 0.68, 0.72],
            );
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(54.0),
                vp.y(ry + 12.5),
                vp.l(9.2),
                "---",
                [0.52, 0.60, 0.72, 0.68],
            );
        }
    }

    if top_records.is_empty() {
        draw_nine_slice(
            q,
            tex.hd.panel_sapphire,
            vp.x(134.0),
            vp.y(304.0),
            vp.l(260.0),
            vp.l(52.0),
            vp.l(14.0),
            vp.l(14.0),
            [1.0, 1.0, 1.0, 0.94],
        );
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(264.0),
            vp.y(323.0),
            vp.l(12.2),
            t(lang, "menu.ta.no_records"),
            [0.90, 0.96, 1.0, 0.98],
        );
    }

    // 4) RIGHT ZONE (`x=518..782, y=86..540`, exact bottom alignment with Left Leaderboard):
    //    Container 2: Map Selector + My Character & Kart Showcase, Container 3: Start Button
    let tx = 518.0;
    let ty = 86.0;
    let tw = 264.0;
    let th = 186.0;
    let track_hovered = no_modal && menu.is_rect_hovered(vp.rect(tx, ty, tw, th));
    q.push(UiQuad::sprite(
        tex.hd.track_card.id,
        vp.x(tx),
        vp.y(ty),
        vp.l(tw),
        vp.l(th),
        [0.0, 0.0, 1.0, 1.0],
        if track_hovered {
            [1.04, 1.06, 1.10, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        },
    ));
    let laps = meta.map(|m| m.laps).unwrap_or(2);
    let diff = meta.map(|m| m.difficulty).unwrap_or(2).clamp(1, 5);
    let stars = "*".repeat(diff as usize);
    let track_hdr = format!("{track_label} | {laps}{} {stars}", t(lang, "menu.l"));
    let hdr_base = 11.4f32;
    let hdr_w = measure_hd_text_for(tex.hd.ui_font, vp.l(hdr_base), &track_hdr);
    let hdr_max = vp.l(tw - 14.0);
    let hdr_sz = if hdr_w > hdr_max && hdr_w > 1.0 {
        (hdr_base * (hdr_max / hdr_w)).max(8.2)
    } else {
        hdr_base
    };
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(tx + tw * 0.5),
        vp.y(ty + 11.0 + (hdr_base - hdr_sz) * 0.35),
        vp.l(hdr_sz),
        &track_hdr,
        [1.0, 1.0, 1.0, 1.0],
    );
    let map_px = tx + 8.0;
    let map_py = ty + 34.0;
    let map_pw = tw - 16.0;
    let map_ph = th - 42.0;
    if let Some(&thumb) = tex
        .thumbs
        .get(&cur_tid.to_ascii_lowercase())
        .or_else(|| tex.thumbs.get(&track_folder.to_ascii_lowercase()))
    {
        q.push(UiQuad::rect(
            vp.x(map_px),
            vp.y(map_py),
            vp.l(map_pw),
            vp.l(map_ph),
            [0.04, 0.09, 0.18, 0.96],
        ));
        let tar = (thumb.width.max(1) as f32) / (thumb.height.max(1) as f32);
        let (dw, dh) = if (map_pw / map_ph) > tar {
            (map_ph * tar, map_ph)
        } else {
            (map_pw, map_pw / tar)
        };
        q.push(UiQuad::sprite(
            thumb.id,
            vp.x(map_px + (map_pw - dw) * 0.5),
            vp.y(map_py + (map_ph - dh) * 0.5),
            vp.l(dw),
            vp.l(dh),
            [0.0, 0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 1.0],
        ));
    } else {
        q.push(UiQuad::rect(
            vp.x(map_px),
            vp.y(map_py),
            vp.l(map_pw),
            vp.l(map_ph),
            [0.08, 0.14, 0.26, 0.90],
        ));
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(tx + tw * 0.5),
            vp.y(map_py + map_ph * 0.44),
            vp.l(12.0),
            t(lang, "menu.click_to_select_track"),
            [0.85, 0.94, 1.0, 1.0],
        );
    }
    if let Some(pb) = pb_ms {
        q.push(UiQuad::rect(
            vp.x(map_px),
            vp.y(map_py),
            vp.l(map_pw),
            vp.l(18.0),
            [0.03, 0.10, 0.24, 0.80],
        ));
        let pb_line = format!("{lvl_tag} {}: {}", t(lang, "menu.my_best"), format_record_ms(pb));
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(tx + tw * 0.5),
            vp.y(map_py + 4.0),
            vp.l(9.4),
            &pb_line,
            [0.62, 0.96, 1.0, 1.0],
        );
    }
    let ct_w = 104.0;
    let ct_h = 22.0;
    let ct_x = tx + tw - ct_w - 10.0;
    let ct_y = ty + th - ct_h - 10.0;
    draw_nine_slice(
        q,
        tex.hd.pill_blue,
        vp.x(ct_x),
        vp.y(ct_y),
        vp.l(ct_w),
        vp.l(ct_h),
        vp.l(10.0),
        vp.l(8.0),
        if track_hovered {
            [1.14, 1.14, 1.14, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        },
    );
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(ct_x + ct_w * 0.5),
        vp.y(ct_y + 5.0),
        vp.l(9.6),
        t(lang, "menu.change_track"),
        [1.0, 1.0, 1.0, 1.0],
    );
    hits.push(UiHitBox {
        rect: vp.rect(tx, ty, tw, th),
        action: MenuHitAction::OpenTrackPicker,
    });

    // 3D Rider & Kart Showcase (`x=518, y=278, w=264, h=192`)
    let sx = 518.0;
    let sy = 278.0;
    let sw = 264.0;
    let sh = 192.0;
    draw_nine_slice(
        q,
        tex.hd.panel_sapphire,
        vp.x(sx),
        vp.y(sy),
        vp.l(sw),
        vp.l(sh),
        vp.l(16.0),
        vp.l(16.0),
        [1.0, 1.0, 1.0, 0.98],
    );
    let my_glove = menu.local_glove();
    let my_char = menu.current_char_name().to_string();
    let my_kart = menu.current_kart_dir().to_string();
    draw_glove_icon(q, tex, vp, sx + 12.0, sy + 10.0, 20.0, my_glove.glove_asset);
    draw_hd_text(
        q,
        tex.hd.ui_font,
        vp.x(sx + 38.0),
        vp.y(sy + 13.0),
        vp.l(11.4),
        &trunc_str(&menu.rider_name.to_ascii_uppercase(), 14),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_rider_kart_portrait(
        q,
        tex,
        vp,
        sx + sw * 0.5,
        sy + 101.0,
        134.0,
        134.0,
        &my_char,
        &my_kart,
        false,
    );
    let loadout_line = format!(
        "{}  |  {}",
        trunc_str(&char_display_name(&my_char, lang), 9),
        trunc_str(&kart_display_name(&my_kart, lang), 12)
    );
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(sx + sw * 0.5),
        vp.y(sy + sh - 21.0),
        vp.l(9.8),
        &loadout_line,
        [0.86, 0.95, 1.0, 0.98],
    );
    hits.push(UiHitBox {
        rect: vp.rect(sx, sy, sw, sh),
        action: MenuHitAction::OpenKartPicker,
    });

    // START BUTTON (`开始` / `START`, `x=518, y=476, w=264, h=64`, bottom=540 matches Left Leaderboard!)
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        518.0,
        476.0,
        264.0,
        64.0,
        tex.hd.pill_emerald,
        t(lang, "menu.ta.start"),
        16.0,
        Some(tex.hd.icon_start),
        MenuHitAction::StartTimeAttack,
    );
}

fn build_bottom_taskbar(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
) {
    // Silky brushed pearl-silver KartRider bottom toolbar (`y=564..596`, Retina metallic gradient)
    q.push(UiQuad::sprite(
        tex.hd.taskbar_chrome.id,
        vp.x(0.0),
        vp.y(564.0),
        vp.l(800.0),
        vp.l(32.0),
        [0.0, 0.0, 1.0, 1.0],
        [1.0, 1.0, 1.0, 1.0],
    ));

    let lang = menu.lang.as_str();
    if matches!(menu.screen, MenuScreen::Room | MenuScreen::TimeAttack) {
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            16.0,
            568.0,
            78.0,
            24.0,
            tex.hd.pill_silver,
            t(lang, "menu.lobby"),
            10.2,
            None,
            MenuHitAction::LeaveToLobby,
        );
        if let Some(ref note) = menu.status_notice {
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(104.0),
                vp.y(574.0),
                vp.l(10.5),
                &trunc_str(&note.to_ascii_uppercase(), 70),
                [0.10, 0.20, 0.40, 0.96],
            );
        }
    } else {
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            16.0,
            568.0,
            88.0,
            24.0,
            tex.hd.pill_red,
            t(lang, "menu.sign_out"),
            10.5,
            None,
            MenuHitAction::SignOut,
        );
        let footer = if menu.server_connected {
            format!(
                "{} {}",
                t(lang, "menu.signed_in_as"),
                menu.rider_name.to_ascii_uppercase()
            )
        } else {
            t(lang, "menu.offline_mode").to_string()
        };
        draw_hd_text(
            q,
            tex.hd.ui_font_clean,
            vp.x(116.0),
            vp.y(574.0),
            vp.l(10.5),
            &trunc_str(&footer, 48),
            [0.16, 0.22, 0.34, 0.92],
        );
    }

    // Graphics & Performance Settings button right beside the Volume button (`x=726`, Volume at `x=758`)
    draw_icon_pill_button(
        q,
        hits,
        menu,
        vp,
        726.0,
        568.0,
        26.0,
        24.0,
        if menu.graphics_popup_open || menu.graphics.needs_reload {
            tex.hd.pill_gold
        } else {
            tex.hd.pill_blue
        },
        Some(tex.hd.icon_settings),
        MenuHitAction::ToggleGraphicsPopup,
    );

    let spk_icon = if menu.audio_enabled && menu.master_volume > 0.01 {
        Some(tex.hd.icon_speaker)
    } else {
        Some(tex.hd.icon_speaker_muted)
    };
    draw_icon_pill_button(
        q,
        hits,
        menu,
        vp,
        758.0,
        568.0,
        26.0,
        24.0,
        if menu.audio_popup_open {
            tex.hd.pill_gold
        } else if menu.audio_enabled {
            tex.hd.pill_blue
        } else {
            tex.hd.pill_silver
        },
        spk_icon,
        MenuHitAction::ToggleAudioPopup,
    );
}

fn build_audio_popup(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
) {
    // Classic KartRider silver/cobalt Audio Adjusting Bar popup anchored above bottom-right Audio button.
    let px = 542.0;
    let py = 424.0;
    let pw = 244.0;
    let ph = 138.0;
    draw_nine_slice(
        q,
        tex.hd.panel_chrome,
        vp.x(px),
        vp.y(py),
        vp.l(pw),
        vp.l(ph),
        vp.l(16.0),
        vp.l(16.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(px + 8.0),
        vp.y(py + 7.0),
        vp.l(pw - 16.0),
        vp.l(24.0),
        vp.l(12.0),
        vp.l(8.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    let lang = menu.lang.as_str();
    draw_hd_text(
        q,
        tex.hd.ui_font,
        vp.x(px + 18.0),
        vp.y(py + 13.0),
        vp.l(11.5),
        t(lang, "menu.sound_adjustment"),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        px + pw - 36.0,
        py + 9.0,
        24.0,
        20.0,
        tex.hd.pill_silver,
        "X",
        10.5,
        None,
        MenuHitAction::ToggleAudioPopup,
    );

    let channels = [
        (
            0u8,
            t(lang, "menu.master"),
            menu.master_volume,
            !menu.audio_enabled,
            MenuHitAction::ToggleMasterMute,
        ),
        (
            1u8,
            t(lang, "menu.bgm"),
            menu.bgm_volume,
            menu.bgm_muted || !menu.audio_enabled,
            MenuHitAction::ToggleBgmMute,
        ),
        (
            2u8,
            t(lang, "menu.sfx"),
            menu.sfx_volume,
            menu.sfx_muted || !menu.audio_enabled,
            MenuHitAction::ToggleSfxMute,
        ),
    ];

    let track_x = px + 68.0;
    let track_w = 112.0;
    let track_h = 12.0;
    for (i, (ch_id, label, vol, muted, mute_action)) in channels.into_iter().enumerate() {
        let row_y = py + 42.0 + i as f32 * 31.0;
        draw_hd_text(
            q,
            tex.hd.ui_font_clean,
            vp.x(px + 14.0),
            vp.y(row_y + 3.0),
            vp.l(10.5),
            label,
            [0.06, 0.12, 0.26, 1.0],
        );

        let ratio = if muted { 0.0 } else { vol.clamp(0.0, 1.0) };
        // Metallic sunken slider groove (`dialog/optionDialog` jaebar scrollbar style)
        q.push(UiQuad::rect(
            vp.x(track_x),
            vp.y(row_y + 4.0),
            vp.l(track_w),
            vp.l(track_h),
            [0.08, 0.14, 0.28, 0.96],
        ));
        q.push(UiQuad::rect(
            vp.x(track_x + 1.5),
            vp.y(row_y + 5.5),
            vp.l(track_w - 3.0),
            vp.l(track_h - 3.0),
            [0.16, 0.26, 0.44, 0.96],
        ));
        let fill_w = (track_w - 3.0) * ratio;
        if fill_w > 0.5 {
            q.push(UiQuad::rect(
                vp.x(track_x + 1.5),
                vp.y(row_y + 5.5),
                vp.l(fill_w),
                vp.l(track_h - 3.0),
                if muted {
                    [0.45, 0.50, 0.58, 0.9]
                } else {
                    [0.16, 0.72, 1.0, 1.0]
                },
            ));
        }
        // Metallic KartRider slider thumb knob (`DefaultHorizonScrollButton`)
        let knob_w = 12.0;
        let knob_x = track_x + ratio * (track_w - knob_w);
        q.push(UiQuad::rect(
            vp.x(knob_x),
            vp.y(row_y + 1.0),
            vp.l(knob_w),
            vp.l(track_h + 6.0),
            [0.12, 0.22, 0.42, 1.0],
        ));
        q.push(UiQuad::rect(
            vp.x(knob_x + 1.5),
            vp.y(row_y + 2.5),
            vp.l(knob_w - 3.0),
            vp.l(track_h + 3.0),
            [0.92, 0.96, 1.0, 1.0],
        ));
        hits.push(UiHitBox {
            rect: vp.rect(track_x - 3.0, row_y - 2.0, track_w + 6.0, track_h + 12.0),
            action: MenuHitAction::AudioSliderTrack(ch_id),
        });

        let state_lbl = if muted {
            t(lang, "menu.off")
        } else {
            t(lang, "menu.on")
        };
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            px + 188.0,
            row_y,
            44.0,
            20.0,
            if muted {
                tex.hd.pill_silver
            } else {
                tex.hd.pill_blue
            },
            state_lbl,
            9.5,
            None,
            mute_action,
        );
    }
}

fn build_graphics_popup(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
) {
    let lang = menu.lang.as_str();
    let gfx = &menu.graphics;
    let is_web = gfx.is_web;
    let row_count: usize = if is_web { 9 } else { 6 };
    let row_step = 28.0f32;
    let status_h = if gfx.active_summary.is_empty() { 0.0 } else { 22.0 };
    let pw = 342.0f32;
    let ph = 38.0 + status_h + row_count as f32 * row_step + 38.0;
    let px = 786.0 - pw;
    let py = (562.0 - ph).max(42.0);

    // Absorb interior clicks so clicks on panel chrome do not hit lobby/room cards behind it.
    hits.push(UiHitBox {
        rect: vp.rect(px, py, pw, ph),
        action: MenuHitAction::ConsumeGraphicsPopup,
    });

    draw_nine_slice(
        q,
        tex.hd.panel_chrome,
        vp.x(px),
        vp.y(py),
        vp.l(pw),
        vp.l(ph),
        vp.l(16.0),
        vp.l(16.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(px + 8.0),
        vp.y(py + 7.0),
        vp.l(pw - 16.0),
        vp.l(24.0),
        vp.l(12.0),
        vp.l(8.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_hd_text(
        q,
        tex.hd.ui_font,
        vp.x(px + 18.0),
        vp.y(py + 13.0),
        vp.l(11.5),
        t(lang, "menu.graphics_settings"),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        px + pw - 36.0,
        py + 9.0,
        24.0,
        20.0,
        tex.hd.pill_silver,
        "X",
        10.5,
        None,
        MenuHitAction::ToggleGraphicsPopup,
    );

    let mut cur_y = py + 36.0;
    if !gfx.active_summary.is_empty() {
        let sx = px + 12.0;
        let sw = pw - 24.0;
        let sh = 18.0;
        q.push(UiQuad::rect(
            vp.x(sx),
            vp.y(cur_y),
            vp.l(sw),
            vp.l(sh),
            [0.05, 0.14, 0.30, 0.90],
        ));
        let base_sz = 8.8f32;
        let est_w = measure_hd_text_for(tex.hd.ui_font_clean, vp.l(base_sz), &gfx.active_summary);
        let max_w = vp.l(sw - 10.0);
        let sz = if est_w > max_w && est_w > 1.0 {
            (base_sz * (max_w / est_w)).max(7.2)
        } else {
            base_sz
        };
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(sx + sw * 0.5),
            vp.y(cur_y + (sh - sz) * 0.5),
            vp.l(sz),
            &gfx.active_summary,
            [0.62, 0.95, 1.0, 1.0],
        );
        cur_y += status_h;
    }

    let opt_x0 = px + 102.0;
    let opt_total_w = pw - 114.0; // 228 px
    let opt_h = 21.0;
    let opt_gap = 4.0;

    // Helper closure to render a labelled segmented option row.
    let mut draw_row = |label: &str, opts: &[(&str, bool, MenuHitAction)], row_y: f32| {
        let lbl_sz = 9.8f32;
        let lbl_est = measure_hd_text_for(tex.hd.ui_font_clean, vp.l(lbl_sz), label);
        let lbl_max = vp.l(84.0);
        let lsz = if lbl_est > lbl_max && lbl_est > 1.0 {
            (lbl_sz * (lbl_max / lbl_est)).max(8.0)
        } else {
            lbl_sz
        };
        draw_hd_text(
            q,
            tex.hd.ui_font_clean,
            vp.x(px + 13.0),
            vp.y(row_y + (opt_h - lsz) * 0.5),
            vp.l(lsz),
            label,
            [0.06, 0.13, 0.28, 1.0],
        );
        let count = opts.len().max(1);
        let btn_w = (opt_total_w - opt_gap * (count - 1) as f32) / count as f32;
        for (idx, (olbl, active, action)) in opts.iter().enumerate() {
            let bx = opt_x0 + idx as f32 * (btn_w + opt_gap);
            let pill = if *active {
                tex.hd.pill_cyan
            } else {
                tex.hd.pill_silver
            };
            let base_t = 9.2f32;
            let tw_est = measure_hd_text_for(tex.hd.ui_font, vp.l(base_t), olbl);
            let tw_max = vp.l((btn_w - 6.0).max(12.0));
            let tsz = if tw_est > tw_max && tw_est > 1.0 {
                (base_t * (tw_max / tw_est)).max(7.4)
            } else {
                base_t
            };
            let hovered = menu.hover_action.as_ref() == Some(action);
            let rect = vp.rect(bx, row_y, btn_w, opt_h);
            let tint = if hovered {
                [1.12, 1.12, 1.12, 1.0]
            } else if *active {
                [1.04, 1.04, 1.04, 1.0]
            } else {
                [0.95, 0.97, 1.0, 0.96]
            };
            draw_nine_slice(
                q,
                pill,
                rect[0],
                rect[1],
                rect[2],
                rect[3],
                vp.l(7.0),
                vp.l(7.0),
                tint,
            );
            draw_hd_text_center(
                q,
                if *active { tex.hd.ui_font } else { tex.hd.ui_font_clean },
                vp.x(bx + btn_w * 0.5),
                vp.y(row_y + (opt_h - tsz) * 0.5),
                vp.l(tsz),
                olbl,
                if *active {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    [0.14, 0.22, 0.36, 0.96]
                },
            );
            hits.push(UiHitBox {
                rect,
                action: action.clone(),
            });
        }
    };

    // Row 1: Resolution / Render Scale (Live)
    draw_row(
        t(lang, "menu.gfx.resolution"),
        &[
            (
                t(lang, "menu.gfx.scale_fast"),
                gfx.scale == "fast",
                MenuHitAction::SetGraphicsScale("fast"),
            ),
            (
                t(lang, "menu.gfx.scale_balanced"),
                gfx.scale == "balanced",
                MenuHitAction::SetGraphicsScale("balanced"),
            ),
            (
                t(lang, "menu.gfx.scale_crisp"),
                gfx.scale == "crisp",
                MenuHitAction::SetGraphicsScale("crisp"),
            ),
            (
                t(lang, "menu.gfx.scale_native"),
                gfx.scale == "native",
                MenuHitAction::SetGraphicsScale("native"),
            ),
        ],
        cur_y,
    );
    cur_y += row_step;

    // Row 2: Frame Rate Cap / VSync (Live)
    draw_row(
        t(lang, "menu.gfx.fps"),
        &[
            (
                t(lang, "menu.gfx.fps_auto"),
                gfx.fps_mode == "auto",
                MenuHitAction::SetGraphicsFps("auto"),
            ),
            (
                t(lang, "menu.gfx.fps_vsync"),
                gfx.fps_mode == "vsync",
                MenuHitAction::SetGraphicsFps("vsync"),
            ),
            (
                "60",
                gfx.fps_mode == "cap60",
                MenuHitAction::SetGraphicsFps("cap60"),
            ),
            (
                "120",
                gfx.fps_mode == "cap120",
                MenuHitAction::SetGraphicsFps("cap120"),
            ),
            (
                t(lang, "menu.gfx.fps_max"),
                gfx.fps_mode == "unlocked",
                MenuHitAction::SetGraphicsFps("unlocked"),
            ),
        ],
        cur_y,
    );
    cur_y += row_step;

    // Row 3: Anti-Aliasing (MSAA)
    draw_row(
        t(lang, "menu.gfx.msaa"),
        &[
            (
                t(lang, "menu.gfx.auto"),
                gfx.msaa == 0,
                MenuHitAction::SetGraphicsMsaa(0),
            ),
            (
                t(lang, "menu.gfx.off"),
                gfx.msaa == 1,
                MenuHitAction::SetGraphicsMsaa(1),
            ),
            ("4x", gfx.msaa >= 2, MenuHitAction::SetGraphicsMsaa(4)),
        ],
        cur_y,
    );
    cur_y += row_step;

    // Row 4: Anisotropic Filtering (AF)
    draw_row(
        t(lang, "menu.gfx.aniso"),
        &[
            (
                t(lang, "menu.gfx.auto"),
                gfx.aniso == 0,
                MenuHitAction::SetGraphicsAniso(0),
            ),
            (
                t(lang, "menu.gfx.off"),
                gfx.aniso == 1,
                MenuHitAction::SetGraphicsAniso(1),
            ),
            ("4x", gfx.aniso == 4, MenuHitAction::SetGraphicsAniso(4)),
            ("8x", gfx.aniso >= 8, MenuHitAction::SetGraphicsAniso(8)),
        ],
        cur_y,
    );
    cur_y += row_step;

    if is_web {
        // Row 5: Graphics Engine (WebGPU vs WebGL2)
        draw_row(
            t(lang, "menu.gfx.gpu"),
            &[
                (
                    t(lang, "menu.gfx.auto"),
                    gfx.gpu_backend == "auto",
                    MenuHitAction::SetGraphicsBackend("auto"),
                ),
                (
                    "WebGPU",
                    gfx.gpu_backend == "webgpu",
                    MenuHitAction::SetGraphicsBackend("webgpu"),
                ),
                (
                    "WebGL2",
                    gfx.gpu_backend == "webgl2",
                    MenuHitAction::SetGraphicsBackend("webgl2"),
                ),
            ],
            cur_y,
        );
        cur_y += row_step;

        // Row 6: Render Thread (OffscreenCanvas Worker vs Main Thread)
        draw_row(
            t(lang, "menu.gfx.thread"),
            &[
                (
                    t(lang, "menu.gfx.auto"),
                    gfx.worker_mode == "auto",
                    MenuHitAction::SetGraphicsWorker("auto"),
                ),
                (
                    t(lang, "menu.gfx.thread_worker"),
                    gfx.worker_mode == "worker",
                    MenuHitAction::SetGraphicsWorker("worker"),
                ),
                (
                    t(lang, "menu.gfx.thread_main"),
                    gfx.worker_mode == "main",
                    MenuHitAction::SetGraphicsWorker("main"),
                ),
            ],
            cur_y,
        );
        cur_y += row_step;

        // Row 7: Performance / GPU Telemetry HUD
        draw_row(
            t(lang, "menu.gfx.diag"),
            &[
                (
                    t(lang, "menu.gfx.off"),
                    !gfx.diag_overlay,
                    MenuHitAction::SetGraphicsDiag(false),
                ),
                (
                    t(lang, "menu.gfx.on"),
                    gfx.diag_overlay,
                    MenuHitAction::SetGraphicsDiag(true),
                ),
            ],
            cur_y,
        );
        cur_y += row_step;
    }

    // Controls rows: customizable Drift & N2O/Item keys (live, works immediately, Mac-friendly presets).
    let mut draw_bind_row =
        |label: &str,
         target: RebindTarget,
         current_code: &str,
         p1_label: &str,
         p1_code: &'static str,
         p1_action: MenuHitAction,
         p2_label: &str,
         p2_code: &'static str,
         p2_action: MenuHitAction,
         row_y: f32| {
            let lbl_sz = 9.8f32;
            let lbl_est = measure_hd_text_for(tex.hd.ui_font_clean, vp.l(lbl_sz), label);
            let lbl_max = vp.l(84.0);
            let lsz = if lbl_est > lbl_max && lbl_est > 1.0 {
                (lbl_sz * (lbl_max / lbl_est)).max(8.0)
            } else {
                lbl_sz
            };
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(px + 13.0),
                vp.y(row_y + (opt_h - lsz) * 0.5),
                vp.l(lsz),
                label,
                [0.06, 0.13, 0.28, 1.0],
            );

            let waiting = menu.rebinding == Some(target);
            let main_txt = if waiting {
                t(lang, "menu.gfx.press_key").to_string()
            } else {
                key_display_label(current_code)
            };
            let widths = [112.0f32, 54.0, 54.0];
            let entries = [
                (main_txt, waiting, true, MenuHitAction::StartRebind(target)),
                (p1_label.to_string(), !waiting && current_code == p1_code, false, p1_action),
                (p2_label.to_string(), !waiting && current_code == p2_code, false, p2_action),
            ];
            let mut bx = opt_x0;
            for (idx, (olbl, active, is_gold, action)) in entries.into_iter().enumerate() {
                let bw = widths[idx];
                let pill = if active && is_gold {
                    tex.hd.pill_gold
                } else if active {
                    tex.hd.pill_cyan
                } else {
                    tex.hd.pill_silver
                };
                let base_t = 9.0f32;
                let tw_est = measure_hd_text_for(tex.hd.ui_font, vp.l(base_t), &olbl);
                let tw_max = vp.l((bw - 6.0).max(12.0));
                let tsz = if tw_est > tw_max && tw_est > 1.0 {
                    (base_t * (tw_max / tw_est)).max(7.2)
                } else {
                    base_t
                };
                let hovered = menu.hover_action.as_ref() == Some(&action);
                let rect = vp.rect(bx, row_y, bw, opt_h);
                let tint = if hovered {
                    [1.12, 1.12, 1.12, 1.0]
                } else if active {
                    [1.04, 1.04, 1.04, 1.0]
                } else {
                    [0.95, 0.97, 1.0, 0.96]
                };
                draw_nine_slice(
                    q,
                    pill,
                    rect[0],
                    rect[1],
                    rect[2],
                    rect[3],
                    vp.l(7.0),
                    vp.l(7.0),
                    tint,
                );
                draw_hd_text_center(
                    q,
                    if active { tex.hd.ui_font } else { tex.hd.ui_font_clean },
                    vp.x(bx + bw * 0.5),
                    vp.y(row_y + (opt_h - tsz) * 0.5),
                    vp.l(tsz),
                    &olbl,
                    if active {
                        [1.0, 1.0, 1.0, 1.0]
                    } else {
                        [0.14, 0.22, 0.36, 0.96]
                    },
                );
                hits.push(UiHitBox { rect, action });
                bx += bw + opt_gap;
            }
        };

    draw_bind_row(
        t(lang, "menu.gfx.drift_key"),
        RebindTarget::Drift,
        &gfx.drift_key,
        "Z",
        "KeyZ",
        MenuHitAction::SetDriftKeyPreset("KeyZ"),
        t(lang, "menu.gfx.preset_shift"),
        DEFAULT_DRIFT_KEY,
        MenuHitAction::SetDriftKeyPreset(DEFAULT_DRIFT_KEY),
        cur_y,
    );
    cur_y += row_step;

    draw_bind_row(
        t(lang, "menu.gfx.item_key"),
        RebindTarget::Item,
        &gfx.item_key,
        t(lang, "menu.gfx.preset_cmd"),
        "MetaLeft",
        MenuHitAction::SetItemKeyPreset("MetaLeft"),
        t(lang, "menu.gfx.preset_ctrl"),
        DEFAULT_ITEM_KEY,
        MenuHitAction::SetItemKeyPreset(DEFAULT_ITEM_KEY),
        cur_y,
    );
    cur_y += row_step;

    // Bottom footer: Reset Defaults on left + live status OR Apply & Reload button on right
    let foot_y = cur_y + 4.0;
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        px + 13.0,
        foot_y,
        96.0,
        22.0,
        tex.hd.pill_silver,
        t(lang, "menu.gfx.reset"),
        9.4,
        None,
        MenuHitAction::ResetGraphicsDefaults,
    );

    if gfx.needs_reload && is_web {
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            px + pw - 146.0,
            foot_y,
            133.0,
            22.0,
            tex.hd.pill_gold,
            t(lang, "menu.gfx.apply_reload"),
            9.6,
            None,
            MenuHitAction::ApplyGraphicsReload,
        );
    } else if gfx.needs_reload {
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(px + pw - 86.0),
            vp.y(foot_y + 5.5),
            vp.l(9.5),
            t(lang, "menu.gfx.restart_to_apply"),
            [0.82, 0.36, 0.04, 1.0],
        );
    } else {
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(px + pw - 78.0),
            vp.y(foot_y + 5.5),
            vp.l(9.5),
            t(lang, "menu.gfx.applied_live"),
            [0.08, 0.44, 0.32, 0.96],
        );
    }
}

fn build_track_picker_modal(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    catalog: &TrackCatalog,
    tex: &UiTextures,
    vp: &Vp,
) {
    // True-aspect 3x3 Track Picker sized to match `xt_trackCard.png` native `281x164` (`1.713:1`) ratio!
    // Sits cleanly between the top header bar (`y=38`) and bottom taskbar (`y=564`).
    let mx = 96.0;
    let my = 38.0;
    let mw = 608.0;
    let mh = 520.0;
    hits.push(UiHitBox {
        rect: vp.rect(mx, my, mw, mh),
        action: MenuHitAction::ConsumeModal,
    });
    draw_nine_slice(
        q,
        tex.hd.panel_chrome,
        vp.x(mx),
        vp.y(my),
        vp.l(mw),
        vp.l(mh),
        vp.l(20.0),
        vp.l(20.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(mx + 14.0),
        vp.y(my + 10.0),
        vp.l(mw - 28.0),
        vp.l(28.0),
        vp.l(14.0),
        vp.l(10.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    let lang = menu.lang.as_str();
    let active_themes = menu.active_track_themes();
    let theme_pages =
        ((active_themes.len().saturating_sub(1) + THEMES_PER_PAGE - 1) / THEMES_PER_PAGE).max(1);
    let cur_theme_page = menu.track_theme_page % theme_pages;
    let mode_count = menu.mode_track_count();
    let is_item_mode = menu.current_mode().is_item_mode();
    let mode_title = if is_item_mode {
        t(lang, "menu.track_picker.item_mode")
    } else {
        t(lang, "menu.track_picker.speed_mode")
    };
    let count_s = mode_count.to_string();
    let page_s = (cur_theme_page + 1).to_string();
    let pages_s = theme_pages.to_string();
    let title_str = t_fmt(
        lang,
        "menu.fmt.track_picker_title",
        &[("mode", mode_title), ("count", &count_s), ("page", &page_s), ("pages", &pages_s)],
    );
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(mx + mw * 0.5),
        vp.y(my + 17.0),
        vp.l(14.0),
        &title_str,
        [1.0, 1.0, 1.0, 1.0],
    );

    // Paged Theme filter tabs (2 clean rows of 6 slots):
    // - Slot 0: ALWAYS pinned "全部 / ALL"
    // - Slots 1..=10: 10 theme pills for `cur_theme_page` (dynamically scoped to current mode!)
    // - Slot 11: compact `<` / `>` theme-page arrows
    {
        let bx = mx + 16.0;
        let by = my + 44.0;
        let selected = menu.track_theme_idx == 0;
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            bx,
            by,
            92.0,
            22.0,
            if selected {
                tex.hd.pill_gold
            } else {
                tex.hd.pill_silver
            },
            theme_tab_label(active_themes[0], lang),
            10.0,
            None,
            MenuHitAction::SelectTheme(0),
        );
    }
    let theme_start = 1 + cur_theme_page * THEMES_PER_PAGE;
    for slot_off in 0..THEMES_PER_PAGE {
        let ti = theme_start + slot_off;
        if ti >= active_themes.len() {
            break;
        }
        let slot = slot_off + 1;
        let row = slot / 6;
        let col = slot % 6;
        let bx = mx + 16.0 + col as f32 * 96.5;
        let by = my + 44.0 + row as f32 * 25.0;
        let selected = ti == menu.track_theme_idx;
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            bx,
            by,
            92.0,
            22.0,
            if selected {
                tex.hd.pill_gold
            } else {
                tex.hd.pill_silver
            },
            theme_tab_label(active_themes[ti], lang),
            10.0,
            None,
            MenuHitAction::SelectTheme(ti),
        );
    }
    // Slot 11 (row 1, col 5): `<` and `>` theme-page switch pills
    {
        let bx = mx + 16.0 + 5.0 * 96.5;
        let by = my + 44.0 + 25.0;
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            bx,
            by,
            44.0,
            22.0,
            tex.hd.pill_blue,
            "<",
            11.0,
            None,
            MenuHitAction::PrevThemePage,
        );
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            bx + 48.0,
            by,
            44.0,
            22.0,
            tex.hd.pill_blue,
            ">",
            11.0,
            None,
            MenuHitAction::NextThemePage,
        );
    }

    // 3x3 Track Grid (`selectTrackEx.bml` style) with exact aspect-preserving `xt_trackCard.png` frames!
    let list: Vec<String> = menu
        .filtered_track_ids()
        .into_iter()
        .map(str::to_string)
        .collect();
    let total_pages = (list.len().max(1) + 8) / 9;
    let cur_page = menu.track_page.min(total_pages - 1);
    let page_start = cur_page * 9;
    let cw = 180.0;
    let ch = 120.0;
    let thumb_box_w = cw - 8.0; // 172.0
    let thumb_box_h = 94.0;     // exact aspect-preserving contain-fit (`161.1 x 94.0` -> 0% stretch!)
    for slot in 0..9usize {
        let Some(tid) = list.get(page_start + slot) else {
            break;
        };
        let col = slot % 3;
        let row = slot / 3;
        let cx = mx + 22.0 + col as f32 * (cw + 12.0);
        let cy = my + 96.0 + row as f32 * (ch + 7.0);
        let is_cur = tid.eq_ignore_ascii_case(menu.current_track_id());
        let action = MenuHitAction::PickTrack(tid.clone());
        let hovered = menu.hover_action.as_ref() == Some(&action);
        // Deep royal-sapphire rounded Track tile with luminous cyan hover / tangerine selected frame
        draw_nine_slice(
            q,
            tex.hd.panel_sapphire,
            vp.x(cx),
            vp.y(cy),
            vp.l(cw),
            vp.l(ch),
            vp.l(12.0),
            vp.l(12.0),
            if hovered {
                [1.10, 1.12, 1.16, 1.0]
            } else {
                [1.0, 1.0, 1.0, 1.0]
            },
        );
        if is_cur {
            draw_hover_highlight_frame(q, vp, cx - 1.5, cy - 1.5, cw + 3.0, ch + 3.0, [1.0, 0.72, 0.14, 1.0]);
        } else if hovered {
            draw_hover_highlight_frame(q, vp, cx - 1.5, cy - 1.5, cw + 3.0, ch + 3.0, [0.24, 0.80, 1.0, 1.0]);
        }
        let is_rand_tile = is_random_track_id(tid);
        let meta = if is_rand_tile { None } else { catalog.get(tid) };
        let folder = meta.map(|m| m.folder.as_str()).unwrap_or(tid.as_str());
        if let Some(&thumb) = tex
            .thumbs
            .get(&tid.to_ascii_lowercase())
            .or_else(|| tex.thumbs.get(&folder.to_ascii_lowercase()))
        {
            let tar = (thumb.width.max(1) as f32) / (thumb.height.max(1) as f32);
            let (dw, dh) = if (thumb_box_w / thumb_box_h) > tar {
                (thumb_box_h * tar, thumb_box_h)
            } else {
                (thumb_box_w, thumb_box_w / tar)
            };
            q.push(UiQuad::sprite(
                thumb.id,
                vp.x(cx + 4.0 + (thumb_box_w - dw) * 0.5),
                vp.y(cy + 4.0 + (thumb_box_h - dh) * 0.5),
                vp.l(dw),
                vp.l(dh),
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 1.0],
            ));
        } else if is_rand_tile {
            q.push(UiQuad::rect(
                vp.x(cx + 4.0),
                vp.y(cy + 4.0),
                vp.l(thumb_box_w),
                vp.l(thumb_box_h),
                [0.10, 0.44, 0.24, 0.96],
            ));
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vp.x(cx + cw * 0.5),
                vp.y(cy + 34.0),
                vp.l(24.0),
                t(lang, "ui.track.random"),
                [1.0, 1.0, 1.0, 1.0],
            );
        }
        // Sleek top-right badge (`随机` for Random Map, laps + difficulty stars for concrete tracks)
        let badge = if is_rand_tile {
            t(lang, "menu.random").to_string()
        } else {
            let laps = meta.map(|m| m.laps).unwrap_or(2);
            let diff = meta.map(|m| m.difficulty).unwrap_or(2).clamp(1, 5);
            format!("{}{} {}", laps, t(lang, "menu.l"), "*".repeat(diff as usize))
        };
        let badge_sz = 8.6f32;
        let badge_tw_px = measure_hd_text_for(tex.hd.ui_font, vp.l(badge_sz), &badge);
        let badge_w = (badge_tw_px / vp.s.max(1e-4) + 10.0).min(cw - 14.0);
        let badge_h = 14.5f32;
        let badge_x = cx + cw - badge_w - 6.0;
        let badge_y = cy + 6.0;
        q.push(UiQuad::rect(
            vp.x(badge_x),
            vp.y(badge_y),
            vp.l(badge_w),
            vp.l(badge_h),
            [0.03, 0.08, 0.18, 0.82],
        ));
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(badge_x + badge_w * 0.5),
            vp.y(badge_y + 2.8),
            vp.l(badge_sz),
            &badge,
            [1.0, 0.90, 0.44, 1.0],
        );

        // Full, untruncated track name with smooth dynamic fit across the 170px card footer
        let tname = track_display_label(
            tid,
            meta.map(|m| m.display_name.as_str()).unwrap_or(""),
            lang,
        );
        let base_sz = if is_cjk_lang(lang) { 10.6 } else { 10.0 };
        let raw_w = measure_hd_text_for(tex.hd.ui_font, vp.l(base_sz), &tname);
        let max_w = vp.l(cw - 10.0);
        let fit_sz = if raw_w > max_w && raw_w > 1.0 {
            (base_sz * (max_w / raw_w)).max(7.6)
        } else {
            base_sz
        };
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(cx + cw * 0.5),
            vp.y(cy + 102.2 + (base_sz - fit_sz) * 0.35),
            vp.l(fit_sz),
            &tname,
            if is_cur {
                [1.0, 0.94, 0.44, 1.0]
            } else {
                [1.0, 1.0, 1.0, 1.0]
            },
        );
        hits.push(UiHitBox {
            rect: vp.rect(cx, cy, cw, ch),
            action,
        });
    }

    // Quick-pick Random Map (hidden in Time Attack where each map has its own Top 10 leaderboard)
    if menu.screen != MenuScreen::TimeAttack {
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            mx + 22.0,
            my + mh - 38.0,
            114.0,
            28.0,
            if menu.random_track_selected {
                tex.hd.pill_gold
            } else {
                tex.hd.pill_emerald
            },
            t(lang, "menu.all_random"),
            11.2,
            None,
            MenuHitAction::PickTrack(RANDOM_TRACK_ID.to_string()),
        );
    }
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + 148.0,
        my + mh - 38.0,
        88.0,
        28.0,
        tex.hd.pill_blue,
        t(lang, "menu.prev"),
        11.5,
        None,
        MenuHitAction::PrevPage,
    );
    let page_lbl = format!("{} / {}", cur_page + 1, total_pages);
    draw_hd_text_center(
        q,
        tex.hd.ui_font_clean,
        vp.x(mx + 296.0),
        vp.y(my + mh - 31.0),
        vp.l(13.5),
        &page_lbl,
        [0.06, 0.12, 0.24, 1.0],
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + 356.0,
        my + mh - 38.0,
        88.0,
        28.0,
        tex.hd.pill_blue,
        t(lang, "menu.next"),
        11.5,
        None,
        MenuHitAction::NextPage,
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + mw - 108.0,
        my + mh - 38.0,
        92.0,
        28.0,
        tex.hd.pill_red,
        t(lang, "menu.close"),
        11.5,
        None,
        MenuHitAction::CloseModal,
    );
}

fn build_kart_picker_modal(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
) {
    let mx = 62.0;
    let my = 38.0;
    let mw = 676.0;
    let mh = 520.0;
    hits.push(UiHitBox {
        rect: vp.rect(mx, my, mw, mh),
        action: MenuHitAction::ConsumeModal,
    });
    draw_nine_slice(
        q,
        tex.hd.panel_chrome,
        vp.x(mx),
        vp.y(my),
        vp.l(mw),
        vp.l(mh),
        vp.l(20.0),
        vp.l(20.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(mx + 14.0),
        vp.y(my + 10.0),
        vp.l(mw - 28.0),
        vp.l(28.0),
        vp.l(14.0),
        vp.l(10.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    let lang = menu.lang.as_str();
    let sorted = menu.filtered_kart_indices();
    let owned_count = if menu.profile.is_some() {
        sorted
            .iter()
            .filter(|&&i| menu.karts.get(i).is_some_and(|k| menu.owns_kart(k.kart_id)))
            .count()
    } else {
        sorted.len()
    };
    let gen_tag = match menu.kart_gen_filter {
        None => String::new(),
        Some(g) => format!(" [{}]", kart_engine_gen_label(g)),
    };
    let title = if menu.profile.is_some() {
        format!(
            "{}{} ({} {}/{}) · {} {}",
            t(lang, "menu.my_garage_shop"),
            gen_tag,
            t(lang, "menu.owned"),
            owned_count,
            sorted.len(),
            t(lang, "menu.lucci"),
            menu.lucci
        )
    } else {
        format!(
            "{}{} ({}) · {} {}",
            t(lang, "menu.my_garage_shop"),
            gen_tag,
            sorted.len(),
            t(lang, "menu.lucci"),
            menu.lucci
        )
    };
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(mx + mw * 0.5),
        vp.y(my + 17.0),
        vp.l(13.4),
        &title,
        [1.0, 1.0, 1.0, 1.0],
    );

    // Engine Generation Filter Bar: `ALL | C1 | E2 | G3 | R4 | PRO | SR | Z7 | ...`
    let gens = menu.available_kart_gens();
    let tab_count = 1 + gens.len();
    let bar_x = mx + 20.0;
    let bar_y = my + 43.0;
    let bar_w = mw - 40.0;
    let tab_gap = 6.0;
    let tab_w = ((bar_w - tab_gap * (tab_count.saturating_sub(1) as f32)) / (tab_count.max(1) as f32))
        .max(42.0);
    let tab_h = 21.0;
    for t_idx in 0..tab_count {
        let gen_opt = if t_idx == 0 { None } else { Some(gens[t_idx - 1]) };
        let selected = menu.kart_gen_filter == gen_opt;
        let label = match gen_opt {
            None => t(lang, "menu.all"),
            Some(g) => kart_engine_gen_label(g),
        };
        let tx = bar_x + t_idx as f32 * (tab_w + tab_gap);
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            tx,
            bar_y,
            tab_w,
            tab_h,
            if selected {
                tex.hd.pill_gold
            } else {
                tex.hd.pill_silver
            },
            label,
            10.0,
            None,
            MenuHitAction::SelectKartGen(gen_opt),
        );
    }

    let total_pages = (sorted.len().max(1) + 8) / 9;
    let cur_page = menu.kart_page.min(total_pages - 1);
    let start = cur_page * 9;
    let cw = 204.0;
    let ch = 120.0;
    for slot in 0..9usize {
        let Some(&idx) = sorted.get(start + slot) else {
            break;
        };
        let Some(k) = menu.karts.get(idx).cloned() else {
            break;
        };
        let col = slot % 3;
        let row = slot / 3;
        let cx = mx + 20.0 + col as f32 * (cw + 12.0);
        let cy = my + 70.0 + row as f32 * (ch + 9.0);
        let is_cur = idx == menu.kart_idx;
        let owned = menu.owns_kart(k.kart_id);
        let kgen = kart_engine_gen(k.kart_id, &k.folder, k.grade);
        let action = MenuHitAction::PickKart(idx);
        let buy_action = MenuHitAction::BuyKartBtn(idx);
        let hovered = menu.hover_action.as_ref() == Some(&action);
        let buy_hovered = menu.hover_action.as_ref() == Some(&buy_action);
        let (gc, card_tint) = if is_cur {
            (tex.hd.garage_card_active, [1.0, 1.0, 1.0, 1.0])
        } else if !owned {
            (
                tex.hd.garage_card_locked,
                if buy_hovered {
                    [1.03, 1.04, 1.06, 1.0]
                } else {
                    [1.0, 1.0, 1.0, 1.0]
                },
            )
        } else if hovered {
            (tex.hd.garage_card_active, [1.04, 1.06, 1.10, 1.0])
        } else {
            (tex.hd.garage_card, [1.0, 1.0, 1.0, 1.0])
        };
        q.push(UiQuad::sprite(
            gc.id,
            vp.x(cx),
            vp.y(cy),
            vp.l(cw),
            vp.l(ch),
            [0.0, 0.0, 1.0, 1.0],
            card_tint,
        ));
        let kname = kart_display_name_for_id(k.kart_id, &k.folder, lang);
        let name_cx = if owned { cx + cw * 0.5 } else { cx + cw * 0.5 - 6.0 };
        let name_tint = if owned {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            [0.86, 0.89, 0.94, 0.96]
        };
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(name_cx),
            vp.y(cy + 8.5),
            vp.l(11.6),
            &trunc_str(&kname, if owned { 14 } else { 12 }),
            name_tint,
        );
        // Nano Banana metallic padlock emblem tucked into the header corner of unowned karts
        if !owned {
            q.push(UiQuad::sprite(
                tex.hd.kart_lock_badge.id,
                vp.x(cx + cw - 22.0),
                vp.y(cy + 5.5),
                vp.l(16.0),
                vp.l(16.0),
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 0.95],
            ));
        }
        // Compact color-coded Engine Generation badge (`C1`, `E2`, `G3`, `R4`, `PRO`, `SR`, `Z7`, `HT`+)
        {
            let gx = cx + 7.5;
            let gy = cy + 28.5;
            let gw = 29.0;
            let gh = 13.5;
            let bg = kart_engine_gen_badge_color(kgen, owned);
            q.push(UiQuad::rect(
                vp.x(gx - 0.8),
                vp.y(gy - 0.8),
                vp.l(gw + 1.6),
                vp.l(gh + 1.6),
                [0.08, 0.14, 0.24, if owned { 0.48 } else { 0.32 }],
            ));
            q.push(UiQuad::rect(vp.x(gx), vp.y(gy), vp.l(gw), vp.l(gh), bg));
            q.push(UiQuad::rect(
                vp.x(gx + 1.0),
                vp.y(gy + 0.8),
                vp.l(gw - 2.0),
                vp.l(2.0),
                [1.0, 1.0, 1.0, if owned { 0.28 } else { 0.14 }],
            ));
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vp.x(gx + gw * 0.5),
                vp.y(gy + 2.5),
                vp.l(8.0),
                kart_engine_gen_label(kgen),
                if owned {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    [0.86, 0.90, 0.95, 0.92]
                },
            );
        }
        // Genuine 3D kart preview: full vibrant color ONLY when owned/purchased;
        // true Rec.709 monochrome grayscale (negative alpha flag in `shader_ui.wgsl`) when unowned!
        let preview_tint = if owned {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            [0.78, 0.80, 0.84, -0.78]
        };
        let kart_key = format!("kart:{}", k.folder.to_ascii_lowercase());
        if let Some(&prev) = tex.previews.get(&kart_key) {
            let box_w = 124.0;
            let box_h = 52.0;
            let kar = (prev.width.max(1) as f32) / (prev.height.max(1) as f32);
            let (pw, ph) = if (box_w / box_h) > kar {
                (box_h * kar, box_h)
            } else {
                (box_w, box_w / kar)
            };
            q.push(UiQuad::sprite(
                prev.id,
                vp.x(cx + (cw - pw) * 0.5),
                vp.y(cy + 29.5 + (box_h - ph) * 0.5),
                vp.l(pw),
                vp.l(ph),
                [0.0, 0.0, 1.0, 1.0],
                preview_tint,
            ));
        } else if let Some(ic) = tex.icon_kart {
            q.push(UiQuad::sprite(
                ic.id,
                vp.x(cx + cw * 0.5 - 22.0),
                vp.y(cy + 36.0),
                vp.l(44.0),
                vp.l(38.0),
                [0.0, 0.0, 1.0, 1.0],
                preview_tint,
            ));
        }
        // Bilingual Kart Store description line right under preview (uses resolved engine generation)
        let kdesc = kart_store_desc(&k.folder, kgen, lang);
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(cx + cw * 0.5),
            vp.y(cy + 81.5),
            vp.l(8.8),
            kdesc,
            if owned {
                [0.20, 0.29, 0.42, 1.0]
            } else {
                [0.40, 0.45, 0.52, 0.92]
            },
        );
        // Base card hitbox (pushed BEFORE the Purchase button hitbox so the Purchase button takes priority!)
        hits.push(UiHitBox {
            rect: vp.rect(cx, cy, cw, ch),
            action,
        });
        if is_cur {
            draw_nine_slice(
                q,
                tex.hd.ready_badge,
                vp.x(cx + cw * 0.5 - 40.0),
                vp.y(cy + 94.5),
                vp.l(80.0),
                vp.l(19.0),
                vp.l(8.0),
                vp.l(7.0),
                [1.0, 1.0, 1.0, 1.0],
            );
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vp.x(cx + cw * 0.5),
                vp.y(cy + 98.0),
                vp.l(9.5),
                t(lang, "menu.equipped"),
                [1.0, 1.0, 1.0, 1.0],
            );
        } else if !owned {
            let price = kr_store::kart_shop_price(k.kart_id, &k.folder);
            let can_afford = menu.lucci >= price;

            // 1) Left grayed-out disabled pill button (`未拥有` / `LOCKED`)
            let lock_x = cx + 8.0;
            let lock_y = cy + 94.0;
            let lock_w = 72.0;
            let lock_h = 19.5;
            draw_nine_slice(
                q,
                tex.hd.pill_disabled,
                vp.x(lock_x),
                vp.y(lock_y),
                vp.l(lock_w),
                vp.l(lock_h),
                vp.l(8.0),
                vp.l(7.0),
                [0.95, 0.96, 0.98, 0.96],
            );
            q.push(UiQuad::sprite(
                tex.hd.kart_lock_badge.id,
                vp.x(lock_x + 9.0),
                vp.y(lock_y + 4.0),
                vp.l(11.5),
                vp.l(11.5),
                [0.0, 0.0, 1.0, 1.0],
                [0.90, 0.92, 0.96, 0.90],
            ));
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vp.x(lock_x + 44.5),
                vp.y(lock_y + 4.4),
                vp.l(8.8),
                t(lang, "menu.locked"),
                [0.86, 0.89, 0.94, 0.92],
            );

            // 2) Right glossy Purchase button (`购买 {price}` / `BUY {price}`) with Nano Banana coin prop
            let buy_x = cx + 85.0;
            let buy_y = cy + 94.0;
            let buy_w = 111.0;
            let buy_h = 19.5;
            let (buy_pill, buy_tint, buy_text_col) = if can_afford {
                (
                    tex.hd.ready_badge,
                    if buy_hovered {
                        [1.10, 1.10, 1.04, 1.0]
                    } else {
                        [1.0, 1.0, 1.0, 1.0]
                    },
                    [1.0, 1.0, 1.0, 1.0],
                )
            } else {
                (
                    tex.hd.pill_blue,
                    if buy_hovered {
                        [0.94, 0.97, 1.04, 1.0]
                    } else {
                        [0.80, 0.84, 0.92, 0.96]
                    },
                    [1.0, 0.93, 0.58, 0.96],
                )
            };
            draw_nine_slice(
                q,
                buy_pill,
                vp.x(buy_x),
                vp.y(buy_y),
                vp.l(buy_w),
                vp.l(buy_h),
                vp.l(8.0),
                vp.l(7.0),
                buy_tint,
            );
            let price_s = price.to_string();
            let buy_tag = t_fmt(lang, "menu.fmt.buy_price", &[("price", &price_s)]);
            let coin_sz = 12.5;
            let text_w = measure_hd_text_for(tex.hd.ui_font, 9.0, &buy_tag);
            let group_w = coin_sz + 4.0 + text_w;
            let group_x = buy_x + (buy_w - group_w) * 0.5;
            q.push(UiQuad::sprite(
                tex.hd.kart_buy_coin.id,
                vp.x(group_x),
                vp.y(buy_y + 3.5),
                vp.l(coin_sz),
                vp.l(coin_sz),
                [0.0, 0.0, 1.0, 1.0],
                if can_afford {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    [0.88, 0.88, 0.92, 0.90]
                },
            ));
            draw_hd_text(
                q,
                tex.hd.ui_font,
                vp.x(group_x + coin_sz + 4.0),
                vp.y(buy_y + 4.3),
                vp.l(9.0),
                &buy_tag,
                buy_text_col,
            );
            hits.push(UiHitBox {
                rect: vp.rect(buy_x, buy_y, buy_w, buy_h),
                action: buy_action,
            });
        } else if menu.profile.is_some() {
            draw_nine_slice(
                q,
                tex.hd.pill_emerald,
                vp.x(cx + cw * 0.5 - 38.0),
                vp.y(cy + 94.5),
                vp.l(76.0),
                vp.l(18.5),
                vp.l(8.0),
                vp.l(7.0),
                [0.95, 1.0, 0.97, 0.95],
            );
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vp.x(cx + cw * 0.5),
                vp.y(cy + 98.0),
                vp.l(9.2),
                t(lang, "menu.owned"),
                [1.0, 1.0, 1.0, 1.0],
            );
        }
    }

    // Inline status feedback (e.g. locked prompt, insufficient Lucci, or purchasing progress)
    if let Some(ref err) = menu.status_error {
        draw_hd_text(
            q,
            tex.hd.ui_font_clean,
            vp.x(mx + 20.0),
            vp.y(my + mh - 34.5),
            vp.l(9.5),
            &trunc_str(err, 22),
            [0.78, 0.16, 0.16, 1.0],
        );
    } else if let Some(ref note) = menu.status_notice {
        draw_hd_text(
            q,
            tex.hd.ui_font_clean,
            vp.x(mx + 20.0),
            vp.y(my + mh - 34.5),
            vp.l(9.5),
            &trunc_str(note, 22),
            [0.10, 0.42, 0.72, 1.0],
        );
    }

    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + 168.0,
        my + mh - 44.0,
        92.0,
        30.0,
        tex.hd.pill_blue,
        t(lang, "menu.prev"),
        12.0,
        None,
        MenuHitAction::PrevPage,
    );
    let page_lbl = format!("{} / {}", cur_page + 1, total_pages);
    draw_hd_text_center(
        q,
        tex.hd.ui_font_clean,
        vp.x(mx + 328.0),
        vp.y(my + mh - 36.0),
        vp.l(14.0),
        &page_lbl,
        [0.06, 0.12, 0.24, 1.0],
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + 396.0,
        my + mh - 44.0,
        92.0,
        30.0,
        tex.hd.pill_blue,
        t(lang, "menu.next"),
        12.0,
        None,
        MenuHitAction::NextPage,
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + mw - 118.0,
        my + mh - 44.0,
        98.0,
        30.0,
        tex.hd.pill_red,
        t(lang, "menu.close"),
        12.0,
        None,
        MenuHitAction::CloseModal,
    );
}

fn build_char_picker_modal(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
) {
    // Portrait-proportioned 4x2 Character Picker matching `448x512` (`0.875:1`) 3D rider renders!
    let mx = 96.0;
    let my = 52.0;
    let mw = 608.0;
    let mh = 486.0;
    hits.push(UiHitBox {
        rect: vp.rect(mx, my, mw, mh),
        action: MenuHitAction::ConsumeModal,
    });
    draw_nine_slice(
        q,
        tex.hd.panel_chrome,
        vp.x(mx),
        vp.y(my),
        vp.l(mw),
        vp.l(mh),
        vp.l(20.0),
        vp.l(20.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(mx + 14.0),
        vp.y(my + 12.0),
        vp.l(mw - 28.0),
        vp.l(28.0),
        vp.l(14.0),
        vp.l(10.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    let lang = menu.lang.as_str();
    let ch_title = format!(
        "{} · {} {}",
        t(lang, "menu.rider_shop_select"),
        t(lang, "menu.lucci"),
        menu.lucci
    );
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(mx + mw * 0.5),
        vp.y(my + 19.0),
        vp.l(14.0),
        &ch_title,
        [1.0, 1.0, 1.0, 1.0],
    );

    let cw = 132.0;
    let ch = 172.0;
    let cur_kart = menu.current_kart_dir().to_string();
    let sorted_chars = menu.sorted_char_indices();
    for (slot, &idx) in sorted_chars.iter().take(8).enumerate() {
        let Some(ch_name) = menu.characters.get(idx).cloned() else {
            break;
        };
        let col = slot % 4;
        let row = slot / 4;
        let cx = mx + 22.0 + col as f32 * (cw + 12.0);
        let cy = my + 54.0 + row as f32 * (ch + 14.0);
        let is_cur = idx == menu.char_idx;
        let ch_owned = menu.owns_char(&ch_name);
        let card_rect = vp.rect(cx, cy, cw, ch);
        let action = MenuHitAction::PickChar(idx);
        let hovered = menu.is_rect_hovered(card_rect);
        let card_tex = if is_cur {
            tex.hd.garage_card_active
        } else if !ch_owned {
            tex.hd.garage_card_locked
        } else if hovered {
            tex.hd.garage_card_active
        } else {
            tex.hd.garage_card
        };
        q.push(UiQuad::sprite(
            card_tex.id,
            vp.x(cx),
            vp.y(cy),
            vp.l(cw),
            vp.l(ch),
            [0.0, 0.0, 1.0, 1.0],
            if hovered && !is_cur && ch_owned {
                [1.04, 1.06, 1.10, 1.0]
            } else {
                [1.0, 1.0, 1.0, 1.0]
            },
        ));
        let cname = char_display_name(&ch_name, lang);
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(cx + cw * 0.5 - if ch_owned { 0.0 } else { 5.0 }),
            vp.y(cy + 14.5),
            vp.l(12.0),
            &cname,
            if ch_owned {
                [1.0, 1.0, 1.0, 1.0]
            } else {
                [0.86, 0.89, 0.94, 0.96]
            },
        );
        if !ch_owned {
            q.push(UiQuad::sprite(
                tex.hd.kart_lock_badge.id,
                vp.x(cx + cw - 20.0),
                vp.y(cy + 10.5),
                vp.l(15.0),
                vp.l(15.0),
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 0.95],
            ));
        }
        draw_rider_kart_portrait_tinted(
            q,
            tex,
            vp,
            cx + cw * 0.5,
            cy + 88.0,
            100.0,
            96.0,
            &ch_name,
            &cur_kart,
            false,
            if ch_owned {
                [1.0, 1.0, 1.0, 1.0]
            } else {
                [0.78, 0.80, 0.84, -0.78]
            },
        );
        // Bilingual Character Store bio/tagline right below portrait
        let cdesc = char_store_desc(&ch_name, lang);
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(cx + cw * 0.5),
            vp.y(cy + 135.0),
            vp.l(8.2),
            cdesc,
            if ch_owned {
                [0.20, 0.29, 0.42, 1.0]
            } else {
                [0.40, 0.45, 0.52, 0.92]
            },
        );
        if is_cur {
            draw_nine_slice(
                q,
                tex.hd.ready_badge,
                vp.x(cx + cw * 0.5 - 40.0),
                vp.y(cy + 148.0),
                vp.l(80.0),
                vp.l(17.5),
                vp.l(8.0),
                vp.l(7.0),
                [1.0, 1.0, 1.0, 1.0],
            );
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vp.x(cx + cw * 0.5),
                vp.y(cy + 150.5),
                vp.l(9.5),
                t(lang, "menu.selected"),
                [1.0, 1.0, 1.0, 1.0],
            );
        } else if !ch_owned {
            let price = kr_store::char_shop_price(&ch_name);
            let can_afford = menu.lucci >= price;
            let price_s = price.to_string();
            let tag = t_fmt(lang, "menu.fmt.buy_price", &[("price", &price_s)]);
            let btn_w = 96.0;
            let btn_x = cx + (cw - btn_w) * 0.5;
            let btn_y = cy + 147.5;
            draw_nine_slice(
                q,
                if can_afford {
                    tex.hd.ready_badge
                } else {
                    tex.hd.pill_blue
                },
                vp.x(btn_x),
                vp.y(btn_y),
                vp.l(btn_w),
                vp.l(18.5),
                vp.l(8.0),
                vp.l(7.0),
                if can_afford {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    [0.80, 0.84, 0.92, 0.96]
                },
            );
            let coin_sz = 12.0;
            let tw = measure_hd_text_for(tex.hd.ui_font, 8.8, &tag);
            let gx = btn_x + (btn_w - (coin_sz + 3.5 + tw)) * 0.5;
            q.push(UiQuad::sprite(
                tex.hd.kart_buy_coin.id,
                vp.x(gx),
                vp.y(btn_y + 3.2),
                vp.l(coin_sz),
                vp.l(coin_sz),
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 0.96],
            ));
            draw_hd_text(
                q,
                tex.hd.ui_font,
                vp.x(gx + coin_sz + 3.5),
                vp.y(btn_y + 4.0),
                vp.l(8.8),
                &tag,
                if can_afford {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    [1.0, 0.93, 0.58, 0.96]
                },
            );
        } else if menu.profile.is_some() {
            draw_nine_slice(
                q,
                tex.hd.pill_emerald,
                vp.x(cx + cw * 0.5 - 38.0),
                vp.y(cy + 148.0),
                vp.l(76.0),
                vp.l(17.5),
                vp.l(8.0),
                vp.l(7.0),
                [0.95, 1.0, 0.97, 0.95],
            );
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vp.x(cx + cw * 0.5),
                vp.y(cy + 151.0),
                vp.l(9.0),
                t(lang, "menu.owned"),
                [1.0, 1.0, 1.0, 1.0],
            );
        }
        hits.push(UiHitBox {
            rect: vp.rect(cx, cy, cw, ch),
            action,
        });
    }

    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + mw * 0.5 - 56.0,
        my + mh - 40.0,
        112.0,
        28.0,
        tex.hd.pill_red,
        t(lang, "menu.close"),
        12.0,
        None,
        MenuHitAction::CloseModal,
    );
}

fn build_channel_picker_modal(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
) {
    let lang = menu.lang.as_str();
    let mx = 152.0;
    let my = 112.0;
    let mw = 496.0;
    let mh = 344.0;
    hits.push(UiHitBox {
        rect: vp.rect(mx, my, mw, mh),
        action: MenuHitAction::ConsumeModal,
    });
    draw_nine_slice(
        q,
        tex.hd.panel_chrome,
        vp.x(mx),
        vp.y(my),
        vp.l(mw),
        vp.l(mh),
        vp.l(18.0),
        vp.l(18.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(mx + 14.0),
        vp.y(my + 12.0),
        vp.l(mw - 28.0),
        vp.l(28.0),
        vp.l(14.0),
        vp.l(10.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(mx + mw * 0.5),
        vp.y(my + 19.0),
        vp.l(13.5),
        t(lang, "menu.select_speed_channel"),
        [1.0, 1.0, 1.0, 1.0],
    );

    let lic_lvl = menu.local_license_level();
    let lic_banner = format!(
        "{}: {}",
        t(lang, "menu.current_license"),
        license_short_label(lic_lvl, lang)
    );
    draw_hd_text_center(
        q,
        tex.hd.ui_font_clean,
        vp.x(mx + mw * 0.5),
        vp.y(my + 49.0),
        vp.l(11.0),
        &lic_banner,
        [0.10, 0.22, 0.44, 1.0],
    );

    let cur_ch = canonical_speed_type(
        menu.room_snapshot
            .as_ref()
            .map(|s| s.settings.speed_type)
            .unwrap_or(menu.speed_type),
    );
    let rows: [(u8, &str, &str, &str); 3] = [
        (
            SPEED_CHANNEL_ROOKIE,
            t(lang, "menu.s1_rookie"),
            t(lang, "menu.open_to_all_riders_rookie_speed"),
            t(lang, "menu.open_2"),
        ),
        (
            SPEED_CHANNEL_L2,
            t(lang, "menu.l2_fast"),
            t(lang, "menu.requires_l2_license_classic_fast_speed"),
            t(lang, "menu.l2_license"),
        ),
        (
            SPEED_CHANNEL_L1,
            t(lang, "menu.l1_pro"),
            t(lang, "menu.requires_l1_license_top_pro_speed"),
            t(lang, "menu.l1_license"),
        ),
    ];

    let card_x = mx + 20.0;
    let card_w = mw - 40.0;
    let card_h = 68.0;
    for (idx, (ch, title, desc, req_tag)) in rows.into_iter().enumerate() {
        let cy = my + 70.0 + idx as f32 * (card_h + 10.0);
        let is_active = cur_ch == ch;
        let self_ok = menu.can_enter_speed_channel(ch);
        let members_ok = menu.room_unlicensed_members_for_channel(ch).is_empty();
        let can_select = self_ok && members_ok;
        let pick_action = MenuHitAction::PickSpeedChannel(ch);
        let hovered = menu.hover_action.as_ref() == Some(&pick_action);

        let card_tint = if is_active {
            [0.92, 0.99, 0.96, 1.0]
        } else if !can_select {
            [0.92, 0.93, 0.96, 0.92]
        } else if hovered {
            [1.04, 1.06, 1.08, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        };
        draw_nine_slice(
            q,
            tex.hd.panel_well_light,
            vp.x(card_x),
            vp.y(cy),
            vp.l(card_w),
            vp.l(card_h),
            vp.l(12.0),
            vp.l(12.0),
            card_tint,
        );
        if is_active {
            draw_hover_highlight_frame(q, vp, card_x, cy, card_w, card_h, [0.16, 0.80, 0.46, 0.95]);
        } else if hovered && can_select {
            draw_hover_highlight_frame(q, vp, card_x, cy, card_w, card_h, [0.20, 0.72, 1.0, 0.95]);
        }

        // Left accent pill tag showing speed tier
        let tier_pill = match ch {
            SPEED_CHANNEL_ROOKIE => tex.hd.pill_cyan,
            SPEED_CHANNEL_L2 => tex.hd.pill_amber_tag,
            _ => tex.hd.pill_red,
        };
        draw_nine_slice(
            q,
            tier_pill,
            vp.x(card_x + 12.0),
            vp.y(cy + 14.0),
            vp.l(76.0),
            vp.l(22.0),
            vp.l(9.0),
            vp.l(8.0),
            if can_select {
                [1.0, 1.0, 1.0, 1.0]
            } else {
                [0.82, 0.82, 0.86, 0.90]
            },
        );
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(card_x + 50.0),
            vp.y(cy + 18.8),
            vp.l(10.0),
            title,
            [1.0, 1.0, 1.0, 1.0],
        );

        let sub_text = if self_ok && !members_ok {
            t(lang, "menu.room_member_lacks_license")
        } else {
            desc
        };
        draw_hd_text(
            q,
            tex.hd.ui_font_clean,
            vp.x(card_x + 14.0),
            vp.y(cy + 43.0),
            vp.l(10.0),
            sub_text,
            if can_select {
                [0.10, 0.20, 0.38, 1.0]
            } else {
                [0.44, 0.24, 0.24, 1.0]
            },
        );

        // Requirement chip beside channel name
        if ch != SPEED_CHANNEL_ROOKIE {
            let rx = card_x + 96.0;
            draw_hd_text(
                q,
                tex.hd.ui_font,
                vp.x(rx),
                vp.y(cy + 18.5),
                vp.l(9.8),
                req_tag,
                if self_ok {
                    [0.10, 0.52, 0.30, 1.0]
                } else {
                    [0.76, 0.16, 0.18, 1.0]
                },
            );
        }

        // Right action / status button
        let btn_w = 104.0;
        let btn_h = 28.0;
        let btn_x = card_x + card_w - btn_w - 12.0;
        let btn_y = cy + (card_h - btn_h) * 0.5;
        if is_active {
            draw_nine_slice(
                q,
                tex.hd.pill_emerald,
                vp.x(btn_x),
                vp.y(btn_y),
                vp.l(btn_w),
                vp.l(btn_h),
                vp.l(10.0),
                vp.l(9.0),
                [1.0, 1.0, 1.0, 1.0],
            );
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vp.x(btn_x + btn_w * 0.5),
                vp.y(btn_y + 7.2),
                vp.l(10.5),
                t(lang, "menu.active"),
                [1.0, 1.0, 1.0, 1.0],
            );
        } else if can_select {
            draw_pill_button(
                q,
                hits,
                menu,
                tex,
                vp,
                btn_x,
                btn_y,
                btn_w,
                btn_h,
                tex.hd.pill_blue,
                t(lang, "menu.select"),
                10.5,
                None,
                pick_action.clone(),
            );
            hits.push(UiHitBox {
                rect: vp.rect(card_x, cy, card_w - btn_w - 14.0, card_h),
                action: pick_action,
            });
        } else if !self_ok {
            draw_pill_button(
                q,
                hits,
                menu,
                tex,
                vp,
                btn_x,
                btn_y,
                btn_w,
                btn_h,
                tex.hd.pill_gold,
                t(lang, "menu.license_2"),
                10.5,
                Some(tex.hd.icon_key),
                MenuHitAction::OpenLicenseExam,
            );
            hits.push(UiHitBox {
                rect: vp.rect(card_x, cy, card_w - btn_w - 14.0, card_h),
                action: pick_action,
            });
        } else {
            draw_nine_slice(
                q,
                tex.hd.pill_silver,
                vp.x(btn_x),
                vp.y(btn_y),
                vp.l(btn_w),
                vp.l(btn_h),
                vp.l(10.0),
                vp.l(9.0),
                [0.92, 0.92, 0.94, 0.95],
            );
            draw_hd_text_center(
                q,
                tex.hd.ui_font,
                vp.x(btn_x + btn_w * 0.5),
                vp.y(btn_y + 7.2),
                vp.l(10.0),
                t(lang, "menu.locked_2"),
                [0.32, 0.36, 0.44, 1.0],
            );
            hits.push(UiHitBox {
                rect: vp.rect(card_x, cy, card_w, card_h),
                action: pick_action,
            });
        }
    }

    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + (mw - 120.0) * 0.5,
        my + mh - 42.0,
        120.0,
        30.0,
        tex.hd.pill_silver,
        t(lang, "menu.close"),
        11.5,
        None,
        MenuHitAction::CloseModal,
    );
}

fn build_text_input_modal(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
) {
    let mx = 180.0;
    let my = 190.0;
    let mw = 440.0;
    let mh = 198.0;
    hits.push(UiHitBox {
        rect: vp.rect(mx, my, mw, mh),
        action: MenuHitAction::ConsumeModal,
    });
    draw_nine_slice(
        q,
        tex.hd.panel_chrome,
        vp.x(mx),
        vp.y(my),
        vp.l(mw),
        vp.l(mh),
        vp.l(18.0),
        vp.l(18.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(mx + 14.0),
        vp.y(my + 12.0),
        vp.l(mw - 28.0),
        vp.l(28.0),
        vp.l(14.0),
        vp.l(10.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    let lang = menu.lang.as_str();
    let (title, prompt, ok_lbl) = if menu.modal == RoomModal::JoinCode {
        (
            t(lang, "menu.join_room_by_code"),
            t(lang, "menu.type_room_code_and_press_enter"),
            t(lang, "menu.join"),
        )
    } else {
        (
            t(lang, "menu.rider_nickname"),
            t(lang, "menu.type_your_rider_name_and_press_enter"),
            t(lang, "menu.save"),
        )
    };
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(mx + mw * 0.5),
        vp.y(my + 19.0),
        vp.l(13.5),
        title,
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_hd_text_center(
        q,
        tex.hd.ui_font_clean,
        vp.x(mx + mw * 0.5),
        vp.y(my + 58.0),
        vp.l(12.0),
        prompt,
        [0.08, 0.14, 0.26, 1.0],
    );

    // Classic KartRider crisp white edit box
    q.push(UiQuad::rect(
        vp.x(mx + 44.0),
        vp.y(my + 84.0),
        vp.l(mw - 88.0),
        vp.l(38.0),
        [0.10, 0.16, 0.28, 1.0],
    ));
    q.push(UiQuad::rect(
        vp.x(mx + 46.0),
        vp.y(my + 86.0),
        vp.l(mw - 92.0),
        vp.l(34.0),
        [1.0, 1.0, 1.0, 1.0],
    ));
    let display = format!("{}_", menu.text_buf.to_ascii_uppercase());
    draw_hd_text(
        q,
        tex.hd.ui_font_clean,
        vp.x(mx + 56.0),
        vp.y(my + 95.0),
        vp.l(16.0),
        &display,
        [0.04, 0.10, 0.24, 1.0],
    );

    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + 104.0,
        my + 144.0,
        106.0,
        32.0,
        tex.hd.pill_gold,
        ok_lbl,
        13.0,
        None,
        MenuHitAction::ConfirmTextModal,
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + 230.0,
        my + 144.0,
        106.0,
        32.0,
        tex.hd.pill_silver,
        t(lang, "menu.cancel"),
        13.0,
        None,
        MenuHitAction::CloseModal,
    );
}

/// Renders the Create Room (`RoomModal::CreateRoom`) and Owner Room Settings (`RoomModal::EditRoom`)
/// modal allowing custom room name and optional password lock/unlock.
fn build_room_meta_modal(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
) {
    let lang = menu.lang.as_str();
    let is_edit = menu.modal == RoomModal::EditRoom;
    let currently_locked = is_edit
        && menu
            .room_snapshot
            .as_ref()
            .is_some_and(|s| s.has_password);

    let lay = room_meta_modal_layout(currently_locked);
    let mw = lay.mw;
    let mh = lay.mh;
    let mx = lay.mx;
    let my = lay.my;
    hits.push(UiHitBox {
        rect: vp.rect(mx, my, mw, mh),
        action: MenuHitAction::ConsumeModal,
    });

    // Drop shadow + classic silver-chrome KartRider dialog panel
    q.push(UiQuad::rect(
        vp.x(mx + 4.0),
        vp.y(my + 6.0),
        vp.l(mw),
        vp.l(mh),
        [0.01, 0.04, 0.12, 0.42],
    ));
    draw_nine_slice(
        q,
        tex.hd.panel_chrome,
        vp.x(mx),
        vp.y(my),
        vp.l(mw),
        vp.l(mh),
        vp.l(18.0),
        vp.l(18.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(mx + 14.0),
        vp.y(my + 12.0),
        vp.l(mw - 28.0),
        vp.l(30.0),
        vp.l(14.0),
        vp.l(10.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    let title = if is_edit {
        t(lang, "menu.room_settings")
    } else {
        t(lang, "menu.create_room")
    };
    draw_hd_text_center(
        q,
        tex.hd.ui_font,
        vp.x(mx + mw * 0.5),
        vp.y(my + 19.5),
        vp.l(13.5),
        title,
        [1.0, 1.0, 1.0, 1.0],
    );

    let blink_on = ((menu.chat_caret_s * 2.0) as u32) % 2 == 0;
    let fx = lay.fx;
    let fw = lay.fw;

    // 1) Custom Room Name field
    let name_lbl_y = lay.name_lbl_y;
    draw_hd_text(
        q,
        tex.hd.ui_font_clean,
        vp.x(fx),
        vp.y(name_lbl_y),
        vp.l(11.5),
        if is_edit {
            t(lang, "menu.room_name")
        } else {
            t(lang, "menu.room_name_optional")
        },
        [0.08, 0.16, 0.30, 1.0],
    );
    let name_box_y = lay.name_box_y;
    let name_rect = vp.rect(fx, name_box_y, fw, 35.0);
    let name_focused = !menu.room_modal_focus_password;
    q.push(UiQuad::rect(
        name_rect[0],
        name_rect[1],
        name_rect[2],
        name_rect[3],
        if name_focused {
            [0.16, 0.48, 0.96, 1.0]
        } else {
            [0.52, 0.62, 0.76, 1.0]
        },
    ));
    q.push(UiQuad::rect(
        vp.x(fx + 2.0),
        vp.y(name_box_y + 2.0),
        vp.l(fw - 4.0),
        vp.l(31.0),
        [1.0, 1.0, 1.0, 1.0],
    ));
    if !menu.web_dom_chat {
        if menu.room_modal_name.is_empty() {
            let ph = if name_focused && blink_on {
                format!("| {}", t(lang, "menu.room_name_placeholder"))
            } else {
                t(lang, "menu.room_name_placeholder").to_string()
            };
            let ph_fit = trunc_str_to_width(tex.hd.ui_font_clean, 12.5, &ph, fw - 20.0);
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(fx + 10.0),
                vp.y(name_box_y + 10.2),
                vp.l(12.5),
                &ph_fit,
                [0.54, 0.60, 0.68, 1.0],
            );
        } else {
            let shown = if name_focused && blink_on {
                format!("{}|", menu.room_modal_name)
            } else {
                menu.room_modal_name.clone()
            };
            let shown_fit = trunc_str_to_width(tex.hd.ui_font_clean, 13.5, &shown, fw - 20.0);
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(fx + 10.0),
                vp.y(name_box_y + 9.5),
                vp.l(13.5),
                &shown_fit,
                [0.05, 0.11, 0.24, 1.0],
            );
        }
    }
    hits.push(UiHitBox {
        rect: name_rect,
        action: MenuHitAction::RoomModalFocusName,
    });

    // 2) Optional Room Password field + SHOW/HIDE toggle
    let pass_lbl_y = lay.pass_lbl_y;
    draw_hd_text(
        q,
        tex.hd.ui_font_clean,
        vp.x(fx),
        vp.y(pass_lbl_y),
        vp.l(11.5),
        if is_edit {
            t(lang, "menu.room_password")
        } else {
            t(lang, "menu.room_password_optional")
        },
        [0.08, 0.16, 0.30, 1.0],
    );
    if is_edit {
        let effective_locked =
            (currently_locked && !menu.room_modal_clear_password) || !menu.room_modal_password.trim().is_empty();
        let status_txt = if effective_locked {
            t(lang, "menu.room_locked_tag")
        } else {
            t(lang, "menu.room_public_tag")
        };
        let status_pill = if effective_locked {
            tex.hd.pill_amber_tag
        } else {
            tex.hd.pill_emerald
        };
        let sw = (measure_hd_text_for(tex.hd.ui_font, 8.8, status_txt) + 16.0).max(46.0);
        let sx = fx + fw - sw;
        let sy = pass_lbl_y - 3.0;
        draw_nine_slice(
            q,
            status_pill,
            vp.x(sx),
            vp.y(sy),
            vp.l(sw),
            vp.l(17.5),
            vp.l(7.0),
            vp.l(6.0),
            [1.0, 1.0, 1.0, 1.0],
        );
        draw_hd_text_center(
            q,
            tex.hd.ui_font,
            vp.x(sx + sw * 0.5),
            vp.y(sy + 3.4),
            vp.l(8.8),
            status_txt,
            [1.0, 1.0, 1.0, 1.0],
        );
    }

    let pass_box_y = lay.pass_box_y;
    let show_btn_w = lay.show_btn_w;
    let pass_w = lay.pass_w;
    let pass_rect = vp.rect(fx, pass_box_y, pass_w, 35.0);
    let pass_focused = menu.room_modal_focus_password;
    q.push(UiQuad::rect(
        pass_rect[0],
        pass_rect[1],
        pass_rect[2],
        pass_rect[3],
        if pass_focused {
            [0.16, 0.48, 0.96, 1.0]
        } else {
            [0.52, 0.62, 0.76, 1.0]
        },
    ));
    q.push(UiQuad::rect(
        vp.x(fx + 2.0),
        vp.y(pass_box_y + 2.0),
        vp.l(pass_w - 4.0),
        vp.l(31.0),
        [1.0, 1.0, 1.0, 1.0],
    ));
    if !menu.web_dom_chat {
        if menu.room_modal_password.is_empty() {
            let base_ph = if currently_locked && !menu.room_modal_clear_password {
                t(lang, "menu.room_password_keep_hint")
            } else {
                t(lang, "menu.room_password_public_hint")
            };
            let ph = if pass_focused && blink_on {
                format!("| {base_ph}")
            } else {
                base_ph.to_string()
            };
            let ph_fit = trunc_str_to_width(tex.hd.ui_font_clean, 12.2, &ph, pass_w - 18.0);
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(fx + 10.0),
                vp.y(pass_box_y + 10.4),
                vp.l(12.2),
                &ph_fit,
                [0.54, 0.60, 0.68, 1.0],
            );
        } else {
            let masked = if menu.room_modal_show_password {
                menu.room_modal_password.clone()
            } else {
                std::iter::repeat('•')
                    .take(menu.room_modal_password.chars().count().min(24))
                    .collect()
            };
            let shown = if pass_focused && blink_on {
                format!("{masked}|")
            } else {
                masked
            };
            let shown_fit = trunc_str_to_width(tex.hd.ui_font_clean, 13.5, &shown, pass_w - 18.0);
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(fx + 10.0),
                vp.y(pass_box_y + 9.5),
                vp.l(13.5),
                &shown_fit,
                [0.05, 0.11, 0.24, 1.0],
            );
        }
    }
    hits.push(UiHitBox {
        rect: pass_rect,
        action: MenuHitAction::RoomModalFocusPassword,
    });
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        fx + pass_w + 8.0,
        pass_box_y + 2.5,
        show_btn_w,
        30.0,
        tex.hd.pill_silver,
        if menu.room_modal_show_password {
            t(lang, "menu.hide_password")
        } else {
            t(lang, "menu.show_password")
        },
        10.5,
        None,
        MenuHitAction::RoomModalToggleShowPassword,
    );

    // Optional Remove Password toggle when editing a currently locked room
    let mut next_y = pass_box_y + 44.0;
    if currently_locked {
        let clear_lbl = if menu.room_modal_clear_password {
            t(lang, "menu.will_unlock")
        } else {
            t(lang, "menu.remove_password")
        };
        let clear_pill = if menu.room_modal_clear_password {
            tex.hd.pill_emerald
        } else {
            tex.hd.pill_red
        };
        let cw = (measure_hd_text_for(tex.hd.ui_font, 10.5, clear_lbl) + 26.0).max(118.0);
        draw_pill_button(
            q,
            hits,
            menu,
            tex,
            vp,
            fx,
            next_y,
            cw,
            24.0,
            clear_pill,
            clear_lbl,
            10.5,
            None,
            MenuHitAction::RoomModalToggleClearPassword,
        );
        next_y += 32.0;
    }

    // Subtle keyboard shortcut hint
    draw_hd_text_center(
        q,
        tex.hd.ui_font_clean,
        vp.x(mx + mw * 0.5),
        vp.y(next_y + 2.0),
        vp.l(10.0),
        t(lang, "menu.room_modal_hint"),
        [0.34, 0.42, 0.56, 1.0],
    );

    // Bottom confirm / cancel action pills
    let btn_y = my + mh - 46.0;
    let ok_lbl = if is_edit {
        t(lang, "menu.save")
    } else {
        t(lang, "menu.create_confirm")
    };
    let ok_action = if is_edit {
        MenuHitAction::ConfirmEditRoom
    } else {
        MenuHitAction::ConfirmCreateRoom
    };
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + mw * 0.5 - 116.0,
        btn_y,
        108.0,
        32.0,
        tex.hd.pill_gold,
        ok_lbl,
        12.5,
        None,
        ok_action,
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + mw * 0.5 + 8.0,
        btn_y,
        108.0,
        32.0,
        tex.hd.pill_silver,
        t(lang, "menu.cancel"),
        12.5,
        None,
        MenuHitAction::CloseModal,
    );
}

/// Renders the Locked Room Password Entry modal (`RoomModal::EnterPassword`).
fn build_enter_password_modal(
    q: &mut Vec<UiQuad>,
    hits: &mut Vec<UiHitBox>,
    menu: &MenuState,
    tex: &UiTextures,
    vp: &Vp,
) {
    let lang = menu.lang.as_str();
    let lay = enter_password_modal_layout(menu.room_modal_error.is_some());
    let mw = lay.mw;
    let mh = lay.mh;
    let mx = lay.mx;
    let my = lay.my;
    hits.push(UiHitBox {
        rect: vp.rect(mx, my, mw, mh),
        action: MenuHitAction::ConsumeModal,
    });

    q.push(UiQuad::rect(
        vp.x(mx + 4.0),
        vp.y(my + 6.0),
        vp.l(mw),
        vp.l(mh),
        [0.01, 0.04, 0.12, 0.42],
    ));
    draw_nine_slice(
        q,
        tex.hd.panel_chrome,
        vp.x(mx),
        vp.y(my),
        vp.l(mw),
        vp.l(mh),
        vp.l(18.0),
        vp.l(18.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    draw_nine_slice(
        q,
        tex.hd.title_bar,
        vp.x(mx + 14.0),
        vp.y(my + 12.0),
        vp.l(mw - 28.0),
        vp.l(30.0),
        vp.l(14.0),
        vp.l(10.0),
        [1.0, 1.0, 1.0, 1.0],
    );
    let title = t(lang, "menu.locked_room");
    let title_w = measure_hd_text_for(tex.hd.ui_font, 13.5, title);
    let lock_sz = 16.0;
    let header_start = mx + (mw - (lock_sz + 6.0 + title_w)) * 0.5;
    q.push(UiQuad::sprite(
        tex.hd.kart_lock_badge.id,
        vp.x(header_start),
        vp.y(my + 19.0),
        vp.l(lock_sz),
        vp.l(lock_sz),
        [0.0, 0.0, 1.0, 1.0],
        [1.0, 1.0, 1.0, 1.0],
    ));
    draw_hd_text(
        q,
        tex.hd.ui_font,
        vp.x(header_start + lock_sz + 6.0),
        vp.y(my + 19.5),
        vp.l(13.5),
        title,
        [1.0, 1.0, 1.0, 1.0],
    );

    // Target room banner (`[KR1001] Room Name`)
    let target_code = menu.pending_join_room_code.as_deref().unwrap_or("");
    let matched_room = menu
        .lobby_rooms
        .iter()
        .find(|r| r.room_code.eq_ignore_ascii_case(target_code));
    let target_has_custom_name = matched_room.is_some_and(|r| !r.room_name.trim().is_empty());
    let target_label = if let Some(room) = matched_room {
        if !room.room_name.trim().is_empty() {
            format!("[{}] {}", room.room_code, room.room_name.trim())
        } else {
            format!("[{}]", room.room_code)
        }
    } else if !target_code.is_empty() {
        format!("[{target_code}]")
    } else {
        t(lang, "menu.enter_room_password").to_string()
    };
    if !(menu.web_dom_chat && target_has_custom_name) {
        let target_fit = trunc_str_to_width(tex.hd.ui_font_clean, 12.5, &target_label, mw - 64.0);
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(mx + mw * 0.5),
            vp.y(my + 55.0),
            vp.l(12.5),
            &target_fit,
            [0.08, 0.16, 0.30, 1.0],
        );
    }
    draw_hd_text_center(
        q,
        tex.hd.ui_font_clean,
        vp.x(mx + mw * 0.5),
        vp.y(my + 76.0),
        vp.l(10.8),
        t(lang, "menu.enter_room_password_hint"),
        [0.34, 0.42, 0.56, 1.0],
    );

    let blink_on = ((menu.chat_caret_s * 2.0) as u32) % 2 == 0;
    let fx = lay.fx;
    let show_btn_w = lay.show_btn_w;
    let pass_w = lay.pass_w;
    let pass_box_y = lay.pass_box_y;
    let pass_rect = vp.rect(fx, pass_box_y, pass_w, 36.0);
    q.push(UiQuad::rect(
        pass_rect[0],
        pass_rect[1],
        pass_rect[2],
        pass_rect[3],
        [0.16, 0.48, 0.96, 1.0],
    ));
    q.push(UiQuad::rect(
        vp.x(fx + 2.0),
        vp.y(pass_box_y + 2.0),
        vp.l(pass_w - 4.0),
        vp.l(32.0),
        [1.0, 1.0, 1.0, 1.0],
    ));
    if !menu.web_dom_chat {
        if menu.room_modal_password.is_empty() {
            let ph = if blink_on {
                format!("| {}", t(lang, "menu.enter_room_password"))
            } else {
                t(lang, "menu.enter_room_password").to_string()
            };
            let ph_fit = trunc_str_to_width(tex.hd.ui_font_clean, 12.5, &ph, pass_w - 18.0);
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(fx + 10.0),
                vp.y(pass_box_y + 10.5),
                vp.l(12.5),
                &ph_fit,
                [0.54, 0.60, 0.68, 1.0],
            );
        } else {
            let masked = if menu.room_modal_show_password {
                menu.room_modal_password.clone()
            } else {
                std::iter::repeat('•')
                    .take(menu.room_modal_password.chars().count().min(24))
                    .collect()
            };
            let shown = if blink_on {
                format!("{masked}|")
            } else {
                masked
            };
            let shown_fit = trunc_str_to_width(tex.hd.ui_font_clean, 14.0, &shown, pass_w - 18.0);
            draw_hd_text(
                q,
                tex.hd.ui_font_clean,
                vp.x(fx + 10.0),
                vp.y(pass_box_y + 9.5),
                vp.l(14.0),
                &shown_fit,
                [0.05, 0.11, 0.24, 1.0],
            );
        }
    }
    hits.push(UiHitBox {
        rect: pass_rect,
        action: MenuHitAction::RoomModalFocusPassword,
    });
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        fx + pass_w + 8.0,
        pass_box_y + 3.0,
        show_btn_w,
        30.0,
        tex.hd.pill_silver,
        if menu.room_modal_show_password {
            t(lang, "menu.hide_password")
        } else {
            t(lang, "menu.show_password")
        },
        10.5,
        None,
        MenuHitAction::RoomModalToggleShowPassword,
    );

    if let Some(ref err) = menu.room_modal_error {
        let err_fit = trunc_str_to_width(tex.hd.ui_font_clean, 11.0, err, mw - 56.0);
        draw_hd_text_center(
            q,
            tex.hd.ui_font_clean,
            vp.x(mx + mw * 0.5),
            vp.y(pass_box_y + 45.0),
            vp.l(11.0),
            &err_fit,
            [0.82, 0.14, 0.16, 1.0],
        );
    }

    let btn_y = my + mh - 46.0;
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + mw * 0.5 - 116.0,
        btn_y,
        108.0,
        32.0,
        tex.hd.pill_gold,
        t(lang, "menu.join"),
        12.5,
        None,
        MenuHitAction::ConfirmEnterPassword,
    );
    draw_pill_button(
        q,
        hits,
        menu,
        tex,
        vp,
        mx + mw * 0.5 + 8.0,
        btn_y,
        108.0,
        32.0,
        tex.hd.pill_silver,
        t(lang, "menu.cancel"),
        12.5,
        None,
        MenuHitAction::CloseModal,
    );
}

#[allow(dead_code)]
fn _keep_measure_used() -> f32 {
    measure_hd_text(12.0, "KR")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_menu() -> MenuState {
        let mut m = MenuState::from_catalog(&TrackCatalog::default(), &KartCatalog::default(), None);
        m.screen = MenuScreen::Room;
        m.open = true;
        m
    }

    #[test]
    fn bottom_right_audio_popup_and_slider_drag() {
        let mut menu = test_menu();
        let vp = Vp::new(800.0, 600.0);

        // Toggle popup open using bottom-right compact speaker icon bounds (`758..784, 568..592`)
        menu.hit_boxes.borrow_mut().push(UiHitBox {
            rect: vp.rect(758.0, 568.0, 26.0, 24.0),
            action: MenuHitAction::ToggleAudioPopup,
        });
        assert_eq!(menu.handle_mouse_click(771.0, 580.0), None);
        assert!(menu.audio_popup_open);

        // Register slider track hitboxes matching `build_audio_popup` (x=610..722, py=424)
        menu.hit_boxes.borrow_mut().push(UiHitBox {
            rect: vp.rect(607.0, 456.0, 118.0, 24.0),
            action: MenuHitAction::AudioSliderTrack(0),
        });
        menu.hit_boxes.borrow_mut().push(UiHitBox {
            rect: vp.rect(607.0, 487.0, 118.0, 24.0),
            action: MenuHitAction::AudioSliderTrack(1),
        });

        // Click midpoint of BGM slider -> ~50%
        let act = menu.handle_mouse_click(666.0, 499.0);
        assert!(matches!(
            act,
            Some(MenuAction::SetAudio {
                bgm_pct: 49..=51,
                audio_enabled: true,
                bgm_muted: false,
                ..
            })
        ));
        // Drag to far right of BGM slider -> 100%
        let drag_act = menu.handle_mouse_drag(725.0, 499.0);
        assert!(matches!(
            drag_act,
            Some(MenuAction::SetAudio { bgm_pct: 100, .. })
        ));
        menu.handle_mouse_release();
        assert_eq!(menu.dragging_audio_channel, None);
    }

    fn test_ui_textures(tex_white: kr_render::overlay::UiTexMeta) -> UiTextures {
        UiTextures {
            white: tex_white,
            aw_01: None,
            tacho_classic_en: None,
            tacho_classic_cn: None,
            tacho_cotton: None,
            tacho_bike: None,
            tacho_pylon: None,
            tacho_angel: None,
            hud_labels_en: None,
            hud_labels_cn: None,
            hud_ranks_hd: None,
            hud_gold_digits_hd: None,
            hud_lucci_digits_hd: None,
            aw_02: None,
            aw_05: None,
            nitro_frame: None,
            nitro_fill: None,
            nitro_icon: None,
            team_nitro_icon: None,
            team_nitro_fill: None,
            hd: crate::hd_hud::HdHudAssets::dummy(tex_white),
            item_icons: Default::default(),
            team_booster_icon: None,
            team_booster_mini: None,
            crosshair_a: None,
            crosshair_b: None,
            crosshair_c: None,
            minimap: None,
            minimap_folder: String::new(),
            thumbs: Default::default(),
            room_bg: None,
            rider_card: None,
            track_card: None,
            room_ui02: None,
            lobby_speed_slot: None,
            lobby_item_slot: None,
            garage_card: None,
            icon_start: None,
            icon_ready: None,
            icon_track: None,
            icon_kart: None,
            icon_char: None,
            icon_mode: None,
            icon_back: None,
            char_faces: Default::default(),
            gloves: Default::default(),
            previews: Default::default(),
            login_bg: None,
        }
    }

    #[test]
    fn bottom_bar_has_only_audio_hitbox() {
        let mut menu = test_menu();
        let vp = Vp::new(800.0, 600.0);
        let tex_white = kr_render::overlay::UiTexMeta {
            id: kr_render::overlay::UiTexId(1),
            width: 4,
            height: 4,
        };
        let mut q = Vec::new();
        let mut hits = Vec::new();
        let tex = test_ui_textures(tex_white);

        menu.screen = MenuScreen::Lobby;
        hits.clear();
        build_bottom_taskbar(&mut q, &mut hits, &menu, &tex, &vp);
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0].action, MenuHitAction::SignOut);
        assert_eq!(hits[1].action, MenuHitAction::ToggleGraphicsPopup);
        assert!((hits[1].rect[0] - 726.0).abs() < 0.5);
        assert_eq!(hits[2].action, MenuHitAction::ToggleAudioPopup);
        assert!((hits[2].rect[0] - 758.0).abs() < 0.5);

        menu.screen = MenuScreen::Room;
        hits.clear();
        build_bottom_taskbar(&mut q, &mut hits, &menu, &tex, &vp);
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0].action, MenuHitAction::LeaveToLobby);
        assert!((hits[0].rect[0] - 16.0).abs() < 0.5);
        assert_eq!(hits[1].action, MenuHitAction::ToggleGraphicsPopup);
        assert!((hits[1].rect[0] - 726.0).abs() < 0.5);
        assert_eq!(hits[2].action, MenuHitAction::ToggleAudioPopup);
        assert!((hits[2].rect[0] - 758.0).abs() < 0.5);
    }

    #[test]
    fn bottom_right_graphics_popup_toggles_and_reload_tracking() {
        let mut menu = test_menu();
        menu.sync_graphics_boot(
            true,
            "balanced",
            "auto",
            0,
            0,
            "auto",
            "auto",
            false,
            "WebGPU · 2400x1800 · 4xAA · 8xAF".into(),
        );
        assert!(!menu.graphics_popup_open);
        assert!(!menu.graphics.needs_reload);

        // Opening Graphics popup closes Audio popup and vice versa.
        menu.audio_popup_open = true;
        let _ = menu.dispatch_hit(MenuHitAction::ToggleGraphicsPopup);
        assert!(menu.graphics_popup_open);
        assert!(!menu.audio_popup_open);

        // Live settings (Resolution / FPS) apply immediately without requiring reload.
        let act = menu.dispatch_hit(MenuHitAction::SetGraphicsScale("fast"));
        assert!(matches!(act, Some(MenuAction::SetGraphics(ref g)) if g.scale == "fast" && !g.needs_reload));
        let act2 = menu.dispatch_hit(MenuHitAction::SetGraphicsFps("cap60"));
        assert!(matches!(act2, Some(MenuAction::SetGraphics(ref g)) if g.fps_mode == "cap60" && !g.needs_reload));

        // Boot-level settings (MSAA, AF, GPU engine, Worker, Diag) mark needs_reload=true,
        // and reverting back to boot values clears needs_reload cleanly.
        let act3 = menu.dispatch_hit(MenuHitAction::SetGraphicsBackend("webgl2"));
        assert!(matches!(act3, Some(MenuAction::SetGraphics(ref g)) if g.gpu_backend == "webgl2" && g.needs_reload));
        let act4 = menu.dispatch_hit(MenuHitAction::SetGraphicsBackend("auto"));
        assert!(matches!(act4, Some(MenuAction::SetGraphics(ref g)) if g.gpu_backend == "auto" && !g.needs_reload));

        let _ = menu.dispatch_hit(MenuHitAction::SetGraphicsMsaa(1));
        assert!(menu.graphics.needs_reload);
        let reload_act = menu.dispatch_hit(MenuHitAction::ApplyGraphicsReload);
        assert!(matches!(reload_act, Some(MenuAction::ApplyGraphicsReload(ref g)) if g.msaa == 1));

        // Reset restores defaults cleanly.
        let reset_act = menu.dispatch_hit(MenuHitAction::ResetGraphicsDefaults);
        assert!(matches!(
            reset_act,
            Some(MenuAction::SetGraphics(ref g))
                if g.scale == "balanced"
                    && g.fps_mode == "auto"
                    && g.msaa == 0
                    && g.aniso == 0
                    && g.gpu_backend == "auto"
                    && g.worker_mode == "auto"
                    && !g.diag_overlay
                    && !g.needs_reload
                    && g.drift_key == DEFAULT_DRIFT_KEY
                    && g.item_key == DEFAULT_ITEM_KEY
        ));
    }

    #[test]
    fn custom_drift_and_item_keybindings_rebind_swap_and_reset() {
        let mut menu = test_menu();
        menu.graphics_popup_open = true;

        // Default dual-Shift / dual-Ctrl / Space resolution.
        assert_eq!(
            match_racing_key("ShiftLeft", "ShiftLeft", "ControlLeft"),
            Some(RacingKeyAction::Drift(1))
        );
        assert_eq!(
            match_racing_key("ShiftRight", "ShiftLeft", "ControlLeft"),
            Some(RacingKeyAction::Drift(2))
        );
        assert_eq!(
            match_racing_key("ControlRight", "ShiftLeft", "ControlLeft"),
            Some(RacingKeyAction::Item(4))
        );
        assert_eq!(
            match_racing_key("Space", "ShiftLeft", "ControlLeft"),
            Some(RacingKeyAction::Item(1))
        );

        // Rebind Drift -> KeyZ via capture mode, Item -> MetaLeft (macOS Command).
        assert!(menu.dispatch_hit(MenuHitAction::StartRebind(RebindTarget::Drift)).is_none());
        assert!(menu.is_rebinding());
        // Escape cancels rebinding without closing the popup.
        assert!(menu.handle_key_escape().is_none());
        assert!(!menu.is_rebinding());
        assert!(menu.graphics_popup_open);

        assert!(menu.dispatch_hit(MenuHitAction::StartRebind(RebindTarget::Drift)).is_none());
        let act_d = menu.handle_key_rebind("KeyZ");
        assert!(matches!(act_d, Some(MenuAction::SetGraphics(ref g)) if g.drift_key == "KeyZ" && !g.needs_reload));

        assert!(menu.dispatch_hit(MenuHitAction::StartRebind(RebindTarget::Item)).is_none());
        let act_i = menu.handle_key_rebind("MetaLeft");
        assert!(matches!(act_i, Some(MenuAction::SetGraphics(ref g)) if g.item_key == "MetaLeft" && !g.needs_reload));

        // Customized Drift=KeyZ must NOT match ShiftLeft/ShiftRight, and Item=MetaLeft must NOT match ControlLeft/ControlRight.
        assert_eq!(match_racing_key("KeyZ", "KeyZ", "MetaLeft"), Some(RacingKeyAction::Drift(1)));
        assert_eq!(match_racing_key("ShiftLeft", "KeyZ", "MetaLeft"), None);
        assert_eq!(match_racing_key("ShiftRight", "KeyZ", "MetaLeft"), None);
        assert_eq!(match_racing_key("MetaLeft", "KeyZ", "MetaLeft"), Some(RacingKeyAction::Item(2)));
        assert_eq!(match_racing_key("ControlLeft", "KeyZ", "MetaLeft"), None);

        // Binding Item to Drift's current key swaps cleanly (no collision or unbound action).
        let swap = menu.dispatch_hit(MenuHitAction::SetItemKeyPreset("KeyZ"));
        assert!(matches!(swap, Some(MenuAction::SetGraphics(ref g)) if g.item_key == "KeyZ" && g.drift_key == "MetaLeft"));

        // Binding Space to Drift gives Drift priority over Space's secondary Item role.
        assert_eq!(match_racing_key("Space", "Space", "MetaLeft"), Some(RacingKeyAction::Drift(1)));

        // Presets + labels.
        assert_eq!(key_display_label("MetaLeft"), "L-CMD");
        assert_eq!(key_display_label("KeyZ"), "Z");
        assert!(menu.dispatch_hit(MenuHitAction::SetDriftKeyPreset("KeyZ")).is_some());
        assert!(menu.dispatch_hit(MenuHitAction::SetItemKeyPreset("MetaLeft")).is_some());
        assert_eq!(menu.graphics.drift_key, "KeyZ");
        assert_eq!(menu.graphics.item_key, "MetaLeft");

        // Reset restores classic defaults.
        let rst = menu.dispatch_hit(MenuHitAction::ResetGraphicsDefaults);
        assert!(matches!(rst, Some(MenuAction::SetGraphics(ref g)) if g.drift_key == "ShiftLeft" && g.item_key == "ControlLeft"));
    }

    #[test]
    fn clicking_outside_modal_closes_it_and_per_slot_hover_isolates_slot() {
        let mut menu = test_menu();
        let vp = Vp::new(800.0, 600.0);

        // 1) Open CharPicker modal -> register backdrop CloseModal + inner ConsumeModal box
        menu.modal = RoomModal::CharPicker;
        {
            let mut hb = menu.hit_boxes.borrow_mut();
            hb.clear();
            hb.push(UiHitBox {
                rect: vp.rect(0.0, 0.0, 800.0, 600.0),
                action: MenuHitAction::CloseModal,
            });
            hb.push(UiHitBox {
                rect: vp.rect(84.0, 72.0, 632.0, 446.0),
                action: MenuHitAction::ConsumeModal,
            });
        }
        // Clicking empty space inside modal does NOT close it
        menu.handle_mouse_click(120.0, 100.0);
        assert_eq!(menu.modal, RoomModal::CharPicker);
        // Clicking outside modal (on the dark scrim) closes it and restores Room view
        menu.handle_mouse_click(20.0, 20.0);
        assert_eq!(menu.modal, RoomModal::None);

        // 2) Per-slot hover check highlights ONLY the hovered slot rect, not adjacent slots
        menu.handle_mouse_move(320.0, 120.0);
        let slot0 = vp.rect(270.0, 50.0, 123.0, 225.0);
        let slot1 = vp.rect(397.0, 50.0, 123.0, 225.0);
        assert!(menu.is_rect_hovered(slot0));
        assert!(!menu.is_rect_hovered(slot1));

        // 3) Clicking a specific empty slot toggles AI on THAT exact slot rather than slot 0
        menu.hit_boxes.borrow_mut().clear();
        menu.hit_boxes.borrow_mut().push(UiHitBox {
            rect: vp.rect(524.0, 279.0, 123.0, 225.0),
            action: MenuHitAction::ToggleAiSlot(5),
        });
        assert!(matches!(
            menu.handle_mouse_click(580.0, 360.0),
            Some(MenuAction::UpdateSettings(_))
        ));
        assert_eq!(menu.ai_count, 1);
        assert_eq!(menu.ai_slots, [false, false, false, false, false, true, false]);
    }

    #[test]
    fn race_pause_popup_actions_escape_retry_return_and_outside_click() {
        let mut menu = test_menu();
        menu.open = false;
        menu.race_loaded = true;
        menu.race_pause_open = true;

        // While waiting room is open with race_loaded, Esc should NOT bypass back into race.
        menu.open = true;
        assert_eq!(menu.handle_key_escape(), None);
        assert!(menu.open);
        menu.open = false;

        let tex_white = kr_render::overlay::UiTexMeta {
            id: kr_render::overlay::UiTexId(0),
            width: 64,
            height: 64,
        };
        let tex = test_ui_textures(tex_white);

        let mut quads = Vec::new();
        append_race_pause_popup_quads(&menu, &tex, 800.0, 600.0, &mut quads);
        assert!(!quads.is_empty());

        // Clicking empty chrome inside dialog consumes click without closing popup
        assert_eq!(menu.handle_mouse_click(400.0, 226.0), None);
        assert!(menu.race_pause_open);

        // Clicking left icon button emits RaceRetry and closes popup
        assert_eq!(menu.handle_mouse_click(350.0, 300.0), Some(MenuAction::RaceRetry));
        assert!(!menu.race_pause_open);

        // Re-open, clicking right icon button emits RaceReturnToRoom and closes popup
        menu.race_pause_open = true;
        append_race_pause_popup_quads(&menu, &tex, 800.0, 600.0, &mut quads);
        assert_eq!(
            menu.handle_mouse_click(450.0, 300.0),
            Some(MenuAction::RaceReturnToRoom)
        );
        assert!(!menu.race_pause_open);

        // Re-open, clicking outside dialog dismisses back into race
        menu.race_pause_open = true;
        append_race_pause_popup_quads(&menu, &tex, 800.0, 600.0, &mut quads);
        assert_eq!(menu.handle_mouse_click(20.0, 20.0), Some(MenuAction::ResumeRace));
        assert!(!menu.race_pause_open);

        // Pressing Esc when race_pause_open also resumes cleanly
        menu.race_pause_open = true;
        assert_eq!(menu.handle_key_escape(), Some(MenuAction::ResumeRace));
        assert!(!menu.race_pause_open);
    }

    #[test]
    fn room_ready_icon_differs_between_owner_and_guest() {
        let mut menu = test_menu();
        let catalog = TrackCatalog::default();
        let vp = Vp::new(800.0, 600.0);
        let tex_white = kr_render::overlay::UiTexMeta {
            id: kr_render::overlay::UiTexId(0),
            width: 64,
            height: 64,
        };
        let start_id = kr_render::overlay::UiTexId(91);
        let ready_id = kr_render::overlay::UiTexId(92);
        let blue_pill_id = kr_render::overlay::UiTexId(93);
        let gold_pill_id = kr_render::overlay::UiTexId(94);
        let silver_pill_id = kr_render::overlay::UiTexId(95);
        let mut tex = test_ui_textures(tex_white);
        tex.hd.pill_blue.id = blue_pill_id;
        tex.hd.pill_gold.id = gold_pill_id;
        tex.hd.pill_silver.id = silver_pill_id;
        tex.icon_start = Some(kr_render::overlay::UiTexMeta {
            id: start_id,
            width: 64,
            height: 64,
        });
        tex.icon_ready = Some(kr_render::overlay::UiTexMeta {
            id: ready_id,
            width: 64,
            height: 64,
        });

        let make_snap = |you_slot: u8, guest_ready: bool| RoomSnapshot {
            room_code: "TEST".to_string(),
            room_name: String::new(),
            has_password: false,
            you_slot,
            owner_slot: 0,
            phase: NetRoomPhase::Lobby,
            race_id: 0,
            server_now_ms: 0,
            server_race_start_ms: 0,
            server_now_us: 0,
            server_race_start_us: 0,
            finish_countdown_end_us: 0,
            sync_hz: 60,
            winner_slot: None,
            settings: RoomSettings::default(),
            members: vec![
                kr_net::room::RoomMember {
                    slot: 0,
                    name: "HOST".to_string(),
                    rp: 0,
                    license_level: 0,
                    team: 0,
                    kart_id: 1,
                    kart_folder: "cottonSR".to_string(),
                    char_name: "dao".to_string(),
                    ready: true,
                    loaded: false,
                    is_owner: true,
                    finished: false,
                    finish_time_ms: None,
                    in_race: false,
                },
                kr_net::room::RoomMember {
                    slot: 1,
                    name: "GUEST".to_string(),
                    rp: 0,
                    license_level: 0,
                    team: 1,
                    kart_id: 1,
                    kart_folder: "cottonSR".to_string(),
                    char_name: "bazzi".to_string(),
                    ready: guest_ready,
                    loaded: false,
                    is_owner: false,
                    finished: false,
                    finish_time_ms: None,
                    in_race: false,
                },
            ],
            notice: None,
        };

        // 1a) Room owner with unready guest sees `icon_start` on locked `pill_silver`, NOT `pill_gold`,
        //     and clicking START blocks race launch with a clear waiting-for-ready error!
        menu.room_snapshot = Some(make_snap(0, false));
        let (mut q, mut hits) = (Vec::new(), Vec::new());
        build_room_screen(&mut q, &mut hits, &menu, &catalog, &tex, &vp);
        assert!(q.iter().any(|quad| quad.tex == start_id));
        assert!(!q.iter().any(|quad| quad.tex == ready_id));
        assert!(!q.iter().any(|quad| quad.tex == gold_pill_id));
        assert!(q.iter().any(|quad| quad.tex == silver_pill_id && quad.y < vp.y(120.0)));
        assert_eq!(menu.dispatch_hit(MenuHitAction::StartOrReady), None);
        assert!(menu
            .status_error
            .as_deref()
            .is_some_and(|s| s.contains("准备") || s.contains("READY")));
        // Also verify English mode produces English ready warning!
        menu.lang = "en".to_string();
        assert_eq!(menu.dispatch_hit(MenuHitAction::StartOrReady), None);
        assert!(menu
            .status_error
            .as_deref()
            .is_some_and(|s| s.contains("READY")));
        menu.lang = "zh-CN".to_string();

        // 1b) Once EVERY guest presses READY, room owner sees bright `pill_gold` and START launches!
        menu.room_snapshot = Some(make_snap(0, true));
        q.clear();
        hits.clear();
        build_room_screen(&mut q, &mut hits, &menu, &catalog, &tex, &vp);
        assert!(q.iter().any(|quad| quad.tex == start_id));
        assert!(q.iter().any(|quad| quad.tex == gold_pill_id));
        assert_eq!(
            menu.dispatch_hit(MenuHitAction::StartOrReady),
            Some(MenuAction::StartRace)
        );

        // 2) Non-room owner sees `icon_ready` (never `icon_start`), with `pill_blue` while unready
        //    and `pill_gold` (orange highlight) only when ready is active
        for guest_ready in [false, true] {
            menu.room_snapshot = Some(make_snap(1, guest_ready));
            q.clear();
            hits.clear();
            build_room_screen(&mut q, &mut hits, &menu, &catalog, &tex, &vp);
            assert!(q.iter().any(|quad| quad.tex == ready_id));
            assert!(!q.iter().any(|quad| quad.tex == start_id));
            assert_eq!(q.iter().any(|quad| quad.tex == gold_pill_id), guest_ready);
            if !guest_ready {
                assert!(q.iter().any(|quad| quad.tex == blue_pill_id && quad.y < vp.y(120.0)));
            }
        }
    }

    #[test]
    fn speed_channel_picker_and_license_gating_block_unlicensed_l2_l1() {
        let catalog = TrackCatalog::default();
        let karts = KartCatalog::default();
        let mut menu = MenuState::from_catalog(&catalog, &karts, None);
        assert_eq!(menu.speed_type, SPEED_CHANNEL_ROOKIE);

        let make_profile = |license_level: u8| kr_store::PlayerProfile {
            id: 1,
            username: "UnlicensedRider".into(),
            has_password: false,
            lucci: 0,
            rp: 0,
            license_level,
            license_exams_cleared: 0,
            story_steps_cleared: 0,
            equipped_kart_id: 114,
            equipped_kart_folder: "cotton7".into(),
            equipped_char: "dao".into(),
            owned_karts: vec![114],
            owned_chars: vec!["dao".into()],
            unlock_all: false,
            records: Vec::new(),
        };

        // 1) Brand-new unlicensed rider (`license_level = 0`): blocked from joining L2/L1 rooms & switching to L2/L1.
        menu.apply_profile(make_profile(0));
        assert_eq!(menu.speed_type, SPEED_CHANNEL_ROOKIE);
        menu.lobby_rooms = vec![
            RoomListing {
                room_code: "KR1001".into(),
                room_name: String::new(),
                has_password: false,
                owner_name: "L2Pro".into(),
                track_id: "village_R01".into(),
                mode: "speedindi".into(),
                speed_type: SPEED_CHANNEL_L2,
                player_count: 1,
                max_players: 8,
                phase: NetRoomPhase::Lobby,
            },
            RoomListing {
                room_code: "KR1002".into(),
                room_name: String::new(),
                has_password: false,
                owner_name: "RookieHost".into(),
                track_id: "village_R01".into(),
                mode: "speedindi".into(),
                speed_type: SPEED_CHANNEL_ROOKIE,
                player_count: 1,
                max_players: 8,
                phase: NetRoomPhase::Lobby,
            },
        ];
        assert_eq!(menu.dispatch_hit(MenuHitAction::JoinListedRoom("KR1001".into())), None);
        assert!(menu.status_error.as_deref().is_some_and(|e| e.contains("L2")));
        assert_eq!(
            menu.dispatch_hit(MenuHitAction::JoinListedRoom("KR1002".into())),
            Some(MenuAction::JoinRoom {
                room_code: "KR1002".into(),
                password: None,
            })
        );

        // Open channel picker modal in solo room -> selecting L2 or L1 is blocked!
        assert_eq!(menu.dispatch_hit(MenuHitAction::OpenChannelPicker), None);
        assert_eq!(menu.modal, RoomModal::ChannelPicker);
        assert_eq!(menu.dispatch_hit(MenuHitAction::PickSpeedChannel(SPEED_CHANNEL_L2)), None);
        assert_eq!(menu.speed_type, SPEED_CHANNEL_ROOKIE);
        assert!(menu.status_error.as_deref().is_some_and(|e| e.contains("L2")));
        assert_eq!(menu.dispatch_hit(MenuHitAction::PickSpeedChannel(SPEED_CHANNEL_L1)), None);
        assert_eq!(menu.speed_type, SPEED_CHANNEL_ROOKIE);
        assert!(menu.status_error.as_deref().is_some_and(|e| e.contains("L1")));

        // 2) After earning L2 License (`license_level = 4`): can select L2, still blocked from L1!
        menu.apply_profile(make_profile(4));
        assert!(matches!(
            menu.dispatch_hit(MenuHitAction::PickSpeedChannel(SPEED_CHANNEL_L2)),
            Some(MenuAction::UpdateSettings(ref s)) if s.speed_type == SPEED_CHANNEL_L2
        ));
        assert_eq!(menu.speed_type, SPEED_CHANNEL_L2);
        assert_eq!(menu.modal, RoomModal::None);
        assert_eq!(menu.dispatch_hit(MenuHitAction::PickSpeedChannel(SPEED_CHANNEL_L1)), None);
        assert!(menu.status_error.as_deref().is_some_and(|e| e.contains("L1")));

        // 3) If an unlicensed guest is in the L2 owner's Rookie room, owner CANNOT upgrade room to L2!
        menu.room_snapshot = Some(RoomSnapshot {
            room_code: "KR2001".into(),
            room_name: String::new(),
            has_password: false,
            you_slot: 0,
            owner_slot: 0,
            phase: NetRoomPhase::Lobby,
            race_id: 0,
            server_now_ms: 0,
            server_race_start_ms: 0,
            server_now_us: 0,
            server_race_start_us: 0,
            finish_countdown_end_us: 0,
            sync_hz: 60,
            winner_slot: None,
            settings: RoomSettings {
                speed_type: SPEED_CHANNEL_ROOKIE,
                ..RoomSettings::default()
            },
            members: vec![
                kr_net::room::RoomMember {
                    slot: 0,
                    name: "UnlicensedRider".into(),
                    rp: 0,
                    license_level: 4,
                    team: 0,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                    ready: true,
                    loaded: false,
                    is_owner: true,
                    finished: false,
                    finish_time_ms: None,
                    in_race: false,
                },
                kr_net::room::RoomMember {
                    slot: 1,
                    name: "NewbieGuest".into(),
                    rp: 0,
                    license_level: 0,
                    team: 1,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                    ready: false,
                    loaded: false,
                    is_owner: false,
                    finished: false,
                    finish_time_ms: None,
                    in_race: false,
                },
            ],
            notice: None,
        });
        menu.speed_type = SPEED_CHANNEL_ROOKIE;
        assert_eq!(menu.dispatch_hit(MenuHitAction::PickSpeedChannel(SPEED_CHANNEL_L2)), None);
        assert!(menu.status_error.as_deref().is_some_and(|e| e.contains("L2")));

        // 4) After earning L1 License (`license_level = 5`) in solo room: L1 Pro unlocks!
        menu.room_snapshot = None;
        menu.apply_profile(make_profile(5));
        assert!(matches!(
            menu.dispatch_hit(MenuHitAction::PickSpeedChannel(SPEED_CHANNEL_L1)),
            Some(MenuAction::UpdateSettings(ref s)) if s.speed_type == SPEED_CHANNEL_L1
        ));
        assert_eq!(menu.speed_type, SPEED_CHANNEL_L1);
    }

    #[test]
    fn chinese_unicode_chat_input_and_emotion_bubbles() {
        let catalog = TrackCatalog::default();
        let karts = KartCatalog::default();
        let mut menu = MenuState::from_catalog(&catalog, &karts, None);
        menu.open = true;
        menu.screen = MenuScreen::Room;
        menu.chat_focused = true;

        // Native char input accepts Chinese & punctuation (not ASCII-only!)
        for ch in "豆包输入法！".chars() {
            assert!(menu.handle_key_char(ch), "expected Chinese char '{ch}' accepted");
        }
        assert_eq!(menu.chat_input, "豆包输入法！");
        assert_eq!(
            menu.submit_chat_input(),
            Some(MenuAction::SendChat("豆包输入法！".into()))
        );
        assert!(menu.chat_input.is_empty());

        // Direct DOM IME submission triggers Chinese emotion gesture & anchor positions
        assert_eq!(
            menu.send_chat_text("哈哈哈来跑城镇高速！"),
            Some(MenuAction::SendChat("哈哈哈来跑城镇高速！".into()))
        );
        assert_eq!(menu.chat_bubbles.len(), 1);
        assert_eq!(menu.chat_bubbles[0].anim_idx, 1); // laugh gesture
        let anchors = menu.active_chat_bubble_anchors();
        assert_eq!(anchors.len(), 1);
        assert_eq!(anchors[0].4, "哈哈哈来跑城镇高速！");

        assert_eq!(
            menu.send_chat_text("加油冲666！"),
            Some(MenuAction::SendChat("加油冲666！".into()))
        );
        assert_eq!(menu.chat_bubbles[0].anim_idx, 49); // cheer gesture

        // In web DOM chat mode, clicking canvas SEND button requests DOM input flush
        menu.web_dom_chat = true;
        assert_eq!(
            menu.dispatch_hit(MenuHitAction::SendChatButton),
            Some(MenuAction::RequestDomChatSubmit)
        );
    }

    #[test]
    fn kart_picker_sorts_owned_first_and_separates_buy_button() {
        let catalog = TrackCatalog::default();
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = kr_rho::Vfs::open_data_dir(&data_dir).expect("vfs");
        let karts = KartCatalog::load(&vfs);
        let mut menu = MenuState::from_catalog(&catalog, &karts, None);
        // Simulate a rider owning 3 karts (including one far down the catalog like bike20 = 293!)
        let prof = kr_store::PlayerProfile {
            id: 7,
            username: "GarageTester".into(),
            has_password: false,
            lucci: 5000,
            rp: 0,
            license_level: 4,
            license_exams_cleared: 0,
            story_steps_cleared: 0,
            equipped_kart_id: 293,
            equipped_kart_folder: "bike20".into(),
            equipped_char: "dao".into(),
            owned_karts: vec![114, 150, 293],
            owned_chars: vec!["dao".into()],
            unlock_all: false,
            records: Vec::new(),
        };
        menu.apply_profile(prof);

        let sorted = menu.sorted_kart_indices();
        assert_eq!(sorted.len(), menu.karts.len());
        let owned_count = menu.karts.iter().filter(|k| menu.owns_kart(k.kart_id)).count();
        assert!(owned_count >= 3 && owned_count < menu.karts.len());
        // Slot 0 MUST be the equipped kart (bike20 = 293), and ALL owned karts precede ALL unowned karts!
        assert_eq!(menu.karts[sorted[0]].kart_id, 293);
        for &idx in &sorted[..owned_count] {
            assert!(
                menu.owns_kart(menu.karts[idx].kart_id),
                "unowned kart {} appeared before owned boundary!",
                menu.karts[idx].folder
            );
        }
        // Every remaining kart MUST be unowned (pushed to later positions/pages)!
        for &idx in &sorted[owned_count..] {
            assert!(
                !menu.owns_kart(menu.karts[idx].kart_id),
                "owned kart {} leaked after unowned boundary!",
                menu.karts[idx].folder
            );
        }

        // OpenKartPicker lands on Page 0 and visible_preview_kart_dirs follows sorted order!
        menu.dispatch_hit(MenuHitAction::OpenKartPicker);
        assert_eq!(menu.modal, RoomModal::KartPicker);
        assert_eq!(menu.kart_page, 0);
        let vis = menu.visible_preview_kart_dirs();
        assert_eq!(vis.first().map(|s| s.as_str()), Some("bike20"));

        // Clicking an unowned card body (`PickKart`) does NOT accidentally buy; it sets status_error!
        let unowned_idx = sorted[owned_count];
        let unowned_id = menu.karts[unowned_idx].kart_id;
        let unowned_folder = menu.karts[unowned_idx].folder.clone();
        assert_eq!(menu.dispatch_hit(MenuHitAction::PickKart(unowned_idx)), None);
        assert!(menu.status_error.is_some());

        // Clicking the dedicated Purchase button (`BuyKartBtn`) emits `MenuAction::BuyKart`!
        assert_eq!(
            menu.dispatch_hit(MenuHitAction::BuyKartBtn(unowned_idx)),
            Some(MenuAction::BuyKart {
                kart_id: unowned_id,
                kart_folder: unowned_folder,
            })
        );

        // Keyboard kart switching (`step_value` on cursor 3) cycles strictly through ALL OWNED
        // karts in chronological engine-generation order without oscillating!
        menu.modal = RoomModal::None;
        menu.cursor = 3;
        let mut visited_owned = std::collections::HashSet::new();
        visited_owned.insert(menu.current_kart_id());
        for _ in 0..(owned_count + 3) {
            menu.step_value(1);
            assert!(
                menu.owns_kart(menu.current_kart_id()),
                "keyboard kart switching selected unowned kart #{}!",
                menu.current_kart_id()
            );
            visited_owned.insert(menu.current_kart_id());
        }
        assert_eq!(
            visited_owned.len(),
            owned_count,
            "keyboard kart cycling must visit every owned kart without oscillating!"
        );

        // Verify engine-generation sorting inside BOTH owned (after equipped slot 0) AND unowned groups!
        let mut prev_owned_gen = 0u8;
        for &idx in &sorted[1..owned_count] {
            let gk = kart_engine_gen_sort_key(menu.kart_gen_of(idx));
            assert!(
                gk >= prev_owned_gen,
                "owned karts not sorted by engine gen: {} (gen {}) after gen {}",
                menu.karts[idx].folder,
                gk,
                prev_owned_gen
            );
            prev_owned_gen = gk;
        }
        let mut prev_unowned_gen = 0u8;
        for &idx in &sorted[owned_count..] {
            let gk = kart_engine_gen_sort_key(menu.kart_gen_of(idx));
            assert!(
                gk >= prev_unowned_gen,
                "unowned karts not sorted by engine gen: {} (gen {}) after gen {}",
                menu.karts[idx].folder,
                gk,
                prev_unowned_gen
            );
            prev_unowned_gen = gk;
        }

        // Verify XML-typo overrides match official PopKart engine generations (`Z7`, `SR`, `E2`)!
        assert_eq!(kart_engine_gen(315, "halloween3", 6), 7); // 超级南瓜车 Z7
        assert_eq!(kart_engine_gen(366, "guardian_sr_pc", 7), 6); // 黄金捍卫者SR
        assert_eq!(kart_engine_gen(212, "lovelove11", 0), 2); // 魔力花篮车 E2
        assert_eq!(kart_engine_gen(114, "cotton7", 6), 6); // 棉花糖 SRX-9
        assert_eq!(kart_engine_gen(1, "burst1", 1), 1); // 爆烈 C1

        // Verify SelectKartGen filter shows ONLY matching generation & resets page to 0!
        menu.dispatch_hit(MenuHitAction::OpenKartPicker);
        menu.kart_page = 3;
        menu.dispatch_hit(MenuHitAction::SelectKartGen(Some(7))); // Z7
        assert_eq!(menu.kart_page, 0);
        let z7_only = menu.filtered_kart_indices();
        assert!(z7_only.len() >= 40, "expected >= 40 Z7 karts, got {}", z7_only.len());
        for &idx in &z7_only {
            assert_eq!(menu.kart_gen_of(idx), 7);
        }
    }

    #[test]
    fn cycle_mode_updates_snapshot_immediately_and_autofills_item_bots() {
        let mut menu = test_menu();
        menu.room_snapshot = Some(RoomSnapshot {
            room_code: "KR1001".into(),
            room_name: String::new(),
            has_password: false,
            you_slot: 0,
            owner_slot: 0,
            phase: NetRoomPhase::Lobby,
            race_id: 1,
            server_now_ms: 0,
            server_race_start_ms: 0,
            server_now_us: 0,
            server_race_start_us: 0,
            finish_countdown_end_us: 0,
            sync_hz: 60,
            winner_slot: None,
            settings: RoomSettings {
                track_id: "village_R01".into(),
                mode: "speed".into(),
                speed_type: SPEED_CHANNEL_ROOKIE,
                ai_count: 0,
            },
            members: vec![kr_net::room::RoomMember {
                slot: 0,
                name: "HOST".into(),
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
                ready: true,
                is_owner: true,
                team: 0,
                loaded: false,
                finished: false,
                finish_time_ms: None,
                in_race: false,
                rp: 0,
                license_level: 0,
            }],
            notice: None,
        });
        assert_eq!(MODES.len(), 4);
        assert!(!MODES.contains(&GameMode::TimeAttack));
        assert_eq!(menu.current_mode_str(), "speed");
        assert_eq!(menu.ai_count, 0);

        // Legacy "time" / "timeattack" strings cleanly normalize to SpeedIndi ("speed").
        menu.set_mode_str("time");
        assert_eq!(menu.current_mode(), GameMode::SpeedIndi);
        assert_eq!(menu.current_mode_str(), "speed");

        // Cycle SpeedIndi -> SpeedTeam: auto-fills 3 AI rivals AND syncs room_snapshot immediately!
        assert!(matches!(
            menu.dispatch_hit(MenuHitAction::CycleMode),
            Some(MenuAction::UpdateSettings(ref s)) if s.mode == "speedteam" && s.ai_count == 3
        ));
        assert_eq!(menu.current_mode_str(), "speedteam");
        assert_eq!(menu.ai_count, 3);
        assert_eq!(
            menu.room_snapshot.as_ref().unwrap().settings.mode,
            "speedteam",
            "room_snapshot.settings.mode must stay synced immediately on CycleMode"
        );

        // Cycle through ItemIndi -> ItemTeam -> back to SpeedIndi (strictly 4 modes, no TimeAttack!).
        for expected in ["item", "itemteam", "speed"] {
            menu.dispatch_hit(MenuHitAction::CycleMode);
            assert_eq!(menu.current_mode_str(), expected);
            assert_eq!(menu.room_snapshot.as_ref().unwrap().settings.mode, expected);
        }
    }

    #[test]
    fn random_map_selection_persists_across_modes_and_resolves_fresh_tracks() {
        let mut menu = test_menu();
        // Ensure at least two Speed and two Item tracks exist for non-repeating roll checks.
        menu.track_ids = vec![
            "village_R01".into(),
            "forest_R01".into(),
            "ice_R01".into(),
            "village_I01".into(),
            "castle_I01".into(),
            "desert_I01".into(),
        ];
        menu.track_is_item = vec![false, false, false, true, true, true];
        menu.track_theme_idx = 0;

        // Slot 0 in Track Picker on "ALL" must be RANDOM_TRACK_ID ("random")!
        let all_speed = menu.filtered_track_ids();
        assert_eq!(all_speed.first().copied(), Some(RANDOM_TRACK_ID));
        assert!(all_speed.contains(&"village_R01"));
        assert!(!all_speed.contains(&"village_I01"));

        // Picking Random Map selects "random" and keeps it selected across all 4 modes!
        menu.dispatch_hit(MenuHitAction::PickTrack(RANDOM_TRACK_ID.to_string()));
        assert!(menu.random_track_selected);
        assert_eq!(menu.current_track_id(), RANDOM_TRACK_ID);
        assert_eq!(track_display_label(RANDOM_TRACK_ID, "", "zh-CN"), "随机赛道");
        assert_eq!(track_display_label(RANDOM_TRACK_ID, "", "en"), "ALL RANDOM");
        for ch in "随机赛道全部竞速道具随机".chars() {
            assert!(
                crate::cjk_font::glyph_covered(ch),
                "Missing CJK glyph '{ch}' in kart_ui_cjk_clean.png"
            );
        }

        // In Speed mode, to_race_config() resolves a concrete Speed track without immediate repeat.
        let r1 = menu.to_race_config().track_id;
        let r2 = menu.to_race_config().track_id;
        assert_ne!(r1, RANDOM_TRACK_ID);
        assert_ne!(r2, RANDOM_TRACK_ID);
        assert_ne!(r1, r2, "consecutive Random Map rolls must avoid immediate repeat");
        assert!(r1.contains("_R") && r2.contains("_R"));
        assert_eq!(menu.current_track_id(), RANDOM_TRACK_ID, "menu stays on random for next race");

        // Cycling to Item mode keeps Random Map selected and resolves Item tracks!
        menu.set_mode_str("item");
        menu.ensure_track_matches_mode();
        assert!(menu.random_track_selected);
        assert_eq!(menu.current_track_id(), RANDOM_TRACK_ID);
        let i1 = menu.to_race_config().track_id;
        let i2 = menu.to_race_config().track_id;
        assert!(i1.contains("_I") && i2.contains("_I"));
        assert_ne!(i1, i2);
    }

    #[test]
    fn late_joiner_lobby_and_waiting_room_ui_behavior() {
        let mut menu = test_menu();
        menu.screen = MenuScreen::Lobby;
        menu.apply_room_list(vec![
            RoomListing {
                room_code: "OPEN1".into(),
                room_name: String::new(),
                has_password: false,
                owner_name: "Host".into(),
                track_id: "village_R01".into(),
                mode: "speed".into(),
                speed_type: SPEED_CHANNEL_ROOKIE,
                player_count: 2,
                max_players: 8,
                phase: NetRoomPhase::Racing,
            },
            RoomListing {
                room_code: "FULL8".into(),
                room_name: String::new(),
                has_password: false,
                owner_name: "FullHost".into(),
                track_id: "village_R01".into(),
                mode: "speed".into(),
                speed_type: SPEED_CHANNEL_ROOKIE,
                player_count: 8,
                max_players: 8,
                phase: NetRoomPhase::Racing,
            },
        ]);

        // Clicking an in-progress room with open slots MUST emit JoinRoom!
        assert_eq!(
            menu.dispatch_hit(MenuHitAction::JoinListedRoom("OPEN1".into())),
            Some(MenuAction::JoinRoom {
                room_code: "OPEN1".into(),
                password: None,
            })
        );
        // Clicking a full (8/8) room is blocked immediately with a clear error.
        assert_eq!(
            menu.dispatch_hit(MenuHitAction::JoinListedRoom("FULL8".into())),
            None
        );
        assert!(menu.status_error.is_some());

        // Apply an in-progress RoomSnapshot where local player (slot 2) is waiting (`in_race = false`)
        // while slot 0 & slot 1 are racing (`in_race = true`).
        menu.apply_room_snapshot(RoomSnapshot {
            room_code: "OPEN1".into(),
            room_name: String::new(),
            has_password: false,
            you_slot: 2,
            owner_slot: 0,
            phase: NetRoomPhase::Racing,
            race_id: 1,
            server_now_ms: 0,
            server_race_start_ms: 0,
            server_now_us: 0,
            server_race_start_us: 0,
            finish_countdown_end_us: 0,
            sync_hz: 60,
            winner_slot: None,
            settings: RoomSettings::default(),
            members: vec![
                kr_net::room::RoomMember {
                    slot: 0,
                    name: "Host".into(),
                    rp: 0,
                    license_level: 0,
                    team: 0,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                    ready: true,
                    loaded: true,
                    is_owner: true,
                    finished: false,
                    finish_time_ms: None,
                    in_race: true,
                },
                kr_net::room::RoomMember {
                    slot: 2,
                    name: "Waiter".into(),
                    rp: 0,
                    license_level: 0,
                    team: 1,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                    ready: false,
                    loaded: false,
                    is_owner: false,
                    finished: false,
                    finish_time_ms: None,
                    in_race: false,
                },
            ],
            notice: Some("Waiter entered room OPEN1 (waiting for next round)".into()),
        });
        assert!(menu.is_waiting_for_match());
        assert!(!menu.is_room_owner());
        // Waiting late-joiner can pre-toggle READY for the next round!
        assert!(matches!(
            menu.dispatch_hit(MenuHitAction::StartOrReady),
            Some(MenuAction::UpdateMember { ready: Some(true), .. })
        ));
        // Verify every Chinese character used in late-joiner banners/badges exists in the CJK atlas!
        for ch in "比赛中已满比赛进行中完赛后加入下一轮当前".chars() {
            assert!(
                crate::cjk_font::glyph_covered(ch),
                "Missing CJK glyph '{ch}' in kart_ui_cjk_clean.png"
            );
        }
        // Build room screen quads and confirm amber `RACING` badge renders on in-race peer card.
        let tex_white = kr_render::overlay::UiTexMeta {
            id: kr_render::overlay::UiTexId(1),
            width: 4,
            height: 4,
        };
        let mut tex = test_ui_textures(tex_white);
        let amber_id = kr_render::overlay::UiTexId(777);
        tex.hd.pill_amber_tag.id = amber_id;
        let catalog = TrackCatalog::default();
        let vp = Vp::new(1280.0, 720.0);
        let (mut q, mut hits) = (Vec::new(), Vec::new());
        build_room_screen(&mut q, &mut hits, &menu, &catalog, &tex, &vp);
        assert!(
            q.iter().any(|quad| quad.tex == amber_id),
            "in-race peer card must render amber RACING pill badge"
        );
    }

    #[test]
    fn create_edit_and_password_room_modals_work_end_to_end() {
        let mut menu = test_menu();
        menu.screen = MenuScreen::Lobby;
        menu.server_connected = true;

        // 1) Clicking Create Room when connected opens the Create Room modal.
        assert_eq!(menu.dispatch_hit(MenuHitAction::CreateRoom), None);
        assert_eq!(menu.modal, RoomModal::CreateRoom);
        assert!(!menu.room_modal_focus_password);

        // Type custom room name, Tab to password, type password, press Enter -> emits CreateRoom!
        for ch in "城镇漂移 Club".chars() {
            assert!(menu.handle_key_char(ch));
        }
        assert!(menu.handle_key_tab());
        assert!(menu.room_modal_focus_password);
        for ch in "drift88".chars() {
            assert!(menu.handle_key_char(ch));
        }
        let act = menu.handle_key_enter();
        assert_eq!(
            act,
            Some(MenuAction::CreateRoom {
                room_name: Some("城镇漂移 Club".into()),
                password: Some("drift88".into()),
            })
        );
        assert_eq!(menu.modal, RoomModal::None);
        assert!(menu.room_modal_password.is_empty());

        // 2) Clicking a locked Lobby room card opens EnterPassword modal instead of joining directly.
        menu.apply_room_list(vec![RoomListing {
            room_code: "LOCK1".into(),
            room_name: "私密房".into(),
            has_password: true,
            owner_name: "Host".into(),
            track_id: "village_R01".into(),
            mode: "speed".into(),
            speed_type: SPEED_CHANNEL_ROOKIE,
            player_count: 1,
            max_players: 8,
            phase: NetRoomPhase::Lobby,
        }]);
        assert_eq!(
            menu.dispatch_hit(MenuHitAction::JoinListedRoom("LOCK1".into())),
            None
        );
        assert_eq!(menu.modal, RoomModal::EnterPassword);
        assert_eq!(menu.pending_join_room_code.as_deref(), Some("LOCK1"));

        // Submitting empty password stays open with inline error.
        assert_eq!(menu.handle_key_enter(), None);
        assert_eq!(menu.modal, RoomModal::EnterPassword);
        assert!(menu.room_modal_error.is_some());

        // Typing a password and pressing Enter emits JoinRoom with that password.
        for ch in "wrong".chars() {
            assert!(menu.handle_key_char(ch));
        }
        assert_eq!(
            menu.handle_key_enter(),
            Some(MenuAction::JoinRoom {
                room_code: "LOCK1".into(),
                password: Some("wrong".into()),
            })
        );

        // Server rejecting with "Incorrect room password" re-opens EnterPassword with error!
        menu.apply_room_error("Incorrect room password".into());
        assert_eq!(menu.modal, RoomModal::EnterPassword);
        assert!(menu.room_modal_password.is_empty());
        assert!(menu.room_modal_error.is_some());

        // 3) Owner enters room -> opens EditRoom, renames & removes password -> emits UpdateRoomMeta!
        menu.apply_room_snapshot(RoomSnapshot {
            room_code: "LOCK1".into(),
            room_name: "城镇漂移 Club".into(),
            has_password: true,
            you_slot: 0,
            owner_slot: 0,
            phase: NetRoomPhase::Lobby,
            race_id: 0,
            server_now_ms: 0,
            server_race_start_ms: 0,
            server_now_us: 0,
            server_race_start_us: 0,
            finish_countdown_end_us: 0,
            sync_hz: 60,
            winner_slot: None,
            settings: RoomSettings::default(),
            members: vec![kr_net::room::RoomMember {
                slot: 0,
                name: "Host".into(),
                rp: 0,
                license_level: 0,
                team: 0,
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
                ready: true,
                loaded: false,
                is_owner: true,
                finished: false,
                finish_time_ms: None,
                in_race: false,
            }],
            notice: None,
        });
        assert_eq!(menu.screen, MenuScreen::Room);
        assert_eq!(menu.modal, RoomModal::None);
        assert_eq!(menu.dispatch_hit(MenuHitAction::OpenEditRoom), None);
        assert_eq!(menu.modal, RoomModal::EditRoom);
        assert_eq!(menu.room_modal_name, "城镇漂移 Club");

        // Backspace + append + toggle Remove Password -> Save emits UpdateRoomMeta with password: Some("")
        assert!(menu.handle_key_backspace());
        assert!(menu.handle_key_char('!'));
        assert_eq!(
            menu.dispatch_hit(MenuHitAction::RoomModalToggleClearPassword),
            None
        );
        assert!(menu.room_modal_clear_password);
        let edit_act = menu.dispatch_hit(MenuHitAction::ConfirmEditRoom);
        assert_eq!(
            edit_act,
            Some(MenuAction::UpdateRoomMeta {
                room_name: Some("城镇漂移 Clu!".into()),
                password: Some(String::new()),
            })
        );
        assert_eq!(menu.modal, RoomModal::None);
        assert!(!menu.room_snapshot.as_ref().unwrap().has_password);

        // Render both Lobby (with locked card) + CreateRoom/EditRoom/EnterPassword modals without panic
        let tex_white = kr_render::overlay::UiTexMeta {
            id: kr_render::overlay::UiTexId(1),
            width: 4,
            height: 4,
        };
        let mut tex = test_ui_textures(tex_white);
        let lock_id = kr_render::overlay::UiTexId(888);
        tex.hd.kart_lock_badge.id = lock_id;
        let catalog = TrackCatalog::default();
        menu.screen = MenuScreen::Lobby;
        menu.modal = RoomModal::None;
        let lobby_quads = build_menu_quads(&menu, &catalog, &tex, 1280.0, 720.0);
        assert!(
            lobby_quads.iter().any(|quad| quad.tex == lock_id),
            "locked lobby room card must render padlock badge"
        );
        menu.open_create_room_modal();
        assert!(!build_menu_quads(&menu, &catalog, &tex, 1280.0, 720.0).is_empty());
        menu.open_enter_password_modal("LOCK1".into());
        assert!(!build_menu_quads(&menu, &catalog, &tex, 1280.0, 720.0).is_empty());
        menu.screen = MenuScreen::Room;
        menu.open_edit_room_modal();
        assert!(!build_menu_quads(&menu, &catalog, &tex, 1280.0, 720.0).is_empty());
    }

    #[test]
    fn arbitrary_unicode_room_names_and_dom_modal_anchors_work_end_to_end() {
        let mut menu = test_menu();
        menu.open = true;
        menu.web_dom_chat = true;
        menu.screen = MenuScreen::Lobby;
        menu.server_connected = true;

        let exotic_name = "饕餮飙车局🔥日本語한국어★";

        // 1) Open CreateRoom modal -> exposes DOM input rects & open_seq; IME text with spaces & exotic Unicode preserved.
        menu.open_create_room_modal();
        assert!(menu.is_text_input_focused());
        let st1 = menu.room_modal_dom_state().expect("create modal DOM state");
        assert_eq!(st1.kind, "create");
        assert!(st1.name_rect.is_some());
        assert!(!st1.focus_password);

        menu.set_room_modal_fields(
            Some(format!(" {exotic_name} ")),
            Some("密🔒99".into()),
            Some(true),
        );
        let st2 = menu.room_modal_dom_state().expect("updated modal DOM state");
        assert_eq!(st2.open_seq, st1.open_seq);
        assert_eq!(st2.name_val, format!(" {exotic_name} "));
        assert_eq!(st2.pass_val, "密🔒99");
        assert!(st2.focus_password);

        assert_eq!(
            menu.handle_key_enter(),
            Some(MenuAction::CreateRoom {
                room_name: Some(exotic_name.into()),
                password: Some("密🔒99".into()),
            })
        );
        assert_eq!(menu.room_modal_dom_state(), None);

        // 2) Lobby card emits DOM Unicode label for custom room name, and omits it while a modal covers Lobby.
        menu.apply_room_list(vec![
            RoomListing {
                room_code: "UNI01".into(),
                room_name: exotic_name.into(),
                has_password: true,
                owner_name: "Dao".into(),
                track_id: "village_R01".into(),
                mode: "speed".into(),
                speed_type: SPEED_CHANNEL_ROOKIE,
                player_count: 1,
                max_players: 8,
                phase: NetRoomPhase::Lobby,
            },
            RoomListing {
                room_code: "DEF02".into(),
                room_name: String::new(),
                has_password: false,
                owner_name: "Bazzi".into(),
                track_id: "ice_R01".into(),
                mode: "speed".into(),
                speed_type: SPEED_CHANNEL_ROOKIE,
                player_count: 2,
                max_players: 8,
                phase: NetRoomPhase::Lobby,
            },
        ]);
        let lobby_labels = menu.active_room_unicode_labels();
        assert_eq!(lobby_labels.len(), 1);
        assert_eq!(lobby_labels[0].style, "lobby_card");
        assert_eq!(lobby_labels[0].text, format!("[UNI01] {exotic_name}"));
        assert!(lobby_labels[0].w > 100.0);

        // 3) Opening EnterPassword modal hides Lobby card labels and emits centered modal_banner + password DOM input.
        menu.open_enter_password_modal("UNI01".into());
        let pw_dom = menu.room_modal_dom_state().expect("enter_password DOM state");
        assert_eq!(pw_dom.kind, "enter_password");
        assert!(pw_dom.name_rect.is_none());
        assert!(pw_dom.open_seq > st1.open_seq);
        let pw_labels = menu.active_room_unicode_labels();
        assert_eq!(pw_labels.len(), 1);
        assert_eq!(pw_labels[0].style, "modal_banner");
        assert_eq!(pw_labels[0].text, format!("[UNI01] {exotic_name}"));

        // 4) Entering Waiting Room emits room_header Unicode label; opening EditRoom increments open_seq & Remove Password increments pass_clear_seq.
        menu.apply_room_snapshot(RoomSnapshot {
            room_code: "UNI01".into(),
            room_name: exotic_name.into(),
            has_password: true,
            you_slot: 0,
            owner_slot: 0,
            phase: NetRoomPhase::Lobby,
            race_id: 0,
            server_now_ms: 0,
            server_race_start_ms: 0,
            server_now_us: 0,
            server_race_start_us: 0,
            finish_countdown_end_us: 0,
            sync_hz: 60,
            winner_slot: None,
            settings: RoomSettings::default(),
            members: vec![kr_net::room::RoomMember {
                slot: 0,
                name: "Dao".into(),
                rp: 0,
                license_level: 0,
                team: 0,
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
                ready: true,
                loaded: false,
                is_owner: true,
                finished: false,
                finish_time_ms: None,
                in_race: false,
            }],
            notice: None,
        });
        let hdr_labels = menu.active_room_unicode_labels();
        assert_eq!(hdr_labels.len(), 1);
        assert_eq!(hdr_labels[0].style, "room_header");
        assert_eq!(hdr_labels[0].text, format!("[UNI01] {exotic_name}"));

        menu.open_edit_room_modal();
        assert!(menu.active_room_unicode_labels().is_empty());
        let edit_dom = menu.room_modal_dom_state().expect("edit DOM state");
        assert_eq!(edit_dom.kind, "edit");
        assert_eq!(edit_dom.name_val, exotic_name);
        let clear_before = edit_dom.pass_clear_seq;
        let _ = menu.dispatch_hit(MenuHitAction::RoomModalToggleClearPassword);
        let edit_dom2 = menu.room_modal_dom_state().expect("edit DOM state after clear");
        assert_eq!(edit_dom2.pass_clear_seq, clear_before.wrapping_add(1));
    }

    #[test]
    fn time_attack_top10_shadow_selection_and_level_awareness() {
        let mut menu = test_menu();
        let catalog = TrackCatalog::default();
        menu.open = true;
        menu.screen = MenuScreen::Lobby;
        menu.tz_offset_secs = -5 * 3600; // EST

        // Verify timestamp formatting (UTC & EST local offset)
        assert_eq!(format_record_created_at(0, 0), "--");
        assert_eq!(format_record_created_at(1, 0), "1970-01-01 00:00");
        assert_eq!(format_record_created_at(1_765_333_740, 0), "2025-12-10 02:29");
        assert_eq!(format_record_created_at(1_765_333_740, -5 * 3600), "2025-12-09 21:29");

        // 1) Clicking Time Attack from Lobby switches to MenuScreen::TimeAttack with concrete speed track.
        menu.random_track_selected = true;
        let act = menu.dispatch_hit(MenuHitAction::OpenTimeAttack);
        assert_eq!(act, Some(MenuAction::OpenTimeAttack));
        assert_eq!(menu.screen, MenuScreen::TimeAttack);
        assert!(!menu.random_track_selected);
        assert_eq!(menu.current_mode(), GameMode::TimeAttack);
        assert_eq!(menu.to_race_config().mode, GameMode::TimeAttack);
        assert_eq!(menu.to_race_config().ai_count, 0);

        // 2) In Time Attack, shadow defaults to own PB (if available); picking any Top 10 rival
        // switches to `run:<id>`, and clicking the same rival again reverts smoothly to own PB.
        assert_eq!(menu.shadow_mode, ShadowMode::Pb);
        assert_eq!(menu.shadow_mode.api_target().as_deref(), Some("pb"));

        let _ = menu.dispatch_hit(MenuHitAction::SelectShadowRival {
            run_id: 777,
            rank: 2,
            username: "ProRacer".into(),
            best_time_ms: 75_420,
        });
        assert!(menu.shadow_mode.is_rival());
        assert_eq!(menu.shadow_mode.api_target().as_deref(), Some("run:777"));

        // Clicking the same rival again reverts back to own PB shadow.
        let _ = menu.dispatch_hit(MenuHitAction::SelectShadowRival {
            run_id: 777,
            rank: 2,
            username: "ProRacer".into(),
            best_time_ms: 75_420,
        });
        assert_eq!(menu.shadow_mode, ShadowMode::Pb);

        // Clicking Watch emits `MenuAction::WatchReplay` and sets `return_to_time_attack`.
        let watch_act = menu.dispatch_hit(MenuHitAction::WatchShadowRival {
            run_id: 777,
            rank: 2,
            username: "ProRacer".into(),
            best_time_ms: 75_420,
        });
        assert_eq!(
            watch_act,
            Some(MenuAction::WatchReplay {
                run_id: 777,
                rank: 2,
                username: "ProRacer".into(),
                best_time_ms: 75_420,
            })
        );
        assert!(menu.return_to_time_attack);

        // Selecting a rival and switching speed level clears the stale cross-level rival back to PB!
        let _ = menu.dispatch_hit(MenuHitAction::SelectShadowRival {
            run_id: 888,
            rank: 1,
            username: "Champ".into(),
            best_time_ms: 71_000,
        });
        assert_eq!(menu.shadow_mode.api_target().as_deref(), Some("run:888"));

        // 3) Personal Best & to_race_config().db_best_time_ms are strictly level-aware (L1 vs L2 vs Rookie).
        let tid = menu.current_track_id().to_string();
        menu.profile = Some(kr_store::PlayerProfile {
            id: 1,
            username: "Rider".into(),
            has_password: false,
            lucci: 0,
            rp: 0,
            license_level: 5,
            license_exams_cleared: 0,
            story_steps_cleared: 0,
            equipped_kart_id: 0,
            equipped_kart_folder: "practice0".into(),
            equipped_char: "dao".into(),
            owned_karts: vec![0],
            owned_chars: vec!["dao".into()],
            unlock_all: false,
            records: vec![
                kr_store::PlayerTrackBest {
                    track_id: tid.clone(),
                    speed_type: SPEED_CHANNEL_L1,
                    best_time_ms: 72_100,
                    kart_id: 0,
                    kart_folder: "practice0".into(),
                    char_name: "dao".into(),
                    run_id: 1,
                    has_ghost: true,
                },
                kr_store::PlayerTrackBest {
                    track_id: tid.clone(),
                    speed_type: SPEED_CHANNEL_L2,
                    best_time_ms: 81_400,
                    kart_id: 0,
                    kart_folder: "practice0".into(),
                    char_name: "dao".into(),
                    run_id: 2,
                    has_ghost: true,
                },
            ],
        });

        let _ = menu.dispatch_hit(MenuHitAction::PickSpeedChannel(SPEED_CHANNEL_L1));
        assert_eq!(menu.shadow_mode, ShadowMode::Pb);
        assert_eq!(menu.current_track_pb_ms(), Some(72_100));
        assert_eq!(menu.to_race_config().db_best_time_ms, Some(72_100));

        let _ = menu.dispatch_hit(MenuHitAction::PickSpeedChannel(SPEED_CHANNEL_L2));
        assert_eq!(menu.current_track_pb_ms(), Some(81_400));
        assert_eq!(menu.to_race_config().db_best_time_ms, Some(81_400));

        let _ = menu.dispatch_hit(MenuHitAction::PickSpeedChannel(SPEED_CHANNEL_ROOKIE));
        assert_eq!(menu.current_track_pb_ms(), None);
        assert_eq!(menu.to_race_config().db_best_time_ms, None);

        // 4) Normal Room renders ZERO shadow controls; Time Attack renders Top 10 shadow hitboxes!
        let tex = test_ui_textures(kr_render::overlay::UiTexMeta {
            id: kr_render::overlay::UiTexId(0),
            width: 1,
            height: 1,
        });
        menu.screen = MenuScreen::Room;
        let _ = build_menu_quads(&menu, &catalog, &tex, 1280.0, 960.0);
        assert!(
            !menu.hit_boxes.borrow().iter().any(|h| matches!(
                h.action,
                MenuHitAction::SelectShadowRival { .. } | MenuHitAction::WatchShadowRival { .. }
            )),
            "normal room must not expose shadow racing or replay watch controls"
        );

        menu.screen = MenuScreen::TimeAttack;
        menu.speed_type = SPEED_CHANNEL_L2;
        menu.active_leaderboard = Some(kr_store::TrackLeaderboard {
            track_id: tid.clone(),
            speed_type: SPEED_CHANNEL_L2,
            personal_best: None,
            top_records: vec![
                kr_store::TrackLeaderboardEntry {
                    rank: 1,
                    username: "Alice".into(),
                    best_time_ms: 74_320,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                    run_id: 501,
                    has_ghost: true,
                    updated_at: 1_765_333_740,
                },
                kr_store::TrackLeaderboardEntry {
                    rank: 2,
                    username: "Bob".into(),
                    best_time_ms: 78_910,
                    kart_id: 0,
                    kart_folder: "practice0".into(),
                    char_name: "bazzi".into(),
                    run_id: 502,
                    has_ghost: false,
                    updated_at: 1_765_333_000,
                },
            ],
            recent_runs: Vec::new(),
        });
        let _ = build_menu_quads(&menu, &catalog, &tex, 1280.0, 960.0);
        let hits = menu.hit_boxes.borrow();
        // Ghosted row exposes both Challenge (`SelectShadowRival`) and Watch (`WatchShadowRival`)!
        assert!(hits.iter().any(|h| matches!(
            h.action,
            MenuHitAction::SelectShadowRival { run_id: 501, .. }
        )));
        assert!(hits.iter().any(|h| matches!(
            h.action,
            MenuHitAction::WatchShadowRival { run_id: 501, .. }
        )));
        assert!(
            !hits.iter().any(|h| matches!(
                h.action,
                MenuHitAction::SelectShadowRival { run_id: 502, .. }
                    | MenuHitAction::WatchShadowRival { run_id: 502, .. }
            )),
            "entries without recorded ghosts must not be selectable as shadow rivals or watchable"
        );
    }
}
