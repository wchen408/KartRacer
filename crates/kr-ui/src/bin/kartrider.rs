//! Playable native macOS classic 4:3 KartRider client (`winit` + Metal `wgpu` + `kr-audio` + `.bml` HUD).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use std::ffi::c_void;
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering};

use kr_game::{
    GameMode, KartCatalog, RaceConfig, RaceEvent, RacePhase, RaceWorld, RemoteKartConfig, TeamId,
};
use kr_net::packets::{NetPacket, UdpTimeSyncUsReq};
use kr_net::room::{
    RoomCmd, RoomListing, RoomPhase as NetRoomPhase, RoomServerMsg, RoomSettings, RoomSnapshot,
    SERVER_SENDER_SLOT, unpack_relay_frame,
};
use kr_net::sync::{ClockSync, NetSendScheduler};
use kr_net::ws::{WsConn, WsMessage};
use kr_physics::{KartConfigTable, KartInput, KartPhysSpec};
use kr_render::camera::{
    CLASSIC_ASPECT, RENDER_HEIGHT, RENDER_WIDTH, fit_classic_4_3_viewport, snap_to_classic_4_3,
};
use kr_render::renderer::KrGpu;
use kr_rho::Vfs;
#[cfg(target_os = "macos")]
use kr_ui::display_clock::DrawableWaitEvent;
use kr_ui::display_clock::{
    DisplayClock, DrawableWait, FrameDivider, RefreshGovernor, SubstepAccumulator,
};
use kr_ui::menu_ui::{MenuAction, MenuScreen, RoomModal};
use kr_ui::native_online::{
    DEFAULT_SERVER_URL, NativeOnlineClient, OnlineCmd, OnlineEvent, SavedSession,
    load_saved_session, save_saved_session, server_host_label,
};
use kr_ui::stage_flow::{InputState, KartRiderSession, PodiumAction};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

/// Locks macOS's native Cocoa `NSWindow` content area to exact `4:3` (`setContentAspectRatio:`),
/// so dragging any edge or corner physically constrains the live window frame to `4:3`.
#[cfg(target_os = "macos")]
fn lock_macos_window_aspect_ratio(window: &Window, aspect_w: f64, aspect_h: f64) {
    use objc2_app_kit::NSView;
    use objc2_foundation::NSSize;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    if let Ok(handle) = window.window_handle() {
        if let RawWindowHandle::AppKit(appkit) = handle.as_raw() {
            // SAFETY: `ns_view` is a live `NSView` owned by `winit::Window` on the main thread.
            unsafe {
                let view = &*(appkit.ns_view.as_ptr() as *const NSView);
                if let Some(ns_window) = view.window() {
                    ns_window.setContentAspectRatio(NSSize::new(aspect_w, aspect_h));
                }
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn lock_macos_window_aspect_ratio(_window: &Window, _aspect_w: f64, _aspect_h: f64) {}

/// Custom `winit` event fired by macOS `CVDisplayLink` on each hardware VBlank so the main
/// AppKit run loop stays unblocked (~15.8 ms/frame) for instant steering/drift input delivery
/// instead of sleeping inside `-[CAMetalLayer nextDrawable]`.
#[derive(Clone, Copy, Debug)]
enum AppEvent {
    #[cfg(target_os = "macos")]
    VSync {
        host_time_ms: f64,
        refresh_period_ms: f64,
    },
}

#[cfg(target_os = "macos")]
mod macos_display_link {
    use super::*;

    #[repr(C)]
    struct CVTimeStamp {
        version: u32,
        video_time_scale: i32,
        video_time: i64,
        host_time: u64,
        rate_scalar: f64,
        video_refresh_period: i64,
        smpte_time: [u8; 24],
        flags: u64,
        reserved: u64,
    }

    #[repr(C)]
    struct MachTimebaseInfo {
        numer: u32,
        denom: u32,
    }

    type CVDisplayLinkRef = *mut c_void;
    type CVDisplayLinkOutputCallback = extern "C" fn(
        display_link: CVDisplayLinkRef,
        in_now: *const CVTimeStamp,
        in_output_time: *const CVTimeStamp,
        flags_in: u64,
        flags_out: *mut u64,
        user_info: *mut c_void,
    ) -> i32;

    #[link(name = "CoreVideo", kind = "framework")]
    unsafe extern "C" {
        fn CVDisplayLinkCreateWithActiveCGDisplays(out: *mut CVDisplayLinkRef) -> i32;
        fn CVDisplayLinkSetCurrentCGDisplay(link: CVDisplayLinkRef, display_id: u32) -> i32;
        fn CVDisplayLinkSetOutputCallback(
            link: CVDisplayLinkRef,
            cb: CVDisplayLinkOutputCallback,
            user_info: *mut c_void,
        ) -> i32;
        fn CVDisplayLinkStart(link: CVDisplayLinkRef) -> i32;
        fn CVDisplayLinkStop(link: CVDisplayLinkRef) -> i32;
        fn CVDisplayLinkRelease(link: CVDisplayLinkRef);
    }

    unsafe extern "C" {
        fn mach_absolute_time() -> u64;
        fn mach_timebase_info(info: *mut MachTimebaseInfo) -> i32;
    }

    struct DisplayLinkCtx {
        proxy: EventLoopProxy<AppEvent>,
        pending: Arc<AtomicBool>,
        t0_mach: u64,
        numer: u64,
        denom: u64,
    }

    impl DisplayLinkCtx {
        #[inline]
        fn mach_to_ms(&self, mach_ticks: u64) -> f64 {
            let delta = mach_ticks.saturating_sub(self.t0_mach) as u128;
            let ns = (delta * self.numer as u128) / self.denom.max(1) as u128;
            ns as f64 / 1_000_000.0
        }
    }

    extern "C" fn output_callback(
        _link: CVDisplayLinkRef,
        in_now: *const CVTimeStamp,
        in_output_time: *const CVTimeStamp,
        _flags_in: u64,
        _flags_out: *mut u64,
        user_info: *mut c_void,
    ) -> i32 {
        if user_info.is_null() {
            return 0;
        }
        // SAFETY: `user_info` points to a live `DisplayLinkCtx` owned by `MacDisplayLink`
        // and only freed in `Drop` AFTER `CVDisplayLinkStop` returns.
        let ctx = unsafe { &*(user_info as *const DisplayLinkCtx) };
        if ctx.pending.swap(true, Ordering::AcqRel) {
            // Main thread hasn't consumed the previous VSync yet (e.g. during track load); coalesce.
            return 0;
        }
        let host_ticks = unsafe {
            if !in_now.is_null() && (*in_now).host_time > 0 {
                (*in_now).host_time
            } else {
                mach_absolute_time()
            }
        };
        let host_time_ms = ctx.mach_to_ms(host_ticks);
        let refresh_period_ms = unsafe {
            if !in_output_time.is_null()
                && (*in_output_time).video_time_scale > 0
                && (*in_output_time).video_refresh_period > 0
            {
                ((*in_output_time).video_refresh_period as f64 * 1000.0)
                    / ((*in_output_time).video_time_scale as f64)
            } else {
                0.0
            }
        };
        if ctx
            .proxy
            .send_event(AppEvent::VSync {
                host_time_ms,
                refresh_period_ms,
            })
            .is_err()
        {
            ctx.pending.store(false, Ordering::Release);
        }
        0
    }

    fn window_display_id(window: &Window) -> Option<u32> {
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send};
        use objc2_app_kit::NSView;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let handle = window.window_handle().ok()?;
        let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
            return None;
        };
        unsafe {
            let view = &*(appkit.ns_view.as_ptr() as *const NSView);
            let ns_window = view.window()?;
            let screen: *mut AnyObject = msg_send![&*ns_window, screen];
            if screen.is_null() {
                return None;
            }
            let desc: *mut AnyObject = msg_send![screen, deviceDescription];
            if desc.is_null() {
                return None;
            }
            let key: *mut AnyObject =
                msg_send![class!(NSString), stringWithUTF8String: c"NSScreenNumber".as_ptr()];
            if key.is_null() {
                return None;
            }
            let num: *mut AnyObject = msg_send![desc, objectForKey: key];
            if num.is_null() {
                return None;
            }
            let display_id: u32 = msg_send![num, unsignedIntValue];
            (display_id != 0).then_some(display_id)
        }
    }

    pub struct MacDisplayLink {
        link: CVDisplayLinkRef,
        ctx_ptr: *mut DisplayLinkCtx,
        pending: Arc<AtomicBool>,
        current_display_id: u32,
        t0_mach: u64,
        numer: u64,
        denom: u64,
    }

    impl MacDisplayLink {
        pub fn start(window: &Window, proxy: EventLoopProxy<AppEvent>) -> Option<Self> {
            let mut tb = MachTimebaseInfo { numer: 1, denom: 1 };
            unsafe {
                mach_timebase_info(&mut tb);
            }
            let numer = (tb.numer as u64).max(1);
            let denom = (tb.denom as u64).max(1);
            let t0_mach = unsafe { mach_absolute_time() };
            let pending = Arc::new(AtomicBool::new(false));
            let ctx = Box::new(DisplayLinkCtx {
                proxy,
                pending: Arc::clone(&pending),
                t0_mach,
                numer,
                denom,
            });
            let ctx_ptr = Box::into_raw(ctx);

            let mut link: CVDisplayLinkRef = std::ptr::null_mut();
            let rc_create = unsafe { CVDisplayLinkCreateWithActiveCGDisplays(&mut link) };
            if rc_create != 0 || link.is_null() {
                unsafe {
                    drop(Box::from_raw(ctx_ptr));
                }
                return None;
            }
            let mut current_display_id = 0u32;
            if let Some(did) = window_display_id(window) {
                unsafe {
                    if CVDisplayLinkSetCurrentCGDisplay(link, did) == 0 {
                        current_display_id = did;
                    }
                }
            }
            let rc_cb = unsafe {
                CVDisplayLinkSetOutputCallback(link, output_callback, ctx_ptr as *mut c_void)
            };
            let rc_start = if rc_cb == 0 {
                unsafe { CVDisplayLinkStart(link) }
            } else {
                rc_cb
            };
            if rc_start != 0 {
                unsafe {
                    CVDisplayLinkRelease(link);
                    drop(Box::from_raw(ctx_ptr));
                }
                return None;
            }
            Some(Self {
                link,
                ctx_ptr,
                pending,
                current_display_id,
                t0_mach,
                numer,
                denom,
            })
        }

        pub fn clear_pending(&self) {
            self.pending.store(false, Ordering::Release);
        }


        /// Returns current monotonic time in milliseconds in the exact same `t0_mach` epoch as
        /// `AppEvent::VSync::host_time_ms` (used for expose/resize fallback redraws).
        pub fn now_ms(&self) -> f64 {
            let delta = unsafe { mach_absolute_time() }.saturating_sub(self.t0_mach) as u128;
            let ns = (delta * self.numer as u128) / self.denom as u128;
            ns as f64 / 1_000_000.0
        }

        /// CGDirectDisplayID the link currently follows (`0` = default/all active displays).
        pub fn display_id(&self) -> u32 {
            self.current_display_id
        }

        /// CGDirectDisplayID of the screen the window is on right now.
        pub fn window_display(window: &Window) -> Option<u32> {
            window_display_id(window)
        }

        /// Re-binds the `CVDisplayLink` oscillator whenever the window moves onto a different monitor.
        /// Two 60 Hz panels are not phase-locked: driving frames from the wrong panel's vblank makes
        /// `nextDrawable` wait for the other panel (measured 8..15 ms of added input latency).
        pub fn sync_screen(&mut self, window: &Window) -> bool {
            if let Some(did) = window_display_id(window) {
                if did != self.current_display_id {
                    let rc = unsafe { CVDisplayLinkSetCurrentCGDisplay(self.link, did) };
                    if rc == 0 {
                        self.current_display_id = did;
                        return true;
                    }
                }
            }
            false
        }
    }

    impl Drop for MacDisplayLink {
        fn drop(&mut self) {
            unsafe {
                CVDisplayLinkStop(self.link);
                CVDisplayLinkRelease(self.link);
                drop(Box::from_raw(self.ctx_ptr));
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PresentPref {
    Vsync,
    Immediate,
}

struct CliArgs {
    headless_out: Option<PathBuf>,
    track: String,
    mode: GameMode,
    ai: usize,
    kart_query: String,
    speed_type: u8,
    target_fps: u32,
    present: PresentPref,
    fps_explicit: bool,
    present_explicit: bool,
    msaa: Option<u32>,
    kart_config: Option<PathBuf>,
    dump_kart_config: Option<PathBuf>,
    list_karts: bool,
    web: bool,
    web_host: String,
    web_port: u16,
    web_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    db_path: Option<PathBuf>,
    unlock_all: bool,
    extra_ports: Vec<u16>,
    server_url: String,
    offline: bool,
    ws_url: Option<String>,
    room_code: Option<String>,
    player_name: String,
    wait_peers: usize,
    auto_start: bool,
    auto_drive: bool,
    collide_peer: bool,
    headless_secs: Option<f32>,
    bench_frames: Option<u32>,
    headless_bench: Option<u32>,
    help: bool,
}

fn print_help() {
    println!(
        "KartRider — Native desktop client & built-in web server\n\
         \n\
         USAGE:\n\
           kartrider [NATIVE FLAGS]             Launch native macOS Metal window (direct GPU)\n\
           kartrider --web [WEB FLAGS]          Serve the WebAssembly browser client over HTTP\n\
         \n\
         WEB SERVER FLAGS:\n\
           --web                                Serve web interface instead of opening OS window\n\
           --host <ADDR>                        Bind address for --web (default: 0.0.0.0)\n\
           --port <PORT>                        TCP port for --web (default: 8080)\n\
           --web-dir <DIR>                      Override path to built web/ assets\n\
           --data-dir <DIR>                     Override pack directory (default: assets/packs)\n\
           --db <FILE>                          SQLite WAL database path (default: kartrider.db)\n\
           --unlock-all                         Unlock all karts & characters for friend nights\n\
           --extra-ports <P1,P2,..>             Also listen on these ports (default: 80,8000,8888,3000)\n\
           --no-extra-ports                     Listen only on --port\n\
         \n\
         MULTIPLAYER FLAGS:\n\
           --server <URL>                       Online server URL (default: https://play.popkart.top)\n\
           --offline                            Start in offline solo mode without server login\n\
           --ws <WS_URL>                        Direct WebSocket URL (e.g. ws://127.0.0.1:8080/ws)\n\
           --room <CODE>                        Room code to create or join (default: KR0001)\n\
           --name <NAME>                        Multiplayer display name (default: NativeRacer)\n\
           --auto-start                         If room owner, start race automatically\n\
           --wait-peers <N>                     Wait for N remote peers before auto-start (default: 0)\n\
           --auto-drive                         Autonomous throttle/steering along track\n\
           --collide-peer                       Actively steer toward peer kart to test collision\n\
           --headless-secs <SECS>               Run networked race session without GUI window for SECS\n\
         \n\
         NATIVE FLAGS:\n\
           --track <ID>                         Track ID (default: village_R01)\n\
           --mode <speed|item|time|...>         Game mode (default: speedindi)\n\
           --ai <N>                             AI racer count 0..7 (default: 0)\n\
           --kart <NAME>                        Kart query or id (default: practice0)\n\
           --speed <0..5>                       Speed channel (default: 3 = S2/L2)\n\
           --present <vsync|immediate>          Presentation sync (default: vsync, tear-free)\n\
           --uncapped                           Alias for --present immediate (benchmark / stress test)\n\
           --fps <N>                            Optional frame rate cap (default: display VSync)\n\
           --msaa <auto|1|4>                    Antialiasing samples (default: auto; 1x on macOS Retina/AMD)\n\
           --list-karts                         List karts and exit\n\
           --headless-capture <PNG>             Render one frame offscreen and exit\n\
           -h, --help                           Print this help message"
    );
}

fn parse_args() -> CliArgs {
    let args: Vec<String> = std::env::args().collect();
    let mut cli = CliArgs {
        headless_out: None,
        track: "village_R01".to_string(),
        mode: GameMode::SpeedIndi,
        ai: 0,
        kart_query: "practice0".to_string(), // Practice Kart / 板车 (`practice0`, spec #0)
        speed_type: 3,                     // S2 classic speed channel (`L2`)
        target_fps: 0,                     // 0 = follow display VSync when `--present vsync`
        present: PresentPref::Vsync,       // Tear-free 1-frame-latency hardware sync by default
        fps_explicit: false,
        present_explicit: false,
        msaa: None,                        // Auto: 1x on macOS Retina/AMD to prevent DPM VBlank misses
        kart_config: None,
        dump_kart_config: None,
        list_karts: false,
        web: false,
        web_host: "0.0.0.0".to_string(),
        web_port: 8080,
        web_dir: None,
        data_dir: None,
        db_path: None,
        unlock_all: false,
        extra_ports: kr_ui::web_server::DEFAULT_EXTRA_PORTS.to_vec(),
        server_url: std::env::var("KR_SERVER_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_SERVER_URL.to_string()),
        offline: false,
        ws_url: None,
        room_code: None,
        player_name: "NativeRacer".to_string(),
        wait_peers: 0,
        auto_start: false,
        auto_drive: false,
        collide_peer: false,
        headless_secs: None,
        bench_frames: None,
        headless_bench: None,
        help: false,
    };
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                cli.help = true;
                i += 1;
            }
            "--web" => {
                cli.web = true;
                i += 1;
            }
            "--host" if i + 1 < args.len() => {
                cli.web_host = args[i + 1].clone();
                i += 2;
            }
            "--port" if i + 1 < args.len() => {
                cli.web_port = args[i + 1].parse().unwrap_or_else(|_| {
                    eprintln!("invalid --port value: {}", args[i + 1]);
                    std::process::exit(2);
                });
                i += 2;
            }
            "--web-dir" if i + 1 < args.len() => {
                cli.web_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--data-dir" if i + 1 < args.len() => {
                cli.data_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--db" if i + 1 < args.len() => {
                cli.db_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--extra-ports" if i + 1 < args.len() => {
                cli.extra_ports = args[i + 1]
                    .split(',')
                    .filter_map(|p| p.trim().parse::<u16>().ok())
                    .collect();
                i += 2;
            }
            "--no-extra-ports" => {
                cli.extra_ports.clear();
                i += 1;
            }
            "--unlock-all" => {
                cli.unlock_all = true;
                i += 1;
            }
            "--headless-capture" if i + 1 < args.len() => {
                cli.headless_out = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--track" if i + 1 < args.len() => {
                cli.track = args[i + 1].clone();
                i += 2;
            }
            "--mode" if i + 1 < args.len() => {
                cli.mode = match args[i + 1].to_ascii_lowercase().as_str() {
                    "item" | "itemindi" => GameMode::ItemIndi,
                    "time" | "timeattack" => GameMode::TimeAttack,
                    "speedteam" => GameMode::SpeedTeam,
                    "itemteam" => GameMode::ItemTeam,
                    _ => GameMode::SpeedIndi,
                };
                i += 2;
            }
            "--ai" if i + 1 < args.len() => {
                cli.ai = args[i + 1].parse().unwrap_or(0).min(7);
                i += 2;
            }
            "--kart" if i + 1 < args.len() => {
                cli.kart_query = args[i + 1].clone();
                i += 2;
            }
            "--speed" if i + 1 < args.len() => {
                cli.speed_type = args[i + 1].parse().unwrap_or(3).min(5);
                i += 2;
            }
            "--fps" if i + 1 < args.len() => {
                cli.target_fps = args[i + 1].parse().unwrap_or(0);
                cli.fps_explicit = true;
                if cli.target_fps == 0 {
                    cli.present = PresentPref::Immediate;
                    cli.present_explicit = true;
                }
                i += 2;
            }
            "--present" if i + 1 < args.len() => {
                cli.present = match args[i + 1].to_ascii_lowercase().as_str() {
                    "immediate" | "uncapped" | "off" | "novsync" => PresentPref::Immediate,
                    _ => PresentPref::Vsync,
                };
                cli.present_explicit = true;
                i += 2;
            }
            "--uncapped" => {
                cli.present = PresentPref::Immediate;
                cli.target_fps = 0;
                cli.fps_explicit = true;
                cli.present_explicit = true;
                i += 1;
            }
            "--msaa" if i + 1 < args.len() => {
                cli.msaa = match args[i + 1].to_ascii_lowercase().as_str() {
                    "auto" => None,
                    "1" | "off" | "none" | "0" => Some(1),
                    "4" | "4x" => Some(4),
                    other => other.parse::<u32>().ok().map(|v| if v <= 1 { 1 } else { 4 }),
                };
                i += 2;
            }
            "--kart-config" if i + 1 < args.len() => {
                cli.kart_config = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--dump-kart-config" if i + 1 < args.len() => {
                cli.dump_kart_config = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--list-karts" => {
                cli.list_karts = true;
                i += 1;
            }
            "--server" if i + 1 < args.len() => {
                cli.server_url = args[i + 1].clone();
                i += 2;
            }
            "--offline" => {
                cli.offline = true;
                i += 1;
            }
            "--ws" if i + 1 < args.len() => {
                cli.ws_url = Some(args[i + 1].clone());
                i += 2;
            }
            "--room" if i + 1 < args.len() => {
                cli.room_code = Some(args[i + 1].clone());
                i += 2;
            }
            "--name" if i + 1 < args.len() => {
                cli.player_name = args[i + 1].clone();
                i += 2;
            }
            "--wait-peers" if i + 1 < args.len() => {
                cli.wait_peers = args[i + 1].parse().unwrap_or(0);
                i += 2;
            }
            "--auto-start" => {
                cli.auto_start = true;
                i += 1;
            }
            "--auto-drive" => {
                cli.auto_drive = true;
                i += 1;
            }
            "--collide-peer" => {
                cli.collide_peer = true;
                cli.auto_drive = true;
                i += 1;
            }
            "--headless-secs" if i + 1 < args.len() => {
                cli.headless_secs = args[i + 1].parse::<f32>().ok().map(|s| s.max(0.5));
                i += 2;
            }
            "--bench" if i + 1 < args.len() => {
                cli.bench_frames = args[i + 1].parse::<u32>().ok().map(|n| n.max(10));
                i += 2;
            }
            "--headless-bench" if i + 1 < args.len() => {
                cli.headless_bench = args[i + 1].parse::<u32>().ok().map(|n| n.max(10));
                i += 2;
            }
            _ => i += 1,
        }
    }
    cli
}

fn default_data_dir() -> PathBuf {
    kr_rho::default_data_dir()
}

struct BenchRecorder {
    target_frames: u32,
    warmed_up: bool,
    start: Instant,
    frame_deltas_us: Vec<u64>,
    step_us: Vec<u64>,
    acquire_us: Vec<u64>,
    render_us: Vec<u64>,
    present_us: Vec<u64>,
    poll_us: Vec<u64>,
    zero_dt_frames: u32,
    /// Display refreshes spanned by each rendered frame (1 = perfect cadence at the target).
    refresh_spans: Vec<u32>,
    /// Refreshes each frame was supposed to span (the cap's whole-refresh divisor).
    expected_span: u32,
    /// Frame deltas recorded while the player kart was yawing faster than `TURN_YAW_DPS`.
    turn_deltas_us: Vec<u64>,
    /// Refresh spans recorded during those sharp-turn frames.
    turn_spans: Vec<u32>,
    /// Keyboard event arrival -> the frame that sampled it (input latency inside the app).
    key_to_sample_us: Vec<u64>,
    /// Keyboard event arrival -> `queue.present()` returned for that frame.
    key_to_present_us: Vec<u64>,
    period_ms: f64,
    gov_switches: u32,
    queue_drains: u32,
}

/// Yaw rate above which a frame counts as a "sharp turn" for the pacing report.
const TURN_YAW_DPS: f32 = 90.0;

impl BenchRecorder {
    fn new(target_frames: u32) -> Self {
        let cap = target_frames as usize;
        Self {
            target_frames,
            warmed_up: false,
            start: Instant::now(),
            frame_deltas_us: Vec::with_capacity(cap),
            step_us: Vec::with_capacity(cap),
            acquire_us: Vec::with_capacity(cap),
            render_us: Vec::with_capacity(cap),
            present_us: Vec::with_capacity(cap),
            poll_us: Vec::with_capacity(cap),
            zero_dt_frames: 0,
            refresh_spans: Vec::with_capacity(cap),
            expected_span: 1,
            turn_deltas_us: Vec::new(),
            turn_spans: Vec::new(),
            key_to_sample_us: Vec::new(),
            key_to_present_us: Vec::new(),
            period_ms: 0.0,
            gov_switches: 0,
            queue_drains: 0,
        }
    }

    fn report_and_print(&mut self, label: &str) {
        let elapsed_s = self.start.elapsed().as_secs_f64().max(1e-6);
        let n = self.frame_deltas_us.len();
        let fps = n as f64 / elapsed_s;
        let pct = |v: &mut Vec<u64>, p: f64| -> u64 {
            if v.is_empty() {
                return 0;
            }
            v.sort_unstable();
            let idx = ((v.len() - 1) as f64 * p).round() as usize;
            v[idx]
        };
        let avg = |v: &[u64]| -> f64 {
            if v.is_empty() {
                0.0
            } else {
                v.iter().sum::<u64>() as f64 / v.len() as f64
            }
        };
        let over_8ms = self.frame_deltas_us.iter().filter(|&&d| d > 8_000).count();
        let over_18ms = self.frame_deltas_us.iter().filter(|&&d| d > 18_500).count();
        println!(
            "[{label}] frames={n} elapsed={elapsed_s:.3}s real_fps={fps:.1} zero_dt={} >8ms={over_8ms} >18.5ms={over_18ms}",
            self.zero_dt_frames
        );
        println!(
            "  delta_us: avg={:.0} p50={} p95={} max={}",
            avg(&self.frame_deltas_us),
            pct(&mut self.frame_deltas_us, 0.50),
            pct(&mut self.frame_deltas_us, 0.95),
            self.frame_deltas_us.last().copied().unwrap_or(0)
        );
        println!(
            "  step_us : avg={:.0} p50={} p95={} max={}",
            avg(&self.step_us),
            pct(&mut self.step_us, 0.50),
            pct(&mut self.step_us, 0.95),
            self.step_us.last().copied().unwrap_or(0)
        );
        println!(
            "  acq_us  : avg={:.0} p50={} p95={} max={}",
            avg(&self.acquire_us),
            pct(&mut self.acquire_us, 0.50),
            pct(&mut self.acquire_us, 0.95),
            self.acquire_us.last().copied().unwrap_or(0)
        );
        println!(
            "  ren_us  : avg={:.0} p50={} p95={} max={}",
            avg(&self.render_us),
            pct(&mut self.render_us, 0.50),
            pct(&mut self.render_us, 0.95),
            self.render_us.last().copied().unwrap_or(0)
        );
        println!(
            "  pres_us : avg={:.0} p50={} p95={} max={}",
            avg(&self.present_us),
            pct(&mut self.present_us, 0.50),
            pct(&mut self.present_us, 0.95),
            self.present_us.last().copied().unwrap_or(0)
        );
        println!(
            "  poll_us : avg={:.0} p50={} p95={} max={}",
            avg(&self.poll_us),
            pct(&mut self.poll_us, 0.50),
            pct(&mut self.poll_us, 0.95),
            self.poll_us.last().copied().unwrap_or(0)
        );
        // Pacing quality: how many display refreshes each rendered frame actually spanned.
        let exp = self.expected_span.max(1);
        let span_hist = |spans: &[u32]| -> (usize, usize, usize) {
            let on = spans.iter().filter(|&&r| r == exp).count();
            let late = spans.iter().filter(|&&r| r > exp).count();
            let early = spans.iter().filter(|&&r| r > 0 && r < exp).count();
            (on, late, early)
        };
        let (on, late, early) = span_hist(&self.refresh_spans);
        let hz = if self.period_ms > 0.0 { 1000.0 / self.period_ms } else { 0.0 };
        println!(
            "  vsync   : display={hz:.2}Hz target_span={exp} on_cadence={on} late(missed vblank)={late} early={early} of {}",
            self.refresh_spans.len()
        );
        if self.gov_switches > 0 || self.queue_drains > 0 {
            println!(
                "  governor: auto half-rate switches={} stale-queue drains={}",
                self.gov_switches, self.queue_drains
            );
        }
        let tn = self.turn_deltas_us.len();
        let (ton, tlate, _) = span_hist(&self.turn_spans);
        println!(
            "  turns   : frames(|yaw|>{TURN_YAW_DPS:.0}deg/s)={tn} on_cadence={ton} late={tlate} delta_us p50={} p95={} max={}",
            pct(&mut self.turn_deltas_us, 0.50),
            pct(&mut self.turn_deltas_us, 0.95),
            self.turn_deltas_us.last().copied().unwrap_or(0)
        );
        if !self.key_to_sample_us.is_empty() {
            println!(
                "  input   : keys={} key->sample_us p50={} p95={} max={} key->present_us p50={} p95={} max={}",
                self.key_to_sample_us.len(),
                pct(&mut self.key_to_sample_us, 0.50),
                pct(&mut self.key_to_sample_us, 0.95),
                self.key_to_sample_us.last().copied().unwrap_or(0),
                pct(&mut self.key_to_present_us, 0.50),
                pct(&mut self.key_to_present_us, 0.95),
                self.key_to_present_us.last().copied().unwrap_or(0)
            );
        }
    }
}

/// Optional per-frame CSV pacing trace (`KR_PACING_TRACE=/path/trace.csv`), written on exit or
/// every 600 frames, so frame cadence can be correlated with steering/yaw on real hardware.
struct PacingTrace {
    path: PathBuf,
    rows: Vec<String>,
    flushed: usize,
    t0: Instant,
}

impl PacingTrace {
    fn from_env() -> Option<Self> {
        let p = std::env::var_os("KR_PACING_TRACE")?;
        let path = PathBuf::from(p);
        let _ = std::fs::write(
            &path,
            "t_ms,delta_us,refreshes,expected_span,sim_ms,acq_us,step_us,ren_us,pres_us,speed_kmh,yaw_dps,key_to_sample_us,vsync_src,cb_lag_us,drains\n",
        );
        Some(Self { path, rows: Vec::new(), flushed: 0, t0: Instant::now() })
    }

    #[allow(clippy::too_many_arguments)]
    fn push(&mut self, delta_us: u64, refreshes: u32, exp: u32, sim_ms: u32, acq: u64, step: u64, ren: u64,
            pres: u64, speed_kmh: f32, yaw_dps: f32, key_us: Option<u64>, vsync_src: u8, cb_lag_us: i64,
            drains: u32) {
        self.rows.push(format!(
            "{:.3},{delta_us},{refreshes},{exp},{sim_ms},{acq},{step},{ren},{pres},{speed_kmh:.1},{yaw_dps:.1},{},{vsync_src},{cb_lag_us},{drains}",
            self.t0.elapsed().as_secs_f64() * 1000.0,
            key_us.map(|v| v.to_string()).unwrap_or_default()
        ));
        if self.rows.len() - self.flushed >= 600 {
            self.flush();
        }
    }

    fn flush(&mut self) {
        use std::io::Write;
        if self.flushed >= self.rows.len() {
            return;
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&self.path) {
            for r in &self.rows[self.flushed..] {
                let _ = writeln!(f, "{r}");
            }
        }
        self.flushed = self.rows.len();
    }
}

impl Drop for PacingTrace {
    fn drop(&mut self) {
        self.flush();
    }
}

/// `true` when this x86_64 process runs translated by Rosetta 2 on Apple Silicon. macOS clamps
/// `CVDisplayLink` to 60 Hz for translated processes, so ProMotion 120 Hz needs the arm64 slice.
#[cfg(target_os = "macos")]
fn running_under_rosetta() -> bool {
    unsafe extern "C" {
        fn sysctlbyname(name: *const std::ffi::c_char, oldp: *mut c_void, oldlenp: *mut usize,
                        newp: *mut c_void, newlen: usize) -> i32;
    }
    let mut v: i32 = 0;
    let mut len = std::mem::size_of::<i32>();
    let rc = unsafe {
        sysctlbyname(c"sysctl.proc_translated".as_ptr(), &mut v as *mut i32 as *mut c_void, &mut len,
                     std::ptr::null_mut(), 0)
    };
    rc == 0 && v == 1
}

struct App {
    data_dir: PathBuf,
    vfs: Arc<Vfs>,
    initial_cfg: RaceConfig,
    kart_config_table: KartConfigTable,
    target_fps: u32,
    present_pref: PresentPref,
    msaa_pref: Option<u32>,
    aniso_pref: u16,
    gfx_scale: String,
    gfx_fps_mode: String,
    backend_label: &'static str,
    is_legacy_mac_gpu: bool,
    supported_present_modes: Vec<wgpu::PresentMode>,
    active_present_mode: wgpu::PresentMode,
    ws_client: Option<NativeWsClient>,
    online: Option<NativeOnlineClient>,
    saved_session: SavedSession,
    ws_connecting: bool,
    race_seq: u32,
    submitted_finish_seq: u32,
    last_lb_key: Option<(String, u8)>,
    auto_drive: bool,
    collide_peer: bool,
    bench: Option<BenchRecorder>,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    surface_cfg: Option<wgpu::SurfaceConfiguration>,
    depth_view: Option<wgpu::TextureView>,
    gpu: Option<KrGpu>,
    session: Option<KartRiderSession>,
    input: InputState,
    last_tick: Instant,
    next_frame_at: Instant,
    clock_epoch: Instant,
    display_clock: DisplayClock,
    substep_accum: SubstepAccumulator,
    last_monitor_mhz: Option<u32>,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    event_proxy: EventLoopProxy<AppEvent>,
    #[cfg(target_os = "macos")]
    display_link: Option<macos_display_link::MacDisplayLink>,
    #[cfg(target_os = "macos")]
    pending_vsync_ms: Option<f64>,
    /// Whole-refresh divider so FPS caps (e.g. 60 on a 120 Hz ProMotion panel) render on exact
    /// vblanks instead of a software timer that beats against VSync.
    frame_divider: FrameDivider,
    pacing_gov: RefreshGovernor,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    screen_check_frames: u32,
    /// Latency-trap recovery: drains a stale queued frame (see `DrawableWait`).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    dwait: DrawableWait,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    dwait_log_lines: u32,
    /// Trace only: 1 = frame driven by a display-link vsync token, 0 = fallback redraw.
    trace_vsync_src: u8,
    /// Trace only: µs between the vblank timestamp and the start of this frame's handling.
    trace_cb_lag_us: i64,
    /// Arrival time of the oldest keyboard event not yet sampled by a frame.
    key_pending_since: Option<Instant>,
    prev_player_fwd: Option<glam::Vec3>,
    pacing_trace: Option<PacingTrace>,
    fps_window_start: Instant,
    fps_window_frames: u32,
    ema_work_ms: f32,
    shot_idx: u32,
    last_snapped_size: Option<(u32, u32)>,
    cursor_pos: (f64, f64),
    left_mouse_down: bool,
    start_in_room_ui: bool,
    ime_allowed: bool,
}

fn is_legacy_mac_gpu(vendor_id: u32, adapter_name: &str) -> bool {
    let lower = adapter_name.to_ascii_lowercase();
    let is_amd = vendor_id == 0x1002 || lower.contains("amd") || lower.contains("radeon");
    let is_intel = vendor_id == 0x8086 || lower.contains("intel");
    is_amd || is_intel
}

fn resolve_native_msaa_samples(
    msaa_pref: Option<u32>,
    is_macos: bool,
    _scale_factor: f64,
    vendor_id: u32,
    adapter_name: &str,
) -> u32 {
    if let Some(m) = msaa_pref {
        return if m <= 1 { 1 } else { 4 };
    }
    if is_macos && is_legacy_mac_gpu(vendor_id, adapter_name) {
        // On Intel/AMD macOS GPUs (whose AMDRadeonX6000 DPM power states downclock during VSync
        // idle gaps, turning 4x MSAA + CbResolve into 12-15 ms spikes), default to crisp 1x.
        // Apple Silicon TBDR resolves 4x MSAA in on-chip tile memory (`StoreOp::Discard`) at
        // ~3-6 ms/frame, so keep 4x MSAA enabled there.
        return 1;
    }
    4
}

fn cap_native_render_dimensions(
    scale: &str,
    raw_w: u32,
    raw_h: u32,
    is_legacy_mac: bool,
) -> (u32, u32) {
    let raw_w = raw_w.max(16);
    let raw_h = raw_h.max(16);
    let (max_w, max_h) = match scale.trim().to_ascii_lowercase().as_str() {
        "fast" | "720p" | "perf" => (1200u32, 900u32),
        "crisp" | "1440p" | "high" => (2880u32, 2160u32),
        "native" | "4k" | "retina" | "ultra" => return (raw_w, raw_h),
        _ => {
            if cfg!(target_os = "macos") && is_legacy_mac {
                (1600u32, 1200u32)
            } else {
                (2400u32, 1800u32)
            }
        }
    };
    let w = raw_w as f32;
    let h = raw_h as f32;
    let s = (max_w as f32 / w).min(max_h as f32 / h).min(1.0);
    (
        (w * s).round().max(16.0) as u32,
        (h * s).round().max(16.0) as u32,
    )
}

fn choose_native_present_mode(
    pref: PresentPref,
    target_fps: u32,
    supported: &[wgpu::PresentMode],
) -> wgpu::PresentMode {
    match pref {
        PresentPref::Immediate => [
            wgpu::PresentMode::Immediate,
            wgpu::PresentMode::Mailbox,
            wgpu::PresentMode::AutoNoVsync,
            wgpu::PresentMode::AutoVsync,
        ]
        .into_iter()
        .find(|m| supported.contains(m))
        .unwrap_or(wgpu::PresentMode::AutoNoVsync),
        PresentPref::Vsync => {
            if target_fps == 0 && supported.contains(&wgpu::PresentMode::AutoVsync) {
                wgpu::PresentMode::AutoVsync
            } else {
                [
                    wgpu::PresentMode::Mailbox,
                    wgpu::PresentMode::AutoVsync,
                    wgpu::PresentMode::Fifo,
                ]
                .into_iter()
                .find(|m| supported.contains(m))
                .unwrap_or(wgpu::PresentMode::AutoVsync)
            }
        }
    }
}

fn detect_local_tz_offset_secs() -> i32 {
    #[cfg(unix)]
    {
        if let Ok(out) = std::process::Command::new("date").arg("+%z").output() {
            if let Ok(s) = std::str::from_utf8(&out.stdout) {
                let s = s.trim();
                if s.len() == 5 {
                    let sign = match s.as_bytes()[0] {
                        b'+' => 1,
                        b'-' => -1,
                        _ => 0,
                    };
                    if sign != 0 {
                        if let (Ok(hh), Ok(mm)) = (s[1..3].parse::<i32>(), s[3..5].parse::<i32>()) {
                            return sign * (hh * 3600 + mm * 60);
                        }
                    }
                }
            }
        }
    }
    0
}

fn parse_mode_str(s: &str) -> GameMode {
    match s.to_ascii_lowercase().as_str() {
        "item" | "itemindi" | "item_indi" => GameMode::ItemIndi,
        "speedteam" | "speed_team" => GameMode::SpeedTeam,
        "itemteam" | "item_team" => GameMode::ItemTeam,
        _ => GameMode::SpeedIndi,
    }
}

fn mode_to_str(m: GameMode) -> &'static str {
    match m {
        GameMode::SpeedIndi | GameMode::TimeAttack => "speed",
        GameMode::ItemIndi => "item",
        GameMode::SpeedTeam => "speedteam",
        GameMode::ItemTeam => "itemteam",
    }
}

struct NativeWsClient {
    conn: WsConn,
    clock: ClockSync,
    tx_sched: NetSendScheduler,
    started_at: Instant,
    last_ping_at: Instant,
    last_kart_tx_at: Instant,
    snapshot: Option<RoomSnapshot>,
    snap_local_us: u64,
    launched_race_id: u32,
    calibrating_race_id: u32,
    calibrating_started_at: Option<Instant>,
    reported_loaded_race_id: u32,
    reported_finished_race_id: u32,
    local_name: String,
    kart_id: i16,
    kart_folder: String,
    char_name: String,
    owner_settings: Option<RoomSettings>,
    sent_owner_settings: bool,
    auto_start: bool,
    wait_peers: usize,
    sent_start_race_for: u32,
    pub rx_pkts: u64,
    pub tx_pkts: u64,
    pub kicked_reason: Option<String>,
    pub disconnected: bool,
    pub pending_snap_for_ui: Option<RoomSnapshot>,
    pub pending_rooms_for_ui: Option<Vec<RoomListing>>,
    pub pending_chats_for_ui: Vec<(u8, String)>,
    pub pending_error_for_ui: Option<String>,
}

impl NativeWsClient {
    #[allow(clippy::too_many_arguments)]
    fn connect(
        ws_url: &str,
        room_code: Option<String>,
        local_name: String,
        kart_id: i16,
        kart_folder: String,
        owner_settings: Option<RoomSettings>,
        auto_start: bool,
        wait_peers: usize,
    ) -> Result<Self, String> {
        let mut conn = WsConn::connect(ws_url).map_err(|e| format!("WS connect {ws_url}: {e}"))?;
        let join = RoomCmd::CreateOrJoin {
            room_code: room_code.or_else(|| Some("KR0001".to_string())),
            name: local_name.clone(),
            kart_id,
            kart_folder: kart_folder.clone(),
            char_name: "dao".to_string(),
            room_name: None,
            password: None,
        };
        conn.send_text(&join.to_json())
            .map_err(|e| format!("send CreateOrJoin: {e}"))?;
        let now = Instant::now();
        let req = UdpTimeSyncUsReq { client_send_us: 1 }.encode();
        let _ = conn.send_binary(&req);
        Ok(Self {
            conn,
            clock: ClockSync::default(),
            tx_sched: NetSendScheduler::default(),
            started_at: now,
            last_ping_at: now,
            last_kart_tx_at: now,
            snapshot: None,
            snap_local_us: 0,
            launched_race_id: 0,
            calibrating_race_id: 0,
            calibrating_started_at: None,
            reported_loaded_race_id: 0,
            reported_finished_race_id: 0,
            local_name,
            kart_id,
            kart_folder,
            char_name: "dao".to_string(),
            owner_settings,
            sent_owner_settings: false,
            auto_start,
            wait_peers,
            sent_start_race_for: u32::MAX,
            rx_pkts: 0,
            tx_pkts: 0,
            kicked_reason: None,
            disconnected: false,
            pending_snap_for_ui: None,
            pending_rooms_for_ui: None,
            pending_chats_for_ui: Vec::new(),
            pending_error_for_ui: None,
        })
    }

    /// Wraps an already-connected `WsConn` for interactive Online Lobby mode (requests room list
    /// instead of auto-joining a room).
    fn from_connected_lobby(
        mut conn: WsConn,
        local_name: String,
        kart_id: i16,
        kart_folder: String,
        char_name: String,
    ) -> Self {
        let _ = conn.send_text(&RoomCmd::ListRooms.to_json());
        let now = Instant::now();
        let req = UdpTimeSyncUsReq { client_send_us: 1 }.encode();
        let _ = conn.send_binary(&req);
        let _ = conn.flush_tx();
        Self {
            conn,
            clock: ClockSync::default(),
            tx_sched: NetSendScheduler::default(),
            started_at: now,
            last_ping_at: now,
            last_kart_tx_at: now,
            snapshot: None,
            snap_local_us: 0,
            launched_race_id: 0,
            calibrating_race_id: 0,
            calibrating_started_at: None,
            reported_loaded_race_id: 0,
            reported_finished_race_id: 0,
            local_name,
            kart_id,
            kart_folder,
            char_name,
            owner_settings: None,
            sent_owner_settings: true,
            auto_start: false,
            wait_peers: 0,
            sent_start_race_for: u32::MAX,
            rx_pkts: 0,
            tx_pkts: 0,
            kicked_reason: None,
            disconnected: false,
            pending_snap_for_ui: None,
            pending_rooms_for_ui: None,
            pending_chats_for_ui: Vec::new(),
            pending_error_for_ui: None,
        }
    }

    fn send_cmd(&mut self, cmd: &RoomCmd) {
        let _ = self.conn.send_text(&cmd.to_json());
        let _ = self.conn.flush_tx();
    }

    fn local_now_us(&self) -> u64 {
        self.started_at.elapsed().as_micros().min(i64::MAX as u128) as u64
    }

    fn poll_and_sync(&mut self, mut world: Option<&mut RaceWorld>) -> Option<RaceConfig> {
        let mut ping_gap_ms = 400u64;
        if let Some(ref snap) = self.snapshot {
            let is_calibrating = snap.race_id > 0
                && self.calibrating_race_id == snap.race_id
                && self.reported_loaded_race_id != snap.race_id;
            if is_calibrating {
                ping_gap_ms = self.clock.calibration_probe_gap_ms();
                let cal_elapsed = self
                    .calibrating_started_at
                    .map(|t| t.elapsed().as_millis())
                    .unwrap_or(0);
                let solo_ready = snap.active_racer_count() <= 1
                    && (self.clock.samples >= 2 || cal_elapsed >= 500);
                if self.clock.is_calibrated() || solo_ready || cal_elapsed >= 2_200 {
                    let rid = snap.race_id;
                    self.reported_loaded_race_id = rid;
                    let _ = self
                        .conn
                        .send_text(&RoomCmd::ReportLoaded { race_id: rid }.to_json());
                }
            } else if snap.local_in_active_race() && snap.phase == NetRoomPhase::Loading {
                ping_gap_ms = 90;
            }
        }
        if self.last_ping_at.elapsed() >= Duration::from_millis(ping_gap_ms) {
            self.last_ping_at = Instant::now();
            let req = UdpTimeSyncUsReq {
                client_send_us: self.local_now_us(),
            }
            .encode();
            let _ = self.conn.send_binary(&req);
        }

        if let Err(e) = self.conn.flush_tx() {
            if e.kind() != std::io::ErrorKind::WouldBlock {
                eprintln!("[ws] flush error: {e}");
                self.disconnected = true;
            }
        }
        let mut inbox = Vec::new();
        match self.conn.try_read_messages(&mut inbox) {
            Ok(closed) => {
                if closed {
                    self.disconnected = true;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => {
                eprintln!("[ws] read error: {e}");
                self.disconnected = true;
            }
        }

        let mut launch_cfg: Option<RaceConfig> = None;
        for msg in inbox {
            match msg {
                WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt) {
                    Some(RoomServerMsg::Snapshot(snap)) => {
                        let is_owner = snap.you_slot == snap.owner_slot;
                        if is_owner && !self.sent_owner_settings {
                            self.sent_owner_settings = true;
                            if let Some(ref s) = self.owner_settings {
                                let _ = self.conn.send_text(&RoomCmd::UpdateSettings(s.clone()).to_json());
                            }
                        }
                        if is_owner
                            && self.auto_start
                            && snap.phase == NetRoomPhase::Lobby
                            && snap.members.len() > self.wait_peers
                            && self.sent_start_race_for != snap.race_id
                        {
                            self.sent_start_race_for = snap.race_id;
                            let _ = self.conn.send_text(&RoomCmd::StartRace.to_json());
                        }
                        if snap.local_in_active_race() && snap.race_id != self.launched_race_id {
                            self.launched_race_id = snap.race_id;
                            launch_cfg = Some(race_config_from_snapshot(
                                &snap,
                                &self.local_name,
                                self.kart_id,
                                &self.kart_folder,
                            ));
                        } else if !snap.local_in_active_race() {
                            self.launched_race_id = 0;
                            self.calibrating_race_id = 0;
                            self.calibrating_started_at = None;
                            self.reported_loaded_race_id = 0;
                            self.reported_finished_race_id = 0;
                        }
                        println!(
                            "[ws] room={} slot={}/{} phase={:?} members={} track={} race_id={}",
                            snap.room_code,
                            snap.you_slot,
                            snap.owner_slot,
                            snap.phase,
                            snap.members.len(),
                            snap.settings.track_id,
                            snap.race_id
                        );
                        self.pending_snap_for_ui = Some(snap.clone());
                        self.snapshot = Some(snap);
                        self.snap_local_us = self.local_now_us();
                    }
                    Some(RoomServerMsg::RoomList { rooms }) => {
                        self.pending_rooms_for_ui = Some(rooms);
                    }
                    Some(RoomServerMsg::Chat { slot, text, .. }) => {
                        self.pending_chats_for_ui.push((slot, text));
                    }
                    Some(RoomServerMsg::Kicked { reason }) => {
                        eprintln!("[ws] kicked from room: {reason}");
                        self.pending_error_for_ui = Some(reason.clone());
                        self.kicked_reason = Some(reason);
                    }
                    Some(RoomServerMsg::Error { message }) => {
                        eprintln!("[ws] server error: {message}");
                        self.pending_error_for_ui = Some(message);
                    }
                    None => {}
                },
                WsMessage::Binary(frame) => {
                    if let Some((slot, payload)) = unpack_relay_frame(&frame) {
                        if let Some(pkt) = NetPacket::decode_datagram(payload) {
                            match pkt {
                                NetPacket::TimeSyncUsResp(r) if slot == SERVER_SENDER_SLOT => {
                                    self.clock.record_reply_us(
                                        r.client_send_us,
                                        r.server_time_us,
                                        self.local_now_us(),
                                    );
                                    if let Some(ref snap) = self.snapshot {
                                        if snap.race_id > 0
                                            && self.calibrating_race_id == snap.race_id
                                            && self.reported_loaded_race_id != snap.race_id
                                            && self.clock.is_calibrated()
                                        {
                                            let rid = snap.race_id;
                                            self.reported_loaded_race_id = rid;
                                            let _ = self.conn.send_text(
                                                &RoomCmd::ReportLoaded { race_id: rid }.to_json(),
                                            );
                                        }
                                    }
                                }
                                NetPacket::TimeSyncResp(r) if slot == SERVER_SENDER_SLOT => {
                                    self.clock.record_reply(
                                        r.client_send_ms,
                                        r.server_time_ms,
                                        (self.local_now_us() / 1000) as u32,
                                    );
                                }
                                NetPacket::Kart(kp) => {
                                    if let Some(ref mut w) = world {
                                        let one_way_ms = if self.clock.samples > 0 {
                                            let base_rtt = if self.clock.best_rtt_ms > 0 {
                                                self.clock.best_rtt_ms
                                            } else {
                                                self.clock.rtt_ms
                                            };
                                            (base_rtt / 2).min(75)
                                        } else {
                                            0
                                        };
                                        if w.apply_remote_kart_packet_with_latency(slot, &kp, one_way_ms) {
                                            self.rx_pkts += 1;
                                        }
                                    }
                                }
                                NetPacket::KartBump(bp) => {
                                    if let Some(ref mut w) = world {
                                        if w.apply_remote_kart_bump(slot, &bp) {
                                            self.rx_pkts += 1;
                                        }
                                    }
                                }
                                NetPacket::Control(cp) => {
                                    if let Some(ref mut w) = world {
                                        if w.apply_remote_control_packet(slot, &cp) {
                                            self.rx_pkts += 1;
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                WsMessage::Ping(p) => {
                    let _ = self.conn.send_pong(&p);
                }
                WsMessage::Close => {
                    self.disconnected = true;
                    eprintln!("[ws] server closed connection");
                }
                WsMessage::Pong(_) => {}
            }
        }

        if let Some(ref mut w) = world {
            if self.clock.samples > 0 {
                w.local_ping_ms = self.clock.rtt_ms.min(4095) as u16;
            }
            w.local_disconnected = self.disconnected;
        }
        if let (Some(snap), Some(w)) = (&self.snapshot, world) {
            if snap.local_in_active_race() && self.launched_race_id == snap.race_id {
                if snap.phase == NetRoomPhase::Racing {
                    for r in &mut w.remote_karts {
                        if !snap.members.iter().any(|m| m.slot == r.slot && m.in_race) {
                            r.disconnected = true;
                        }
                    }
                }
                let now_us = self.local_now_us();
                let server_now_us = if self.clock.has_offset() {
                    self.clock.local_to_server_us(now_us)
                } else {
                    snap.server_now_us
                        .saturating_add(now_us.saturating_sub(self.snap_local_us))
                        as i64
                };
                if snap.phase == NetRoomPhase::Loading {
                    w.hold_for_network_sync();
                    w.server_finish_countdown_ms = None;
                } else if snap.phase == NetRoomPhase::Racing && snap.server_race_start_us > 0 {
                    let rem_us = snap.server_race_start_us as i64 - server_now_us;
                    w.sync_countdown_to_server_remaining_us(rem_us);
                    w.server_finish_countdown_ms = if snap.finish_countdown_end_us > 0 {
                        let rem_fin_us = snap.finish_countdown_end_us as i64 - server_now_us;
                        Some((rem_fin_us.max(0) / 1000) as u32)
                    } else {
                        None
                    };
                }
                let done_local = w.player_finished || w.phase == RacePhase::Finished;
                if snap.phase == NetRoomPhase::Racing
                    && done_local
                    && snap.race_id > 0
                    && self.reported_finished_race_id != snap.race_id
                {
                    let finish_time_ms = if w.player_finished {
                        w.player_finish_ms.unwrap_or_else(|| w.elapsed_race_ms())
                    } else {
                        u32::MAX
                    };
                    if self
                        .conn
                        .send_text(
                            &RoomCmd::ReportFinished {
                                race_id: snap.race_id,
                                finish_time_ms,
                            }
                            .to_json(),
                        )
                        .is_ok()
                    {
                        self.reported_finished_race_id = snap.race_id;
                    }
                }
            }
        }
        let _ = self.conn.flush_tx();
        launch_cfg
    }

    fn report_loaded(&mut self) {
        let Some(ref snap) = self.snapshot else {
            return;
        };
        if snap.race_id > 0
            && self.launched_race_id == snap.race_id
            && self.reported_loaded_race_id != snap.race_id
            && self.calibrating_race_id != snap.race_id
        {
            let rid = snap.race_id;
            self.calibrating_race_id = rid;
            self.calibrating_started_at = Some(Instant::now());
            self.clock.reset_for_calibration();
            let req = UdpTimeSyncUsReq {
                client_send_us: self.local_now_us(),
            }
            .encode();
            let _ = self.conn.send_binary(&req);
            let _ = self.conn.flush_tx();
        }
    }

    fn maybe_send_state(&mut self, world: &mut RaceWorld, force: bool) {
        if self.launched_race_id == 0 || world.remote_karts.is_empty() {
            world.pending_remote_bumps.clear();
            world.pending_remote_controls.clear();
            return;
        }
        for bp in world.pending_remote_bumps.drain(..) {
            let pkt = bp.encode();
            if self.conn.send_binary(&pkt).is_ok() {
                self.tx_pkts += 1;
            }
        }
        for cp in world.pending_remote_controls.drain(..) {
            let pkt = cp.encode();
            if self.conn.send_binary(&pkt).is_ok() {
                self.tx_pkts += 1;
            }
        }
        let elapsed_ms = self.last_kart_tx_at.elapsed().as_millis().min(u32::MAX as u128) as u32;
        let server_max_hz = self
            .snapshot
            .as_ref()
            .map(|s| s.sync_hz)
            .unwrap_or(kr_net::SYNC_MAX_HZ);
        let nearest_dist = world.nearest_remote_kart_distance_m();
        let Some(is_half) = self.tx_sched.poll_adaptive(
            elapsed_ms,
            world.player.speed_kmh,
            world.player.is_drifting,
            world.player.is_boosting(),
            world.player_progress.lap.max(1) as u32,
            world.player_finished,
            force,
            nearest_dist,
            server_max_hz,
        ) else {
            return;
        };
        self.last_kart_tx_at = Instant::now();
        let pkt = world.build_local_kart_packet(is_half).encode();
        if self.conn.send_binary(&pkt).is_ok() {
            self.tx_pkts += 1;
        }
    }
}

fn race_config_from_snapshot(
    snap: &RoomSnapshot,
    fallback_name: &str,
    local_kart_id: i16,
    local_kart_folder: &str,
) -> RaceConfig {
    let mut remote_racers = Vec::new();
    let mut player_name = fallback_name.to_string();
    let mut player_team = TeamId::Red;
    let mut my_kart_id = local_kart_id;
    let mut my_kart_folder = local_kart_folder.to_string();
    let mut my_char_name = "dao".to_string();
    for m in &snap.members {
        if m.slot == snap.you_slot {
            player_name = m.name.clone();
            player_team = TeamId::from_u8(m.team);
            my_kart_id = m.kart_id;
            my_kart_folder = m.kart_folder.clone();
            my_char_name = m.char_name.clone();
        } else if m.in_race || snap.phase == NetRoomPhase::Lobby {
            remote_racers.push(RemoteKartConfig {
                slot: m.slot,
                name: m.name.clone(),
                team: TeamId::from_u8(m.team),
                kart_id: m.kart_id,
                kart_folder: m.kart_folder.clone(),
                char_name: m.char_name.clone(),
            });
        }
    }
    RaceConfig {
        track_id: snap.settings.track_id.clone(),
        mode: parse_mode_str(&snap.settings.mode),
        speed_type: snap.settings.speed_type,
        kart_id: my_kart_id,
        kart_folder: Some(my_kart_folder),
        kart_override: None,
        ai_count: snap
            .settings
            .ai_count
            .min(7usize.saturating_sub(remote_racers.len())),
        ai_difficulty_pt: 75,
        laps_override: None,
        skip_countdown: false,
        local_slot: snap.you_slot,
        player_team,
        player_name,
        char_name: my_char_name,
        remote_racers,
        ..Default::default()
    }
}

fn bot_input_for_world(world: &RaceWorld, collide_peer: bool) -> KartInput {
    let p = &world.player;
    let fwd = p.forward.normalize_or(glam::Vec3::Y);
    let fwd_flat = glam::Vec3::new(fwd.x, fwd.y, 0.0).normalize_or(glam::Vec3::Y);
    // Compute true world-right (`fwd × +Z`) cleanly regardless of kart local `rot.x_axis` handedness.
    let right_flat = fwd_flat.cross(glam::Vec3::Z).normalize_or(glam::Vec3::X);

    let (spline_pt, _) = world.course.sample_ahead(&world.player_progress, 14.0);
    let mut target = spline_pt;
    let mut max_steer = 0.85f32;
    let mut want_boost = false;

    if collide_peer && !world.remote_karts.is_empty() && world.elapsed_race_ms() > 100 {
        let peer = &world.remote_karts[0];
        let to_peer = peer.net.pos - p.pos;
        let horiz_dist = glam::Vec2::new(to_peer.x, to_peer.y).length();
        if horiz_dist < 45.0 {
            let lead_pos = peer.net.pos + peer.net.vel * 0.08 + peer.net.forward * 2.5;
            target = lead_pos;
            max_steer = if horiz_dist < 6.0 { 0.35 } else { 0.50 };
            if to_peer.dot(fwd_flat) > 2.0 {
                want_boost = true;
            }
        }
    }

    let mut to_target = target - p.pos;
    to_target.z = 0.0;
    let dir = to_target.normalize_or(fwd_flat);
    let lat = dir.dot(right_flat);
    let ahead = dir.dot(fwd_flat);
    let steer = if ahead < 0.0 {
        (lat.signum() * max_steer).clamp(-max_steer, max_steer)
    } else {
        (lat * 1.15).clamp(-max_steer, max_steer)
    };
    KartInput {
        throttle: 1.0,
        brake: 0.0,
        steer,
        left_down: Some(steer < -0.15),
        right_down: Some(steer > 0.15),
        drift: false,
        trigger_booster: want_boost,
    }
}

#[allow(clippy::too_many_arguments)]
fn run_headless_ws_session(
    vfs: &Vfs,
    ws_url: &str,
    room_code: Option<String>,
    player_name: String,
    kart_id: i16,
    kart_folder: String,
    owner_settings: RoomSettings,
    auto_start: bool,
    wait_peers: usize,
    collide_peer: bool,
    run_secs: f32,
) -> Result<(), String> {
    let mut client = NativeWsClient::connect(
        ws_url,
        room_code,
        player_name.clone(),
        kart_id,
        kart_folder,
        Some(owner_settings),
        auto_start,
        wait_peers,
    )?;

    let deadline = Instant::now() + Duration::from_secs_f32(run_secs);
    let mut world: Option<RaceWorld> = None;
    let mut total_bumps = 0u64;
    let mut min_peer_dist = f32::MAX;
    let mut last_log = Instant::now();

    while Instant::now() < deadline {
        if client.kicked_reason.is_some() {
            return Err("kicked from room".into());
        }
        if let Some(cfg) = client.poll_and_sync(world.as_mut()) {
            let mut w = RaceWorld::from_vfs(vfs, cfg)?;
            w.hold_for_network_sync();
            client.report_loaded();
            println!(
                "[session] loaded track={} local_slot={} remotes={} ais={}",
                w.config.track_id,
                w.config.local_slot,
                w.remote_karts.len(),
                w.ai_karts.len()
            );
            world = Some(w);
        }
        if let Some(ref mut w) = world {
            let inp = bot_input_for_world(w, collide_peer);
            w.step(20, inp, false, false);
            for r in &w.remote_karts {
                let d = (w.player.pos - r.net.pos).length();
                if d < min_peer_dist {
                    min_peer_dist = d;
                }
            }
            for ev in w.drain_events() {
                match ev {
                    RaceEvent::RaceGo => println!("[session] GO! phase=Racing"),
                    RaceEvent::KartBump { impact_speed, .. } => {
                        total_bumps += 1;
                        println!(
                            "[session] COLLISION DETECTED: impact={impact_speed:.2} m/s speed_kmh={:.1}",
                            w.player.speed_kmh
                        );
                    }
                    _ => {}
                }
            }
            let force_tx = w.bumped_last_step;
            client.maybe_send_state(w, force_tx);
            if last_log.elapsed() >= Duration::from_secs(1) {
                last_log = Instant::now();
                let peer_str = w
                    .remote_karts
                    .first()
                    .map(|r| {
                        format!(
                            "peer0_dist={:.2}m peer0_kmh={:.1}",
                            (w.player.pos - r.net.pos).length(),
                            r.net.speed_kmh
                        )
                    })
                    .unwrap_or_else(|| "no_peers".to_string());
                println!(
                    "[session] t={}ms phase={:?} speed={:.1}km/h {} tx={} rx={} bumps={}",
                    w.now_ms,
                    w.phase,
                    w.player.speed_kmh,
                    peer_str,
                    client.tx_pkts,
                    client.rx_pkts,
                    total_bumps
                );
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    println!(
        "[session] summary: raced={} tx_pkts={} rx_pkts={} min_peer_dist={:.2}m bumps={}",
        world.is_some(),
        client.tx_pkts,
        client.rx_pkts,
        if min_peer_dist.is_finite() { min_peer_dist } else { -1.0 },
        total_bumps
    );
    if world.is_none() {
        return Err("timed out before race started in WS room".into());
    }
    Ok(())
}

impl App {
    fn map_cursor_to_overlay(&self, pos: (f64, f64)) -> (f32, f32) {
        if let Some(cfg) = &self.surface_cfg {
            let (sx, sy) = if let Some(win) = &self.window {
                let sz = win.inner_size();
                (
                    cfg.width as f64 / sz.width.max(1) as f64,
                    cfg.height as f64 / sz.height.max(1) as f64,
                )
            } else {
                (1.0, 1.0)
            };
            let (vp_x, vp_y, _, _) = fit_classic_4_3_viewport(cfg.width, cfg.height);
            (
                (pos.0 * sx) as f32 - vp_x as f32,
                (pos.1 * sy) as f32 - vp_y as f32,
            )
        } else {
            (pos.0 as f32, pos.1 as f32)
        }
    }

    /// macOS: every VSync-presented mode (including FPS caps) is driven by `CVDisplayLink`, so a
    /// cap renders on exact whole vblanks (60 on 120 Hz ProMotion = every 2nd refresh) instead of
    /// a software timer that drifts against the display and judders.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn wants_display_link(&self) -> bool {
        self.present_pref == PresentPref::Vsync
            && matches!(
                self.active_present_mode,
                wgpu::PresentMode::Fifo | wgpu::PresentMode::AutoVsync
            )
    }

    /// Whole display refreshes per rendered frame for the active FPS cap (`1` = every vblank).
    fn refreshes_per_frame(&self) -> u32 {
        if self.target_fps == 0 {
            if self.gfx_fps_mode == "auto" {
                self.pacing_gov.divisor()
            } else {
                1
            }
        } else {
            self.display_clock
                .refreshes_per_frame(1000.0 / self.target_fps as f64)
        }
    }

    fn uses_hardware_vsync_pacing(&self) -> bool {
        #[cfg(target_os = "macos")]
        if self.display_link.is_some() {
            return true;
        }
        let is_hardware_vsync = matches!(
            self.active_present_mode,
            wgpu::PresentMode::Fifo | wgpu::PresentMode::AutoVsync
        );
        if !is_hardware_vsync {
            return false;
        }
        let mon_hz = self
            .last_monitor_mhz
            .map(|m| m as f64 / 1000.0)
            .unwrap_or(60.0);
        self.target_fps == 0 || (self.target_fps as f64) >= (mon_hz - 2.0)
    }

    fn apply_native_surface_scale(&mut self, raw_w: u32, raw_h: u32) {
        if raw_w == 0 || raw_h == 0 {
            return;
        }
        let (target_w, target_h) = cap_native_render_dimensions(
            &self.gfx_scale,
            raw_w,
            raw_h,
            self.is_legacy_mac_gpu,
        );
        if let (Some(gpu), Some(surface), Some(cfg), Some(sess)) = (
            &self.gpu,
            &self.surface,
            &mut self.surface_cfg,
            &mut self.session,
        ) {
            let max_dim = gpu.device.limits().max_texture_dimension_2d.max(16);
            let (w, h) = (target_w.min(max_dim), target_h.min(max_dim));
            if cfg.width != w || cfg.height != h {
                cfg.width = w;
                cfg.height = h;
                surface.configure(&gpu.device, cfg);
                let dt = gpu.create_depth_texture(cfg.width, cfg.height);
                self.depth_view = Some(dt.create_view(&wgpu::TextureViewDescriptor::default()));
                gpu.ensure_blur_target(cfg.width, cfg.height);
                sess.camera.aspect = CLASSIC_ASPECT;
            }
            sess.menu.update_graphics_active_summary(format!(
                "{} · {}x{} · {}xAA · {}xAF",
                self.backend_label, cfg.width, cfg.height, gpu.msaa_samples, gpu.anisotropy_clamp
            ));
        }
    }

    fn apply_native_fps_mode(&mut self, fps_mode: &str) {
        let (pref, target_fps, norm_mode) = match fps_mode.trim().to_ascii_lowercase().as_str() {
            "unlocked" | "uncapped" | "max" => (PresentPref::Immediate, 0u32, "unlocked"),
            "cap120" | "120" | "120hz" => (PresentPref::Vsync, 120u32, "cap120"),
            "cap60" | "60" | "60hz" => (PresentPref::Vsync, 60u32, "cap60"),
            "cap30" | "30" | "30hz" => (PresentPref::Vsync, 30u32, "cap30"),
            "vsync" => (PresentPref::Vsync, 0u32, "vsync"),
            _ => (PresentPref::Vsync, 0u32, "auto"),
        };
        self.present_pref = pref;
        self.target_fps = target_fps;
        self.gfx_fps_mode = norm_mode.to_string();
        let next_present = choose_native_present_mode(
            self.present_pref,
            self.target_fps,
            &self.supported_present_modes,
        );
        if next_present != self.active_present_mode {
            self.active_present_mode = next_present;
            if let (Some(gpu), Some(surface), Some(cfg)) =
                (&self.gpu, &self.surface, &mut self.surface_cfg)
            {
                cfg.present_mode = next_present;
                surface.configure(&gpu.device, cfg);
            }
        }
        let now = Instant::now();
        self.display_clock.reanchor();
        self.substep_accum.reset();
        self.next_frame_at = now;
        self.fps_window_start = now;
        self.fps_window_frames = 0;
        self.frame_divider.reset();
        self.pacing_gov.reset();
        self.dwait.reset();
        #[cfg(target_os = "macos")]
        {
            let use_dl = self.wants_display_link();
            self.pending_vsync_ms = None;
            if use_dl {
                if self.display_link.is_none() {
                    if let Some(ref win) = self.window {
                        self.display_link = macos_display_link::MacDisplayLink::start(
                            win,
                            self.event_proxy.clone(),
                        );
                    }
                }
            } else {
                self.display_link = None;
            }
        }
        if let Some(ref win) = self.window {
            win.request_redraw();
        }
    }

    fn poll_online_events(&mut self) {
        let mut events = Vec::new();
        if let Some(ref online) = self.online {
            while let Some(ev) = online.try_recv() {
                events.push(ev);
            }
        }
        if events.is_empty() {
            return;
        }
        let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) else {
            return;
        };
        for ev in events {
            match ev {
                OnlineEvent::LoggedIn { token, profile } => {
                    self.saved_session.token = token.clone();
                    self.saved_session.username = profile.username.clone();
                    self.saved_session.lang = sess.menu.lang.clone();
                    if let Some(ref mut online) = self.online {
                        self.saved_session.server_url = online.server_url.clone();
                        online.token = Some(token.clone());
                        if !self.ws_connecting && self.ws_client.is_none() {
                            self.ws_connecting = true;
                            online.send(OnlineCmd::ConnectWs { token });
                        }
                    }
                    save_saved_session(&self.saved_session);
                    sess.menu.apply_profile(profile);
                    sess.menu.login_busy = false;
                    sess.menu.login_error = None;
                    sess.menu.login_password.clear();
                    sess.menu.status_error = None;
                    sess.menu.screen = MenuScreen::Lobby;
                    sess.menu.open = true;
                    sess.sync_bgm_for_stage();
                    sess.ensure_menu_preview(gpu);
                }
                OnlineEvent::LoginFailed {
                    message,
                    clear_token,
                } => {
                    if clear_token {
                        self.saved_session.token.clear();
                        save_saved_session(&self.saved_session);
                        if let Some(ref mut online) = self.online {
                            online.token = None;
                        }
                    }
                    sess.menu.login_busy = false;
                    sess.menu.login_error = Some(message);
                    sess.menu.screen = MenuScreen::Login;
                    sess.menu.open = true;
                }
                OnlineEvent::ProfileUpdated { profile, notice } => {
                    sess.menu.apply_profile(profile);
                    if let Some(n) = notice {
                        sess.menu.status_notice = Some(n);
                    }
                    sess.menu.status_error = None;
                    sess.ensure_menu_preview(gpu);
                }
                OnlineEvent::ShopError(msg) => {
                    sess.menu.status_error = Some(msg);
                }
                OnlineEvent::LeaderboardLoaded(lb) => {
                    sess.menu.active_leaderboard = Some(lb);
                }
                OnlineEvent::WsConnected(conn) => {
                    self.ws_connecting = false;
                    let ws = NativeWsClient::from_connected_lobby(
                        conn,
                        sess.menu.rider_name.clone(),
                        sess.menu.current_kart_id(),
                        sess.menu.current_kart_dir().to_string(),
                        sess.menu.current_char_name().to_string(),
                    );
                    self.ws_client = Some(ws);
                    sess.menu.server_connected = true;
                    sess.menu.status_error = None;
                    sess.menu.status_notice = None;
                }
                OnlineEvent::WsFailed(err) => {
                    self.ws_connecting = false;
                    sess.menu.server_connected = false;
                    sess.menu.status_error = Some(format!("SERVER CONNECT FAILED: {err}"));
                }
            }
        }
    }

    fn maybe_refresh_leaderboard(&mut self) {
        let (Some(online), Some(sess)) = (&self.online, &self.session) else {
            return;
        };
        if !sess.menu.open || !matches!(sess.menu.screen, MenuScreen::Room | MenuScreen::TimeAttack)
        {
            return;
        }
        let tid = sess.menu.current_track_id();
        if tid.eq_ignore_ascii_case("random") || tid.is_empty() {
            return;
        }
        let speed_canon = kr_store::canonical_speed_type(sess.menu.speed_type);
        let key = (tid.to_string(), speed_canon);
        if self.last_lb_key.as_ref() == Some(&key) {
            return;
        }
        self.last_lb_key = Some(key.clone());
        online.send(OnlineCmd::FetchLeaderboard {
            token: online.token.clone(),
            track_id: key.0,
            speed_type: key.1,
        });
    }

    fn maybe_submit_finished_run(&mut self) {
        let (Some(online), Some(sess)) = (&self.online, &mut self.session) else {
            return;
        };
        let Some(ref token) = online.token else {
            return;
        };
        if sess.world.config.replay_watch_mode {
            return;
        }
        if !sess.world.player_finished || self.submitted_finish_seq == self.race_seq {
            return;
        }
        let Some(finish_ms) = sess.world.player_finish_ms else {
            return;
        };
        self.submitted_finish_seq = self.race_seq;
        let rank = sess.world.rank_of(0).clamp(1, 8) as u8;
        let track_id = sess.world.config.track_id.clone();
        let speed_type = kr_store::canonical_speed_type(sess.world.config.speed_type);
        let ghost_b64 = if sess.world.mission.is_none() && !sess.world.config.mode.is_item_mode() {
            sess.world
                .pending_finished_ghost
                .take()
                .and_then(|gt| gt.encode_compressed().ok())
                .map(|blob| kr_store::base64_encode(&blob))
        } else {
            let _ = sess.world.pending_finished_ghost.take();
            None
        };
        online.send(OnlineCmd::SubmitRun {
            token: token.clone(),
            track_id: track_id.clone(),
            mode: mode_to_str(sess.world.config.mode).to_string(),
            speed_type,
            kart_id: sess.world.config.kart_id,
            kart_folder: sess
                .world
                .config
                .kart_folder
                .clone()
                .unwrap_or_else(|| sess.menu.current_kart_dir().to_string()),
            char_name: sess.menu.current_char_name().to_string(),
            finish_time_ms: finish_ms,
            lap_splits_ms: sess.world.lap_splits_ms.clone(),
            rank,
            ghost_b64,
        });
        // Invalidate cached leaderboard so returning to Room shows the updated PB/ranking.
        self.last_lb_key = None;
        online.send(OnlineCmd::FetchLeaderboard {
            token: Some(token.clone()),
            track_id,
            speed_type,
        });
    }

    fn execute_menu_action(&mut self, action: MenuAction) {
        match action {
            MenuAction::SetGraphics(g) | MenuAction::ApplyGraphicsReload(g) => {
                let scale_changed = self.gfx_scale != g.scale;
                let fps_changed = self.gfx_fps_mode != g.fps_mode;
                let keys_changed = self.saved_session.drift_key != g.drift_key
                    || self.saved_session.item_key != g.item_key;
                self.gfx_scale = g.scale.clone();
                self.saved_session.gfx_scale = g.scale;
                self.saved_session.gfx_fps = g.fps_mode.clone();
                self.saved_session.gfx_msaa = g.msaa;
                self.saved_session.gfx_aniso = g.aniso;
                self.saved_session.drift_key = g.drift_key;
                self.saved_session.item_key = g.item_key;
                if keys_changed {
                    self.input.set_drift_bit(0xff, false);
                    self.input.set_item_bit(0xff, false);
                }
                save_saved_session(&self.saved_session);
                if fps_changed {
                    self.apply_native_fps_mode(&g.fps_mode);
                }
                if scale_changed {
                    if let Some(win) = &self.window {
                        let sz = win.inner_size();
                        self.apply_native_surface_scale(sz.width, sz.height);
                    }
                }
                return;
            }
            _ => {}
        }
        let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) else {
            return;
        };
        match action {
            MenuAction::CreateRoom {
                room_name,
                password,
            } => {
                if let Some(ws) = self.ws_client.as_mut() {
                    ws.send_cmd(&RoomCmd::CreateOrJoin {
                        room_code: None,
                        name: sess.menu.rider_name.clone(),
                        kart_id: sess.menu.current_kart_id(),
                        kart_folder: sess.menu.current_kart_dir().to_string(),
                        char_name: sess.menu.current_char_name().to_string(),
                        room_name,
                        password,
                    });
                } else {
                    sess.menu.screen = MenuScreen::Room;
                }
            }
            MenuAction::JoinRoom {
                room_code,
                password,
            } => {
                if let Some(ws) = self.ws_client.as_mut() {
                    ws.send_cmd(&RoomCmd::CreateOrJoin {
                        room_code: Some(room_code),
                        name: sess.menu.rider_name.clone(),
                        kart_id: sess.menu.current_kart_id(),
                        kart_folder: sess.menu.current_kart_dir().to_string(),
                        char_name: sess.menu.current_char_name().to_string(),
                        room_name: None,
                        password,
                    });
                } else {
                    sess.menu.status_error = Some(
                        kr_ui::ui_i18n::t(&sess.menu.lang, "ui.err.not_connected").into(),
                    );
                }
            }
            MenuAction::LeaveRoom => {
                if let Some(ws) = self.ws_client.as_mut() {
                    ws.snapshot = None;
                    ws.send_cmd(&RoomCmd::LeaveRoom);
                    ws.send_cmd(&RoomCmd::ListRooms);
                }
            }
            MenuAction::RefreshRooms => {
                if let Some(ws) = self.ws_client.as_mut() {
                    ws.send_cmd(&RoomCmd::ListRooms);
                }
            }
            MenuAction::QuickSolo => {
                if let Some(ws) = self.ws_client.as_mut() {
                    ws.send_cmd(&RoomCmd::LeaveRoom);
                }
                sess.menu.room_snapshot = None;
                sess.menu.speed_type = kr_net::room::clamp_speed_channel_for_license(
                    sess.menu.speed_type,
                    sess.menu.local_license_level(),
                    sess.menu.local_unlock_all(),
                );
                sess.menu.screen = MenuScreen::Room;
            }
            MenuAction::OpenTimeAttack => {
                if let Some(ws) = self.ws_client.as_mut() {
                    ws.snapshot = None;
                    ws.send_cmd(&RoomCmd::LeaveRoom);
                }
                sess.menu.room_snapshot = None;
                sess.menu.speed_type = kr_net::room::clamp_speed_channel_for_license(
                    sess.menu.speed_type,
                    sess.menu.local_license_level(),
                    sess.menu.local_unlock_all(),
                );
                sess.menu.ensure_speed_track_for_time_attack();
                sess.menu.clear_rival_shadow_if_needed();
                sess.menu.screen = MenuScreen::TimeAttack;
                self.last_lb_key = None;
            }
            MenuAction::OpenStoryMode => {
                let story = kr_game::StoryCatalog::load(&sess.vfs);
                if let Some(st) = story.step(1, 1) {
                    let cfg = sess.race_config_from_mission(st.mission.clone());
                    let aspect = sess.camera.aspect;
                    sess.menu.open = false;
                    let _ = sess.reload_race(gpu, cfg, aspect);
                    self.display_clock.reanchor();
                    self.substep_accum.reset();
                    self.last_tick = Instant::now();
                }
            }
            MenuAction::OpenLicenseExam => {
                let lic = kr_game::LicenseCatalog::load(&sess.vfs);
                if let Some(ex) = lic.exams.first() {
                    let cfg = sess.race_config_from_mission(ex.to_mission_config());
                    let aspect = sess.camera.aspect;
                    sess.menu.open = false;
                    let _ = sess.reload_race(gpu, cfg, aspect);
                    self.display_clock.reanchor();
                    self.substep_accum.reset();
                    self.last_tick = Instant::now();
                }
            }
            MenuAction::UpdateSettings(settings) => {
                sess.ensure_menu_preview(gpu);
                if sess.menu.screen == MenuScreen::TimeAttack {
                    self.last_lb_key = None;
                }
                if let Some(ws) = self.ws_client.as_mut() {
                    if ws.snapshot.is_some() {
                        ws.send_cmd(&RoomCmd::UpdateSettings(settings));
                    }
                }
            }
            MenuAction::UpdateRoomMeta {
                room_name,
                password,
            } => {
                if let Some(ws) = self.ws_client.as_mut() {
                    ws.send_cmd(&RoomCmd::UpdateRoomMeta {
                        room_name,
                        password,
                    });
                }
            }
            MenuAction::UpdateMember {
                name,
                kart_id,
                kart_folder,
                char_name,
                ready,
                team,
            } => {
                if let Some(ref online) = self.online {
                    if let Some(ref tok) = online.token {
                        if kart_id.is_some() || kart_folder.is_some() || char_name.is_some() {
                            online.send(OnlineCmd::Equip {
                                token: tok.clone(),
                                kart_id,
                                kart_folder: kart_folder.clone(),
                                char_name: char_name.clone(),
                            });
                        }
                    }
                }
                if let Some(ws) = self.ws_client.as_mut() {
                    if let Some(ref n) = name {
                        ws.local_name = n.clone();
                    }
                    if let Some(id) = kart_id {
                        ws.kart_id = id;
                    }
                    if let Some(ref f) = kart_folder {
                        ws.kart_folder = f.clone();
                    }
                    if let Some(ref c) = char_name {
                        ws.char_name = c.clone();
                    }
                    ws.send_cmd(&RoomCmd::UpdateMember {
                        name,
                        kart_id,
                        kart_folder,
                        char_name,
                        ready,
                        team,
                    });
                }
            }
            MenuAction::BuyKart { kart_id, kart_folder } => {
                if let Some(ref online) = self.online {
                    if let Some(ref tok) = online.token {
                        online.send(OnlineCmd::Buy {
                            token: tok.clone(),
                            item_kind: "kart".to_string(),
                            item_key: kart_id.to_string(),
                            kart_folder: Some(kart_folder),
                        });
                        sess.ensure_menu_preview(gpu);
                        return;
                    }
                }
                sess.menu.select_kart_id(kart_id);
                sess.menu.status_notice = Some(format!("EQUIPPED {}", kart_folder.to_ascii_uppercase()));
            }
            MenuAction::BuyChar { char_name } => {
                if let Some(ref online) = self.online {
                    if let Some(ref tok) = online.token {
                        online.send(OnlineCmd::Buy {
                            token: tok.clone(),
                            item_kind: "char".to_string(),
                            item_key: char_name,
                            kart_folder: None,
                        });
                        sess.ensure_menu_preview(gpu);
                        return;
                    }
                }
                sess.menu.select_char_name(&char_name);
                sess.menu.status_notice = Some(format!("EQUIPPED {}", char_name.to_ascii_uppercase()));
            }
            MenuAction::KickMember(target_slot) => {
                if let Some(ws) = self.ws_client.as_mut() {
                    ws.send_cmd(&RoomCmd::KickMember { target_slot });
                }
            }
            MenuAction::StartRace => {
                if let Some(ws) = self.ws_client.as_mut() {
                    if ws.snapshot.is_some() {
                        ws.send_cmd(&RoomCmd::StartRace);
                        return;
                    }
                }
                let mut cfg = sess.menu.to_race_config();
                // Shadow / Ghost racing is exclusively enabled in Time Attack (`计时赛`), never normal rooms.
                if cfg.mission.is_none()
                    && cfg.mode == GameMode::TimeAttack
                    && cfg.remote_racers.is_empty()
                {
                    if let (Some(online), Some(target)) =
                        (&self.online, sess.menu.shadow_mode.api_target())
                    {
                        if let Some(gt) =
                            online.fetch_track_ghost_sync(&cfg.track_id, cfg.speed_type, &target)
                        {
                            cfg.ghost_is_server_record = target != "pb";
                            cfg.ghost_track = Some(gt);
                        }
                    }
                }
                let aspect = sess.camera.aspect;
                match sess.reload_race(gpu, cfg, aspect) {
                    Ok(()) => {
                        self.race_seq = self.race_seq.wrapping_add(1);
                        self.input = InputState::default();
                        sess.menu.open = false;
                        sess.menu.race_loaded = true;
                        sess.menu.status_error = None;
                        sess.sync_bgm_for_stage();
                        self.display_clock.reanchor();
                        self.substep_accum.reset();
                        self.last_tick = Instant::now();
                    }
                    Err(err) => {
                        sess.menu.status_error = Some(err);
                    }
                }
                if let Some(scfg) = &self.surface_cfg {
                    gpu.ensure_blur_target(scfg.width, scfg.height);
                }
            }
            MenuAction::WatchReplay {
                run_id,
                rank,
                username,
                best_time_ms,
            } => {
                let mut cfg = sess.menu.to_race_config();
                let canon_speed = kr_store::canonical_speed_type(cfg.speed_type);
                cfg.mode = GameMode::TimeAttack;
                cfg.speed_type = canon_speed;
                cfg.ai_count = 0;
                cfg.skip_countdown = false;
                cfg.replay_watch_mode = true;
                cfg.replay_watch_rank = rank;
                cfg.player_name = username;
                cfg.db_best_time_ms = Some(best_time_ms);
                cfg.ghost_is_server_record = false;
                let fetched = self.online.as_ref().and_then(|online| {
                    online.fetch_track_ghost_sync(
                        &cfg.track_id,
                        canon_speed,
                        &format!("run:{run_id}"),
                    )
                });
                let Some(gt) = fetched.filter(|g| !g.samples.is_empty()) else {
                    sess.menu.status_error = Some("REPLAY DATA UNAVAILABLE".to_string());
                    return;
                };
                cfg.kart_id = gt.kart_id;
                cfg.kart_folder = Some(gt.kart_folder.clone());
                cfg.char_name = gt.char_name.clone();
                cfg.player_name = gt.rider_name.clone();
                cfg.db_best_time_ms = Some(gt.finish_time_ms);
                cfg.ghost_track = Some(gt);
                let aspect = sess.camera.aspect;
                match sess.reload_race(gpu, cfg, aspect) {
                    Ok(()) => {
                        self.race_seq = self.race_seq.wrapping_add(1);
                        sess.menu.open = false;
                        sess.menu.race_loaded = true;
                        sess.menu.status_error = None;
                        sess.sync_bgm_for_stage();
                        self.display_clock.reanchor();
                        self.substep_accum.reset();
                        self.last_tick = Instant::now();
                    }
                    Err(err) => {
                        sess.menu.status_error = Some(err);
                    }
                }
                if let Some(scfg) = &self.surface_cfg {
                    gpu.ensure_blur_target(scfg.width, scfg.height);
                }
            }
            MenuAction::ResumeRace => {
                sess.menu.open = false;
                sess.menu.race_pause_open = false;
                sess.sync_bgm_for_stage();
            }
            MenuAction::RaceRetry => {
                sess.menu.race_pause_open = false;
                sess.mixer.stop_engine();
                sess.mixer.stop_drift();
                sess.mixer.stop_booster();
                sess.mixer.stop_bgm();
                sess.reset_bgm_state();
                self.input = InputState::default();
                if let Some(ws) = self.ws_client.as_mut() {
                    if ws.snapshot.is_some() {
                        ws.send_cmd(&RoomCmd::StartRace);
                        return;
                    }
                }
                let mut cfg = sess.world.config.clone();
                if cfg.mission.is_none() && !cfg.replay_watch_mode {
                    let canon_speed = kr_store::canonical_speed_type(cfg.speed_type);
                    cfg.speed_type = canon_speed;
                    cfg.db_best_time_ms = sess
                        .menu
                        .profile
                        .as_ref()
                        .and_then(|p| p.best_for_track(&cfg.track_id, canon_speed))
                        .map(|r| r.best_time_ms);
                    cfg.ghost_track = None;
                    cfg.ghost_is_server_record = false;
                    if cfg.mode == GameMode::TimeAttack && cfg.remote_racers.is_empty() {
                        if let (Some(online), Some(target)) =
                            (&self.online, sess.menu.shadow_mode.api_target())
                        {
                            if let Some(gt) =
                                online.fetch_track_ghost_sync(&cfg.track_id, canon_speed, &target)
                            {
                                cfg.ghost_is_server_record = target != "pb";
                                cfg.ghost_track = Some(gt);
                            }
                        }
                    }
                }
                let aspect = sess.camera.aspect;
                match sess.reload_race(gpu, cfg, aspect) {
                    Ok(()) => {
                        self.race_seq = self.race_seq.wrapping_add(1);
                        sess.menu.open = false;
                        sess.menu.race_loaded = true;
                        sess.menu.status_error = None;
                        sess.sync_bgm_for_stage();
                        self.display_clock.reanchor();
                        self.substep_accum.reset();
                        self.last_tick = Instant::now();
                    }
                    Err(err) => {
                        sess.menu.status_error = Some(err);
                    }
                }
                if let Some(scfg) = &self.surface_cfg {
                    gpu.ensure_blur_target(scfg.width, scfg.height);
                }
            }
            MenuAction::RaceReturnToRoom => {
                sess.menu.race_pause_open = false;
                sess.menu.race_pause_is_mp = false;
                sess.mixer.stop_engine();
                sess.mixer.stop_drift();
                sess.mixer.stop_booster();
                self.input = InputState::default();
                if let Some(ws) = self.ws_client.as_mut() {
                    if ws.snapshot.is_some() {
                        ws.send_cmd(&RoomCmd::ReturnToLobby);
                    }
                }
                sess.menu.open = true;
                sess.menu.screen = if sess.menu.return_to_time_attack {
                    self.last_lb_key = None;
                    MenuScreen::TimeAttack
                } else {
                    MenuScreen::Room
                };
                sess.menu.modal = RoomModal::None;
                sess.menu.race_loaded = false;
                sess.sync_bgm_for_stage();
                sess.ensure_menu_preview(gpu);
            }
            MenuAction::RaceForfeitToLobby => {
                sess.menu.race_pause_open = false;
                sess.menu.race_pause_is_mp = false;
                sess.mixer.stop_engine();
                sess.mixer.stop_drift();
                sess.mixer.stop_booster();
                self.input = InputState::default();
                if let Some(ws) = self.ws_client.as_mut() {
                    ws.snapshot = None;
                    ws.send_cmd(&RoomCmd::LeaveRoom);
                }
                sess.menu.open = true;
                sess.menu.screen = MenuScreen::Lobby;
                sess.menu.room_snapshot = None;
                sess.menu.modal = RoomModal::None;
                sess.menu.race_loaded = false;
                sess.menu.status_notice = Some("LEFT RACE".into());
                sess.sync_bgm_for_stage();
                sess.ensure_menu_preview(gpu);
            }
            MenuAction::SendChat(text) => {
                if let Some(ws) = &mut self.ws_client {
                    ws.send_cmd(&RoomCmd::Chat { text });
                }
            }
            MenuAction::RequestDomChatSubmit => {}
            MenuAction::SignOut => {
                if let Some(mut ws) = self.ws_client.take() {
                    let _ = ws.conn.send_close();
                }
                self.ws_connecting = false;
                if let Some(ref mut online) = self.online {
                    if let Some(tok) = online.token.take() {
                        online.send(OnlineCmd::Logout { token: tok });
                    }
                }
                self.saved_session.token.clear();
                save_saved_session(&self.saved_session);
                self.last_lb_key = None;
                sess.menu.server_connected = false;
                sess.menu.profile = None;
                sess.menu.room_snapshot = None;
                sess.menu.lobby_rooms.clear();
                sess.menu.active_leaderboard = None;
                sess.menu.login_busy = false;
                sess.menu.login_error = None;
                sess.menu.login_password.clear();
                if self.online.is_some() {
                    sess.menu.screen = MenuScreen::Login;
                    sess.menu.status_notice = None;
                } else {
                    sess.menu.status_notice = Some("OFFLINE MODE — CLOSE WINDOW TO EXIT".into());
                }
            }
            MenuAction::ReconnectServer => {
                if let Some(ws) = &mut self.ws_client {
                    ws.send_cmd(&RoomCmd::ListRooms);
                } else if let Some(ref online) = self.online {
                    if let Some(ref tok) = online.token {
                        if !self.ws_connecting {
                            self.ws_connecting = true;
                            online.send(OnlineCmd::ConnectWs { token: tok.clone() });
                        }
                    } else {
                        sess.menu.screen = MenuScreen::Login;
                        sess.menu.login_error = None;
                    }
                }
            }
            MenuAction::SubmitLogin { username, password } => {
                if let Some(ref online) = self.online {
                    online.send(OnlineCmd::Login { username, password });
                } else {
                    sess.menu.login_busy = false;
                    sess.menu.screen = MenuScreen::Lobby;
                }
            }
            MenuAction::ContinueOffline => {
                sess.menu.login_busy = false;
                sess.menu.login_error = None;
                sess.menu.server_connected = false;
                sess.menu.screen = MenuScreen::Lobby;
                sess.sync_bgm_for_stage();
            }
            MenuAction::SetLang(lang) => {
                let canon = kr_ui::ui_i18n::normalize_lang(&lang).to_string();
                kr_ui::ui_i18n::set_hud_lang(&canon);
                self.saved_session.lang = canon;
                save_saved_session(&self.saved_session);
            }
            MenuAction::SetAudio {
                master_pct,
                bgm_pct,
                sfx_pct,
                audio_enabled,
                bgm_muted,
                sfx_muted,
            } => {
                let m = if audio_enabled {
                    master_pct as f32 / 100.0
                } else {
                    0.0
                };
                sess.mixer.set_volumes(
                    m,
                    bgm_pct as f32 / 100.0,
                    sfx_pct as f32 / 100.0,
                    !audio_enabled || bgm_muted,
                    !audio_enabled || sfx_muted,
                );
            }
            MenuAction::SetGraphics(_) | MenuAction::ApplyGraphicsReload(_) => {}
        }
        sess.ensure_menu_preview(gpu);
    }
}

impl ApplicationHandler<AppEvent> for App {
    #[cfg(target_os = "macos")]
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: AppEvent) {
        let AppEvent::VSync {
            host_time_ms,
            refresh_period_ms,
        } = event;
        if let Some(ref dl) = self.display_link {
            dl.clear_pending();
        }
        if (2.5..=45.0).contains(&refresh_period_ms) {
            let cur = self.display_clock.period_ms().unwrap_or(0.0);
            if cur <= 0.0 || (cur - refresh_period_ms).abs() > 0.5 {
                self.display_clock.seed_period_ms(refresh_period_ms);
            }
        }
        self.pending_vsync_ms = Some(host_time_ms);
        if let Some(ref w) = self.window {
            w.request_redraw();
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        // Classic KartRider 4:3 aspect ratio (matching original 800x600 / 1600x1200 client):
        // default 960x720 logical (1920x1440 Retina), min 640x480, locked strictly to 4:3 scaling.
        let attrs = Window::default_attributes()
            .with_title("跑跑卡丁车 · KartRider")
            .with_inner_size(LogicalSize::new(960.0, 720.0))
            .with_min_inner_size(LogicalSize::new(640.0, 480.0))
            .with_resize_increments(LogicalSize::new(4.0, 3.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        lock_macos_window_aspect_ratio(&window, 4.0, 3.0);

        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone()).expect("surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .expect("adapter");

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let size = window.inner_size();
        let adapter_info = adapter.get_info();
        let legacy_mac = is_legacy_mac_gpu(adapter_info.vendor, &adapter_info.name);
        self.is_legacy_mac_gpu = legacy_mac;
        self.backend_label = match adapter_info.backend {
            wgpu::Backend::Metal => "Metal",
            wgpu::Backend::Vulkan => "Vulkan",
            wgpu::Backend::Dx12 => "DX12",
            wgpu::Backend::Gl => "GL",
            wgpu::Backend::BrowserWebGpu => "WebGPU",
            _ => "GPU",
        };
        #[cfg(target_os = "macos")]
        if adapter_info.backend == wgpu::Backend::Metal && running_under_rosetta() {
            eprintln!(
                "[pacing] WARNING: this x86_64 build is running under Rosetta 2. macOS clamps CVDisplayLink to 60 Hz for translated apps, so ProMotion 120 Hz needs the Apple Silicon (arm64 / universal) build."
            );
            self.backend_label = "Metal (Rosetta 60Hz)";
        }
        let target_msaa = resolve_native_msaa_samples(
            self.msaa_pref,
            cfg!(target_os = "macos"),
            window.scale_factor(),
            adapter_info.vendor,
            &adapter_info.name,
        );
        let target_aniso: u16 = if self.aniso_pref >= 1 {
            self.aniso_pref.clamp(1, 16)
        } else if (cfg!(target_os = "macos") && legacy_mac) || target_msaa <= 1 {
            4
        } else {
            8
        };
        let gpu = KrGpu::from_adapter_with_quality(
            &adapter,
            format,
            false,
            target_msaa,
            target_aniso,
        );
        let max_dim = gpu.device.limits().max_texture_dimension_2d.max(16);
        let (cap_w, cap_h) = cap_native_render_dimensions(
            &self.gfx_scale,
            size.width.max(1),
            size.height.max(1),
            legacy_mac,
        );
        let (w, h) = (cap_w.min(max_dim), cap_h.min(max_dim));
        // Hardware display sync (`AutoVsync` / `Fifo` — or `Mailbox` when exposed by GPU driver)
        // eliminates rolling-shutter scanline tearing and macOS CAMetalLayer 15ms drawable stalls.
        // Only select `Immediate` when explicitly requested via `--uncapped` / `--present immediate`.
        self.supported_present_modes = caps.present_modes.clone();
        let present_mode = choose_native_present_mode(
            self.present_pref,
            self.target_fps,
            &caps.present_modes,
        );
        self.active_present_mode = present_mode;
        if self.bench.is_some() {
            println!(
                "[bench] adapter='{}' size={}x{} scale={:.2} msaa={} caps.present_modes={:?} chosen={:?} latency=2",
                adapter_info.name,
                w,
                h,
                window.scale_factor(),
                gpu.msaa_samples,
                caps.present_modes,
                present_mode
            );
        }
        let cfg = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: w,
            height: h,
            present_mode,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&gpu.device, &cfg);
        let depth_view = gpu
            .create_depth_texture(w, h)
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut session = KartRiderSession::boot_with_kart_configs(
            &gpu,
            Arc::clone(&self.vfs),
            self.data_dir.parent(),
            self.initial_cfg.clone(),
            self.kart_config_table.clone(),
            CLASSIC_ASPECT,
            true,
        )
        .expect("boot KartRiderSession");
        if self.start_in_room_ui {
            session.menu.open = true;
            session.menu.lang = self.saved_session.lang.clone();
            kr_ui::ui_i18n::set_hud_lang(&session.menu.lang);
            if let Some(ref online) = self.online {
                session.menu.login_server_label = server_host_label(&online.server_url);
                session.menu.login_username = self.saved_session.username.clone();
                session.menu.screen = MenuScreen::Login;
                session.menu.server_connected = false;
                let same_server = self
                    .saved_session
                    .server_url
                    .trim_end_matches('/')
                    .eq_ignore_ascii_case(&online.server_url);
                if same_server && !self.saved_session.token.is_empty() {
                    session.menu.login_busy = true;
                    online.send(OnlineCmd::ResumeSession {
                        token: self.saved_session.token.clone(),
                    });
                }
            } else {
                session.menu.screen = MenuScreen::Room;
                session.menu.server_connected = self.ws_client.is_some();
            }
            session.sync_bgm_for_stage();
            session.ensure_menu_preview(&gpu);
        }
        session.menu.tz_offset_secs = detect_local_tz_offset_secs();
        let active_summary = format!(
            "{} · {}x{} · {}xAA · {}xAF",
            self.backend_label, w, h, gpu.msaa_samples, gpu.anisotropy_clamp
        );
        session.menu.sync_graphics_boot(
            false,
            &self.gfx_scale,
            &self.gfx_fps_mode,
            self.msaa_pref.unwrap_or(0) as u8,
            self.aniso_pref as u8,
            "auto",
            "auto",
            false,
            active_summary,
        );
        session
            .menu
            .sync_controls_boot(&self.saved_session.drift_key, &self.saved_session.item_key);
        // Pre-allocate the offscreen Nitro radial-blur target for exact physical Retina/4K size!
        gpu.ensure_blur_target(w, h);

        let now = Instant::now();
        let mon_mhz = window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz());
        self.last_monitor_mhz = mon_mhz;
        if let Some(mhz) = mon_mhz.filter(|&v| v >= 24_000 && v <= 360_000) {
            self.display_clock.seed_period_ms(1_000_000.0 / mhz as f64);
        }
        self.clock_epoch = now;
        self.display_clock.reanchor();
        self.substep_accum.reset();
        #[cfg(target_os = "macos")]
        {
            let use_dl = self.wants_display_link();
            self.pending_vsync_ms = None;
            self.display_link = if use_dl {
                macos_display_link::MacDisplayLink::start(&window, self.event_proxy.clone())
            } else {
                None
            };
        }
        if self.bench.is_some() || self.pacing_trace.is_some() {
            #[cfg(target_os = "macos")]
            let dl_on = self.display_link.is_some();
            #[cfg(not(target_os = "macos"))]
            let dl_on = false;
            println!(
                "[pacing] monitor={:?}mHz present={:?} fps_mode={} target_fps={} display_link={} refreshes_per_frame={}",
                self.last_monitor_mhz,
                self.active_present_mode,
                self.gfx_fps_mode,
                self.target_fps,
                dl_on,
                self.refreshes_per_frame()
            );
        }
        self.gpu = Some(gpu);
        self.session = Some(session);
        self.surface = Some(surface);
        self.surface_cfg = Some(cfg);
        self.depth_view = Some(depth_view);
        self.window = Some(window);
        self.last_tick = now;
        self.next_frame_at = now;
        self.fps_window_start = now;
        self.fps_window_frames = 0;
        self.ema_work_ms = 2.0;
        if let Some(ref mut b) = self.bench {
            b.start = now;
        }
        #[cfg(target_os = "macos")]
        let dl_active = self.display_link.is_some();
        #[cfg(not(target_os = "macos"))]
        let dl_active = false;
        if !dl_active {
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                #[cfg(target_os = "macos")]
                {
                    self.display_link = None;
                }
                if let Some(mut ws) = self.ws_client.take() {
                    let _ = ws.conn.send_close();
                }
                if let Some(ref online) = self.online {
                    online.send_bye_sync();
                }
                event_loop.exit();
            }
            WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(win) = &self.window {
                    #[cfg(target_os = "macos")]
                    if let Some(ref mut dl) = self.display_link {
                        if dl.sync_screen(win) {
                            self.display_clock.reanchor();
                        }
                    }
                    let mon_mhz = win
                        .current_monitor()
                        .and_then(|m| m.refresh_rate_millihertz());
                    if mon_mhz != self.last_monitor_mhz {
                        self.last_monitor_mhz = mon_mhz;
                        if let Some(mhz) = mon_mhz.filter(|&v| v >= 24_000 && v <= 360_000) {
                            self.display_clock.seed_period_ms(1_000_000.0 / mhz as f64);
                        }
                    }
                }
            }
            WindowEvent::Resized(new_size) => {
                if new_size.width > 0 && new_size.height > 0 {
                    // Cross-platform & window-manager fallback: if a windowed resize ever
                    // deviates from exact 4:3 (e.g. tiling snap), immediately snap it back
                    // while preserving the dominant dragged axis! Fullscreen/maximized
                    // windows are instead centered with crisp pure-black 4:3 pillarboxes.
                    if let (Some(win), Some(cfg)) = (&self.window, &self.surface_cfg) {
                        let ratio_err = ((new_size.width as f32 / new_size.height as f32) - CLASSIC_ASPECT).abs();
                        if win.fullscreen().is_none() && !win.is_maximized() && ratio_err > 0.012 {
                            let (sw, sh) = snap_to_classic_4_3(
                                new_size.width,
                                new_size.height,
                                cfg.width,
                                cfg.height,
                            );
                            if self.last_snapped_size != Some((sw, sh)) {
                                self.last_snapped_size = Some((sw, sh));
                                let _ = win.request_inner_size(PhysicalSize::new(sw, sh));
                            }
                        } else {
                            self.last_snapped_size = None;
                        }
                    }
                    self.apply_native_surface_scale(new_size.width, new_size.height);
                }
            }
            WindowEvent::Focused(false) => {
                self.input = InputState::default();
                self.left_mouse_down = false;
                if let Some(sess) = &mut self.session {
                    sess.replay_bar_pointer_up();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_pos = (position.x, position.y);
                let (mx, my) = self.map_cursor_to_overlay(self.cursor_pos);
                let (vp_w, vp_h) = self
                    .surface_cfg
                    .as_ref()
                    .map(|c| {
                        let (_, _, w, h) = fit_classic_4_3_viewport(c.width, c.height);
                        (w as f32, h as f32)
                    })
                    .unwrap_or((1280.0, 960.0));
                let drag_act = if let Some(sess) = &mut self.session {
                    if sess.is_award_podium_open() {
                        sess.podium_pointer_move(mx, my);
                        None
                    } else if sess.menu.is_pointer_active() {
                        sess.menu.handle_mouse_move(mx, my);
                        if self.left_mouse_down {
                            sess.menu.handle_mouse_drag(mx, my)
                        } else {
                            None
                        }
                    } else if self.left_mouse_down && sess.replay_scrubbing {
                        sess.replay_bar_pointer_drag(mx, vp_w, vp_h);
                        None
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(action) = drag_act {
                    self.execute_menu_action(action);
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.left_mouse_down = false;
                if let Some(sess) = &mut self.session {
                    sess.menu.handle_mouse_release();
                    sess.replay_bar_pointer_up();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.left_mouse_down = true;
                let (mx, my) = self.map_cursor_to_overlay(self.cursor_pos);
                let (vp_w, vp_h) = self
                    .surface_cfg
                    .as_ref()
                    .map(|c| {
                        let (_, _, w, h) = fit_classic_4_3_viewport(c.width, c.height);
                        (w as f32, h as f32)
                    })
                    .unwrap_or((1280.0, 960.0));
                let mut podium_act = None;
                let mut replay_bar_consumed = false;
                let act = if let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) {
                    if sess.is_award_podium_open() {
                        podium_act = sess.podium_pointer_click(mx, my);
                        None
                    } else if sess.menu.is_pointer_active() {
                        let a = sess.menu.handle_mouse_click(mx, my);
                        if sess.menu.open {
                            sess.ensure_menu_preview(gpu);
                        }
                        a
                    } else if sess.replay_bar_pointer_down(mx, my, vp_w, vp_h) {
                        replay_bar_consumed = true;
                        None
                    } else {
                        None
                    }
                } else {
                    None
                };
                if replay_bar_consumed {
                    return;
                }
                if let Some(pa) = podium_act {
                    match pa {
                        PodiumAction::BackToRoom => {
                            self.input = InputState::default();
                            if let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) {
                                sess.exit_award_podium_to_room(gpu);
                            }
                        }
                        PodiumAction::RaceAgain => {
                            self.execute_menu_action(MenuAction::RaceRetry);
                        }
                        PodiumAction::ToggleTable => {
                            if let Some(sess) = &mut self.session {
                                sess.podium_toggle_table();
                            }
                        }
                    }
                } else if let Some(action) = act {
                    self.execute_menu_action(action);
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        repeat,
                        text,
                        ..
                    },
                ..
            } => {
                let down = state == ElementState::Pressed;
                let menu_open = self.session.as_ref().is_some_and(|s| s.menu.open);
                if repeat {
                    let allow_menu_scroll = menu_open
                        && down
                        && matches!(
                            code,
                            KeyCode::ArrowUp
                                | KeyCode::ArrowDown
                                | KeyCode::ArrowLeft
                                | KeyCode::ArrowRight
                                | KeyCode::Backspace
                        );
                    if !allow_menu_scroll {
                        return;
                    }
                }

                if down && code == KeyCode::F12 {
                    if let (Some(gpu), Some(sess)) = (&self.gpu, &self.session) {
                        self.shot_idx += 1;
                        let p = PathBuf::from(format!("kr_shot_{:03}.png", self.shot_idx));
                        sess.capture_png(gpu, RENDER_WIDTH, RENDER_HEIGHT, &p);
                    }
                    return;
                }
                let podium_open = self
                    .session
                    .as_ref()
                    .is_some_and(|s| s.is_award_podium_open());
                let ui_blocks_input = menu_open
                    || podium_open
                    || self.session.as_ref().is_some_and(|s| s.menu.race_pause_open);
                if !down && ui_blocks_input && code != KeyCode::Escape {
                    if let Some(dom_code) = winit_keycode_to_dom(code) {
                        if let Some(action) = kr_ui::menu_ui::match_racing_key(
                            dom_code,
                            &self.saved_session.drift_key,
                            &self.saved_session.item_key,
                        ) {
                            match action {
                                kr_ui::menu_ui::RacingKeyAction::Drift(bit) => {
                                    self.input.set_drift_bit(bit, false);
                                }
                                kr_ui::menu_ui::RacingKeyAction::Item(bit) => {
                                    self.input.set_item_bit(bit, false);
                                }
                            }
                        }
                    }
                    match code {
                        KeyCode::ArrowUp => self.input.set_throttle_bit(1, false),
                        KeyCode::KeyW => self.input.set_throttle_bit(2, false),
                        KeyCode::ArrowDown => self.input.set_brake_bit(1, false),
                        KeyCode::KeyS => self.input.set_brake_bit(2, false),
                        KeyCode::ArrowLeft => self.input.set_left_bit(1, false),
                        KeyCode::KeyA => self.input.set_left_bit(2, false),
                        KeyCode::ArrowRight => self.input.set_right_bit(1, false),
                        KeyCode::KeyD => self.input.set_right_bit(2, false),
                        KeyCode::KeyR => self.input.reset = false,
                        _ => {}
                    }
                    return;
                }
                if podium_open {
                    if down {
                        match code {
                            KeyCode::Escape | KeyCode::Enter | KeyCode::Space => {
                                self.input = InputState::default();
                                if let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) {
                                    sess.exit_award_podium_to_room(gpu);
                                }
                            }
                            KeyCode::KeyR => {
                                let is_mp = self
                                    .session
                                    .as_ref()
                                    .and_then(|s| s.award_podium.as_ref())
                                    .is_some_and(|p| p.is_multiplayer);
                                if !is_mp {
                                    self.execute_menu_action(MenuAction::RaceRetry);
                                }
                            }
                            KeyCode::Tab => {
                                if let Some(sess) = &mut self.session {
                                    sess.podium_toggle_table();
                                }
                            }
                            _ => {}
                        }
                    }
                    return;
                }
                if down && code == KeyCode::Escape {
                    if menu_open {
                        let act = self
                            .session
                            .as_mut()
                            .and_then(|s| s.menu.handle_key_escape());
                        if let Some(a) = act {
                            self.execute_menu_action(a);
                        }
                    } else if self
                        .session
                        .as_ref()
                        .is_some_and(|s| s.world.config.replay_watch_mode)
                    {
                        self.execute_menu_action(MenuAction::RaceReturnToRoom);
                    } else if let Some(s) = &mut self.session {
                        if s.menu.race_pause_open {
                            s.menu.race_pause_open = false;
                            s.menu.race_pause_is_mp = false;
                        } else if s.world.phase != RacePhase::Finished {
                            let is_solo = s.is_single_player_race();
                            s.menu.race_pause_is_mp = !is_solo;
                            s.menu.race_pause_open = true;
                            if is_solo {
                                s.mixer.stop_engine();
                                s.mixer.stop_drift();
                                s.mixer.stop_booster();
                                self.input = InputState::default();
                            }
                        }
                    }
                    return;
                }
                if down && !menu_open && code == KeyCode::Space {
                    if let Some(sess) = &mut self.session {
                        if sess.toggle_replay_pause() {
                            return;
                        }
                    }
                }

                if menu_open && down {
                    if !repeat
                        && self.session.as_ref().is_some_and(|s| s.menu.is_rebinding())
                    {
                        if let Some(dom_code) = winit_keycode_to_dom(code) {
                            let act = self
                                .session
                                .as_mut()
                                .and_then(|s| s.menu.handle_key_rebind(dom_code));
                            if let Some(action) = act {
                                self.execute_menu_action(action);
                            }
                        }
                        return;
                    }
                    if let Some(sess) = &mut self.session {
                        if code == KeyCode::Tab && sess.menu.handle_key_tab() {
                            return;
                        }
                        if code == KeyCode::Backspace && sess.menu.handle_key_backspace() {
                            return;
                        }
                        if let Some(ref txt) = text {
                            let mut consumed = false;
                            for ch in txt.chars() {
                                if sess.menu.handle_key_char(ch) {
                                    consumed = true;
                                }
                            }
                            if consumed {
                                return;
                            }
                        }
                    }
                    let act = if let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) {
                        match code {
                            KeyCode::ArrowUp => {
                                sess.menu.step_row(-1);
                                None
                            }
                            KeyCode::ArrowDown => {
                                sess.menu.step_row(1);
                                None
                            }
                            KeyCode::ArrowLeft => {
                                sess.menu.step_value(-1);
                                sess.ensure_menu_preview(gpu);
                                None
                            }
                            KeyCode::ArrowRight => {
                                sess.menu.step_value(1);
                                sess.ensure_menu_preview(gpu);
                                None
                            }
                            KeyCode::Enter => sess.menu.handle_key_enter(),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    if let Some(action) = act {
                        self.execute_menu_action(action);
                    }
                    return;
                }

                if self.session.as_ref().is_some_and(|s| s.menu.race_pause_open) {
                    return;
                }

                let dom_code = winit_keycode_to_dom(code);
                let bound_action = dom_code.and_then(|dc| {
                    kr_ui::menu_ui::match_racing_key(
                        dc,
                        &self.saved_session.drift_key,
                        &self.saved_session.item_key,
                    )
                });
                if (bound_action.is_some()
                    || matches!(
                        code,
                        KeyCode::ArrowUp
                            | KeyCode::ArrowDown
                            | KeyCode::ArrowLeft
                            | KeyCode::ArrowRight
                            | KeyCode::KeyW
                            | KeyCode::KeyA
                            | KeyCode::KeyS
                            | KeyCode::KeyD
                    ))
                    && self.key_pending_since.is_none()
                {
                    self.key_pending_since = Some(Instant::now());
                }
                if let Some(action) = bound_action {
                    match action {
                        kr_ui::menu_ui::RacingKeyAction::Drift(bit) => {
                            self.input.set_drift_bit(bit, down);
                        }
                        kr_ui::menu_ui::RacingKeyAction::Item(bit) => {
                            self.input.set_item_bit(bit, down);
                        }
                    }
                    return;
                }
                match code {
                    KeyCode::ArrowUp => self.input.set_throttle_bit(1, down),
                    KeyCode::KeyW => self.input.set_throttle_bit(2, down),
                    KeyCode::ArrowDown => self.input.set_brake_bit(1, down),
                    KeyCode::KeyS => self.input.set_brake_bit(2, down),
                    KeyCode::ArrowLeft => self.input.set_left_bit(1, down),
                    KeyCode::KeyA => self.input.set_left_bit(2, down),
                    KeyCode::ArrowRight => self.input.set_right_bit(1, down),
                    KeyCode::KeyD => self.input.set_right_bit(2, down),
                    KeyCode::Tab | KeyCode::AltLeft | KeyCode::AltRight if down => {
                        if let Some(sess) = &mut self.session {
                            if !sess.menu.open && sess.world.config.mode.is_item_mode() {
                                let _ = sess.world.swap_player_item_slots();
                            }
                        }
                    }
                    KeyCode::KeyC if down => {
                        if let Some(sess) = &mut self.session {
                            if !sess.menu.open {
                                sess.toggle_minimap_mode();
                            }
                        }
                    }
                    KeyCode::KeyR => self.input.reset = down,
                    _ => {}
                }
            }
            WindowEvent::Ime(winit::event::Ime::Commit(txt)) => {
                if let Some(sess) = &mut self.session {
                    if sess.menu.open {
                        for ch in txt.chars() {
                            sess.menu.handle_key_char(ch);
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                // Under CVDisplayLink pacing, ignore spurious AppKit `drawRect` redraws that
                // arrive without a VSync token right after a freshly presented frame, so
                // `CAImageQueue` never accumulates an extra queued drawable (+16.7 ms latency).
                #[cfg(target_os = "macos")]
                if self.display_link.is_some()
                    && self.pending_vsync_ms.is_none()
                    && self.last_tick.elapsed() < Duration::from_millis(10)
                {
                    return;
                }
                if let (Some(win), Some(sess)) = (&self.window, &self.session) {
                    let wants_ime = sess.menu.is_text_input_focused();
                    if wants_ime != self.ime_allowed {
                        self.ime_allowed = wants_ime;
                        win.set_ime_allowed(wants_ime);
                    }
                }
                self.poll_online_events();
                self.maybe_refresh_leaderboard();
                self.maybe_submit_finished_run();
                if self.ws_client.as_ref().is_some_and(|w| w.disconnected) {
                    self.ws_client = None;
                    if let Some(ref mut sess) = self.session {
                        sess.menu.server_connected = false;
                        if sess.menu.open && sess.menu.room_snapshot.is_some() {
                            sess.menu.room_snapshot = None;
                            sess.menu.screen = MenuScreen::Lobby;
                        }
                    }
                }
                let use_display_clock = self.uses_hardware_vsync_pacing();
                let expected_span = self.refreshes_per_frame();
                // macOS display-link pacing: count vblanks first and skip the vblanks a cap does
                // not render on, without touching the swapchain (no extra queued drawable).
                #[allow(unused_mut)]
                let mut predecided: Option<(Option<u64>, u32)> = None;
                // Windows can open on (or be dragged to) another monitor without a `Moved` event
                // reaching us before the first frames; re-check which screen we are on twice a
                // second so the display link always follows the panel that actually shows us.
                #[cfg(target_os = "macos")]
                if let (Some(dl), Some(win)) = (self.display_link.as_mut(), self.window.as_ref()) {
                    if self.screen_check_frames == 0 {
                        self.screen_check_frames = 30;
                        if dl.sync_screen(win) {
                            eprintln!("[pacing] display link re-bound to display {}", dl.display_id());
                            self.display_clock.reanchor();
                            self.frame_divider.reset();
                            self.dwait.reset();
                        }
                    } else {
                        self.screen_check_frames -= 1;
                    }
                }
                #[cfg(target_os = "macos")]
                if let Some(ref dl) = self.display_link {
                    let token = self.pending_vsync_ms.take();
                    let ts_ms = token.unwrap_or_else(|| dl.now_ms());
                    self.trace_vsync_src = token.is_some() as u8;
                    self.trace_cb_lag_us = ((dl.now_ms() - ts_ms) * 1000.0) as i64;
                    let tick = self.display_clock.tick(ts_ms);
                    match self.frame_divider.frame_due_span(tick, expected_span) {
                        // `DrawableWait` may skip this vblank once to drain a stale queued frame.
                        Some((us, spanned)) => match self.dwait.frame_due(us, spanned) {
                            Some((us, spanned)) => predecided = Some((Some(us), spanned)),
                            None => return,
                        },
                        None => return,
                    }
                }
                if let (Some(gpu), Some(sess), Some(surface), Some(cfg), Some(depth_view)) = (
                    &self.gpu,
                    &mut self.session,
                    &self.surface,
                    &self.surface_cfg,
                    &self.depth_view,
                ) {
                    // Acquire swapchain drawable BEFORE reading input / stepping physics so the
                    // `Fifo` VSync wait completes *before* input sampling (cutting input-to-photon lag!).
                    let t_acq0 = Instant::now();
                    match surface.get_current_texture() {
                        wgpu::CurrentSurfaceTexture::Success(frame)
                        | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                            let acq_dt_us = t_acq0.elapsed().as_micros() as u64;
                            let tick_now = Instant::now();
                            let elapsed_us = (tick_now - self.last_tick).as_micros().min(100_000) as u64;
                            self.last_tick = tick_now;
                            let mut frame_refreshes = 1u32;
                            let paced_us = if let Some((us, refreshes)) = predecided {
                                frame_refreshes = refreshes;
                                us
                            } else if use_display_clock {
                                let ts_ms = (tick_now - self.clock_epoch).as_secs_f64() * 1000.0;
                                let tick = self.display_clock.tick(ts_ms);
                                frame_refreshes = tick.refreshes;
                                (tick.refreshes > 0).then_some(tick.elapsed_us)
                            } else {
                                Some(elapsed_us.clamp(500, 50_000))
                            };
                            // Input latency: key events that arrived before this frame sampled input.
                            let key_to_sample_us = self
                                .key_pending_since
                                .take()
                                .map(|t| tick_now.saturating_duration_since(t).as_micros() as u64);

                            let ws_reload = self
                                .ws_client
                                .as_mut()
                                .and_then(|ws| ws.poll_and_sync(Some(&mut sess.world)));
                            if let Some(ws) = self.ws_client.as_mut() {
                                sess.menu.server_connected = true;
                                if let Some(snap) = ws.pending_snap_for_ui.take() {
                                    let is_lobby = snap.phase == NetRoomPhase::Lobby;
                                    let is_racing_active =
                                        snap.phase == NetRoomPhase::Racing && snap.local_in_active_race();
                                    let is_waiting = snap.is_waiting_for_match();
                                    let was_racing =
                                        !sess.menu.open && !sess.is_award_podium_open();
                                    let race_had_started = sess.world.player_finished
                                        || matches!(
                                            sess.world.phase,
                                            RacePhase::Racing
                                                | RacePhase::FinishHold
                                                | RacePhase::Finished
                                        )
                                        || sess.world.elapsed_race_ms() > 0;
                                    let keep_podium = sess.is_award_podium_open();
                                    let was_in_room_menu =
                                        sess.menu.open && sess.menu.screen == MenuScreen::Room;
                                    sess.menu.apply_room_snapshot(snap);
                                    if is_waiting && sess.menu.open {
                                        sess.menu.race_loaded = false;
                                    }
                                    if is_racing_active && !sess.menu.open && sess.bgm_suppressed {
                                        sess.set_bgm_suppressed(false);
                                    }
                                    if is_lobby {
                                        if keep_podium {
                                            // Keep showing 3D Award Podium while room updates silently!
                                        } else if was_racing && race_had_started {
                                            sess.enter_award_podium(gpu, true);
                                        } else {
                                            sess.mixer.stop_engine();
                                            sess.mixer.stop_drift();
                                            sess.mixer.stop_booster();
                                            sess.menu.open = true;
                                            sess.menu.race_pause_open = false;
                                            sess.menu.screen = MenuScreen::Room;
                                            if !was_in_room_menu {
                                                sess.menu.modal = RoomModal::None;
                                            }
                                            sess.menu.race_loaded = false;
                                            sess.set_bgm_suppressed(false);
                                        }
                                    }
                                    if sess.menu.open {
                                        sess.ensure_menu_preview(gpu);
                                    }
                                }
                                if let Some(rooms) = ws.pending_rooms_for_ui.take() {
                                    sess.menu.apply_room_list(rooms);
                                }
                                for (slot, text) in ws.pending_chats_for_ui.drain(..) {
                                    sess.menu.push_chat_bubble(slot, text);
                                }
                                if let Some(err) = ws.pending_error_for_ui.take() {
                                    sess.menu.apply_room_error(err);
                                }
                                if let Some(_reason) = ws.kicked_reason.take() {
                                    ws.snapshot = None;
                                    sess.menu.room_snapshot = None;
                                    sess.menu.open = true;
                                    sess.menu.screen = MenuScreen::Lobby;
                                    sess.menu.modal = RoomModal::None;
                                    ws.send_cmd(&RoomCmd::ListRooms);
                                }
                            }
                            if let Some(new_cfg) = ws_reload {
                                // Silence lobby/track BGM while loading into a multiplayer race;
                                // race music resumes once the room transitions to `Racing`.
                                sess.set_bgm_suppressed(true);
                                if let Err(err) = sess.reload_race(gpu, new_cfg, CLASSIC_ASPECT) {
                                    eprintln!("[ws] reload_race error: {err}");
                                    sess.menu.status_error = Some(err);
                                    sess.set_bgm_suppressed(false);
                                } else {
                                    self.race_seq = self.race_seq.wrapping_add(1);
                                    self.input = InputState::default();
                                    sess.menu.open = false;
                                    sess.menu.race_loaded = true;
                                    sess.world.hold_for_network_sync();
                                    if let Some(ref mut ws) = self.ws_client {
                                        let already_racing = ws
                                            .snapshot
                                            .as_ref()
                                            .is_some_and(|s| s.phase == NetRoomPhase::Racing);
                                        if already_racing {
                                            sess.set_bgm_suppressed(false);
                                        }
                                        ws.report_loaded();
                                    }
                                    self.display_clock.reanchor();
                                    self.substep_accum.reset();
                                    self.last_tick = Instant::now();
                                }
                            }
                            let t_step0 = Instant::now();
                            let mut stepped_sim_ms = 0u32;
                            if let Some(step_us) = paced_us {
                                let paced = self.substep_accum.advance(step_us);
                                stepped_sim_ms = paced.sim_dt_ms;
                                let drive = if self.auto_drive {
                                    let bi = bot_input_for_world(&sess.world, self.collide_peer);
                                    InputState {
                                        throttle: bi.throttle > 0.5,
                                        brake: bi.brake > 0.5,
                                        left: bi.steer < -0.15,
                                        right: bi.steer > 0.15,
                                        last_steer_dir: if bi.steer < -0.15 {
                                            -1
                                        } else if bi.steer > 0.15 {
                                            1
                                        } else {
                                            0
                                        },
                                        ..Default::default()
                                    }
                                } else {
                                    let snap = self.input;
                                    if paced.sim_dt_ms > 0 {
                                        self.input.clear_events();
                                    }
                                    snap
                                };
                                sess.step_frame_paced(
                                    paced.sim_dt_ms,
                                    paced.render_dt_s,
                                    paced.interp_alpha,
                                    drive,
                                    gpu,
                                );
                            }
                            if sess.is_award_podium_open() {
                                if sess.podium_auto_return_ready() {
                                    self.input = InputState::default();
                                    sess.exit_award_podium_to_room(gpu);
                                }
                            } else if sess.world.phase == RacePhase::Finished && !sess.menu.open {
                                let is_mp = self
                                    .ws_client
                                    .as_ref()
                                    .is_some_and(|ws| ws.snapshot.is_some());
                                let waiting_on_server = self.ws_client.as_ref().is_some_and(|ws| {
                                    ws.snapshot
                                        .as_ref()
                                        .is_some_and(|s| {
                                            s.phase == NetRoomPhase::Racing
                                                && s.local_in_active_race()
                                        })
                                });
                                let timed_out_waiting = sess.finish_cam_elapsed_ms >= 13_500.0;
                                let retire_hold_done = sess.world.player_finished
                                    || sess.finish_cam_elapsed_ms >= 2_400.0;
                                if (!waiting_on_server && retire_hold_done) || timed_out_waiting {
                                    if timed_out_waiting {
                                        if let Some(ws) = self.ws_client.as_mut() {
                                            ws.launched_race_id = 0;
                                            ws.send_cmd(&RoomCmd::ReturnToLobby);
                                        }
                                    }
                                    self.input = InputState::default();
                                    sess.enter_award_podium(gpu, is_mp);
                                }
                            }
                            let step_dt_us = t_step0.elapsed().as_micros() as u64;
                            if let Some(ws) = self.ws_client.as_mut() {
                                let force_tx = sess.world.bumped_last_step;
                                ws.maybe_send_state(&mut sess.world, force_tx);
                            }

                            let t_ren0 = Instant::now();
                            let view = frame
                                .texture
                                .create_view(&wgpu::TextureViewDescriptor::default());
                            sess.render_to_view(gpu, &view, depth_view, cfg.width, cfg.height);
                            let ren_dt_us = t_ren0.elapsed().as_micros() as u64;
                            let t_pres0 = Instant::now();
                            gpu.queue.present(frame);
                            let pres_dt_us = t_pres0.elapsed().as_micros() as u64;
                            // Reap completed Metal staging & command buffers every frame so
                            // macOS AMD `IOAccelResource` allocations never accumulate or deadlock.
                            let t_poll0 = Instant::now();
                            let _ = gpu.device.poll(wgpu::PollType::Poll);
                            let poll_dt_us = t_poll0.elapsed().as_micros() as u64;

                            // Player yaw rate for the sharp-turn pacing statistics.
                            let fwd = sess.world.player.forward;
                            let yaw_dps = match self.prev_player_fwd {
                                Some(prev) if elapsed_us > 0 => {
                                    // KartRider world is Z-up: heading lives in the XY plane.
                                    let a0 = prev.y.atan2(prev.x);
                                    let a1 = fwd.y.atan2(fwd.x);
                                    let mut d = a1 - a0;
                                    if d > std::f32::consts::PI {
                                        d -= std::f32::consts::TAU;
                                    } else if d < -std::f32::consts::PI {
                                        d += std::f32::consts::TAU;
                                    }
                                    d.abs().to_degrees() / (elapsed_us as f32 * 1e-6)
                                }
                                _ => 0.0,
                            };
                            self.prev_player_fwd = Some(fwd);
                            let present_done = Instant::now();
                            #[cfg(target_os = "macos")]
                            if predecided.is_some() && self.trace_vsync_src == 1 {
                                let period_us = self.display_clock.period_ms().unwrap_or(16.667) * 1000.0;
                                let ev = self.dwait.observe(acq_dt_us, period_us);
                                if ev != DrawableWaitEvent::None && self.dwait_log_lines < 8 {
                                    self.dwait_log_lines += 1;
                                    eprintln!(
                                        "[pacing] drawable wait: {:?} (acquire {:.1} ms)",
                                        ev,
                                        acq_dt_us as f64 / 1000.0
                                    );
                                }
                            }
                            #[cfg(target_os = "macos")]
                            if predecided.is_some() && self.gfx_fps_mode == "auto" {
                                let hz = self.display_clock.period_ms().map(|p| 1000.0 / p).unwrap_or(60.0);
                                let now_ms = present_done.saturating_duration_since(self.clock_epoch).as_secs_f64() * 1000.0;
                                if let Some(div) =
                                    self.pacing_gov.observe(frame_refreshes, expected_span, hz, now_ms)
                                {
                                    self.frame_divider.reset();
                                    eprintln!(
                                        "[pacing] auto: {} ({:.0} Hz display, {} missed vblanks/{} frames)",
                                        if div > 1 {
                                            "GPU over the per-refresh budget -> holding a steady half-rate"
                                        } else {
                                            "re-probing full display rate"
                                        },
                                        hz,
                                        RefreshGovernor::LATE_LIMIT,
                                        RefreshGovernor::WINDOW
                                    );
                                }
                            }
                            if let Some(ref mut tr) = self.pacing_trace {
                                tr.push(
                                    elapsed_us,
                                    frame_refreshes,
                                    expected_span,
                                    stepped_sim_ms,
                                    acq_dt_us,
                                    step_dt_us,
                                    ren_dt_us,
                                    pres_dt_us,
                                    sess.world.player.speed_kmh,
                                    yaw_dps,
                                    key_to_sample_us,
                                    self.trace_vsync_src,
                                    self.trace_cb_lag_us,
                                    self.dwait.drains(),
                                );
                            }
                            if let Some(ref mut b) = self.bench {
                                if !b.warmed_up {
                                    b.warmed_up = true;
                                    b.start = tick_now;
                                } else {
                                    b.expected_span = expected_span;
                                    b.gov_switches = self.pacing_gov.switches();
                                    b.queue_drains = self.dwait.drains();
                                    b.period_ms = self.display_clock.period_ms().unwrap_or(0.0);
                                    if use_display_clock {
                                        b.refresh_spans.push(frame_refreshes);
                                    }
                                    if yaw_dps > TURN_YAW_DPS {
                                        b.turn_deltas_us.push(elapsed_us);
                                        if use_display_clock {
                                            b.turn_spans.push(frame_refreshes);
                                        }
                                    }
                                    if let Some(k) = key_to_sample_us {
                                        b.key_to_sample_us.push(k);
                                        b.key_to_present_us.push(
                                            k + present_done.saturating_duration_since(tick_now).as_micros() as u64,
                                        );
                                    }
                                    if stepped_sim_ms == 0 {
                                        b.zero_dt_frames += 1;
                                    }
                                    b.frame_deltas_us.push(elapsed_us);
                                    b.step_us.push(step_dt_us);
                                    b.acquire_us.push(acq_dt_us);
                                    b.render_us.push(ren_dt_us);
                                    b.present_us.push(pres_dt_us);
                                    b.poll_us.push(poll_dt_us);
                                    if b.frame_deltas_us.len() >= b.target_frames as usize {
                                        b.report_and_print("window-metal");
                                        #[cfg(target_os = "macos")]
                                        if let (Some(dl), Some(win)) = (self.display_link.as_ref(), self.window.as_ref()) {
                                            println!(
                                                "  display : link_display={} window_display={:?}",
                                                dl.display_id(),
                                                macos_display_link::MacDisplayLink::window_display(win)
                                            );
                                        }
                                        #[cfg(target_os = "macos")]
                                        {
                                            self.display_link = None;
                                        }
                                        event_loop.exit();
                                    }
                                }
                            }

                            let work_ms = (step_dt_us + ren_dt_us + pres_dt_us) as f32 * 0.001;
                            let ema_alpha = (elapsed_us as f32 * 1e-6 * 6.0).clamp(0.01, 0.25);
                            self.ema_work_ms += (work_ms - self.ema_work_ms) * ema_alpha;
                            sess.live_frame_ms = self.ema_work_ms;
                            self.fps_window_frames += 1;
                            let win_s = self.fps_window_start.elapsed().as_secs_f32();
                            if win_s >= 0.35 {
                                sess.live_fps = self.fps_window_frames as f32 / win_s;
                                self.fps_window_frames = 0;
                                self.fps_window_start = Instant::now();
                            }
                        }
                        wgpu::CurrentSurfaceTexture::Lost
                        | wgpu::CurrentSurfaceTexture::Outdated => {
                            surface.configure(&gpu.device, cfg);
                            gpu.ensure_blur_target(cfg.width, cfg.height);
                        }
                        wgpu::CurrentSurfaceTexture::Timeout
                        | wgpu::CurrentSurfaceTexture::Occluded => {
                            let _ = gpu.device.poll(wgpu::PollType::Poll);
                            #[cfg(target_os = "macos")]
                            let dl_active = self.display_link.is_some();
                            #[cfg(not(target_os = "macos"))]
                            let dl_active = false;
                            if !dl_active {
                                std::thread::sleep(Duration::from_millis(8));
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(w) = &self.window else {
            return;
        };
        let is_hardware_vsync = matches!(
            self.active_present_mode,
            wgpu::PresentMode::Fifo | wgpu::PresentMode::AutoVsync
        );
        // Under hardware VSync (unless user asked for a sub-refresh software cap like `cap60` on
        // 120 Hz or `cap30`), let Metal/WindowServer pace frames via `ControlFlow::Wait` +
        // `request_redraw()`. Never double-wait with a `WaitUntil` software sleep on top of `Fifo`!
        if self.target_fps == 0 || self.uses_hardware_vsync_pacing() {
            if is_hardware_vsync {
                event_loop.set_control_flow(ControlFlow::Wait);
                #[cfg(target_os = "macos")]
                if self.display_link.is_some() {
                    // CVDisplayLink wakes the run loop cleanly on each hardware VBlank; leave
                    // the main thread idle between frames so keyboard/mouse input arrives immediately.
                    return;
                }
            } else {
                event_loop.set_control_flow(ControlFlow::Poll);
            }
            w.request_redraw();
            return;
        }
        let frame_dur = Duration::from_nanos(1_000_000_000 / self.target_fps.max(1) as u64);
        let now = Instant::now();
        // Wake 400us early via OS timer (`WaitUntil`) then polish with a short spin for exact
        // custom-cap cadence without saturating the OS run loop.
        if now + Duration::from_micros(450) >= self.next_frame_at {
            while Instant::now() < self.next_frame_at {
                std::hint::spin_loop();
            }
            let after = Instant::now();
            self.next_frame_at += frame_dur;
            if self.next_frame_at < after {
                self.next_frame_at = after + frame_dur;
            }
            w.request_redraw();
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                self.next_frame_at - Duration::from_micros(350),
            ));
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                self.next_frame_at - Duration::from_micros(350),
            ));
        }
    }
}

fn main() {
    let cli = parse_args();
    if cli.help {
        print_help();
        return;
    }
    // When launched directly from a macOS `.app/Contents/MacOS/` bundle (without `--web`),
    // Finder sets CWD to `/` (read-only). Switch to a writable Application Support directory
    // while `default_data_dir()` discovers `Contents/Resources/assets/packs` from `current_exe()`.
    #[cfg(target_os = "macos")]
    if !cli.web {
        if let Ok(exe) = std::env::current_exe() {
            let in_app_bundle = exe
                .parent()
                .and_then(|p| p.file_name())
                .is_some_and(|n| n == "MacOS")
                && exe
                    .parent()
                    .and_then(|p| p.parent())
                    .and_then(|p| p.file_name())
                    .is_some_and(|n| n == "Contents");
            if in_app_bundle {
                if let Ok(home) = std::env::var("HOME") {
                    let app_support = PathBuf::from(home)
                        .join("Library")
                        .join("Application Support")
                        .join("KartRider");
                    let _ = std::fs::create_dir_all(&app_support);
                    let _ = std::env::set_current_dir(&app_support);
                }
            }
        }
    }
    let data_dir = cli.data_dir.clone().unwrap_or_else(default_data_dir);
    if cli.web {
        let cfg = kr_ui::web_server::WebServerConfig {
            host: cli.web_host,
            port: cli.web_port,
            web_dir: cli.web_dir,
            data_dir,
            db_path: cli.db_path,
            unlock_all: cli.unlock_all,
            extra_ports: cli.extra_ports,
        };
        if let Err(err) = kr_ui::web_server::serve_forever(cfg) {
            eprintln!("kartrider --web failed: {err}");
            std::process::exit(1);
        }
        return;
    }
    let vfs = Arc::new(Vfs::open_data_dir(&data_dir).expect("mount KartRider data"));
    let kart_catalog = KartCatalog::load(&vfs);

    // Load explicit `--kart-config <path>` or auto-discover `./kart_config.json` if present.
    let kart_config_table = if let Some(ref cfg_path) = cli.kart_config {
        KartConfigTable::load_file(cfg_path).unwrap_or_else(|e| {
            eprintln!("error loading --kart-config: {e}");
            std::process::exit(1);
        })
    } else if Path::new("kart_config.json").exists() {
        KartConfigTable::load_file(Path::new("kart_config.json")).unwrap_or_else(|e| {
            eprintln!("warning: ignoring invalid kart_config.json: {e}");
            KartConfigTable::default()
        })
    } else {
        KartConfigTable::default()
    };

    if cli.list_karts {
        println!(
            "{:>4}  {:<22} {:>5} {:>5} {:>8} {:>8} {:>8} {:>8} {:>7}",
            "ID", "FOLDER", "GRADE", "TRANS", "FWD_ACC", "DRAG", "ESCAPE", "GAUGE", "N2O_FAC"
        );
        for e in kart_catalog.playable() {
            if let Some(mut spec) = KartPhysSpec::from_kart_id(e.kart_id, cli.speed_type) {
                kart_config_table.apply_for(&mut spec, &e.folder);
                println!(
                    "{:>4}  {:<22} {:>5} {:>5} {:>8.1} {:>8.4} {:>8.1} {:>8.1} {:>7.4}",
                    e.kart_id,
                    e.folder,
                    e.grade,
                    if spec.use_transform_booster { "yes" } else { "no" },
                    spec.forward_accel,
                    spec.drag_factor,
                    spec.drift_escape_force,
                    spec.drift_max_gauge,
                    spec.trans_accel_factor,
                );
            }
        }
        println!("Total playable karts: {}", kart_catalog.playable().len());
        return;
    }

    let resolved = kart_catalog.find(&cli.kart_query);
    let (kart_id, kart_folder) = match resolved {
        Some(entry) => (entry.kart_id, entry.folder.clone()),
        None => {
            let fallback_id = cli.kart_query.parse::<i16>().unwrap_or(0).clamp(0, 1000);
            let fallback_folder = kart_catalog
                .by_id(fallback_id)
                .map(|e| e.folder.clone())
                .unwrap_or_else(|| "practice0".to_string());
            eprintln!(
                "warning: kart '{}' not found in itemTable.xml; using {} (#{})",
                cli.kart_query, fallback_folder, fallback_id
            );
            (fallback_id, fallback_folder)
        }
    };

    if let Some(ref dump_path) = cli.dump_kart_config {
        let mut spec = KartPhysSpec::from_kart_id(kart_id, cli.speed_type)
            .or_else(|| KartPhysSpec::rider_school(cli.speed_type))
            .expect("valid KartPhysSpec");
        kart_config_table.apply_for(&mut spec, &kart_folder);
        let json = spec.to_pretty_json(&kart_folder);
        std::fs::write(dump_path, json).expect("write --dump-kart-config");
        println!(
            "dumped {} (id #{}, speed_type {}) physics config -> {}",
            kart_folder,
            kart_id,
            cli.speed_type,
            dump_path.display()
        );
        return;
    }

    let cfg = RaceConfig {
        track_id: cli.track,
        mode: cli.mode,
        speed_type: cli.speed_type,
        kart_id,
        kart_folder: Some(kart_folder),
        kart_override: None,
        ai_count: cli.ai,
        ai_difficulty_pt: 75,
        laps_override: None,
        skip_countdown: cli.headless_out.is_some(),
        ..Default::default()
    };

    if let Some(out) = cli.headless_out {
        let gpu = KrGpu::new_headless();
        let mut session = KartRiderSession::boot_with_kart_configs(
            &gpu,
            vfs,
            data_dir.parent(),
            cfg,
            kart_config_table,
            CLASSIC_ASPECT,
            false,
        )
        .expect("boot headless KartRider");
        let drive = InputState {
            throttle: true,
            ..Default::default()
        };
        for _ in 0..80 {
            session.step_frame(20, drive, &gpu);
        }
        session.capture_png(&gpu, RENDER_WIDTH, RENDER_HEIGHT, &out);
        println!("captured {}x{} (4:3) frame -> {}", RENDER_WIDTH, RENDER_HEIGHT, out.display());
        return;
    }

    if let Some(n_frames) = cli.headless_bench {
        let mut cfg_b = cfg;
        cfg_b.skip_countdown = true;
        let gpu = KrGpu::new_headless();
        let mut session = KartRiderSession::boot_with_kart_configs(
            &gpu,
            vfs,
            data_dir.parent(),
            cfg_b,
            kart_config_table,
            CLASSIC_ASPECT,
            false,
        )
        .expect("boot headless bench");
        let w = 1440u32;
        let h = 1080u32;
        let color_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bench-color"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: gpu.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = gpu
            .create_depth_texture(w, h)
            .create_view(&wgpu::TextureViewDescriptor::default());
        let drive = InputState {
            throttle: true,
            ..Default::default()
        };
        let mut bench = BenchRecorder::new(n_frames);
        let mut world_us = Vec::with_capacity(n_frames as usize);
        let mut sync_us = Vec::with_capacity(n_frames as usize);
        bench.start = Instant::now();
        let mut last = Instant::now();
        for _ in 0..n_frames {
            let f0 = Instant::now();
            let delta = (f0 - last).as_micros() as u64;
            last = f0;
            let tw0 = Instant::now();
            session.world.step(4, drive.to_kart_input(), false, false);
            world_us.push(tw0.elapsed().as_micros() as u64);
            let ts0 = Instant::now();
            session.sync_transforms_and_camera(&gpu.queue, 0.004);
            sync_us.push(ts0.elapsed().as_micros() as u64);
            let step_total = tw0.elapsed().as_micros() as u64;
            let tr0 = Instant::now();
            session.render_to_view(&gpu, &color_view, &depth_view, w, h);
            let ren = tr0.elapsed().as_micros() as u64;
            let tp0 = Instant::now();
            let _ = gpu.device.poll(wgpu::PollType::Poll);
            let pol = tp0.elapsed().as_micros() as u64;
            bench.frame_deltas_us.push(delta);
            bench.step_us.push(step_total);
            bench.acquire_us.push(0);
            bench.render_us.push(ren);
            bench.present_us.push(0);
            bench.poll_us.push(pol);
        }
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        bench.report_and_print("headless-1080p");
        let avg_w = world_us.iter().sum::<u64>() as f64 / world_us.len() as f64;
        let avg_s = sync_us.iter().sum::<u64>() as f64 / sync_us.len() as f64;
        println!("  breakdown: world.step avg={avg_w:.0}us  sync_transforms avg={avg_s:.0}us");
        return;
    }

    if let Some(secs) = cli.headless_secs {
        let Some(ref ws_url) = cli.ws_url else {
            eprintln!("--headless-secs requires --ws <WS_URL>");
            std::process::exit(2);
        };
        let settings = RoomSettings {
            track_id: cfg.track_id.clone(),
            mode: mode_to_str(cfg.mode).to_string(),
            speed_type: cfg.speed_type,
            ai_count: cfg.ai_count,
        };
        if let Err(err) = run_headless_ws_session(
            &vfs,
            ws_url,
            cli.room_code,
            cli.player_name,
            kart_id,
            cfg.kart_folder.clone().unwrap_or_else(|| "practice0".to_string()),
            settings,
            cli.auto_start,
            cli.wait_peers,
            cli.collide_peer,
            secs,
        ) {
            eprintln!("headless ws session failed: {err}");
            std::process::exit(1);
        }
        return;
    }

    let ws_client = cli.ws_url.as_ref().map(|ws_url| {
        let settings = RoomSettings {
            track_id: cfg.track_id.clone(),
            mode: mode_to_str(cfg.mode).to_string(),
            speed_type: cfg.speed_type,
            ai_count: cfg.ai_count,
        };
        NativeWsClient::connect(
            ws_url,
            cli.room_code.clone(),
            cli.player_name.clone(),
            kart_id,
            cfg.kart_folder.clone().unwrap_or_else(|| "practice0".to_string()),
            Some(settings),
            cli.auto_start,
            cli.wait_peers,
        )
        .unwrap_or_else(|e| {
            eprintln!("failed to connect --ws: {e}");
            std::process::exit(1);
        })
    });

    let event_loop = EventLoop::<AppEvent>::with_user_event()
        .build()
        .expect("event loop");
    let event_proxy = event_loop.create_proxy();
    event_loop.set_control_flow(if cli.present == PresentPref::Immediate && cli.target_fps == 0 {
        ControlFlow::Poll
    } else {
        ControlFlow::Wait
    });
    let start_in_room_ui = cli.bench_frames.is_none()
        && !cli.auto_start
        && !cli.auto_drive
        && cli.headless_out.is_none();
    let online = if start_in_room_ui && !cli.offline && ws_client.is_none() {
        Some(NativeOnlineClient::new(&cli.server_url))
    } else {
        None
    };
    let saved_session = load_saved_session();
    let (eff_present, eff_target_fps, eff_fps_mode) = if cli.fps_explicit || cli.present_explicit {
        let mode = if cli.present == PresentPref::Immediate && cli.target_fps == 0 {
            "unlocked"
        } else if cli.target_fps == 120 {
            "cap120"
        } else if cli.target_fps == 60 {
            "cap60"
        } else if cli.target_fps == 30 {
            "cap30"
        } else {
            "vsync"
        };
        (cli.present, cli.target_fps, mode.to_string())
    } else {
        match saved_session.gfx_fps.trim().to_ascii_lowercase().as_str() {
            "unlocked" | "uncapped" | "max" => (PresentPref::Immediate, 0u32, "unlocked".to_string()),
            "cap120" | "120" | "120hz" => (PresentPref::Vsync, 120u32, "cap120".to_string()),
            "cap60" | "60" | "60hz" => (PresentPref::Vsync, 60u32, "cap60".to_string()),
            "cap30" | "30" | "30hz" => (PresentPref::Vsync, 30u32, "cap30".to_string()),
            "vsync" => (PresentPref::Vsync, 0u32, "vsync".to_string()),
            _ => (PresentPref::Vsync, 0u32, "auto".to_string()),
        }
    };
    let eff_msaa = cli.msaa.or_else(|| match saved_session.gfx_msaa {
        1 => Some(1),
        2.. => Some(4),
        0 => None,
    });
    let eff_aniso: u16 = match saved_session.gfx_aniso {
        1 => 1,
        2..=4 => 4,
        5.. => 8,
        0 => 0,
    };
    let eff_scale = match saved_session.gfx_scale.trim().to_ascii_lowercase().as_str() {
        "fast" | "720p" | "perf" => "fast",
        "crisp" | "1440p" | "high" => "crisp",
        "native" | "4k" | "retina" | "ultra" => "native",
        _ => "balanced",
    }
    .to_string();
    event_loop.set_control_flow(if eff_present == PresentPref::Immediate && eff_target_fps == 0 {
        ControlFlow::Poll
    } else {
        ControlFlow::Wait
    });
    let now = Instant::now();
    let mut app = App {
        data_dir,
        vfs,
        initial_cfg: cfg,
        kart_config_table,
        target_fps: eff_target_fps,
        present_pref: eff_present,
        msaa_pref: eff_msaa,
        aniso_pref: eff_aniso,
        gfx_scale: eff_scale,
        gfx_fps_mode: eff_fps_mode,
        backend_label: "GPU",
        is_legacy_mac_gpu: false,
        supported_present_modes: Vec::new(),
        active_present_mode: wgpu::PresentMode::AutoVsync,
        ws_client,
        online,
        saved_session,
        ws_connecting: false,
        race_seq: 1,
        submitted_finish_seq: 0,
        last_lb_key: None,
        auto_drive: cli.auto_drive,
        collide_peer: cli.collide_peer,
        bench: cli.bench_frames.map(BenchRecorder::new),
        window: None,
        surface: None,
        surface_cfg: None,
        depth_view: None,
        gpu: None,
        session: None,
        input: InputState::default(),
        last_tick: now,
        next_frame_at: now,
        clock_epoch: now,
        display_clock: DisplayClock::new(),
        substep_accum: SubstepAccumulator::new(),
        last_monitor_mhz: None,
        event_proxy,
        #[cfg(target_os = "macos")]
        display_link: None,
        #[cfg(target_os = "macos")]
        pending_vsync_ms: None,
        frame_divider: FrameDivider::new(),
        pacing_gov: RefreshGovernor::new(),
        screen_check_frames: 0,
        dwait_log_lines: 0,
        dwait: DrawableWait::new(),
        trace_vsync_src: 0,
        trace_cb_lag_us: 0,
        key_pending_since: None,
        prev_player_fwd: None,
        pacing_trace: PacingTrace::from_env(),
        fps_window_start: now,
        fps_window_frames: 0,
        ema_work_ms: 2.0,
        shot_idx: 0,
        last_snapped_size: None,
        cursor_pos: (0.0, 0.0),
        left_mouse_down: false,
        start_in_room_ui,
        ime_allowed: false,
    };
    event_loop.run_app(&mut app).expect("run app");
}

#[cfg(test)]
mod tests {
    use super::{cap_native_render_dimensions, resolve_native_msaa_samples};

    #[test]
    fn native_msaa_auto_cuts_only_intel_amd_macs_and_respects_override() {
        // Apple Silicon Retina: TBDR resolves 4x MSAA on-chip, so keep 4x
        assert_eq!(resolve_native_msaa_samples(None, true, 2.0, 0x106b, "Apple M3 Pro"), 4);
        // Intel/AMD macOS GPUs: auto -> 1x to prevent DPM VBlank spikes
        assert_eq!(resolve_native_msaa_samples(None, true, 1.0, 0x1002, "AMD Radeon Pro 5500M"), 1);
        assert_eq!(resolve_native_msaa_samples(None, true, 2.0, 0x8086, "Intel UHD Graphics 630"), 1);
        // Non-macOS (Windows/Linux): auto -> 4x
        assert_eq!(resolve_native_msaa_samples(None, false, 2.0, 0x1002, "AMD Radeon RX 7800 XT"), 4);
        // Explicit overrides always win
        assert_eq!(resolve_native_msaa_samples(Some(4), true, 2.0, 0x1002, "AMD Radeon Pro 5500M"), 4);
        assert_eq!(resolve_native_msaa_samples(Some(1), false, 1.0, 0x10de, "NVIDIA RTX 4080"), 1);
    }

    #[test]
    fn native_render_scale_caps_cleanly() {
        assert_eq!(cap_native_render_dimensions("fast", 2560, 1920, false), (1200, 900));
        assert_eq!(cap_native_render_dimensions("balanced", 3200, 2400, false), (2400, 1800));
        if cfg!(target_os = "macos") {
            assert_eq!(cap_native_render_dimensions("balanced", 3200, 2400, true), (1600, 1200));
        }
        assert_eq!(cap_native_render_dimensions("crisp", 3840, 2880, true), (2880, 2160));
        assert_eq!(cap_native_render_dimensions("native", 3840, 2880, true), (3840, 2880));
    }
}

fn winit_keycode_to_dom(code: KeyCode) -> Option<&'static str> {
    match code {
        KeyCode::ShiftLeft => Some("ShiftLeft"),
        KeyCode::ShiftRight => Some("ShiftRight"),
        KeyCode::ControlLeft => Some("ControlLeft"),
        KeyCode::ControlRight => Some("ControlRight"),
        KeyCode::SuperLeft => Some("MetaLeft"),
        KeyCode::SuperRight => Some("MetaRight"),
        KeyCode::AltLeft => Some("AltLeft"),
        KeyCode::AltRight => Some("AltRight"),
        KeyCode::Space => Some("Space"),
        KeyCode::Tab => Some("Tab"),
        KeyCode::CapsLock => Some("CapsLock"),
        KeyCode::Backquote => Some("Backquote"),
        KeyCode::Minus => Some("Minus"),
        KeyCode::Equal => Some("Equal"),
        KeyCode::BracketLeft => Some("BracketLeft"),
        KeyCode::BracketRight => Some("BracketRight"),
        KeyCode::Backslash => Some("Backslash"),
        KeyCode::Semicolon => Some("Semicolon"),
        KeyCode::Quote => Some("Quote"),
        KeyCode::Comma => Some("Comma"),
        KeyCode::Period => Some("Period"),
        KeyCode::Slash => Some("Slash"),
        KeyCode::Enter | KeyCode::NumpadEnter => Some("Enter"),
        KeyCode::Escape => Some("Escape"),
        KeyCode::KeyA => Some("KeyA"),
        KeyCode::KeyB => Some("KeyB"),
        KeyCode::KeyC => Some("KeyC"),
        KeyCode::KeyD => Some("KeyD"),
        KeyCode::KeyE => Some("KeyE"),
        KeyCode::KeyF => Some("KeyF"),
        KeyCode::KeyG => Some("KeyG"),
        KeyCode::KeyH => Some("KeyH"),
        KeyCode::KeyI => Some("KeyI"),
        KeyCode::KeyJ => Some("KeyJ"),
        KeyCode::KeyK => Some("KeyK"),
        KeyCode::KeyL => Some("KeyL"),
        KeyCode::KeyM => Some("KeyM"),
        KeyCode::KeyN => Some("KeyN"),
        KeyCode::KeyO => Some("KeyO"),
        KeyCode::KeyP => Some("KeyP"),
        KeyCode::KeyQ => Some("KeyQ"),
        KeyCode::KeyR => Some("KeyR"),
        KeyCode::KeyS => Some("KeyS"),
        KeyCode::KeyT => Some("KeyT"),
        KeyCode::KeyU => Some("KeyU"),
        KeyCode::KeyV => Some("KeyV"),
        KeyCode::KeyW => Some("KeyW"),
        KeyCode::KeyX => Some("KeyX"),
        KeyCode::KeyY => Some("KeyY"),
        KeyCode::KeyZ => Some("KeyZ"),
        KeyCode::Digit0 => Some("Digit0"),
        KeyCode::Digit1 => Some("Digit1"),
        KeyCode::Digit2 => Some("Digit2"),
        KeyCode::Digit3 => Some("Digit3"),
        KeyCode::Digit4 => Some("Digit4"),
        KeyCode::Digit5 => Some("Digit5"),
        KeyCode::Digit6 => Some("Digit6"),
        KeyCode::Digit7 => Some("Digit7"),
        KeyCode::Digit8 => Some("Digit8"),
        KeyCode::Digit9 => Some("Digit9"),
        _ => None,
    }
}
