//! WebAssembly + WebGPU / WebGL2 browser entry point for KartRider.
//! Keeps native macOS Metal desktop builds untouched via `#[cfg(target_arch = "wasm32")]`.

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn is_amd_gpu_adapter(
    vendor_id: u32,
    adapter_name: &str,
    adapter_driver: &str,
    adapter_driver_info: &str,
    extra_gpu_info: Option<&str>,
) -> bool {
    let is_amd_str = |s: &str| {
        let lower = s.to_ascii_lowercase();
        lower.contains("amd")
            || lower.contains("radeon")
            || lower.contains("ati technologies")
            || lower.contains("gcn-")
            || lower.contains("rdna")
    };
    vendor_id == 0x1002
        || is_amd_str(adapter_name)
        || is_amd_str(adapter_driver)
        || is_amd_str(adapter_driver_info)
        || extra_gpu_info.is_some_and(is_amd_str)
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn is_intel_gpu_adapter(
    vendor_id: u32,
    adapter_name: &str,
    adapter_driver: &str,
    adapter_driver_info: &str,
    extra_gpu_info: Option<&str>,
) -> bool {
    let is_intel_str = |s: &str| {
        let lower = s.to_ascii_lowercase();
        lower.contains("intel")
            || lower.contains("uhd graphics")
            || lower.contains("iris")
    };
    vendor_id == 0x8086
        || is_intel_str(adapter_name)
        || is_intel_str(adapter_driver)
        || is_intel_str(adapter_driver_info)
        || extra_gpu_info.is_some_and(is_intel_str)
}

/// Resolves the effective MSAA sample count for the web client.
///
/// `requested` encoding passed from JS via `kr_web_set_msaa`:
/// - `0`: automatic — drops to `1x` MSAA ONLY on Intel/AMD macOS GPUs (where our Intel i9 +
///   AMD Radeon Pro 5500M Metal traces measured `ApplyBackpressure` stalls up to 10.9 ms with
///   4x MSAA and `gpuDone` up to 31.9 ms under dual HiDPI displays). Apple Silicon Macs (whose
///   TBDR GPUs resolve 4x MSAA in on-chip tile SRAM with `StoreOp::Discard` at 3–6 ms `gpuDone`)
///   and Windows/Linux GPUs keep crisp `4x` MSAA.
/// - `1`: explicit `1x` MSAA (`?aa=1`, `?aa=0`, `?aa=off`)
/// - `>= 2` (typically `4`): explicit `4x` MSAA (`?aa=4`, `?aa=4x`, `?aa=on`)
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn resolve_web_msaa_samples(
    requested: u32,
    is_macos: bool,
    is_amd: bool,
    is_intel: bool,
) -> u32 {
    if requested == 1 {
        return 1;
    }
    if requested >= 2 {
        return 4;
    }
    if is_macos && (is_amd || is_intel) {
        1
    } else {
        4
    }
}

/// Resolves the default `balanced` render-resolution cap `(max_w, max_h)`.
///
/// Intel/AMD macOS GPUs driving dual/external 4K HiDPI displays (measured on Intel MacBook Pro
/// 16" + AMD Radeon Pro 5500M: `gpuDone` p50 `8.61 ms -> 4.63 ms`, `ApplyBackpressure > 5 ms`
/// `7 -> 0` at `1600x1200`) and WebGL2 cap at `1600x1200` (exact 2x KartRider native `800x600`).
/// Apple Silicon Macs (3–6 ms `gpuDone` at full resolution) and Windows/Linux WebGPU stay at
/// `2400x1800`. Explicit `?scale=fast|crisp|native|4k` always overrides this cap.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn resolve_web_balanced_cap(
    is_webgl2: bool,
    is_macos: bool,
    is_amd: bool,
    is_intel: bool,
) -> (u32, u32) {
    if is_webgl2 || (is_macos && (is_amd || is_intel)) {
        (1600, 1200)
    } else {
        (2400, 1800)
    }
}

/// Resolves the sampler anisotropic filtering clamp (`anisotropy_clamp`).
///
/// `requested` encoding passed from JS via `kr_web_set_aniso`:
/// - `0`: automatic — caps Intel/AMD macOS GPUs, AMD GPUs, WebGL2, and `1x` MSAA profiles at
///   `4x` AF (cutting grazing-angle road TMU taps up to 4x while keeping track markings sharp).
///   Apple Silicon Macs and high-bandwidth Windows/Linux WebGPU (`4x` MSAA) use `8x` AF.
/// - `1`: explicit `1x` (Off)
/// - `2..=16`: explicit clamp (typically `4` or `8`).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn resolve_web_anisotropy(
    requested: u16,
    is_webgl2: bool,
    is_macos: bool,
    is_amd: bool,
    is_intel: bool,
    max_msaa: u32,
) -> u16 {
    if requested >= 1 {
        return requested.clamp(1, 16);
    }
    if is_webgl2 || (is_macos && (is_amd || is_intel)) || is_amd || max_msaa <= 1 {
        4
    } else {
        8
    }
}

/// Resolves whether to compose the 3D scene + HUD into a private VRAM offscreen target and blit
/// once into the WebGPU canvas (`KrGpu::offscreen_compose`).
///
/// `requested` encoding passed from JS via `kr_web_set_offscreen_compose`:
/// - `0`: automatic — enabled on Intel/AMD macOS WebGPU (where Chrome's swapchain texture is a
///   compositor-shared `IOSurface` whose per-pass alpha blending is much slower than private VRAM).
/// - `1`: explicit off (`?compose=0` / `?compose=off`)
/// - `2`: explicit on (`?compose=1` / `?compose=on`)
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn resolve_web_offscreen_compose(
    requested: u8,
    is_webgpu: bool,
    is_macos: bool,
    is_amd: bool,
    is_intel: bool,
) -> bool {
    match requested {
        1 => false,
        2 => true,
        _ => is_webgpu && is_macos && (is_amd || is_intel),
    }
}

/// Resolves the maximum dimension (in texels) for the GPU village/track texture upscaler.
///
/// Intel/AMD macOS GPUs (e.g. RDNA1 5300M/5500M with 2 MB L2 cache and UHD 630) suffer heavy VRAM
/// bloat (~105 MB RGBA8 on `village_R01`) and L2 thrashing at 1024x1024 uncompressed mip chains;
/// capping to 512x512 cuts texture VRAM ~3-4x and speeds up `reload_race` while keeping Apple
/// Silicon and desktop Windows/Linux GPUs at full 1024x1024.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn resolve_web_upscale_max_dim(is_macos: bool, is_amd: bool, is_intel: bool) -> u32 {
    if is_macos && (is_amd || is_intel) {
        512
    } else {
        1024
    }
}

#[cfg(test)]
mod msaa_tests {
    use super::{
        is_amd_gpu_adapter, is_intel_gpu_adapter, resolve_web_anisotropy,
        resolve_web_balanced_cap, resolve_web_msaa_samples, resolve_web_offscreen_compose,
        resolve_web_upscale_max_dim,
    };

    #[test]
    fn explicit_overrides_always_win() {
        assert_eq!(resolve_web_msaa_samples(4, true, true, false), 4);
        assert_eq!(resolve_web_msaa_samples(1, true, false, false), 1);
    }

    #[test]
    fn auto_msaa_cuts_only_intel_and_amd_macs_not_apple_silicon() {
        // Intel Mac with AMD Radeon Pro (PCI ID, WebGPU adapter.info, or WebGL2 unmasked renderer)
        assert!(is_amd_gpu_adapter(0x1002, "", "", "", None));
        assert!(is_amd_gpu_adapter(0, "", "", "", Some("amd gcn-5")));
        assert!(is_amd_gpu_adapter(0, "", "", "", Some("rdna-2")));
        assert!(is_amd_gpu_adapter(
            0,
            "",
            "",
            "",
            Some(r#"{"unmaskedVendor":"ATI Technologies Inc.","unmaskedRenderer":"AMD Radeon Pro 5500M OpenGL Engine"}"#),
        ));
        assert!(is_intel_gpu_adapter(0x8086, "", "", "", None));
        assert!(is_intel_gpu_adapter(0, "", "", "", Some("intel uhd graphics 630")));

        // Intel/AMD Mac drops to 1x MSAA
        assert_eq!(resolve_web_msaa_samples(0, true, true, false), 1);
        assert_eq!(resolve_web_msaa_samples(0, true, false, true), 1);
        // Apple Silicon Mac (Retina or external 4K) keeps 4x MSAA
        assert_eq!(resolve_web_msaa_samples(0, true, false, false), 4);
        // Windows/Linux keep 4x MSAA (even on AMD/Intel discrete/desktop)
        assert_eq!(resolve_web_msaa_samples(0, false, true, false), 4);
        assert_eq!(resolve_web_msaa_samples(0, false, false, false), 4);
    }

    #[test]
    fn balanced_scale_cap_keeps_apple_silicon_full_and_caps_legacy_mac_and_webgl2() {
        assert_eq!(resolve_web_balanced_cap(false, true, true, false), (1600, 1200));
        assert_eq!(resolve_web_balanced_cap(false, true, false, true), (1600, 1200));
        assert_eq!(resolve_web_balanced_cap(false, true, false, false), (2400, 1800));
        assert_eq!(resolve_web_balanced_cap(false, false, true, false), (2400, 1800));
        assert_eq!(resolve_web_balanced_cap(false, false, false, false), (2400, 1800));
        assert_eq!(resolve_web_balanced_cap(true, false, false, false), (1600, 1200));
    }

    #[test]
    fn anisotropy_cap_scales_for_legacy_mac_amd_webgl2_and_apple_silicon() {
        assert_eq!(resolve_web_anisotropy(0, false, true, true, false, 1), 4);
        assert_eq!(resolve_web_anisotropy(0, false, true, false, true, 1), 4);
        assert_eq!(resolve_web_anisotropy(0, false, true, false, false, 4), 8);
        assert_eq!(resolve_web_anisotropy(0, true, true, false, false, 4), 4);
        assert_eq!(resolve_web_anisotropy(0, false, false, true, false, 4), 4);
        assert_eq!(resolve_web_anisotropy(0, false, false, false, false, 1), 4);
        assert_eq!(resolve_web_anisotropy(0, false, false, false, false, 4), 8);
        // Explicit user overrides always win over automatic profile defaults.
        assert_eq!(resolve_web_anisotropy(1, false, false, false, false, 4), 1);
        assert_eq!(resolve_web_anisotropy(4, false, false, false, false, 4), 4);
        assert_eq!(resolve_web_anisotropy(8, true, true, true, false, 1), 8);
    }

    #[test]
    fn offscreen_compose_auto_targets_only_intel_and_amd_mac_webgpu() {
        assert!(resolve_web_offscreen_compose(0, true, true, true, false));
        assert!(resolve_web_offscreen_compose(0, true, true, false, true));
        // Apple Silicon Mac, Windows/Linux, and WebGL2 stay off in automatic mode.
        assert!(!resolve_web_offscreen_compose(0, true, true, false, false));
        assert!(!resolve_web_offscreen_compose(0, true, false, true, false));
        assert!(!resolve_web_offscreen_compose(0, false, true, true, false));
        // Explicit `?compose=0` / `?compose=1` overrides always win.
        assert!(!resolve_web_offscreen_compose(1, true, true, true, false));
        assert!(resolve_web_offscreen_compose(2, true, true, false, false));
        assert!(resolve_web_offscreen_compose(2, false, false, false, false));
    }

    #[test]
    fn upscale_max_dim_caps_intel_and_amd_mac_only() {
        assert_eq!(resolve_web_upscale_max_dim(true, true, false), 512);
        assert_eq!(resolve_web_upscale_max_dim(true, false, true), 512);
        assert_eq!(resolve_web_upscale_max_dim(true, false, false), 1024);
        assert_eq!(resolve_web_upscale_max_dim(false, true, false), 1024);
        assert_eq!(resolve_web_upscale_max_dim(false, false, false), 1024);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn crate_ready() -> bool {
    true
}

#[cfg(target_arch = "wasm32")]
mod wasm_app {
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;

    use kr_game::{
        GameMode, KartCatalog, RaceConfig, RacePhase, RaceWorld, RemoteKartConfig, TeamId,
        TrackCatalog,
    };
    use kr_net::packets::{NetPacket, UdpTimeSyncUsReq};
    use kr_net::room::{
        RoomCmd, RoomListing, RoomPhase as NetRoomPhase, RoomServerMsg, RoomSettings, RoomSnapshot,
        SERVER_SENDER_SLOT, unpack_relay_frame,
    };
    use kr_net::sync::{ClockSync, NetSendScheduler};
    use kr_net::{GameControlPacket, GameKartBumpPacket, GameKartPacket};
    use kr_physics::KartConfigTable;
    use kr_render::camera::{CLASSIC_ASPECT, fit_classic_4_3_viewport};
    use kr_render::renderer::KrGpu;
    use kr_rho::Vfs;
    use kr_ui::menu_ui::{MenuAction, MenuScreen, RoomModal};
    use kr_ui::stage_flow::{
        InputState, KartRiderSession, MissionHudAction, PodiumAction, missing_packs_for_track_in_vfs,
    };
    use std::collections::VecDeque;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{
        BinaryType, CloseEvent, HtmlCanvasElement, MessageEvent, OffscreenCanvas, WebSocket,
    };
    use web_time::Instant;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum KeyCode {
        ArrowUp,
        ArrowDown,
        ArrowLeft,
        ArrowRight,
        KeyW,
        KeyA,
        KeyS,
        KeyD,
        ShiftLeft,
        ShiftRight,
        Space,
        ControlLeft,
        ControlRight,
        KeyR,
        KeyC,
        Tab,
        AltLeft,
        AltRight,
        Escape,
        Enter,
        Backspace,
        Other,
    }

    impl KeyCode {
        fn from_dom_code(code: &str) -> Self {
            match code {
                "ArrowUp" => Self::ArrowUp,
                "ArrowDown" => Self::ArrowDown,
                "ArrowLeft" => Self::ArrowLeft,
                "ArrowRight" => Self::ArrowRight,
                "KeyW" => Self::KeyW,
                "KeyA" => Self::KeyA,
                "KeyS" => Self::KeyS,
                "KeyD" => Self::KeyD,
                "ShiftLeft" => Self::ShiftLeft,
                "ShiftRight" => Self::ShiftRight,
                "Space" => Self::Space,
                "ControlLeft" => Self::ControlLeft,
                "ControlRight" => Self::ControlRight,
                "KeyR" => Self::KeyR,
                "KeyC" => Self::KeyC,
                "Tab" => Self::Tab,
                "AltLeft" => Self::AltLeft,
                "AltRight" => Self::AltRight,
                "Escape" => Self::Escape,
                "Enter" | "NumpadEnter" => Self::Enter,
                "Backspace" => Self::Backspace,
                _ => Self::Other,
            }
        }
    }

    #[derive(Clone)]
    enum CanvasSurfaceTarget {
        Html(HtmlCanvasElement),
        Offscreen(OffscreenCanvas),
    }

    impl CanvasSurfaceTarget {
        fn set_size(&self, w: u32, h: u32) {
            match self {
                Self::Html(c) => {
                    if c.width() != w {
                        c.set_width(w);
                    }
                    if c.height() != h {
                        c.set_height(h);
                    }
                }
                Self::Offscreen(c) => {
                    if c.width() != w {
                        c.set_width(w);
                    }
                    if c.height() != h {
                        c.set_height(h);
                    }
                }
            }
        }

        fn surface_target(&self) -> wgpu::SurfaceTarget<'static> {
            match self {
                Self::Html(c) => wgpu::SurfaceTarget::Canvas(c.clone()),
                Self::Offscreen(c) => wgpu::SurfaceTarget::OffscreenCanvas(c.clone()),
            }
        }

        /// Pre-creates the WebGL2 context with `powerPreference: "high-performance"` (and
        /// `antialias: false`, matching `wgpu-hal`) before `wgpu` calls `getContext("webgl2")`,
        /// because `wgpu-hal` omits `powerPreference` and the browser reuses the first created
        /// context's attributes on subsequent `getContext("webgl2")` calls.
        /// Returns a compact JSON string describing the actual granted context attributes and
        /// GL vendor/renderer/version for `?diag=1` inspection.
        fn create_high_performance_webgl2_context(&self) -> Option<String> {
            let opts = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&opts, &JsValue::from_str("antialias"), &JsValue::FALSE);
            // wgpu renders into its own color/depth targets and blits to the canvas on present, so
            // the default framebuffer's depth/stencil buffers are pure waste. Leave `alpha` at its
            // default so Windows/Firefox ANGLE drivers do not hit non-alpha composition slow paths.
            for key in ["depth", "stencil", "preserveDrawingBuffer"] {
                let _ = js_sys::Reflect::set(&opts, &JsValue::from_str(key), &JsValue::FALSE);
            }
            let _ = js_sys::Reflect::set(
                &opts,
                &JsValue::from_str("powerPreference"),
                &JsValue::from_str("high-performance"),
            );
            let ctx_obj = match self {
                Self::Html(c) => c.get_context_with_context_options("webgl2", &opts).ok().flatten(),
                Self::Offscreen(c) => c.get_context_with_context_options("webgl2", &opts).ok().flatten(),
            }?;
            Some(inspect_webgl2_context_json(&ctx_obj))
        }
    }

    fn inspect_webgl2_context_json(ctx: &js_sys::Object) -> String {
        let call_param = |pname: u32| -> String {
            let Ok(fn_val) = js_sys::Reflect::get(ctx, &JsValue::from_str("getParameter")) else {
                return String::new();
            };
            let Ok(func) = fn_val.dyn_into::<js_sys::Function>() else {
                return String::new();
            };
            func.call1(ctx, &JsValue::from_f64(pname as f64))
                .ok()
                .and_then(|v| v.as_string())
                .unwrap_or_default()
        };

        let mut power_pref = String::new();
        let mut antialias = false;
        let mut alpha = true;
        let mut desync = false;
        let mut fail_caveat = false;
        if let Ok(fn_val) = js_sys::Reflect::get(ctx, &JsValue::from_str("getContextAttributes")) {
            if let Ok(func) = fn_val.dyn_into::<js_sys::Function>() {
                if let Ok(attrs) = func.call0(ctx) {
                    if !attrs.is_null() && !attrs.is_undefined() {
                        power_pref = js_sys::Reflect::get(&attrs, &JsValue::from_str("powerPreference"))
                            .ok()
                            .and_then(|v| v.as_string())
                            .unwrap_or_default();
                        antialias = js_sys::Reflect::get(&attrs, &JsValue::from_str("antialias"))
                            .ok()
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        alpha = js_sys::Reflect::get(&attrs, &JsValue::from_str("alpha"))
                            .ok()
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true);
                        desync = js_sys::Reflect::get(&attrs, &JsValue::from_str("desynchronized"))
                            .ok()
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        fail_caveat = js_sys::Reflect::get(
                            &attrs,
                            &JsValue::from_str("failIfMajorPerformanceCaveat"),
                        )
                        .ok()
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    }
                }
            }
        }

        let vendor = call_param(0x1F00); // GL_VENDOR
        let renderer = call_param(0x1F01); // GL_RENDERER
        let version = call_param(0x1F02); // GL_VERSION
        let mut unmasked_vendor = String::new();
        let mut unmasked_renderer = String::new();
        if let Ok(fn_val) = js_sys::Reflect::get(ctx, &JsValue::from_str("getExtension")) {
            if let Ok(func) = fn_val.dyn_into::<js_sys::Function>() {
                if let Ok(ext) = func.call1(ctx, &JsValue::from_str("WEBGL_debug_renderer_info")) {
                    if !ext.is_null() && !ext.is_undefined() {
                        unmasked_vendor = call_param(0x9245); // UNMASKED_VENDOR_WEBGL
                        unmasked_renderer = call_param(0x9246); // UNMASKED_RENDERER_WEBGL
                    }
                }
            }
        }

        format!(
            "{{\"powerPreference\":{},\"antialias\":{},\"alpha\":{},\"desynchronized\":{},\"failIfMajorPerformanceCaveat\":{},\"vendor\":{},\"renderer\":{},\"version\":{},\"unmaskedVendor\":{},\"unmaskedRenderer\":{}}}",
            json_escape(&power_pref),
            if antialias { "true" } else { "false" },
            if alpha { "true" } else { "false" },
            if desync { "true" } else { "false" },
            if fail_caveat { "true" } else { "false" },
            json_escape(&vendor),
            json_escape(&renderer),
            json_escape(&version),
            json_escape(&unmasked_vendor),
            json_escape(&unmasked_renderer),
        )
    }

    use kr_game::display_clock::{DisplayClock, FrameDivider};

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum FpsMode {
        Auto,
        AutoPrefer60,
        LowLat,
        Unlocked,
        Vsync,
        Cap120,
        Cap60,
        Cap30,
    }

    impl FpsMode {
        fn parse(s: &str) -> Self {
            match s.trim().to_ascii_lowercase().as_str() {
                "auto-ff" | "firefox" => Self::AutoPrefer60,
                "auto" | "" => Self::Auto,
                "unlocked" | "uncapped" | "max" => Self::Unlocked,
                "lowlat" | "low-lat" => Self::LowLat,
                "120" | "120hz" | "cap120" => Self::Cap120,
                "60" | "60hz" | "cap60" => Self::Cap60,
                "30" | "30hz" | "cap30" => Self::Cap30,
                _ => Self::Vsync,
            }
        }

        fn as_str(self) -> &'static str {
            match self {
                Self::Auto => "auto",
                Self::AutoPrefer60 => "auto-ff",
                Self::LowLat => "lowlat",
                Self::Unlocked => "unlocked",
                Self::Vsync => "vsync",
                Self::Cap120 => "cap120",
                Self::Cap60 => "cap60",
                Self::Cap30 => "cap30",
            }
        }

        /// Automatic modes may additionally cap lobby/garage/podium menus at 60 FPS on high-refresh
        /// displays; explicit user choices (`vsync`, `cap*`, `unlocked`) never are.
        fn is_auto(self) -> bool {
            matches!(self, Self::Auto | Self::AutoPrefer60)
        }

        /// Returns the active frame-cap period in ms given the chosen GPU backend.
        /// - Explicit `?fps=60` / `?fps=30` / `?fps=120` / `?fps=vsync` are always honored.
        /// - Automatic mode (`Auto` / `AutoPrefer60`) phase-locks `WebGL2` and Firefox to `60 FPS`
        ///   on high-refresh ProMotion displays (exact 2:1 division, zero missed 8.33 ms slots and
        ///   zero WebGL2/WebRender judder) while native `60 Hz` panels pass every VSync untouched.
        fn effective_cap_period_ms(self, backend_name: &str) -> Option<f64> {
            match self {
                Self::Cap60 | Self::AutoPrefer60 => Some(1000.0 / 60.0),
                Self::Cap30 => Some(1000.0 / 30.0),
                Self::Cap120 => Some(1000.0 / 120.0),
                Self::Auto if backend_name == "WebGL2" => Some(1000.0 / 60.0),
                _ => None,
            }
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum RenderScale {
        Fast,
        Balanced,
        Crisp,
        Native,
    }

    impl RenderScale {
        fn parse(s: &str) -> Self {
            match s.trim().to_ascii_lowercase().as_str() {
                "fast" | "720p" | "perf" => Self::Fast,
                "crisp" | "1440p" | "high" => Self::Crisp,
                "native" | "4k" | "retina" | "ultra" => Self::Native,
                _ => Self::Balanced,
            }
        }

        fn as_str(self) -> &'static str {
            match self {
                Self::Fast => "fast",
                Self::Balanced => "balanced",
                Self::Crisp => "crisp",
                Self::Native => "native",
            }
        }

        fn cap_dimensions(
            self,
            raw_w: u32,
            raw_h: u32,
            is_webgl2: bool,
            is_macos: bool,
            is_amd: bool,
            is_intel: bool,
        ) -> (u32, u32) {
            let (max_w, max_h) = match self {
                Self::Fast => (1200u32, 900u32),
                Self::Balanced => {
                    super::resolve_web_balanced_cap(is_webgl2, is_macos, is_amd, is_intel)
                }
                Self::Crisp => (2880u32, 2160u32),
                Self::Native => (3840u32, 2880u32),
            };
            let w = raw_w.max(16) as f32;
            let h = raw_h.max(16) as f32;
            let s = (max_w as f32 / w).min(max_h as f32 / h).min(1.0);
            (
                (w * s).round().max(16.0) as u32,
                (h * s).round().max(16.0) as u32,
            )
        }
    }

    #[derive(Default)]
    struct PerfTelemetry {
        backend: &'static str,
        adapter_name: String,
        adapter_type: &'static str,
        adapter_driver: String,
        adapter_driver_info: String,
        gl_diag_json: Option<String>,
        msaa: u32,
        aniso: u16,
        w: u32,
        h: u32,
        raw_w: u32,
        raw_h: u32,
        render_scale: &'static str,
        fps_mode: &'static str,
        menu_open: bool,
        track_id: String,
        game_mode: &'static str,
        fps: f32,
        pacer_hz: u32,
        compose: bool,
        display_hz: u32,
        display_period_ms: f64,
        rpf: u32,
        raf_ts_active: bool,
        work_ms: f32,
        rendered_frames: u32,
        skipped_frames: u32,
        clock_stalls: u32,
        clock_reanchors: u32,
        clock_switches: u32,
        clock_dups: u32,
        clock_multi: u32,
        max_step_us: u64,
        max_acq_us: u64,
        max_ren_us: u64,
        max_pres_us: u64,
        max_pump_us: u64,
        resizes: u32,
        outdated: u32,
        timeouts: u32,
        ws_connected: bool,
        ws_rtt_ms: u32,
        ws_sync_hz: u8,
        ready: bool,
    }

    thread_local! {
        static ENGINE: RefCell<Option<WebEngine>> = const { RefCell::new(None) };
        static PENDING_EVENTS: RefCell<VecDeque<WebEvent>> = const { RefCell::new(VecDeque::new()) };
        static DISPATCHING_EVENTS: Cell<bool> = const { Cell::new(false) };
        static RAF_CLOSURE: RefCell<Option<Closure<dyn FnMut(f64)>>> = const { RefCell::new(None) };
        static TIMEOUT_CLOSURE: RefCell<Option<Closure<dyn FnMut()>>> = const { RefCell::new(None) };
        static RAF_FN: RefCell<Option<js_sys::Function>> = const { RefCell::new(None) };
        static SET_TIMEOUT_FN: RefCell<Option<js_sys::Function>> = const { RefCell::new(None) };
        static PERF_NOW_OBJ: RefCell<Option<(JsValue, js_sys::Function)>> = const { RefCell::new(None) };
        static DIAG_RAF_FN: RefCell<Option<js_sys::Function>> = const { RefCell::new(None) };
        static INPUT_SAB: RefCell<Option<js_sys::Int32Array>> = const { RefCell::new(None) };
        static ROOM_CLIENT: RefCell<Option<WasmRoomClient>> = const { RefCell::new(None) };
        static ACTIVE_MIXER: RefCell<Option<kr_audio::AudioMixer>> = const { RefCell::new(None) };
        static AUDIO_MIX_SCRATCH: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
        static AUDIO_OUT_L: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
        static AUDIO_OUT_R: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
        static FETCH_PACKS_FN: RefCell<Option<js_sys::Function>> = const { RefCell::new(None) };
        static FETCH_PREVIEWS_FN: RefCell<Option<js_sys::Function>> = const { RefCell::new(None) };
        static FETCH_GHOST_FN: RefCell<Option<js_sys::Function>> = const { RefCell::new(None) };
        static INITIAL_PROFILE: RefCell<Option<kr_store::PlayerProfile>> = const { RefCell::new(None) };
        static INITIAL_LANG: RefCell<String> = RefCell::new(String::from("zh-CN"));
        static SESSION_BLOCKED_REASON: RefCell<Option<String>> = const { RefCell::new(None) };
        static HOST_IS_MACOS: Cell<bool> = const { Cell::new(false) };
        static REQUESTED_MAX_MSAA: Cell<u32> = const { Cell::new(0) };
        static REQUESTED_MAX_ANISO: Cell<u16> = const { Cell::new(0) };
        /// `0` = auto (Intel/AMD macOS WebGPU), `1` = force off, `2` = force on.
        static REQUESTED_OFFSCREEN_COMPOSE: Cell<u8> = const { Cell::new(0) };
        static REQUESTED_GPU_PREF: RefCell<String> = const { RefCell::new(String::new()) };
        static REQUESTED_WORKER_PREF: RefCell<String> = const { RefCell::new(String::new()) };
        static REQUESTED_DIAG_PREF: Cell<bool> = const { Cell::new(false) };
        static REQUESTED_DRIFT_KEY: RefCell<String> = const { RefCell::new(String::new()) };
        static REQUESTED_ITEM_KEY: RefCell<String> = const { RefCell::new(String::new()) };
        static LAST_RAF_TS_MS: Cell<f64> = const { Cell::new(0.0) };
        static PERF_TELEMETRY: RefCell<PerfTelemetry> = RefCell::new(PerfTelemetry::default());
    }

    fn init_global_sched_fns() {
        let g = js_sys::global();
        RAF_FN.with(|c| {
            if c.borrow().is_none() {
                if let Ok(v) = js_sys::Reflect::get(&g, &JsValue::from_str("requestAnimationFrame")) {
                    if let Ok(f) = v.dyn_into::<js_sys::Function>() {
                        *c.borrow_mut() = Some(f);
                    }
                }
            }
        });
        SET_TIMEOUT_FN.with(|c| {
            if c.borrow().is_none() {
                if let Ok(v) = js_sys::Reflect::get(&g, &JsValue::from_str("setTimeout")) {
                    if let Ok(f) = v.dyn_into::<js_sys::Function>() {
                        *c.borrow_mut() = Some(f);
                    }
                }
            }
        });
        PERF_NOW_OBJ.with(|c| {
            if c.borrow().is_none() {
                if let Ok(perf) = js_sys::Reflect::get(&g, &JsValue::from_str("performance")) {
                    if let Ok(now_v) = js_sys::Reflect::get(&perf, &JsValue::from_str("now")) {
                        if let Ok(now_f) = now_v.dyn_into::<js_sys::Function>() {
                            *c.borrow_mut() = Some((perf, now_f));
                        }
                    }
                }
            }
        });
    }

    #[inline]
    fn js_perf_now_ms() -> f64 {
        PERF_NOW_OBJ.with(|c| {
            if let Some((ref perf, ref now_f)) = *c.borrow() {
                now_f.call0(perf).ok().and_then(|v| v.as_f64()).unwrap_or(0.0)
            } else {
                0.0
            }
        })
    }

    fn has_web_engine() -> bool {
        ENGINE.with(|c| c.borrow().is_some())
    }

    fn send_web_event(ev: WebEvent) {
        PENDING_EVENTS.with(|q| q.borrow_mut().push_back(ev));
        drain_web_events();
    }

    fn drain_web_events() {
        let already = DISPATCHING_EVENTS.with(|d| {
            if d.get() {
                true
            } else {
                d.set(true);
                false
            }
        });
        if already {
            return;
        }
        loop {
            // If `ENGINE` is currently mutably borrowed (e.g. an `on_status` JS callback
            // synchronously re-entered WASM during a click/key/rAF handler), stop draining here;
            // the outer caller invokes `drain_web_events()` right after releasing its borrow!
            let can_borrow = ENGINE.with(|cell| cell.try_borrow_mut().is_ok());
            if !can_borrow {
                break;
            }
            let next_ev = PENDING_EVENTS.with(|q| q.borrow_mut().pop_front());
            let Some(ev) = next_ev else {
                break;
            };
            ENGINE.with(|cell| {
                if let Some(eng) = cell.borrow_mut().as_mut() {
                    eng.handle_event(ev);
                }
            });
        }
        DISPATCHING_EVENTS.with(|d| d.set(false));
    }

    fn request_next_frame_tick(unlocked: bool) {
        let g = js_sys::global();
        if unlocked {
            TIMEOUT_CLOSURE.with(|cb_cell| {
                if let Some(ref cb) = *cb_cell.borrow() {
                    SET_TIMEOUT_FN.with(|f_cell| {
                        if let Some(ref f) = *f_cell.borrow() {
                            let _ = f.call2(&g, cb.as_ref().unchecked_ref(), &JsValue::from_f64(1.0));
                        }
                    });
                }
            });
        } else {
            let mut scheduled = false;
            RAF_CLOSURE.with(|cb_cell| {
                if let Some(ref cb) = *cb_cell.borrow() {
                    RAF_FN.with(|f_cell| {
                        if let Some(ref f) = *f_cell.borrow() {
                            scheduled = f.call1(&g, cb.as_ref().unchecked_ref()).is_ok();
                        }
                    });
                }
            });
            // Workers without `requestAnimationFrame` would otherwise stall forever: fall back to
            // a ~60 Hz timer tick.
            if !scheduled {
                TIMEOUT_CLOSURE.with(|cb_cell| {
                    if let Some(ref cb) = *cb_cell.borrow() {
                        SET_TIMEOUT_FN.with(|f_cell| {
                            if let Some(ref f) = *f_cell.borrow() {
                                let _ = f.call2(
                                    &g,
                                    cb.as_ref().unchecked_ref(),
                                    &JsValue::from_f64(1000.0 / 60.0),
                                );
                            }
                        });
                    }
                });
            }
        }
    }

    fn install_persistent_raf_loop() {
        init_global_sched_fns();
        RAF_CLOSURE.with(|cell| {
            if cell.borrow().is_some() {
                return;
            }
            let cb = Closure::wrap(Box::new(move |ts: f64| {
                if ts.is_finite() && ts > 0.0 {
                    LAST_RAF_TS_MS.with(|c| c.set(ts));
                }
                let has_diag = DIAG_RAF_FN.with(|c| c.borrow().is_some());
                let t0 = if has_diag { js_perf_now_ms() } else { 0.0 };

                let mut next_unlocked = false;
                let mut should_continue = false;
                ENGINE.with(|eng_cell| {
                    if let Some(eng) = eng_cell.borrow_mut().as_mut() {
                        eng.raf_pending = false;
                        eng.poll_input_sab();
                        eng.step_and_render_frame();
                        next_unlocked = eng.fps_mode == FpsMode::Unlocked;
                        should_continue = eng.session.is_some();
                        if should_continue {
                            eng.raf_pending = true;
                        }
                    }
                });
                drain_web_events();
                if should_continue {
                    request_next_frame_tick(next_unlocked);
                }
                if has_diag {
                    let work = js_perf_now_ms() - t0;
                    DIAG_RAF_FN.with(|c| {
                        if let Some(ref f) = *c.borrow() {
                            let _ = f.call3(
                                &JsValue::UNDEFINED,
                                &JsValue::from_f64(ts),
                                &JsValue::from_f64(t0),
                                &JsValue::from_f64(work),
                            );
                        }
                    });
                }
            }) as Box<dyn FnMut(f64)>);
            *cell.borrow_mut() = Some(cb);
        });
        TIMEOUT_CLOSURE.with(|cell| {
            if cell.borrow().is_some() {
                return;
            }
            let cb = Closure::wrap(Box::new(move || {
                let ts = js_perf_now_ms();
                let has_diag = DIAG_RAF_FN.with(|c| c.borrow().is_some());
                let t0 = if has_diag { ts } else { 0.0 };
                let mut next_unlocked = false;
                let mut should_continue = false;
                ENGINE.with(|eng_cell| {
                    if let Some(eng) = eng_cell.borrow_mut().as_mut() {
                        eng.raf_pending = false;
                        eng.poll_input_sab();
                        eng.step_and_render_frame();
                        next_unlocked = eng.fps_mode == FpsMode::Unlocked;
                        should_continue = eng.session.is_some();
                        if should_continue {
                            eng.raf_pending = true;
                        }
                    }
                });
                drain_web_events();
                if should_continue {
                    request_next_frame_tick(next_unlocked);
                }
                if has_diag {
                    let work = js_perf_now_ms() - t0;
                    DIAG_RAF_FN.with(|c| {
                        if let Some(ref f) = *c.borrow() {
                            let _ = f.call3(
                                &JsValue::UNDEFINED,
                                &JsValue::from_f64(ts),
                                &JsValue::from_f64(t0),
                                &JsValue::from_f64(work),
                            );
                        }
                    });
                }
            }) as Box<dyn FnMut()>);
            *cell.borrow_mut() = Some(cb);
        });
    }

    #[wasm_bindgen]
    pub fn kr_web_set_diag_raf_hook(cb: js_sys::Function) {
        init_global_sched_fns();
        DIAG_RAF_FN.with(|c| *c.borrow_mut() = Some(cb));
    }

    #[wasm_bindgen]
    pub fn kr_web_set_input_sab(view: js_sys::Int32Array) {
        INPUT_SAB.with(|c| *c.borrow_mut() = Some(view));
    }

    #[wasm_bindgen]
    pub fn kr_web_on_resize(phys_w: u32, phys_h: u32) {
        ENGINE.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                if let Some(eng) = guard.as_mut() {
                    eng.apply_surface_resize(phys_w, phys_h);
                }
            }
        });
        drain_web_events();
    }

    #[wasm_bindgen]
    pub fn kr_web_on_display_change() {
        ENGINE.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                if let Some(eng) = guard.as_mut() {
                    eng.on_display_change();
                }
            }
        });
        drain_web_events();
    }

    #[wasm_bindgen]
    pub fn kr_web_on_pointer_move(phys_x: f64, phys_y: f64) {
        ENGINE.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                if let Some(eng) = guard.as_mut() {
                    eng.handle_cursor_moved(phys_x, phys_y);
                }
            }
        });
        drain_web_events();
    }

    #[wasm_bindgen]
    pub fn kr_web_on_pointer_button(button: u8, down: bool) {
        if button != 0 {
            return;
        }
        ENGINE.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                if let Some(eng) = guard.as_mut() {
                    eng.handle_left_mouse_button(down);
                }
            }
        });
        drain_web_events();
    }

    #[wasm_bindgen]
    pub fn kr_web_on_key(code: &str, text: &str, down: bool, repeat: bool) {
        let kc = KeyCode::from_dom_code(code);
        ENGINE.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                if let Some(eng) = guard.as_mut() {
                    eng.handle_keyboard_input(code, kc, text, down, repeat);
                }
            }
        });
        drain_web_events();
    }

    #[wasm_bindgen]
    pub fn kr_web_on_blur() {
        ENGINE.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                if let Some(eng) = guard.as_mut() {
                    eng.input = InputState::default();
                    eng.left_mouse_down = false;
                    if let Some(sess) = &mut eng.session {
                        sess.replay_bar_pointer_up();
                    }
                }
            }
        });
    }

    #[wasm_bindgen]
    pub fn kr_web_set_host_os(is_macos: bool) {
        HOST_IS_MACOS.with(|c| c.set(is_macos));
    }

    #[wasm_bindgen]
    pub fn kr_web_set_msaa(max_samples: u32) {
        let normalized = match max_samples {
            0 => 0,
            1 => 1,
            _ => 4,
        };
        REQUESTED_MAX_MSAA.with(|c| c.set(normalized));
    }

    #[wasm_bindgen]
    pub fn kr_web_set_aniso(max_aniso: u16) {
        let normalized = match max_aniso {
            0 => 0,
            1 => 1,
            2..=4 => 4,
            _ => 8,
        };
        REQUESTED_MAX_ANISO.with(|c| c.set(normalized));
    }

    /// `?compose=0|1` forces VRAM offscreen composition off/on (default: automatic).
    #[wasm_bindgen]
    pub fn kr_web_set_offscreen_compose(mode: u8) {
        REQUESTED_OFFSCREEN_COMPOSE.with(|c| c.set(mode.min(2)));
    }

    #[wasm_bindgen]
    pub fn kr_web_set_graphics_prefs(
        gpu_pref: &str,
        worker_mode: &str,
        diag_overlay: bool,
        drift_key: &str,
        item_key: &str,
    ) {
        let norm_gpu = match gpu_pref.trim().to_ascii_lowercase().as_str() {
            "webgpu" => "webgpu",
            "webgl2" | "webgl" | "gl" => "webgl2",
            _ => "auto",
        };
        let norm_worker = match worker_mode.trim().to_ascii_lowercase().as_str() {
            "worker" | "1" | "on" | "true" => "worker",
            "main" | "0" | "off" | "false" => "main",
            _ => "auto",
        };
        let mut norm_drift = kr_ui::menu_ui::normalize_bind_key(
            drift_key,
            kr_ui::menu_ui::DEFAULT_DRIFT_KEY,
        );
        let mut norm_item = kr_ui::menu_ui::normalize_bind_key(
            item_key,
            kr_ui::menu_ui::DEFAULT_ITEM_KEY,
        );
        if norm_drift == norm_item {
            norm_drift = kr_ui::menu_ui::DEFAULT_DRIFT_KEY.to_string();
            norm_item = kr_ui::menu_ui::DEFAULT_ITEM_KEY.to_string();
        }
        REQUESTED_GPU_PREF.with(|c| *c.borrow_mut() = norm_gpu.to_string());
        REQUESTED_WORKER_PREF.with(|c| *c.borrow_mut() = norm_worker.to_string());
        REQUESTED_DIAG_PREF.with(|c| c.set(diag_overlay));
        REQUESTED_DRIFT_KEY.with(|c| *c.borrow_mut() = norm_drift);
        REQUESTED_ITEM_KEY.with(|c| *c.borrow_mut() = norm_item);
    }

    #[wasm_bindgen]
    pub fn kr_web_note_raf_ts(ts_ms: f64) {
        if ts_ms.is_finite() && ts_ms > 0.0 {
            LAST_RAF_TS_MS.with(|c| c.set(ts_ms));
        }
    }

    #[wasm_bindgen]
    pub fn kr_web_perf_snapshot() -> String {
        PERF_TELEMETRY.with(|c| {
            let mut t = c.borrow_mut();
            if !t.ready {
                return String::new();
            }
            let gl_field = t.gl_diag_json.as_deref().unwrap_or("null");
            const MB: f64 = 1024.0 * 1024.0;
            let tex = kr_render::renderer::live_scene_texture_stats();
            // Render-target VRAM: swapchain + depth (MSAA) + MSAA color + offscreen blur/compose.
            let px = t.w as f64 * t.h as f64 * 4.0;
            let samples = t.msaa.max(1) as f64;
            let msaa_color = if t.msaa > 1 { samples } else { 0.0 };
            let rt_mb = px * (1.0 + samples + msaa_color + 1.0) / MB;
            let out = format!(
                "{{\"backend\":{},\"adapter\":{{\"name\":{},\"type\":{},\"driver\":{},\"driverInfo\":{}}},\"gl\":{},\"msaa\":{},\"aniso\":{},\"vram\":{{\"texMb\":{:.1},\"texCount\":{},\"rtMb\":{:.1},\"compose\":{}}},\"w\":{},\"h\":{},\"rawW\":{},\"rawH\":{},\"scale\":{},\"fpsMode\":{},\"menuOpen\":{},\"track\":{},\"mode\":{},\"fps\":{:.1},\"pacerHz\":{},\"displayHz\":{},\"displayPeriodMs\":{:.3},\"rpf\":{},\"rafTs\":{},\"workMs\":{:.2},\"rendered\":{},\"skipped\":{},\"clock\":{{\"stalls\":{},\"reanchors\":{},\"switches\":{},\"dups\":{},\"multi\":{}}},\"maxStepUs\":{},\"maxAcqUs\":{},\"maxRenUs\":{},\"maxPresUs\":{},\"maxPumpUs\":{},\"resizes\":{},\"outdated\":{},\"timeouts\":{},\"net\":{{\"ws\":{},\"rttMs\":{},\"syncHz\":{}}}}}",
                json_escape(t.backend),
                json_escape(&t.adapter_name),
                json_escape(t.adapter_type),
                json_escape(&t.adapter_driver),
                json_escape(&t.adapter_driver_info),
                gl_field,
                t.msaa,
                t.aniso,
                tex.bytes as f64 / MB,
                tex.textures,
                rt_mb,
                if t.compose { "true" } else { "false" },
                t.w,
                t.h,
                t.raw_w,
                t.raw_h,
                json_escape(t.render_scale),
                json_escape(t.fps_mode),
                if t.menu_open { "true" } else { "false" },
                json_escape(&t.track_id),
                json_escape(t.game_mode),
                t.fps,
                t.pacer_hz,
                t.display_hz,
                t.display_period_ms,
                t.rpf,
                if t.raf_ts_active { "true" } else { "false" },
                t.work_ms,
                t.rendered_frames,
                t.skipped_frames,
                t.clock_stalls,
                t.clock_reanchors,
                t.clock_switches,
                t.clock_dups,
                t.clock_multi,
                t.max_step_us,
                t.max_acq_us,
                t.max_ren_us,
                t.max_pres_us,
                t.max_pump_us,
                t.resizes,
                t.outdated,
                t.timeouts,
                if t.ws_connected { "true" } else { "false" },
                t.ws_rtt_ms,
                t.ws_sync_hz,
            );
            // Reset peak timers & per-window counters ONLY when polled by diagnostics so spikes
            // anywhere in the full 2.5s window are never discarded prematurely!
            t.max_step_us = 0;
            t.max_acq_us = 0;
            t.max_ren_us = 0;
            t.max_pres_us = 0;
            t.max_pump_us = 0;
            t.rendered_frames = 0;
            t.skipped_frames = 0;
            out
        })
    }

    #[wasm_bindgen]
    pub fn kr_web_bind_host(
        fetch_packs: js_sys::Function,
        fetch_previews: js_sys::Function,
        fetch_ghost: js_sys::Function,
    ) {
        FETCH_PACKS_FN.with(|c| *c.borrow_mut() = Some(fetch_packs));
        FETCH_PREVIEWS_FN.with(|c| *c.borrow_mut() = Some(fetch_previews));
        FETCH_GHOST_FN.with(|c| *c.borrow_mut() = Some(fetch_ghost));
    }

    const COUNTDOWN_SFX_TAG: u8 = 1;

    struct WasmRoomClient {
        ws: WebSocket,
        on_room_msg: js_sys::Function,
        clock: ClockSync,
        tx_sched: NetSendScheduler,
        started_at: Instant,
        last_ping_at: Instant,
        last_kart_tx_at: Instant,
        snap: Option<RoomSnapshot>,
        snap_local_us: u64,
        launched_race_id: u32,
        calibrating_race_id: u32,
        calibrating_started_at: Option<Instant>,
        reported_loaded_race_id: u32,
        reported_finished_race_id: u32,
        scheduled_audio_race_id: u32,
        scheduled_go_local_us: i64,
        local_name: String,
        local_kart_id: i16,
        local_kart_folder: String,
        local_char_name: String,
        rooms: Vec<RoomListing>,
        pending_kart_pkts: Vec<(u8, GameKartPacket)>,
        pending_bump_pkts: Vec<(u8, GameKartBumpPacket)>,
        pending_control_pkts: Vec<(u8, GameControlPacket)>,
        _on_open: Closure<dyn FnMut()>,
        _on_message: Closure<dyn FnMut(MessageEvent)>,
        _on_close: Closure<dyn FnMut(CloseEvent)>,
        _on_error: Closure<dyn FnMut(JsValue)>,
    }

    impl WasmRoomClient {
        fn local_now_us(&self) -> u64 {
            self.started_at.elapsed().as_micros().min(i64::MAX as u128) as u64
        }

        fn send_cmd(&self, cmd: &RoomCmd) -> Result<(), JsValue> {
            if self.ws.ready_state() != WebSocket::OPEN {
                return Err(JsValue::from_str("WebSocket is not open"));
            }
            self.ws.send_with_str(&cmd.to_json())
        }

        fn send_binary(&self, data: &[u8]) {
            if self.ws.ready_state() == WebSocket::OPEN {
                let _ = self.ws.send_with_u8_array(data);
            }
        }

        fn send_time_sync_probe(&mut self) {
            if self.ws.ready_state() != WebSocket::OPEN {
                return;
            }
            self.last_ping_at = Instant::now();
            let req = UdpTimeSyncUsReq {
                client_send_us: self.local_now_us(),
            }
            .encode();
            self.send_binary(&req);
        }

        fn estimated_server_now_us(&self, now_us: u64, snap: &RoomSnapshot) -> i64 {
            if self.clock.has_offset() {
                self.clock.local_to_server_us(now_us)
            } else {
                snap.server_now_us
                    .saturating_add(now_us.saturating_sub(self.snap_local_us))
                    as i64
            }
        }
    }

    fn race_config_from_room_snap(
        snap: &RoomSnapshot,
        fallback_name: &str,
        fallback_kart_id: i16,
        fallback_kart_folder: &str,
    ) -> RaceConfig {
        let mut remote_racers = Vec::new();
        let mut player_name = fallback_name.to_string();
        let mut player_team = TeamId::Red;
        let mut kart_id = fallback_kart_id;
        let mut kart_folder = fallback_kart_folder.to_string();
        let mut char_name = "dao".to_string();
        for m in &snap.members {
            if m.slot == snap.you_slot {
                player_name = m.name.clone();
                player_team = TeamId::from_u8(m.team);
                kart_id = m.kart_id;
                kart_folder = m.kart_folder.clone();
                char_name = m.char_name.clone();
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
            kart_id,
            kart_folder: Some(kart_folder),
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
            char_name,
            remote_racers,
            ..Default::default()
        }
    }

    fn room_pre_step(sess: &mut KartRiderSession, warming_gpu: bool, hold_transition: bool) {
        if hold_transition {
            sess.world.hold_for_network_sync();
        }
        ROOM_CLIENT.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(rc) = borrow.as_mut() else {
                return;
            };
            let one_way_ms = if rc.clock.samples > 0 {
                sess.world.local_ping_ms = rc.clock.rtt_ms.min(4095) as u16;
                let base_rtt = if rc.clock.best_rtt_ms > 0 {
                    rc.clock.best_rtt_ms
                } else {
                    rc.clock.rtt_ms
                };
                (base_rtt / 2).min(75)
            } else {
                0
            };
            let ws_state = rc.ws.ready_state();
            sess.world.local_disconnected =
                ws_state == WebSocket::CLOSING || ws_state == WebSocket::CLOSED;
            for (slot, pkt) in rc.pending_kart_pkts.drain(..) {
                sess.world
                    .apply_remote_kart_packet_with_latency(slot, &pkt, one_way_ms);
            }
            for (slot, bp) in rc.pending_bump_pkts.drain(..) {
                sess.world.apply_remote_kart_bump(slot, &bp);
            }
            for (slot, cp) in rc.pending_control_pkts.drain(..) {
                sess.world.apply_remote_control_packet(slot, &cp);
            }
            let in_net_race = rc.snap.as_ref().is_some_and(|s| {
                s.local_in_active_race() && rc.launched_race_id == s.race_id
            });
            if !in_net_race {
                // Solo Race / Time Attack owns its local 3-2-1-GO countdown — keep held ONLY
                // while the NanoBanana race loading transition screen is still active!
                if hold_transition {
                    sess.world.hold_for_network_sync();
                } else {
                    sess.world.network_countdown_locked = false;
                }
                return;
            }
            if warming_gpu || hold_transition {
                sess.world.hold_for_network_sync();
                return;
            }
            let now_us = rc.local_now_us();
            let Some(ref snap) = rc.snap else {
                return;
            };
            if snap.phase == NetRoomPhase::Racing {
                for r in &mut sess.world.remote_karts {
                    if !snap.members.iter().any(|m| m.slot == r.slot && m.in_race) {
                        r.disconnected = true;
                    }
                }
            }
            let snap_phase = snap.phase;
            let snap_race_id = snap.race_id;
            let snap_server_race_start_us = snap.server_race_start_us;
            let snap_finish_countdown_end_us = snap.finish_countdown_end_us;
            let server_now_us = rc.estimated_server_now_us(now_us, snap);
            if snap_phase == NetRoomPhase::Loading {
                sess.world.hold_for_network_sync();
                sess.world.server_finish_countdown_ms = None;
            } else if snap_phase == NetRoomPhase::Racing && snap_server_race_start_us > 0 {
                let remaining_us = snap_server_race_start_us as i64 - server_now_us;
                sess.world.server_finish_countdown_ms = if snap_finish_countdown_end_us > 0 {
                    let rem_fin_us = snap_finish_countdown_end_us as i64 - server_now_us;
                    Some((rem_fin_us.max(0) / 1000) as u32)
                } else {
                    None
                };

                // Pre-schedule all 4 countdown SFX (`3`, `2`, `1`, `GO!`) at exact local
                // microseconds so every client plays on the identical hardware audio sample
                // (`±0.02 ms` at 48 kHz), completely free of 16.7 ms VSync frame jitter!
                let local_go_us = if rc.clock.has_offset() {
                    rc.clock.server_to_local_us(snap_server_race_start_us)
                } else {
                    now_us as i64 + remaining_us
                };
                if rc.scheduled_audio_race_id != snap_race_id && remaining_us > 20_000 {
                    rc.scheduled_audio_race_id = snap_race_id;
                    rc.scheduled_go_local_us = local_go_us;
                    sess.mixer.cancel_tagged_sfx(COUNTDOWN_SFX_TAG);
                    let count_n = sess.bank.load(&sess.vfs, "sound/fx/etc/count_n").ok();
                    let count_go = sess.bank.load(&sess.vfs, "sound/fx/etc/count_go").ok();
                    if let Some(ref clip_n) = count_n {
                        for step_s in [3i64, 2, 1] {
                            let target_us = local_go_us - step_s * 1_000_000;
                            if target_us > now_us as i64 - 40_000 {
                                sess.mixer.play_sfx_at_us(
                                    clip_n.clone(),
                                    0.9,
                                    0.0,
                                    1.0,
                                    target_us.max(0) as u64,
                                    COUNTDOWN_SFX_TAG,
                                );
                            }
                        }
                    }
                    if let Some(clip_go) = count_go {
                        sess.mixer.play_sfx_at_us(
                            clip_go,
                            1.0,
                            0.0,
                            1.0,
                            local_go_us.max(0) as u64,
                            COUNTDOWN_SFX_TAG,
                        );
                    }
                    sess.world.countdown_audio_scheduled = true;
                } else if rc.scheduled_audio_race_id == snap_race_id && remaining_us > 0 {
                    // Gently keep pending scheduled tones aligned if clock offset refines further.
                    let delta_us = local_go_us - rc.scheduled_go_local_us;
                    if delta_us.abs() >= 100 && delta_us.abs() <= 250_000 {
                        sess.mixer
                            .nudge_pending_tagged_sfx(COUNTDOWN_SFX_TAG, delta_us);
                        rc.scheduled_go_local_us = local_go_us;
                    }
                }

                sess.world
                    .sync_countdown_to_server_remaining_us(remaining_us);
            }
        });
    }

    fn room_post_step(world: &mut RaceWorld) {
        ROOM_CLIENT.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(rc) = borrow.as_mut() else {
                world.pending_remote_bumps.clear();
                world.pending_remote_controls.clear();
                return;
            };
            if rc.snap.is_none() {
                world.pending_remote_bumps.clear();
                world.pending_remote_controls.clear();
                return;
            }

            // Drive active post-load clock calibration burst & high-precision Loading/Countdown
            // probes before signaling `ReportLoaded` to the room barrier!
            let mut report_race_id: Option<u32> = None;
            let ping_interval_ms: u128 = if let Some(ref snap) = rc.snap {
                let is_calibrating = snap.race_id > 0
                    && rc.calibrating_race_id == snap.race_id
                    && rc.reported_loaded_race_id != snap.race_id;
                if is_calibrating {
                    let cal_elapsed_ms = rc
                        .calibrating_started_at
                        .map(|t| t.elapsed().as_millis())
                        .unwrap_or(0);
                    let solo_ready = snap.active_racer_count() <= 1
                        && (rc.clock.samples >= 2 || cal_elapsed_ms >= 500);
                    if rc.clock.is_calibrated() || solo_ready || cal_elapsed_ms >= 2_200 {
                        report_race_id = Some(snap.race_id);
                    }
                    rc.clock.calibration_probe_gap_ms() as u128
                } else if snap.local_in_active_race() && snap.phase == NetRoomPhase::Loading {
                    90
                } else if snap.local_in_active_race()
                    && snap.phase == NetRoomPhase::Racing
                    && snap.server_race_start_us > 0
                {
                    let now_us = rc.local_now_us();
                    let server_now_us = rc.estimated_server_now_us(now_us, snap);
                    if server_now_us < snap.server_race_start_us as i64 {
                        75
                    } else {
                        400
                    }
                } else {
                    400
                }
            } else {
                400
            };

            if let Some(race_id) = report_race_id {
                rc.reported_loaded_race_id = race_id;
                let _ = rc.send_cmd(&RoomCmd::ReportLoaded { race_id });
            }
            if let Some(ref snap) = rc.snap {
                let done_local = world.player_finished || world.phase == RacePhase::Finished;
                if snap.local_in_active_race()
                    && snap.phase == NetRoomPhase::Racing
                    && rc.launched_race_id == snap.race_id
                    && done_local
                    && snap.race_id > 0
                    && rc.reported_finished_race_id != snap.race_id
                {
                    let finish_time_ms = if world.player_finished {
                        world.player_finish_ms.unwrap_or_else(|| world.elapsed_race_ms())
                    } else {
                        u32::MAX
                    };
                    if rc
                        .send_cmd(&RoomCmd::ReportFinished {
                            race_id: snap.race_id,
                            finish_time_ms,
                        })
                        .is_ok()
                    {
                        rc.reported_finished_race_id = snap.race_id;
                    }
                }
            }

            if rc.last_ping_at.elapsed().as_millis() >= ping_interval_ms {
                rc.send_time_sync_probe();
            }

            let has_peers = rc.snap.as_ref().is_some_and(|s| {
                s.local_in_active_race()
                    && s.phase == NetRoomPhase::Racing
                    && s.active_racer_count() > 1
            });
            if !has_peers || rc.launched_race_id == 0 {
                world.pending_remote_bumps.clear();
                world.pending_remote_controls.clear();
                return;
            }
            for bp in world.pending_remote_bumps.drain(..) {
                let bytes = bp.encode();
                rc.send_binary(&bytes);
            }
            for cp in world.pending_remote_controls.drain(..) {
                let bytes = cp.encode();
                rc.send_binary(&bytes);
            }
            let force = world.bumped_last_step;
            let elapsed_ms = rc.last_kart_tx_at.elapsed().as_millis().min(u32::MAX as u128) as u32;
            let server_max_hz = rc
                .snap
                .as_ref()
                .map(|s| s.sync_hz)
                .unwrap_or(kr_net::SYNC_MAX_HZ);
            let nearest_dist = world.nearest_remote_kart_distance_m();
            if let Some(is_half) = rc.tx_sched.poll_adaptive(
                elapsed_ms,
                world.player.speed_kmh,
                world.player.is_drifting,
                world.player.is_boosting(),
                world.player_progress.lap.max(1) as u32,
                world.player_finished,
                force,
                nearest_dist,
                server_max_hz,
            ) {
                rc.last_kart_tx_at = Instant::now();
                let bytes = world.build_local_kart_packet(is_half).encode();
                rc.send_binary(&bytes);
            }
        });
    }

    fn json_escape(s: &str) -> String {
        let mut out = String::with_capacity(s.len() + 2);
        out.push('"');
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => {
                    use std::fmt::Write;
                    let _ = write!(out, "\\u{:04x}", c as u32);
                }
                c => out.push(c),
            }
        }
        out.push('"');
        out
    }

    fn format_graphics_prefs_json(g: &kr_ui::menu_ui::GraphicsSettings) -> String {
        format!(
            "{{\"scale\":{},\"fpsMode\":{},\"msaa\":{},\"aniso\":{},\"gpuBackend\":{},\"workerMode\":{},\"diagOverlay\":{},\"driftKey\":{},\"itemKey\":{}}}",
            json_escape(&g.scale),
            json_escape(&g.fps_mode),
            g.msaa,
            g.aniso,
            json_escape(&g.gpu_backend),
            json_escape(&g.worker_mode),
            if g.diag_overlay { "true" } else { "false" },
            json_escape(&g.drift_key),
            json_escape(&g.item_key),
        )
    }

    fn parse_mode_str(s: &str) -> GameMode {
        match s.to_ascii_lowercase().as_str() {
            "item" | "itemindi" | "item_indi" => GameMode::ItemIndi,
            "speedteam" | "speed_team" => GameMode::SpeedTeam,
            "itemteam" | "item_team" => GameMode::ItemTeam,
            _ => GameMode::SpeedIndi,
        }
    }

    fn mode_to_key(mode: GameMode) -> &'static str {
        match mode {
            GameMode::SpeedIndi | GameMode::TimeAttack => "speed",
            GameMode::ItemIndi => "item",
            GameMode::SpeedTeam => "speedteam",
            GameMode::ItemTeam => "itemteam",
        }
    }

    fn emit_status(cb: &js_sys::Function, kind: &str, payload: &str) {
        let _ = cb.call2(
            &JsValue::NULL,
            &JsValue::from_str(kind),
            &JsValue::from_str(payload),
        );
    }

    fn install_panic_hook() {
        #[cfg(debug_assertions)]
        {
            static INIT: std::sync::Once = std::sync::Once::new();
            INIT.call_once(|| {
                std::panic::set_hook(Box::new(|info| {
                    web_sys::console::error_1(&JsValue::from_str(&format!("panic: {info}")));
                }));
            });
        }
    }

    /// Incremental in-memory VFS loader exposed to browser JavaScript.
    #[wasm_bindgen]
    pub struct KrWebVfs {
        vfs: Vfs,
    }

    #[wasm_bindgen]
    impl KrWebVfs {
        #[wasm_bindgen(constructor)]
        pub fn new(pk_bytes: &[u8]) -> Result<KrWebVfs, JsValue> {
            install_panic_hook();
            let vfs = Vfs::from_pk_bytes(pk_bytes)
                .map_err(|_| JsValue::from_str("Failed to load game catalog"))?;
            Ok(Self { vfs })
        }

        pub fn mount_pack(&mut self, file_name: &str, bytes: &[u8]) -> Result<bool, JsValue> {
            if let Some(vfs_path) = file_name.strip_prefix("vfs:") {
                self.vfs.insert_memory_file(vfs_path, bytes.to_vec());
                return Ok(true);
            }
            self.vfs
                .mount_pack_bytes(file_name, bytes.to_vec())
                .map_err(|_| JsValue::from_str("Failed to load game data"))
        }

        pub fn merge_extra_manifest(&mut self, bytes: &[u8]) -> Result<usize, JsValue> {
            self.vfs
                .merge_extra_manifest(bytes)
                .map_err(|_| JsValue::from_str("Failed to parse expansion manifest"))
        }

        pub fn has_pack(&self, file_name: &str) -> bool {
            self.vfs.has_pack(file_name)
        }

        pub fn missing_packs_for_track(&self, track_id: &str) -> js_sys::Array {
            let catalog = TrackCatalog::load(&self.vfs);
            let arr = js_sys::Array::new();
            for f in missing_packs_for_track_in_vfs(&self.vfs, &catalog, track_id) {
                arr.push(&JsValue::from_str(&f));
            }
            arr
        }

        pub fn list_catalog_json(&self) -> String {
            let track_cat = TrackCatalog::load(&self.vfs);
            let kart_cat = KartCatalog::load(&self.vfs);
            let preferred = track_cat.picker_track_ids(Some(&self.vfs), true);

            let mut json = String::from("{\"tracks\":[");
            for (i, id) in preferred.iter().enumerate() {
                if i > 0 {
                    json.push(',');
                }
                let meta = track_cat.get(id);
                let laps = meta.map(|m| m.laps).unwrap_or(2);
                let diff = meta.map(|m| m.difficulty).unwrap_or(2);
                let folder = meta.map(|m| m.folder.as_str()).unwrap_or(id);
                json.push_str("{\"id\":");
                json.push_str(&json_escape(id));
                json.push_str(",\"folder\":");
                json.push_str(&json_escape(folder));
                json.push_str(",\"laps\":");
                json.push_str(&laps.to_string());
                json.push_str(",\"difficulty\":");
                json.push_str(&diff.to_string());
                json.push('}');
            }
            json.push_str("],\"karts\":[");
            for (i, k) in kart_cat.playable().iter().enumerate() {
                if i > 0 {
                    json.push(',');
                }
                json.push_str("{\"id\":");
                json.push_str(&k.kart_id.to_string());
                json.push_str(",\"folder\":");
                json.push_str(&json_escape(&k.folder));
                json.push_str(",\"grade\":");
                json.push_str(&k.grade.to_string());
                json.push('}');
            }
            json.push_str("]}");
            json
        }

        #[allow(clippy::too_many_arguments)]
        pub fn start_game(
            self,
            canvas_id: &str,
            track_id: &str,
            mode_str: &str,
            speed_type: u8,
            kart_query: &str,
            ai_count: usize,
            gpu_pref: &str,
            fps_mode: &str,
            scale_mode: &str,
            on_status: js_sys::Function,
        ) -> Result<(), JsValue> {
            let win = web_sys::window().ok_or_else(|| JsValue::from_str("missing window"))?;
            let doc = win.document().ok_or_else(|| JsValue::from_str("missing document"))?;
            let el = doc
                .get_element_by_id(canvas_id)
                .ok_or_else(|| JsValue::from_str(&format!("canvas #{canvas_id} not found")))?;
            let canvas: HtmlCanvasElement = el
                .dyn_into::<HtmlCanvasElement>()
                .map_err(|_| JsValue::from_str("target element is not a <canvas>"))?;
            let dpr = win.device_pixel_ratio().max(1.0);
            let raw_w = (canvas.client_width().max(720) as f64 * dpr).round() as u32;
            let raw_h = (canvas.client_height().max(540) as f64 * dpr).round() as u32;
            self.start_engine_target(
                CanvasSurfaceTarget::Html(canvas),
                raw_w,
                raw_h,
                track_id,
                mode_str,
                speed_type,
                kart_query,
                ai_count,
                gpu_pref,
                fps_mode,
                scale_mode,
                on_status,
            )
        }

        #[allow(clippy::too_many_arguments)]
        pub fn start_game_offscreen(
            self,
            offscreen: OffscreenCanvas,
            raw_w: u32,
            raw_h: u32,
            track_id: &str,
            mode_str: &str,
            speed_type: u8,
            kart_query: &str,
            ai_count: usize,
            gpu_pref: &str,
            fps_mode: &str,
            scale_mode: &str,
            on_status: js_sys::Function,
        ) -> Result<(), JsValue> {
            self.start_engine_target(
                CanvasSurfaceTarget::Offscreen(offscreen),
                raw_w.max(320),
                raw_h.max(240),
                track_id,
                mode_str,
                speed_type,
                kart_query,
                ai_count,
                gpu_pref,
                fps_mode,
                scale_mode,
                on_status,
            )
        }

        #[allow(clippy::too_many_arguments)]
        fn start_engine_target(
            self,
            canvas_target: CanvasSurfaceTarget,
            raw_w: u32,
            raw_h: u32,
            track_id: &str,
            mode_str: &str,
            speed_type: u8,
            kart_query: &str,
            ai_count: usize,
            gpu_pref: &str,
            fps_mode: &str,
            scale_mode: &str,
            on_status: js_sys::Function,
        ) -> Result<(), JsValue> {
            let kart_catalog = KartCatalog::load(&self.vfs);
            let (kart_id, kart_folder) = resolve_kart(&kart_catalog, kart_query);
            let mut cfg = RaceConfig {
                track_id: track_id.to_string(),
                mode: parse_mode_str(mode_str),
                speed_type,
                kart_id,
                kart_folder: Some(kart_folder),
                kart_override: None,
                ai_count: ai_count.min(7),
                ai_difficulty_pt: 75,
                laps_override: None,
                skip_countdown: false,
                ..Default::default()
            };
            let mut in_active_race_on_boot = false;
            ROOM_CLIENT.with(|cell| {
                let mut borrow = cell.borrow_mut();
                if let Some(rc) = borrow.as_mut() {
                    if let Some(ref snap) = rc.snap {
                        if snap.local_in_active_race() {
                            cfg = race_config_from_room_snap(
                                snap,
                                &rc.local_name,
                                rc.local_kart_id,
                                &rc.local_kart_folder,
                            );
                            rc.launched_race_id = snap.race_id;
                            in_active_race_on_boot = true;
                        }
                    }
                }
            });

            let render_scale = RenderScale::parse(scale_mode);
            let fps_mode = FpsMode::parse(fps_mode);
            let prefer_60_in_auto = fps_mode == FpsMode::AutoPrefer60;
            let is_macos = HOST_IS_MACOS.with(|c| c.get());
            let (init_w, init_h) = render_scale.cap_dimensions(raw_w, raw_h, false, is_macos, false, false);
            canvas_target.set_size(init_w, init_h);

            let gpu_pref_s = gpu_pref.to_string();
            let target_for_init = canvas_target.clone();
            let vfs_for_init = self.vfs;
            let cfg_for_init = cfg;

            let engine = WebEngine {
                raw_size: (raw_w, raw_h),
                pending_size: (init_w, init_h),
                fps_mode,
                prefer_60_in_auto,
                render_scale,
                is_macos,
                is_amd_gpu: false,
                is_intel_gpu: false,
                raf_pending: false,
                canvas_target,
                on_status: on_status.clone(),
                gpu: None,
                surface: None,
                surface_cfg: None,
                view_format: None,
                depth_view: None,
                session: None,
                backend_name: "initializing",
                input: InputState::default(),
                touch_input: InputState::default(),
                last_input_sab_read_idx: 0,
                last_input_sab_resync_gen: 0,
                last_input_sab_ui_active: true,
                boot_instant: Instant::now(),
                last_tick: Instant::now(),
                accum_us: 0,
                display_clock: DisplayClock::new(),
                frame_divider: FrameDivider::new(),
                fps_window_start: Instant::now(),
                fps_window_frames: 0,
                ema_work_ms: 2.0,
                max_step_us: 0,
                max_acq_us: 0,
                max_ren_us: 0,
                max_pres_us: 0,
                resize_count: 0,
                outdated_count: 0,
                timeout_count: 0,
                loading_packs: false,
                loading_char_packs: false,
                loading_track_previews: false,
                requested_track_previews: std::collections::HashSet::new(),
                session_blocked_reason: None,
                pending_room_cfg: None,
                pending_compile_cfg: None,
                race_transition: None,
                transition_counter: 0,
                warm_frames_remaining: 0,
                initial_boot_ready_pending: false,
                cursor_pos: (0.0, 0.0),
                left_mouse_down: false,
                campaign_overlay_open: false,
                launch_gen: 0,
                mission_hud_last_emit_ms: 0,
                mission_result_emitted: false,
                last_room_chat_json: String::new(),
                last_room_unicode_json: String::new(),
                pending_bgm_decode: None,
            };

            install_persistent_raf_loop();
            ENGINE.with(|cell| {
                *cell.borrow_mut() = Some(engine);
            });
            emit_status(&on_status, "loading", "Entering Boom Hill...");

            spawn_local(async move {
                let res = create_web_gpu_and_session(
                    target_for_init,
                    vfs_for_init,
                    cfg_for_init,
                    gpu_pref_s,
                    (init_w, init_h),
                    is_macos,
                    in_active_race_on_boot,
                )
                .await;
                send_web_event(WebEvent::SessionReady(res));
            });
            Ok(())
        }
    }

    fn resolve_kart(catalog: &KartCatalog, query: &str) -> (i16, String) {
        if let Some(e) = catalog.find(query) {
            return (e.kart_id, e.folder.clone());
        }
        let fallback_id = query.parse::<i16>().unwrap_or(0).clamp(0, 1000);
        let fallback_folder = catalog
            .by_id(fallback_id)
            .map(|e| e.folder.clone())
            .unwrap_or_else(|| "practice0".to_string());
        (fallback_id, fallback_folder)
    }

    #[wasm_bindgen]
    pub fn kr_web_reload(
        track_id: &str,
        mode_str: &str,
        speed_type: u8,
        kart_query: &str,
        ai_count: usize,
    ) {
        send_web_event(WebEvent::RequestConfig {
                    track_id: track_id.to_string(),
                    mode_str: mode_str.to_string(),
                    speed_type,
                    kart_query: kart_query.to_string(),
                    ai_count: ai_count.min(7),
                });
    }

    #[wasm_bindgen]
    pub fn kr_web_unlock_audio() {
        // AudioContext lifecycle is driven synchronously by JS WebAudio (`kr_web_mix_audio`)
        // inside browser user-gesture handlers; keep this export for backwards compatibility.
    }

    /// Mixes stereo PCM frames from the active Rust `AudioMixer` directly into browser WebAudio
    /// output channels (`out_l`, `out_r`). Returns the active voice count.
    #[wasm_bindgen]
    pub fn kr_web_mix_audio(out_l: &mut [f32], out_r: &mut [f32], sample_rate: u32) -> u32 {
        let frames = out_l.len().min(out_r.len());
        if frames == 0 || sample_rate == 0 {
            out_l.fill(0.0);
            out_r.fill(0.0);
            return 0;
        }
        let now_us = ROOM_CLIENT.with(|c| c.borrow().as_ref().map(|rc| rc.local_now_us()));
        ACTIVE_MIXER.with(|cell| {
            let borrow = cell.borrow();
            let Some(mixer) = borrow.as_ref() else {
                out_l.fill(0.0);
                out_r.fill(0.0);
                return 0;
            };
            AUDIO_MIX_SCRATCH.with(|scratch_cell| {
                let mut scratch = scratch_cell.borrow_mut();
                let needed = frames * 2;
                if scratch.len() != needed {
                    scratch.resize(needed, 0.0);
                }
                mixer.mix_stereo_frames_at(&mut scratch[..needed], sample_rate, now_us);
                for i in 0..frames {
                    out_l[i] = scratch[i * 2];
                    out_r[i] = scratch[i * 2 + 1];
                }
            });
            mixer.active_voice_count() as u32
        })
    }

    /// Zero-copy stereo mix into persistent WASM planar buffers (`AUDIO_OUT_L` / `AUDIO_OUT_R`).
    /// JS reads directly from `wasm.memory.buffer` at `kr_web_audio_out_l_ptr()` / `_r_ptr()`
    /// with ZERO per-callback `wasm-bindgen` malloc/free! `lead_us` offsets scheduled SFX timestamps
    /// by the ring buffer's queued duration so multiplayer countdown audio remains sample-accurate.
    #[wasm_bindgen]
    pub fn kr_web_mix_audio_into_buf(frames: usize, sample_rate: u32, lead_us: u32) -> u32 {
        if frames == 0 || sample_rate == 0 {
            return 0;
        }
        let now_us = ROOM_CLIENT.with(|c| {
            c.borrow()
                .as_ref()
                .map(|rc| rc.local_now_us().saturating_add(lead_us as u64))
        });
        AUDIO_OUT_L.with(|l_cell| {
            AUDIO_OUT_R.with(|r_cell| {
                let mut out_l = l_cell.borrow_mut();
                let mut out_r = r_cell.borrow_mut();
                if out_l.len() < frames {
                    out_l.resize(frames, 0.0);
                }
                if out_r.len() < frames {
                    out_r.resize(frames, 0.0);
                }
                ACTIVE_MIXER.with(|cell| {
                    let borrow = cell.borrow();
                    let Some(mixer) = borrow.as_ref() else {
                        out_l[..frames].fill(0.0);
                        out_r[..frames].fill(0.0);
                        return 0;
                    };
                    AUDIO_MIX_SCRATCH.with(|scratch_cell| {
                        let mut scratch = scratch_cell.borrow_mut();
                        let needed = frames * 2;
                        if scratch.len() < needed {
                            scratch.resize(needed, 0.0);
                        }
                        mixer.mix_stereo_frames_at(&mut scratch[..needed], sample_rate, now_us);
                        for i in 0..frames {
                            out_l[i] = scratch[i * 2];
                            out_r[i] = scratch[i * 2 + 1];
                        }
                    });
                    mixer.active_voice_count() as u32
                })
            })
        })
    }

    #[wasm_bindgen]
    pub fn kr_web_audio_out_l_ptr() -> *const f32 {
        AUDIO_OUT_L.with(|c| c.borrow().as_ptr())
    }

    #[wasm_bindgen]
    pub fn kr_web_audio_out_r_ptr() -> *const f32 {
        AUDIO_OUT_R.with(|c| c.borrow().as_ptr())
    }

    #[wasm_bindgen]
    pub fn kr_web_audio_voice_count() -> u32 {
        ACTIVE_MIXER.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|m| m.active_voice_count() as u32)
                .unwrap_or(0)
        })
    }

    #[wasm_bindgen]
    pub fn kr_web_audio_bgm_active() -> bool {
        ACTIVE_MIXER.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|m| m.is_bgm_playing())
                .unwrap_or(false)
        })
    }

    #[wasm_bindgen]
    pub fn kr_web_toggle_menu() {
        send_web_event(WebEvent::ToggleMenu);
    }

    #[wasm_bindgen]
    pub fn kr_web_set_perf(fps_mode: &str, scale_mode: &str) {
        let fps = FpsMode::parse(fps_mode);
        let scale = RenderScale::parse(scale_mode);
        send_web_event(WebEvent::SetPerf { fps, scale });
    }

    fn send_room_cmd(cmd: &RoomCmd) -> Result<(), JsValue> {
        ROOM_CLIENT.with(|cell| {
            let borrow = cell.borrow();
            let rc = borrow
                .as_ref()
                .ok_or_else(|| JsValue::from_str("Not connected to a room"))?;
            rc.send_cmd(cmd)
        })
    }

    #[wasm_bindgen]
    pub fn kr_web_room_connect(
        ws_url: &str,
        room_code: &str,
        player_name: &str,
        kart_folder: &str,
        kart_id: i16,
        on_room_msg: js_sys::Function,
    ) -> Result<(), JsValue> {
        kr_web_room_disconnect();
        SESSION_BLOCKED_REASON.with(|c| {
            *c.borrow_mut() = None;
        });

        let ws = WebSocket::new(ws_url)?;
        ws.set_binary_type(BinaryType::Arraybuffer);

        let clean_name = if player_name.trim().is_empty() {
            "WebRacer".to_string()
        } else {
            player_name.trim().to_string()
        };
        let clean_folder = if kart_folder.trim().is_empty() {
            "practice0".to_string()
        } else {
            kart_folder.trim().to_string()
        };
        let clean_char = INITIAL_PROFILE.with(|c| {
            c.borrow()
                .as_ref()
                .map(|p| p.equipped_char.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "dao".to_string())
        });
        let clean_code = room_code.trim();
        let initial_join = if clean_code.is_empty() {
            None
        } else {
            Some(RoomCmd::CreateOrJoin {
                room_code: Some(clean_code.to_string()),
                name: clean_name.clone(),
                kart_id,
                kart_folder: clean_folder.clone(),
                char_name: clean_char.clone(),
                room_name: None,
                password: None,
            })
        };

        let on_open = Closure::<dyn FnMut()>::new(move || {
            let mut cb_out: Option<js_sys::Function> = None;
            let mut ping_bytes: Option<Vec<u8>> = None;
            let mut ws_clone: Option<WebSocket> = None;
            ROOM_CLIENT.with(|cell| {
                let mut borrow = cell.borrow_mut();
                if let Some(rc) = borrow.as_mut() {
                    if let Some(ref join_cmd) = initial_join {
                        let _ = rc.send_cmd(join_cmd);
                    }
                    let _ = rc.send_cmd(&RoomCmd::ListRooms);
                    ping_bytes = Some(
                        UdpTimeSyncUsReq {
                            client_send_us: rc.local_now_us(),
                        }
                        .encode(),
                    );
                    ws_clone = Some(rc.ws.clone());
                    cb_out = Some(rc.on_room_msg.clone());
                }
            });
            send_web_event(WebEvent::WsConnected(true));
            if let (Some(w), Some(bytes)) = (ws_clone, ping_bytes) {
                let _ = w.send_with_u8_array(&bytes);
            }
            if let Some(cb) = cb_out {
                emit_status(&cb, "ws_open", "");
            }
        });
        ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));

        let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |ev: MessageEvent| {
            let data = ev.data();
            if let Some(txt) = data.as_string() {
                let mut cb_out: Option<js_sys::Function> = None;
                let mut launch_cfg: Option<RaceConfig> = None;
                let mut ui_event: Option<WebEvent> = None;
                ROOM_CLIENT.with(|cell| {
                    let mut borrow = cell.borrow_mut();
                    let Some(rc) = borrow.as_mut() else {
                        return;
                    };
                    cb_out = Some(rc.on_room_msg.clone());
                    match RoomServerMsg::from_json(&txt) {
                        Some(RoomServerMsg::Snapshot(snap)) => {
                            let now_us = rc.local_now_us();
                            rc.snap_local_us = now_us;
                            let should_auto_launch = snap.local_in_active_race()
                                && snap.race_id != rc.launched_race_id;
                            if should_auto_launch {
                                let has_proxy = has_web_engine();
                                if has_proxy {
                                    rc.launched_race_id = snap.race_id;
                                    rc.calibrating_race_id = 0;
                                    rc.calibrating_started_at = None;
                                    rc.reported_loaded_race_id = 0;
                                    rc.reported_finished_race_id = 0;
                                    rc.scheduled_audio_race_id = 0;
                                    launch_cfg = Some(race_config_from_room_snap(
                                        &snap,
                                        &rc.local_name,
                                        rc.local_kart_id,
                                        &rc.local_kart_folder,
                                    ));
                                }
                            } else if !snap.local_in_active_race() {
                                rc.launched_race_id = 0;
                                rc.calibrating_race_id = 0;
                                rc.calibrating_started_at = None;
                                rc.reported_loaded_race_id = 0;
                                rc.reported_finished_race_id = 0;
                                rc.scheduled_audio_race_id = 0;
                                ACTIVE_MIXER.with(|m| {
                                    if let Some(mixer) = m.borrow().as_ref() {
                                        mixer.cancel_tagged_sfx(COUNTDOWN_SFX_TAG);
                                    }
                                });
                            }
                            ui_event = Some(WebEvent::RoomSnapshot(snap.clone()));
                            rc.snap = Some(snap);
                        }
                        Some(RoomServerMsg::RoomList { rooms }) => {
                            rc.rooms = rooms.clone();
                            ui_event = Some(WebEvent::RoomList { rooms });
                        }
                        Some(RoomServerMsg::Chat { slot, text, .. }) => {
                            ui_event = Some(WebEvent::RoomChat { slot, text });
                        }
                        Some(RoomServerMsg::Kicked { reason }) => {
                            rc.snap = None;
                            rc.launched_race_id = 0;
                            if reason.to_ascii_lowercase().contains("already active") {
                                SESSION_BLOCKED_REASON.with(|c| {
                                    *c.borrow_mut() = Some(reason.clone());
                                });
                                if let Some(ref cb) = cb_out {
                                    emit_status(cb, "session_blocked", &reason);
                                }
                                ui_event = Some(WebEvent::SessionBlocked(reason));
                            } else {
                                ui_event = Some(WebEvent::KickedFromRoom(reason));
                            }
                        }
                        Some(RoomServerMsg::Error { message }) => {
                            ui_event = Some(WebEvent::RoomError(message));
                        }
                        None => {}
                    }
                });
                if let Some(ev) = ui_event {
                    send_web_event(ev);
                }
                if let Some(cfg) = launch_cfg {
                    send_web_event(WebEvent::LaunchRoomConfig(cfg));
                }
                if let Some(cb) = cb_out {
                    emit_status(&cb, "room", &txt);
                }
                return;
            }

            if let Ok(abuf) = data.dyn_into::<js_sys::ArrayBuffer>() {
                let bytes = js_sys::Uint8Array::new(&abuf).to_vec();
                if let Some((slot, payload)) = unpack_relay_frame(&bytes) {
                    if let Some(pkt) = NetPacket::decode_datagram(payload) {
                        ROOM_CLIENT.with(|cell| {
                            let mut borrow = cell.borrow_mut();
                            let Some(rc) = borrow.as_mut() else {
                                return;
                            };
                            match pkt {
                                NetPacket::TimeSyncUsResp(r) if slot == SERVER_SENDER_SLOT => {
                                    let now_us = rc.local_now_us();
                                    rc.clock.record_reply_us(
                                        r.client_send_us,
                                        r.server_time_us,
                                        now_us,
                                    );
                                    if let Some(ref snap) = rc.snap {
                                        let solo_ready = snap.active_racer_count() <= 1
                                            && rc.clock.samples >= 2;
                                        if snap.race_id > 0
                                            && rc.calibrating_race_id == snap.race_id
                                            && rc.reported_loaded_race_id != snap.race_id
                                            && (rc.clock.is_calibrated() || solo_ready)
                                        {
                                            let rid = snap.race_id;
                                            rc.reported_loaded_race_id = rid;
                                            let _ = rc.send_cmd(&RoomCmd::ReportLoaded {
                                                race_id: rid,
                                            });
                                        }
                                    }
                                }
                                NetPacket::TimeSyncResp(r) if slot == SERVER_SENDER_SLOT => {
                                    let now_ms = (rc.local_now_us() / 1000) as u32;
                                    rc.clock.record_reply(
                                        r.client_send_ms,
                                        r.server_time_ms,
                                        now_ms,
                                    );
                                }
                                NetPacket::Kart(kp) => {
                                    if rc.pending_kart_pkts.len() < 128 {
                                        rc.pending_kart_pkts.push((slot, kp));
                                    }
                                }
                                NetPacket::KartBump(bp) => {
                                    if rc.pending_bump_pkts.len() < 32 {
                                        rc.pending_bump_pkts.push((slot, bp));
                                    }
                                }
                                NetPacket::Control(cp) => {
                                    if rc.pending_control_pkts.len() < 64 {
                                        rc.pending_control_pkts.push((slot, cp));
                                    }
                                }
                                _ => {}
                            }
                        });
                    }
                }
            }
        });
        ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));

        let on_close = Closure::<dyn FnMut(CloseEvent)>::new(move |ev: CloseEvent| {
            let reason = if ev.reason().is_empty() {
                format!("code {}", ev.code())
            } else {
                ev.reason()
            };
            let cb_out = ROOM_CLIENT.with(|cell| {
                let mut borrow = cell.borrow_mut();
                borrow.take().map(|rc| rc.on_room_msg)
            });
            send_web_event(WebEvent::WsConnected(false));
            if let Some(cb) = cb_out {
                emit_status(&cb, "ws_closed", &reason);
            }
        });
        ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));

        // Per WHATWG WebSocket spec, `onerror` dispatches a plain `Event` (not `ErrorEvent`).
        // Typing it as `ErrorEvent` and calling `ev.message()` throws `TypeError: Illegal invocation`
        // inside the Dedicated Worker, triggering `worker.onerror` -> permanent main-thread fallback!
        let on_error = Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
            let msg = js_sys::Reflect::get(&ev, &JsValue::from_str("message"))
                .ok()
                .and_then(|v| v.as_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "websocket connection error".to_string());
            let cb_out = ROOM_CLIENT.with(|cell| cell.borrow().as_ref().map(|rc| rc.on_room_msg.clone()));
            if let Some(cb) = cb_out {
                emit_status(&cb, "ws_error", &msg);
            }
        });
        ws.set_onerror(Some(on_error.as_ref().unchecked_ref()));

        let now = Instant::now();
        ROOM_CLIENT.with(|cell| {
            *cell.borrow_mut() = Some(WasmRoomClient {
                ws,
                on_room_msg,
                clock: ClockSync::default(),
                tx_sched: NetSendScheduler::default(),
                started_at: now,
                last_ping_at: now,
                last_kart_tx_at: now,
                snap: None,
                snap_local_us: 0,
                launched_race_id: 0,
                calibrating_race_id: 0,
                calibrating_started_at: None,
                reported_loaded_race_id: 0,
                reported_finished_race_id: 0,
                scheduled_audio_race_id: 0,
                scheduled_go_local_us: 0,
                local_name: clean_name,
                local_kart_id: kart_id,
                local_kart_folder: clean_folder,
                local_char_name: clean_char,
                rooms: Vec::new(),
                pending_kart_pkts: Vec::with_capacity(16),
                pending_bump_pkts: Vec::with_capacity(8),
                pending_control_pkts: Vec::with_capacity(8),
                _on_open: on_open,
                _on_message: on_message,
                _on_close: on_close,
                _on_error: on_error,
            });
        });
        Ok(())
    }

    #[wasm_bindgen]
    pub fn kr_web_room_ping_clock() {
        ROOM_CLIENT.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(rc) = borrow.as_mut() else {
                return;
            };
            if rc.ws.ready_state() != WebSocket::OPEN {
                return;
            }
            let min_gap_ms: u128 = if let Some(ref snap) = rc.snap {
                let is_calibrating = snap.race_id > 0
                    && rc.calibrating_race_id == snap.race_id
                    && rc.reported_loaded_race_id != snap.race_id;
                if is_calibrating {
                    rc.clock.calibration_probe_gap_ms() as u128
                } else if snap.phase == NetRoomPhase::Loading {
                    90
                } else {
                    400
                }
            } else {
                400
            };
            if rc.last_ping_at.elapsed().as_millis() >= min_gap_ms {
                rc.send_time_sync_probe();
            }
        });
    }

    #[wasm_bindgen]
    pub fn kr_web_room_sync_stats() -> String {
        ROOM_CLIENT.with(|cell| {
            let borrow = cell.borrow();
            let Some(rc) = borrow.as_ref() else {
                return "{}".to_string();
            };
            format!(
                "{{\"rttUs\":{},\"bestRttUs\":{},\"offsetUs\":{:.1},\"samples\":{},\"calibrated\":{}}}",
                rc.clock.rtt_us,
                rc.clock.best_rtt_us,
                rc.clock.offset_us,
                rc.clock.samples,
                if rc.clock.is_calibrated() { "true" } else { "false" }
            )
        })
    }

    /// Starts the clean post-load idle microsecond clock calibration burst after all `.rho` packs,
    /// audio PCM buffers, and warm-up GPU frames have completed. `ReportLoaded` is sent once
    /// `ClockSync::is_calibrated()` locks onto minimum-RTT samples (typically ~150 ms on LAN).
    fn begin_post_load_clock_calibration() {
        ROOM_CLIENT.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(rc) = borrow.as_mut() else {
                return;
            };
            let Some(ref snap) = rc.snap else {
                return;
            };
            if snap.race_id > 0
                && rc.launched_race_id == snap.race_id
                && rc.reported_loaded_race_id != snap.race_id
                && rc.calibrating_race_id != snap.race_id
            {
                let rid = snap.race_id;
                rc.calibrating_race_id = rid;
                rc.calibrating_started_at = Some(Instant::now());
                // Discard noisy RTT samples captured during HTTP pack downloads (while preserving
                // the clean pre-download Waiting Room baseline offset inside `ClockSync`) and run
                // a clean microsecond probe burst while the network & worker thread are idle!
                rc.clock.reset_for_calibration();
                rc.send_time_sync_probe();
            }
        });
    }

    #[wasm_bindgen]
    pub fn kr_web_room_disconnect() {
        ROOM_CLIENT.with(|cell| {
            if let Some(rc) = cell.borrow_mut().take() {
                rc.ws.set_onopen(None);
                rc.ws.set_onmessage(None);
                rc.ws.set_onclose(None);
                rc.ws.set_onerror(None);
                let _ = rc.ws.close();
            }
        });
    }

    #[wasm_bindgen]
    pub fn kr_web_room_update_settings(
        track_id: &str,
        mode_str: &str,
        speed_type: u8,
        ai_count: usize,
    ) -> Result<(), JsValue> {
        send_room_cmd(&RoomCmd::UpdateSettings(RoomSettings {
            track_id: track_id.to_string(),
            mode: mode_str.to_string(),
            speed_type: speed_type.min(5),
            ai_count: ai_count.min(7),
        }))
    }

    #[wasm_bindgen]
    pub fn kr_web_room_update_member(
        player_name: &str,
        kart_folder: &str,
        kart_id: i16,
        ready: bool,
    ) -> Result<(), JsValue> {
        ROOM_CLIENT.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let rc = borrow
                .as_mut()
                .ok_or_else(|| JsValue::from_str("Not connected to a room"))?;
            if !player_name.trim().is_empty() {
                rc.local_name = player_name.trim().to_string();
            }
            if !kart_folder.trim().is_empty() {
                rc.local_kart_folder = kart_folder.trim().to_string();
            }
            rc.local_kart_id = kart_id;
            rc.send_cmd(&RoomCmd::UpdateMember {
                name: Some(rc.local_name.clone()),
                kart_id: Some(kart_id),
                kart_folder: Some(rc.local_kart_folder.clone()),
                char_name: None,
                ready: Some(ready),
                team: None,
            })
        })
    }

    #[wasm_bindgen]
    pub fn kr_web_room_transfer_owner(target_slot: u8) -> Result<(), JsValue> {
        send_room_cmd(&RoomCmd::TransferOwner { target_slot })
    }

    #[wasm_bindgen]
    pub fn kr_web_room_kick(target_slot: u8) -> Result<(), JsValue> {
        send_room_cmd(&RoomCmd::KickMember { target_slot })
    }

    #[wasm_bindgen]
    pub fn kr_web_room_start_race() -> Result<(), JsValue> {
        send_room_cmd(&RoomCmd::StartRace)
    }

    #[wasm_bindgen]
    pub fn kr_web_room_return_lobby() -> Result<(), JsValue> {
        send_room_cmd(&RoomCmd::ReturnToLobby)
    }

    #[wasm_bindgen]
    pub fn kr_web_set_touch_input(
        throttle: bool,
        brake: bool,
        left: bool,
        right: bool,
        drift: bool,
        item_or_boost: bool,
        reset: bool,
    ) {
        let mut st = InputState {
            throttle,
            brake,
            drift,
            item_or_boost,
            reset,
            ..Default::default()
        };
        if left {
            st.set_left(true);
        }
        if right {
            st.set_right(true);
        }
        send_web_event(WebEvent::TouchInput(st));
    }

    #[wasm_bindgen]
    pub fn kr_web_apply_profile_json(json: &str) {
        let Some(prof) = kr_store::PlayerProfile::from_json(json) else {
            return;
        };
        INITIAL_PROFILE.with(|c| {
            *c.borrow_mut() = Some(prof.clone());
        });
        ROOM_CLIENT.with(|c| {
            if let Some(rc) = c.borrow_mut().as_mut() {
                rc.local_name = prof.username.clone();
                rc.local_kart_id = prof.equipped_kart_id;
                rc.local_kart_folder = prof.equipped_kart_folder.clone();
                rc.local_char_name = prof.equipped_char.clone();
                let _ = rc.send_cmd(&RoomCmd::UpdateMember {
                    name: Some(prof.username.clone()),
                    kart_id: Some(prof.equipped_kart_id),
                    kart_folder: Some(prof.equipped_kart_folder.clone()),
                    char_name: Some(prof.equipped_char.clone()),
                    ready: None,
                    team: None,
                });
            }
        });
        send_web_event(WebEvent::ProfileUpdated(prof));
    }

    #[wasm_bindgen]
    pub fn kr_web_apply_leaderboard_json(json: &str) {
        let Some(lb) = kr_store::TrackLeaderboard::from_json(json) else {
            return;
        };
        send_web_event(WebEvent::LeaderboardUpdated(lb));
    }

    #[wasm_bindgen]
    pub fn kr_web_shop_error(msg: &str) {
        send_web_event(WebEvent::RoomError(msg.to_string()));
    }

    #[wasm_bindgen]
    pub fn kr_web_start_mission(mission_json: &str) -> Result<(), JsValue> {
        let mcfg = kr_game::MissionConfig::from_json(mission_json)
            .map_err(|e| JsValue::from_str(&e))?;
        send_web_event(WebEvent::StartMission(mcfg));
        Ok(())
    }

    #[wasm_bindgen]
    pub fn kr_web_return_to_lobby() {
        send_web_event(WebEvent::ReturnToLobby);
    }

    #[wasm_bindgen]
    pub fn kr_web_set_campaign_open(open: bool) {
        send_web_event(WebEvent::SetCampaignOverlayOpen(open));
    }

    #[wasm_bindgen]
    pub fn kr_web_set_lang(lang: &str) {
        let canon = kr_ui::ui_i18n::normalize_lang(lang).to_string();
        INITIAL_LANG.with(|c| *c.borrow_mut() = canon.clone());
        kr_ui::ui_i18n::set_hud_lang(&canon);
        send_web_event(WebEvent::SetLang(canon));
    }

    #[wasm_bindgen]
    pub fn kr_web_send_chat(text: &str) {
        let owned = text.to_string();
        send_web_event(WebEvent::SendDomChat(owned));
    }

    #[wasm_bindgen]
    pub fn kr_web_set_chat_focused(focused: bool) {
        send_web_event(WebEvent::SetChatFocused(focused));
    }

    #[wasm_bindgen]
    pub fn kr_web_set_room_modal_fields(
        name: Option<String>,
        password: Option<String>,
        focus_password: Option<bool>,
    ) {
        send_web_event(WebEvent::SetRoomModalFields {
            name,
            password,
            focus_password,
        });
    }

    #[wasm_bindgen]
    pub fn kr_web_submit_room_modal() {
        send_web_event(WebEvent::SubmitRoomModal);
    }

    #[wasm_bindgen]
    pub fn kr_web_cancel_room_modal() {
        send_web_event(WebEvent::CancelRoomModal);
    }

    /// STRICTLY DEV-ONLY (`dev_debug_hooks` feature, OFF by default & blocked by `build_web.sh`
    /// in production builds!) — teleports the local kart to `(x, y, z)` facing `(fx, fy)` for
    /// rapid mid-track verification without driving full laps.
    #[cfg(feature = "dev_debug_hooks")]
    #[wasm_bindgen]
    pub fn kr_web_debug_teleport(
        x: f32,
        y: f32,
        z: f32,
        fx: f32,
        fy: f32,
        speed_kmh: f32,
        grant_n2o: u8,
    ) -> bool {
        ENGINE.with(|cell| {
            let Ok(mut guard) = cell.try_borrow_mut() else {
                return false;
            };
            let Some(eng) = guard.as_mut() else {
                return false;
            };
            let Some(sess) = eng.session.as_mut() else {
                return false;
            };
            sess.world.debug_teleport_player(
                glam::Vec3::new(x, y, z),
                glam::Vec3::new(fx, fy, 0.0),
                speed_kmh,
                grant_n2o,
            );
            true
        })
    }

    /// STRICTLY DEV-ONLY (`dev_debug_hooks` feature, OFF in production) — teleports to course section `sec_idx`.
    #[cfg(feature = "dev_debug_hooks")]
    #[wasm_bindgen]
    pub fn kr_web_debug_teleport_section(
        sec_idx: u32,
        offset_m: f32,
        speed_kmh: f32,
        grant_n2o: u8,
    ) -> bool {
        ENGINE.with(|cell| {
            let Ok(mut guard) = cell.try_borrow_mut() else {
                return false;
            };
            let Some(eng) = guard.as_mut() else {
                return false;
            };
            let Some(sess) = eng.session.as_mut() else {
                return false;
            };
            sess.world
                .debug_teleport_to_section(sec_idx as usize, offset_m, speed_kmh, grant_n2o)
        })
    }

    /// STRICTLY DEV-ONLY (`dev_debug_hooks` feature, OFF in production) — teleports `lead_m` ahead of `warpnext`.
    #[cfg(feature = "dev_debug_hooks")]
    #[wasm_bindgen]
    pub fn kr_web_debug_teleport_before_warp(lead_m: f32, speed_kmh: f32) -> bool {
        ENGINE.with(|cell| {
            let Ok(mut guard) = cell.try_borrow_mut() else {
                return false;
            };
            let Some(eng) = guard.as_mut() else {
                return false;
            };
            let Some(sess) = eng.session.as_mut() else {
                return false;
            };
            sess.world.debug_teleport_before_warp(lead_m, speed_kmh)
        })
    }

    /// STRICTLY DEV-ONLY (`dev_debug_hooks` feature, OFF in production) — returns live JSON telemetry.
    #[cfg(feature = "dev_debug_hooks")]
    #[wasm_bindgen]
    pub fn kr_web_debug_state_json() -> String {
        ENGINE.with(|cell| {
            let Ok(guard) = cell.try_borrow() else {
                return String::new();
            };
            let Some(eng) = guard.as_ref() else {
                return String::new();
            };
            let Some(sess) = eng.session.as_ref() else {
                return String::new();
            };
            let w = &sess.world;
            let p = &w.player;
            let pr = &w.player_progress;
            let wp = &w.player_warp;
            format!(
                "{{\"trackId\":{},\"pos\":[{:.2},{:.2},{:.2}],\"fwd\":[{:.3},{:.3},{:.3}],\"speedKmh\":{:.1},\"lap\":{},\"secId\":{},\"secS\":{:.1},\"totalProgress\":{:.1},\"respawnCount\":{},\"wrongWay\":{},\"onGround\":{},\"wall\":{},\"warpPhase\":{:?},\"warpElapsedMs\":{},\"hideHud\":{},\"cutCam\":{},\"fade\":{:.2},\"lb\":{:.2},\"n2o\":{}}}",
                json_escape(&w.config.track_id),
                p.pos.x,
                p.pos.y,
                p.pos.z,
                p.forward.x,
                p.forward.y,
                p.forward.z,
                p.speed_kmh,
                pr.lap,
                pr.section_id,
                pr.section_progress,
                pr.total_progress,
                w.respawn_count,
                if pr.is_wrong_way { "true" } else { "false" },
                if p.on_ground { "true" } else { "false" },
                if p.last_ground_is_wall { "true" } else { "false" },
                format!("{:?}", wp.phase),
                wp.elapsed_ms,
                if wp.hide_hud() { "true" } else { "false" },
                if wp.use_cutscene_camera() { "true" } else { "false" },
                wp.fade_black_alpha(),
                wp.letterbox_progress(),
                p.n2o_stock,
            )
        })
    }

    fn is_dom_text_input_focused() -> bool {
        web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.active_element())
            .is_some_and(|el| {
                let tag = el.tag_name();
                tag.eq_ignore_ascii_case("INPUT") || tag.eq_ignore_ascii_case("TEXTAREA")
            })
    }

    struct ReadyBundle {
        gpu: KrGpu,
        surface: wgpu::Surface<'static>,
        surface_cfg: wgpu::SurfaceConfiguration,
        view_format: Option<wgpu::TextureFormat>,
        depth_view: wgpu::TextureView,
        session: KartRiderSession,
        backend_name: &'static str,
        adapter_name: String,
        adapter_type: &'static str,
        adapter_driver: String,
        adapter_driver_info: String,
        gl_diag_json: Option<String>,
        is_amd_gpu: bool,
        is_intel_gpu: bool,
    }

    enum WebEvent {
        SessionReady(Result<ReadyBundle, String>),
        RequestConfig {
            track_id: String,
            mode_str: String,
            speed_type: u8,
            kart_query: String,
            ai_count: usize,
        },
        LaunchRoomConfig(RaceConfig),
        PacksReady {
            launch_gen: u64,
            cfg: RaceConfig,
            packs: Vec<(String, Vec<u8>)>,
        },
        BgmPacksReady {
            launch_gen: u64,
            packs: Vec<(String, Vec<u8>)>,
        },
        CharPacksReady(Vec<(String, Vec<u8>)>),
        TrackPreviewsReady(Vec<(String, Vec<u8>)>),
        PacksFailed {
            launch_gen: u64,
            err: String,
        },
        ToggleMenu,
        TouchInput(InputState),
        SetPerf {
            fps: FpsMode,
            scale: RenderScale,
        },
        WsConnected(bool),
        RoomSnapshot(RoomSnapshot),
        RoomList {
            rooms: Vec<RoomListing>,
        },
        RoomChat {
            slot: u8,
            text: String,
        },
        RoomError(String),
        KickedFromRoom(String),
        SessionBlocked(String),
        ProfileUpdated(kr_store::PlayerProfile),
        LeaderboardUpdated(kr_store::TrackLeaderboard),
        StartMission(kr_game::MissionConfig),
        ReturnToLobby,
        SetCampaignOverlayOpen(bool),
        SetLang(String),
        SendDomChat(String),
        SetChatFocused(bool),
        SetRoomModalFields {
            name: Option<String>,
            password: Option<String>,
            focus_password: Option<bool>,
        },
        SubmitRoomModal,
        CancelRoomModal,
    }

    struct RaceTransitionState {
        track_id: String,
        mode_label: &'static str,
        art_index: u8,
        started_at: Instant,
        min_hold_ms: u64,
        scene_compiled: bool,
        calibration_started: bool,
        net_race_id: u32,
        last_emitted_stage: u8,
        last_emitted_note: String,
    }

    struct PendingBgmDecode {
        launch_gen: u64,
        expected_track_id: String,
        path: String,
        decoder: kr_audio::IncrementalAudioDecoder,
    }

    struct WebEngine {
        raw_size: (u32, u32),
        pending_size: (u32, u32),
        fps_mode: FpsMode,
        prefer_60_in_auto: bool,
        render_scale: RenderScale,
        is_macos: bool,
        is_amd_gpu: bool,
        is_intel_gpu: bool,
        raf_pending: bool,
        canvas_target: CanvasSurfaceTarget,
        on_status: js_sys::Function,
        gpu: Option<KrGpu>,
        surface: Option<wgpu::Surface<'static>>,
        surface_cfg: Option<wgpu::SurfaceConfiguration>,
        view_format: Option<wgpu::TextureFormat>,
        depth_view: Option<wgpu::TextureView>,
        session: Option<KartRiderSession>,
        backend_name: &'static str,
        input: InputState,
        touch_input: InputState,
        last_input_sab_read_idx: i32,
        last_input_sab_resync_gen: i32,
        last_input_sab_ui_active: bool,
        boot_instant: Instant,
        last_tick: Instant,
        accum_us: u64,
        display_clock: DisplayClock,
        frame_divider: FrameDivider,
        fps_window_start: Instant,
        fps_window_frames: u32,
        ema_work_ms: f32,
        max_step_us: u64,
        max_acq_us: u64,
        max_ren_us: u64,
        max_pres_us: u64,
        resize_count: u32,
        outdated_count: u32,
        timeout_count: u32,
        loading_packs: bool,
        loading_char_packs: bool,
        loading_track_previews: bool,
        requested_track_previews: std::collections::HashSet<String>,
        session_blocked_reason: Option<String>,
        pending_room_cfg: Option<(RaceConfig, Option<i64>)>,
        pending_compile_cfg: Option<RaceConfig>,
        race_transition: Option<RaceTransitionState>,
        transition_counter: u8,
        warm_frames_remaining: u8,
        /// True on initial boot until the first Lobby frames have rendered & presented to GPU
        /// so `#login-gate` never vanishes onto a black unrendered canvas.
        initial_boot_ready_pending: bool,
        cursor_pos: (f64, f64),
        left_mouse_down: bool,
        campaign_overlay_open: bool,
        launch_gen: u64,
        mission_hud_last_emit_ms: u32,
        mission_result_emitted: bool,
        last_room_chat_json: String,
        last_room_unicode_json: String,
        /// Late-arriving cold-network Ogg Vorbis BGM decoded incrementally (~1.5 ms/frame after
        /// `present()`) so 450 KB–4.2 MB BGM packs NEVER drop a live race frame.
        pending_bgm_decode: Option<PendingBgmDecode>,
    }

    /// Requests a WebGPU adapter BEFORE creating a `GPUCanvasContext` surface on the canvas.
    /// Calling `create_surface` first would permanently bind the canvas to `"webgpu"`, breaking
    /// fallback to WebGL2 whenever `navigator.gpu` exists without a usable hardware adapter.
    async fn webgpu_surface_and_adapter(
        canvas_target: &CanvasSurfaceTarget,
    ) -> Option<(wgpu::Surface<'static>, wgpu::Adapter)> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
                ..Default::default()
            })
            .await
            .ok()?;
        let surface = instance.create_surface(canvas_target.surface_target()).ok()?;
        Some((surface, adapter))
    }

    /// Initializes WebGL2 with an explicit `powerPreference: "high-performance"` context before
    /// handing the canvas to `wgpu-hal` (whose GL backend requires a surface to expose an adapter).
    async fn webgl2_surface_and_adapter(
        canvas_target: &CanvasSurfaceTarget,
    ) -> Option<(wgpu::Surface<'static>, wgpu::Adapter, Option<String>)> {
        let gl_diag = canvas_target.create_high_performance_webgl2_context();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::GL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance.create_surface(canvas_target.surface_target()).ok()?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                ..Default::default()
            })
            .await
            .ok()?;
        Some((surface, adapter, gl_diag))
    }

    /// Reads `navigator.gpu.requestAdapter({ powerPreference: "high-performance" }).info`
    /// directly via JS reflection because `wgpu` 30's `BrowserWebGpu` `Adapter::get_info()`
    /// only maps `description` (which Chrome often blanks) and drops `vendor` and `architecture`.
    async fn probe_webgpu_adapter_info_hint() -> Option<String> {
        let g = js_sys::global();
        let nav = js_sys::Reflect::get(&g, &JsValue::from_str("navigator")).ok()?;
        if nav.is_null() || nav.is_undefined() {
            return None;
        }
        let gpu = js_sys::Reflect::get(&nav, &JsValue::from_str("gpu")).ok()?;
        if gpu.is_null() || gpu.is_undefined() {
            return None;
        }
        let req_fn = js_sys::Reflect::get(&gpu, &JsValue::from_str("requestAdapter"))
            .ok()?
            .dyn_into::<js_sys::Function>()
            .ok()?;
        let opts = js_sys::Object::new();
        let _ = js_sys::Reflect::set(
            &opts,
            &JsValue::from_str("powerPreference"),
            &JsValue::from_str("high-performance"),
        );
        let promise: js_sys::Promise = req_fn.call1(&gpu, &opts).ok()?.dyn_into().ok()?;
        let adapter = JsFuture::from(promise).await.ok()?;
        if adapter.is_null() || adapter.is_undefined() {
            return None;
        }
        let info = js_sys::Reflect::get(&adapter, &JsValue::from_str("info")).ok()?;
        if info.is_null() || info.is_undefined() {
            return None;
        }
        let read_str = |k: &str| {
            js_sys::Reflect::get(&info, &JsValue::from_str(k))
                .ok()
                .and_then(|v| v.as_string())
                .unwrap_or_default()
        };
        let combined = format!(
            "{} {} {} {}",
            read_str("vendor"),
            read_str("architecture"),
            read_str("device"),
            read_str("description")
        );
        let trimmed = combined.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }

    async fn create_web_gpu_and_session(
        canvas_target: CanvasSurfaceTarget,
        vfs: Vfs,
        cfg: RaceConfig,
        gpu_pref: String,
        fallback_size: (u32, u32),
        is_macos: bool,
        load_initial_race: bool,
    ) -> Result<ReadyBundle, String> {
        let (w, h) = fallback_size;

        let force_webgl = matches!(
            gpu_pref.trim().to_ascii_lowercase().as_str(),
            "webgl" | "webgl2" | "gl"
        );
        let picked = if force_webgl {
            webgl2_surface_and_adapter(&canvas_target)
                .await
                .map(|(s, a, gl)| (s, a, "WebGL2", gl))
        } else if let Some((s, a)) = webgpu_surface_and_adapter(&canvas_target).await {
            Some((s, a, "WebGPU", None))
        } else {
            webgl2_surface_and_adapter(&canvas_target)
                .await
                .map(|(s, a, gl)| (s, a, "WebGL2", gl))
        };

        let (surface, adapter, backend_name, gl_diag_json) = picked.ok_or_else(|| {
            "Graphics acceleration is unavailable in this browser".to_string()
        })?;
        let adapter_info = adapter.get_info();
        let adapter_type = match adapter_info.device_type {
            wgpu::DeviceType::DiscreteGpu => "DiscreteGpu",
            wgpu::DeviceType::IntegratedGpu => "IntegratedGpu",
            wgpu::DeviceType::VirtualGpu => "VirtualGpu",
            wgpu::DeviceType::Cpu => "Cpu",
            wgpu::DeviceType::Other => "Other",
        };

        let (surface_cfg, target_format, view_format) = KrGpu::configure_surface_srgb(
            &adapter,
            &surface,
            w,
            h,
            wgpu::PresentMode::AutoVsync,
        );
        let requested_msaa = REQUESTED_MAX_MSAA.with(|c| c.get());
        let mut extra_gpu_info = gl_diag_json.clone();
        if (requested_msaa == 0 || is_macos)
            && backend_name == "WebGPU"
            && extra_gpu_info.is_none()
        {
            extra_gpu_info = probe_webgpu_adapter_info_hint().await;
        }
        let is_amd_gpu = super::is_amd_gpu_adapter(
            adapter_info.vendor,
            &adapter_info.name,
            &adapter_info.driver,
            &adapter_info.driver_info,
            extra_gpu_info.as_deref(),
        );
        let is_intel_gpu = super::is_intel_gpu_adapter(
            adapter_info.vendor,
            &adapter_info.name,
            &adapter_info.driver,
            &adapter_info.driver_info,
            extra_gpu_info.as_deref(),
        );
        let max_msaa = super::resolve_web_msaa_samples(
            requested_msaa,
            is_macos,
            is_amd_gpu,
            is_intel_gpu,
        );
        let requested_aniso = REQUESTED_MAX_ANISO.with(|c| c.get());
        let max_aniso = super::resolve_web_anisotropy(
            requested_aniso,
            backend_name != "WebGPU",
            is_macos,
            is_amd_gpu,
            is_intel_gpu,
            max_msaa,
        );
        let mut gpu = KrGpu::from_adapter_async_with_quality(
            &adapter,
            target_format,
            false,
            max_msaa,
            max_aniso,
        )
        .await?;
        // Chrome's WebGPU canvas texture on dual-GPU (Intel UHD + AMD Radeon Pro) Macs is a
        // compositor-shared IOSurface: blending straight into it runs several times slower than
        // into private VRAM. Compose offscreen and blit once per frame there.
        gpu.offscreen_compose = super::resolve_web_offscreen_compose(
            REQUESTED_OFFSCREEN_COMPOSE.with(|c| c.get()),
            backend_name == "WebGPU",
            is_macos,
            is_amd_gpu,
            is_intel_gpu,
        );
        gpu.upscaler.max_dim = gpu.upscaler.max_dim.min(super::resolve_web_upscale_max_dim(
            is_macos,
            is_amd_gpu,
            is_intel_gpu,
        ));
        gpu.device.on_uncaptured_error(Arc::new(|err| {
            web_sys::console::error_1(&JsValue::from_str(&format!("kr-web GPU uncaptured error: {err}")));
        }));
        surface.configure(&gpu.device, &surface_cfg);
        let depth_view = gpu
            .create_depth_texture(w, h)
            .create_view(&wgpu::TextureViewDescriptor::default());

        let session = KartRiderSession::boot_with_kart_configs_opt(
            &gpu,
            Arc::new(vfs),
            None,
            cfg,
            KartConfigTable::default(),
            CLASSIC_ASPECT,
            false,
            load_initial_race,
        )?;
        gpu.ensure_blur_target(w, h);

        Ok(ReadyBundle {
            gpu,
            surface,
            surface_cfg,
            view_format,
            depth_view,
            session,
            backend_name,
            adapter_name: adapter_info.name,
            adapter_type,
            adapter_driver: adapter_info.driver,
            adapter_driver_info: adapter_info.driver_info,
            gl_diag_json,
            is_amd_gpu,
            is_intel_gpu,
        })
    }

    async fn js_fetch_packs(names: Vec<String>) -> Result<Vec<(String, Vec<u8>)>, String> {
        let func = FETCH_PACKS_FN
            .with(|c| c.borrow().clone())
            .ok_or_else(|| "host hook unavailable".to_string())?;
        let js_names = js_sys::Array::new();
        for name in names {
            js_names.push(&JsValue::from_str(&name));
        }
        let promise_val = func
            .call1(&JsValue::UNDEFINED, &js_names)
            .map_err(|_| "pack fetch failed".to_string())?;
        let promise: js_sys::Promise = promise_val
            .dyn_into()
            .map_err(|_| "pack fetch invalid promise".to_string())?;
        let resolved = JsFuture::from(promise)
            .await
            .map_err(|_| "pack download failed".to_string())?;
        let arr: js_sys::Array = resolved
            .dyn_into()
            .map_err(|_| "pack fetch invalid result".to_string())?;
        let mut out = Vec::with_capacity(arr.length() as usize);
        for item in arr.iter() {
            let name = js_sys::Reflect::get(&item, &JsValue::from_str("name"))
                .ok()
                .and_then(|v| v.as_string())
                .ok_or_else(|| "missing pack name".to_string())?;
            let data_val = js_sys::Reflect::get(&item, &JsValue::from_str("data"))
                .map_err(|_| "missing pack data".to_string())?;
            let u8arr = js_sys::Uint8Array::new(&data_val);
            out.push((name, u8arr.to_vec()));
        }
        Ok(out)
    }

    async fn js_fetch_track_previews(
        folders: Vec<String>,
    ) -> Result<Vec<(String, Vec<u8>)>, String> {
        let func = FETCH_PREVIEWS_FN
            .with(|c| c.borrow().clone())
            .ok_or_else(|| "host hook unavailable".to_string())?;
        let js_folders = js_sys::Array::new();
        for f in folders {
            js_folders.push(&JsValue::from_str(&f));
        }
        let promise_val = func
            .call1(&JsValue::UNDEFINED, &js_folders)
            .map_err(|_| "preview fetch failed".to_string())?;
        let promise: js_sys::Promise = promise_val
            .dyn_into()
            .map_err(|_| "preview fetch invalid promise".to_string())?;
        let resolved = JsFuture::from(promise)
            .await
            .map_err(|_| "preview download failed".to_string())?;
        let arr: js_sys::Array = resolved
            .dyn_into()
            .map_err(|_| "preview fetch invalid result".to_string())?;
        let mut out = Vec::with_capacity(arr.length() as usize);
        for item in arr.iter() {
            let folder = js_sys::Reflect::get(&item, &JsValue::from_str("folder"))
                .ok()
                .and_then(|v| v.as_string());
            let data_val = js_sys::Reflect::get(&item, &JsValue::from_str("data")).ok();
            if let (Some(folder), Some(data_val)) = (folder, data_val) {
                let u8arr = js_sys::Uint8Array::new(&data_val);
                if u8arr.length() > 0 {
                    out.push((folder, u8arr.to_vec()));
                }
            }
        }
        Ok(out)
    }

    async fn js_fetch_track_ghost(
        track_id: String,
        speed_type: u8,
        target: String,
    ) -> Option<kr_store::GhostTrack> {
        let func = FETCH_GHOST_FN.with(|c| c.borrow().clone())?;
        let promise_val = func
            .call3(
                &JsValue::UNDEFINED,
                &JsValue::from_str(&track_id),
                &JsValue::from_f64(speed_type as f64),
                &JsValue::from_str(&target),
            )
            .ok()?;
        let promise: js_sys::Promise = promise_val.dyn_into().ok()?;
        let resolved = JsFuture::from(promise).await.ok()?;
        if resolved.is_null() || resolved.is_undefined() {
            return None;
        }
        let u8arr = js_sys::Uint8Array::new(&resolved);
        if u8arr.length() == 0 {
            return None;
        }
        kr_store::GhostTrack::decode_compressed(&u8arr.to_vec()).ok()
    }

    impl WebEngine {
        fn map_cursor_to_overlay(&self, pos: (f64, f64)) -> (f32, f32) {
            if let Some(cfg) = &self.surface_cfg {
                let (rw, rh) = self.raw_size;
                let sx = cfg.width as f32 / rw.max(1) as f32;
                let sy = cfg.height as f32 / rh.max(1) as f32;
                let (vp_x, vp_y, _, _) = fit_classic_4_3_viewport(cfg.width, cfg.height);
                (pos.0 as f32 * sx - vp_x as f32, pos.1 as f32 * sy - vp_y as f32)
            } else {
                (pos.0 as f32, pos.1 as f32)
            }
        }

        fn execute_menu_action(&mut self, action: MenuAction) {
            if let Some(ref blocked) = self.session_blocked_reason {
                let is_blocked_action = matches!(
                    action,
                    MenuAction::CreateRoom { .. }
                        | MenuAction::JoinRoom { .. }
                        | MenuAction::RefreshRooms
                        | MenuAction::QuickSolo
                        | MenuAction::OpenTimeAttack
                        | MenuAction::WatchReplay { .. }
                        | MenuAction::StartRace
                        | MenuAction::RaceRetry
                );
                if is_blocked_action {
                    if let Some(sess) = &mut self.session {
                        sess.menu.open = true;
                        sess.menu.screen = MenuScreen::Lobby;
                        sess.menu.room_snapshot = None;
                        sess.menu.server_connected = false;
                        sess.menu.status_error = Some(blocked.to_ascii_uppercase());
                    }
                    emit_status(&self.on_status, "session_blocked", blocked);
                    return;
                }
            }
            let mut solo_launch_cfg: Option<(RaceConfig, Option<i64>)> = None;
            let mut need_reset_input = false;
            let mut audio_state_json: Option<String> = None;
            let mut shop_buy_json: Option<String> = None;
            let mut equip_json: Option<String> = None;
            let mut track_sel_json: Option<String> = None;
            let mut emit_room_left = false;
            let mut emit_sign_out = false;
            let mut emit_reconnect = false;
            let mut emit_open_campaign: Option<&'static str> = None;
            let mut emit_chat_submit = false;
            let mut emit_lang_changed: Option<String> = None;
            let mut apply_graphics_live: Option<(FpsMode, RenderScale)> = None;
            let mut emit_graphics_prefs: Option<String> = None;
            let mut emit_graphics_reload: Option<String> = None;

            if let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) {
                match action {
                    MenuAction::CreateRoom {
                        room_name,
                        password,
                    } => {
                        let name = sess.menu.rider_name.clone();
                        let kart_id = sess.menu.current_kart_id();
                        let kart_folder = sess.menu.current_kart_dir().to_string();
                        let char_name = sess.menu.current_char_name().to_string();
                        let sent = ROOM_CLIENT.with(|c| {
                            let mut b = c.borrow_mut();
                            if let Some(rc) = b.as_mut() {
                                rc.local_name = name.clone();
                                rc.local_kart_id = kart_id;
                                rc.local_kart_folder = kart_folder.clone();
                                rc.local_char_name = char_name.clone();
                                rc.send_cmd(&RoomCmd::CreateOrJoin {
                                    room_code: None,
                                    name,
                                    kart_id,
                                    kart_folder,
                                    char_name,
                                    room_name,
                                    password,
                                })
                                .is_ok()
                            } else {
                                false
                            }
                        });
                        if !sent {
                            sess.menu.screen = MenuScreen::Room;
                        }
                    }
                    MenuAction::JoinRoom {
                        room_code,
                        password,
                    } => {
                        let name = sess.menu.rider_name.clone();
                        let kart_id = sess.menu.current_kart_id();
                        let kart_folder = sess.menu.current_kart_dir().to_string();
                        let char_name = sess.menu.current_char_name().to_string();
                        ROOM_CLIENT.with(|c| {
                            let mut b = c.borrow_mut();
                            if let Some(rc) = b.as_mut() {
                                rc.local_name = name.clone();
                                rc.local_kart_id = kart_id;
                                rc.local_kart_folder = kart_folder.clone();
                                rc.local_char_name = char_name.clone();
                                let _ = rc.send_cmd(&RoomCmd::CreateOrJoin {
                                    room_code: Some(room_code),
                                    name,
                                    kart_id,
                                    kart_folder,
                                    char_name,
                                    room_name: None,
                                    password,
                                });
                            }
                        });
                    }
                    MenuAction::LeaveRoom => {
                        ROOM_CLIENT.with(|c| {
                            let mut b = c.borrow_mut();
                            if let Some(rc) = b.as_mut() {
                                rc.snap = None;
                                rc.launched_race_id = 0;
                                let _ = rc.send_cmd(&RoomCmd::LeaveRoom);
                            }
                        });
                        emit_room_left = true;
                    }
                    MenuAction::RefreshRooms => {
                        ROOM_CLIENT.with(|c| {
                            if let Some(rc) = c.borrow().as_ref() {
                                let _ = rc.send_cmd(&RoomCmd::ListRooms);
                            }
                        });
                    }
                    MenuAction::QuickSolo => {
                        ROOM_CLIENT.with(|c| {
                            let mut b = c.borrow_mut();
                            if let Some(rc) = b.as_mut() {
                                rc.snap = None;
                                let _ = rc.send_cmd(&RoomCmd::LeaveRoom);
                            }
                        });
                        sess.menu.room_snapshot = None;
                        sess.menu.speed_type = kr_net::room::clamp_speed_channel_for_license(
                            sess.menu.speed_type,
                            sess.menu.local_license_level(),
                            sess.menu.local_unlock_all(),
                        );
                        sess.menu.screen = MenuScreen::Room;
                        track_sel_json = Some(format!(
                            "{{\"trackId\":{},\"speedType\":{}}}",
                            json_escape(sess.menu.current_track_id()),
                            sess.menu.speed_type
                        ));
                    }
                    MenuAction::OpenTimeAttack => {
                        ROOM_CLIENT.with(|c| {
                            let mut b = c.borrow_mut();
                            if let Some(rc) = b.as_mut() {
                                rc.snap = None;
                                rc.launched_race_id = 0;
                                let _ = rc.send_cmd(&RoomCmd::LeaveRoom);
                            }
                        });
                        sess.menu.room_snapshot = None;
                        sess.menu.speed_type = kr_net::room::clamp_speed_channel_for_license(
                            sess.menu.speed_type,
                            sess.menu.local_license_level(),
                            sess.menu.local_unlock_all(),
                        );
                        sess.menu.ensure_speed_track_for_time_attack();
                        sess.menu.clear_rival_shadow_if_needed();
                        sess.menu.screen = MenuScreen::TimeAttack;
                        track_sel_json = Some(format!(
                            "{{\"trackId\":{},\"speedType\":{}}}",
                            json_escape(sess.menu.current_track_id()),
                            kr_store::canonical_speed_type(sess.menu.speed_type)
                        ));
                    }
                    MenuAction::OpenStoryMode => {
                        sess.set_bgm_suppressed(true);
                        emit_open_campaign = Some("{\"mode\":\"story\"}");
                    }
                    MenuAction::OpenLicenseExam => {
                        sess.set_bgm_suppressed(true);
                        emit_open_campaign = Some("{\"mode\":\"license\"}");
                    }
                    MenuAction::UpdateSettings(settings) => {
                        track_sel_json = Some(format!(
                            "{{\"trackId\":{},\"speedType\":{}}}",
                            json_escape(&settings.track_id),
                            kr_store::canonical_speed_type(settings.speed_type)
                        ));
                        ROOM_CLIENT.with(|c| {
                            if let Some(rc) = c.borrow().as_ref() {
                                if rc.snap.is_some() {
                                    let _ = rc.send_cmd(&RoomCmd::UpdateSettings(settings));
                                }
                            }
                        });
                    }
                    MenuAction::UpdateRoomMeta {
                        room_name,
                        password,
                    } => {
                        ROOM_CLIENT.with(|c| {
                            if let Some(rc) = c.borrow().as_ref() {
                                let _ = rc.send_cmd(&RoomCmd::UpdateRoomMeta {
                                    room_name,
                                    password,
                                });
                            }
                        });
                    }
                    MenuAction::UpdateMember {
                        name,
                        kart_id,
                        kart_folder,
                        char_name,
                        ready,
                        team,
                    } => {
                        if kart_id.is_some() || char_name.is_some() {
                            let kid = kart_id.unwrap_or_else(|| sess.menu.current_kart_id());
                            let kdir = kart_folder
                                .clone()
                                .unwrap_or_else(|| sess.menu.current_kart_dir().to_string());
                            let ch = char_name
                                .clone()
                                .unwrap_or_else(|| sess.menu.current_char_name().to_string());
                            equip_json = Some(format!(
                                "{{\"kartId\":{kid},\"kartFolder\":{},\"charName\":{}}}",
                                json_escape(&kdir),
                                json_escape(&ch)
                            ));
                        }
                        ROOM_CLIENT.with(|c| {
                            let mut b = c.borrow_mut();
                            if let Some(rc) = b.as_mut() {
                                if let Some(ref n) = name {
                                    rc.local_name = n.clone();
                                }
                                if let Some(id) = kart_id {
                                    rc.local_kart_id = id;
                                }
                                if let Some(ref f) = kart_folder {
                                    rc.local_kart_folder = f.clone();
                                }
                                if let Some(ref ch) = char_name {
                                    rc.local_char_name = ch.clone();
                                }
                                let _ = rc.send_cmd(&RoomCmd::UpdateMember {
                                    name,
                                    kart_id,
                                    kart_folder,
                                    char_name,
                                    ready,
                                    team,
                                });
                            }
                        });
                    }
                    MenuAction::BuyKart {
                        kart_id,
                        kart_folder,
                    } => {
                        shop_buy_json = Some(format!(
                            "{{\"itemKind\":\"kart\",\"itemKey\":\"{kart_id}\",\"kartFolder\":{}}}",
                            json_escape(&kart_folder)
                        ));
                        sess.menu.status_notice = Some(format!(
                            "PURCHASING {}...",
                            kart_folder.to_ascii_uppercase()
                        ));
                    }
                    MenuAction::BuyChar { char_name } => {
                        shop_buy_json = Some(format!(
                            "{{\"itemKind\":\"char\",\"itemKey\":{}}}",
                            json_escape(&char_name)
                        ));
                        sess.menu.status_notice = Some(format!(
                            "PURCHASING {}...",
                            char_name.to_ascii_uppercase()
                        ));
                    }
                    MenuAction::KickMember(target_slot) => {
                        ROOM_CLIENT.with(|c| {
                            if let Some(rc) = c.borrow().as_ref() {
                                let _ = rc.send_cmd(&RoomCmd::KickMember { target_slot });
                            }
                        });
                    }
                    MenuAction::StartRace => {
                        let sent_net = ROOM_CLIENT.with(|c| {
                            if let Some(rc) = c.borrow().as_ref() {
                                if rc.snap.is_some() {
                                    return rc.send_cmd(&RoomCmd::StartRace).is_ok();
                                }
                            }
                            false
                        });
                        if !sent_net {
                            solo_launch_cfg = Some((sess.menu.to_race_config(), None));
                        }
                    }
                    MenuAction::WatchReplay {
                        run_id,
                        rank,
                        username,
                        best_time_ms,
                    } => {
                        let mut cfg = sess.menu.to_race_config();
                        cfg.mode = GameMode::TimeAttack;
                        cfg.speed_type = kr_store::canonical_speed_type(cfg.speed_type);
                        cfg.ai_count = 0;
                        cfg.skip_countdown = false;
                        cfg.replay_watch_mode = true;
                        cfg.replay_watch_rank = rank;
                        cfg.player_name = username;
                        cfg.db_best_time_ms = Some(best_time_ms);
                        cfg.ghost_track = None;
                        cfg.ghost_is_server_record = false;
                        solo_launch_cfg = Some((cfg, Some(run_id)));
                    }
                    MenuAction::ResumeRace => {
                        sess.menu.open = false;
                        sess.menu.race_pause_open = false;
                    }
                    MenuAction::RaceRetry => {
                        sess.menu.race_pause_open = false;
                        sess.mixer.stop_engine();
                        sess.mixer.stop_drift();
                        sess.mixer.stop_booster();
                        sess.mixer.stop_bgm();
                        sess.reset_bgm_state();
                        need_reset_input = true;
                        let sent_net = ROOM_CLIENT.with(|c| {
                            if let Some(rc) = c.borrow().as_ref() {
                                if rc.snap.is_some() {
                                    return rc.send_cmd(&RoomCmd::StartRace).is_ok();
                                }
                            }
                            false
                        });
                        if !sent_net {
                            let mut retry_cfg = sess.world.config.clone();
                            if retry_cfg.mission.is_none() && !retry_cfg.replay_watch_mode {
                                retry_cfg.speed_type =
                                    kr_store::canonical_speed_type(retry_cfg.speed_type);
                                retry_cfg.ghost_track = None;
                                retry_cfg.ghost_is_server_record = false;
                                retry_cfg.db_best_time_ms = None;
                            }
                            solo_launch_cfg = Some((retry_cfg, None));
                        }
                    }
                    MenuAction::RaceReturnToRoom => {
                        self.launch_gen = self.launch_gen.wrapping_add(1);
                        self.pending_bgm_decode = None;
                        self.loading_packs = false;
                        self.pending_room_cfg = None;
                        self.mission_result_emitted = false;
                        self.campaign_overlay_open = false;
                        Self::dismiss_race_transition(
                            &self.on_status,
                            &mut self.pending_compile_cfg,
                            &mut self.race_transition,
                        );
                        if sess.world.mission.is_some() {
                            sess.world.mission = None;
                            emit_status(&self.on_status, "mission_hud", "{\"active\":false}");
                        }
                        sess.menu.race_pause_open = false;
                        sess.menu.race_pause_is_mp = false;
                        sess.mixer.stop_engine();
                        sess.mixer.stop_drift();
                        sess.mixer.stop_booster();
                        self.input = InputState::default();
                        ROOM_CLIENT.with(|c| {
                            let mut b = c.borrow_mut();
                            if let Some(rc) = b.as_mut() {
                                if rc.snap.is_some() {
                                    rc.launched_race_id = 0;
                                    let _ = rc.send_cmd(&RoomCmd::ReturnToLobby);
                                }
                            }
                        });
                        sess.menu.open = true;
                        sess.menu.screen = if sess.menu.return_to_time_attack {
                            MenuScreen::TimeAttack
                        } else {
                            MenuScreen::Room
                        };
                        sess.menu.modal = RoomModal::None;
                        sess.menu.race_loaded = false;
                        sess.release_race_scene(gpu);
                        if sess.menu.return_to_time_attack {
                            track_sel_json = Some(format!(
                                "{{\"trackId\":{},\"speedType\":{}}}",
                                json_escape(sess.menu.current_track_id()),
                                kr_store::canonical_speed_type(sess.menu.speed_type)
                            ));
                        }
                        sess.set_bgm_suppressed(false);
                        sess.ensure_menu_preview(gpu);
                    }
                    MenuAction::RaceForfeitToLobby => {
                        self.launch_gen = self.launch_gen.wrapping_add(1);
                        self.pending_bgm_decode = None;
                        self.loading_packs = false;
                        self.pending_room_cfg = None;
                        self.mission_result_emitted = false;
                        self.campaign_overlay_open = false;
                        Self::dismiss_race_transition(
                            &self.on_status,
                            &mut self.pending_compile_cfg,
                            &mut self.race_transition,
                        );
                        if sess.world.mission.is_some() {
                            sess.world.mission = None;
                            emit_status(&self.on_status, "mission_hud", "{\"active\":false}");
                        }
                        sess.menu.race_pause_open = false;
                        sess.menu.race_pause_is_mp = false;
                        sess.mixer.stop_engine();
                        sess.mixer.stop_drift();
                        sess.mixer.stop_booster();
                        self.input = InputState::default();
                        ROOM_CLIENT.with(|c| {
                            let mut b = c.borrow_mut();
                            if let Some(rc) = b.as_mut() {
                                rc.snap = None;
                                rc.launched_race_id = 0;
                                let _ = rc.send_cmd(&RoomCmd::LeaveRoom);
                            }
                        });
                        sess.menu.open = true;
                        sess.menu.screen = MenuScreen::Lobby;
                        sess.menu.room_snapshot = None;
                        sess.menu.modal = RoomModal::None;
                        sess.menu.race_loaded = false;
                        sess.release_race_scene(gpu);
                        sess.menu.status_notice = Some("LEFT RACE".into());
                        sess.set_bgm_suppressed(false);
                        sess.ensure_menu_preview(gpu);
                        emit_room_left = true;
                    }
                    MenuAction::SendChat(text) => {
                        ROOM_CLIENT.with(|c| {
                            if let Some(rc) = c.borrow_mut().as_mut() {
                                let _ = rc.send_cmd(&RoomCmd::Chat { text });
                            }
                        });
                    }
                    MenuAction::RequestDomChatSubmit => {
                        emit_chat_submit = true;
                    }
                    MenuAction::SignOut => {
                        Self::dismiss_race_transition(
                            &self.on_status,
                            &mut self.pending_compile_cfg,
                            &mut self.race_transition,
                        );
                        sess.mixer.stop_engine();
                        sess.mixer.stop_drift();
                        sess.mixer.stop_booster();
                        sess.mixer.stop_bgm();
                        kr_web_room_disconnect();
                        emit_sign_out = true;
                    }
                    MenuAction::ReconnectServer => {
                        self.session_blocked_reason = None;
                        SESSION_BLOCKED_REASON.with(|c| *c.borrow_mut() = None);
                        sess.menu.status_error = None;
                        emit_reconnect = true;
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
                        audio_state_json = Some(format!(
                            "{{\"enabled\":{},\"master\":{m:.3},\"bgm\":{:.3},\"sfx\":{:.3},\"bgmMuted\":{},\"sfxMuted\":{}}}",
                            if audio_enabled { "true" } else { "false" },
                            bgm_pct as f32 / 100.0,
                            sfx_pct as f32 / 100.0,
                            if !audio_enabled || bgm_muted { "true" } else { "false" },
                            if !audio_enabled || sfx_muted { "true" } else { "false" }
                        ));
                    }
                    MenuAction::SetLang(lang) => {
                        let canon = kr_ui::ui_i18n::normalize_lang(&lang).to_string();
                        kr_ui::ui_i18n::set_hud_lang(&canon);
                        sess.menu.lang = canon.clone();
                        emit_lang_changed = Some(canon);
                    }
                    MenuAction::SetGraphics(g) => {
                        let parsed_fps = if g.fps_mode == "auto" && self.prefer_60_in_auto {
                            FpsMode::AutoPrefer60
                        } else {
                            FpsMode::parse(&g.fps_mode)
                        };
                        let parsed_scale = RenderScale::parse(&g.scale);
                        let keys_changed = REQUESTED_DRIFT_KEY.with(|c| *c.borrow() != g.drift_key)
                            || REQUESTED_ITEM_KEY.with(|c| *c.borrow() != g.item_key);
                        REQUESTED_DRIFT_KEY.with(|c| *c.borrow_mut() = g.drift_key.clone());
                        REQUESTED_ITEM_KEY.with(|c| *c.borrow_mut() = g.item_key.clone());
                        if keys_changed {
                            self.input.set_drift_bit(0xff, false);
                            self.input.set_item_bit(0xff, false);
                        }
                        apply_graphics_live = Some((parsed_fps, parsed_scale));
                        emit_graphics_prefs = Some(format_graphics_prefs_json(&g));
                    }
                    MenuAction::ApplyGraphicsReload(g) => {
                        emit_graphics_reload = Some(format_graphics_prefs_json(&g));
                    }
                    MenuAction::SubmitLogin { .. } | MenuAction::ContinueOffline => {}
                }
                sess.ensure_menu_preview(gpu);
            }
            self.ensure_menu_char_packs();
            self.ensure_menu_track_previews();

            if let Some((fps, scale)) = apply_graphics_live {
                if self.fps_mode != fps {
                    self.fps_mode = fps;
                    self.display_clock.reset();
                    self.frame_divider.reset();
                    self.fps_window_frames = 0;
                    self.fps_window_start = Instant::now();
                }
                if self.render_scale != scale {
                    self.render_scale = scale;
                    let (rw, rh) = self.raw_size;
                    self.apply_surface_resize(rw, rh);
                }
            }
            if let Some(j) = emit_graphics_prefs {
                emit_status(&self.on_status, "graphics_prefs", &j);
            }
            if let Some(j) = emit_graphics_reload {
                emit_status(&self.on_status, "graphics_reload", &j);
            }

            if let Some(j) = audio_state_json {
                emit_status(&self.on_status, "audio_state", &j);
            }
            if let Some(j) = shop_buy_json {
                emit_status(&self.on_status, "shop_buy", &j);
            }
            if let Some(j) = equip_json {
                emit_status(&self.on_status, "equip_loadout", &j);
            }
            if let Some(j) = track_sel_json {
                emit_status(&self.on_status, "track_selected", &j);
            }
            if emit_room_left {
                emit_status(&self.on_status, "room_left", "");
            }
            if emit_reconnect {
                emit_status(&self.on_status, "reconnect_ws", "");
            }
            if emit_sign_out {
                emit_status(&self.on_status, "sign_out", "");
            }
            if emit_chat_submit {
                emit_status(&self.on_status, "room_chat_submit", "");
            }
            if let Some(lang) = emit_lang_changed {
                emit_status(&self.on_status, "lang_changed", &lang);
            }
            if let Some(payload) = emit_open_campaign {
                self.campaign_overlay_open = true;
                self.input = InputState::default();
                emit_status(&self.on_status, "open_campaign", payload);
            }
            self.sync_room_chat_ui();
            if need_reset_input {
                self.reset_race_input();
            }
            if let Some((cfg, watch_run_id)) = solo_launch_cfg {
                self.launch_race_config_with_watch(cfg, watch_run_id);
            }
        }

        fn sync_room_unicode_ui(&mut self) {
            let menu_active = self
                .session
                .as_ref()
                .is_some_and(|s| s.menu.open && !s.is_award_podium_open())
                && !self.campaign_overlay_open
                && self.race_transition.is_none();

            if !menu_active {
                const EMPTY_JSON: &str = "{\"modal\":null,\"labels\":[]}";
                if self.last_room_unicode_json != EMPTY_JSON {
                    self.last_room_unicode_json.clear();
                    self.last_room_unicode_json.push_str(EMPTY_JSON);
                    emit_status(&self.on_status, "room_unicode_ui", EMPTY_JSON);
                }
                return;
            }
            let Some(sess) = &self.session else {
                return;
            };
            let modal = sess.menu.room_modal_dom_state();
            let labels = sess.menu.active_room_unicode_labels();
            let mut json = String::with_capacity(256 + labels.len() * 112);
            json.push_str("{\"modal\":");
            if let Some(m) = modal {
                json.push_str("{\"kind\":");
                json.push_str(&json_escape(m.kind));
                json.push_str(&format!(
                    ",\"openSeq\":{},\"passClearSeq\":{},\"nameRect\":",
                    m.open_seq, m.pass_clear_seq
                ));
                if let Some(r) = m.name_rect {
                    json.push_str(&format!("[{:.1},{:.1},{:.1},{:.1}]", r[0], r[1], r[2], r[3]));
                } else {
                    json.push_str("null");
                }
                let pr = m.pass_rect;
                json.push_str(&format!(
                    ",\"passRect\":[{:.1},{:.1},{:.1},{:.1}],\"nameVal\":",
                    pr[0], pr[1], pr[2], pr[3]
                ));
                json.push_str(&json_escape(&m.name_val));
                json.push_str(",\"passVal\":");
                json.push_str(&json_escape(&m.pass_val));
                json.push_str(",\"namePh\":");
                json.push_str(&json_escape(&m.name_placeholder));
                json.push_str(",\"passPh\":");
                json.push_str(&json_escape(&m.pass_placeholder));
                json.push_str(&format!(
                    ",\"focusPass\":{},\"showPass\":{}}}",
                    if m.focus_password { "true" } else { "false" },
                    if m.show_password { "true" } else { "false" }
                ));
            } else {
                json.push_str("null");
            }
            json.push_str(",\"labels\":[");
            for (i, lbl) in labels.iter().enumerate() {
                if i > 0 {
                    json.push(',');
                }
                json.push_str("{\"id\":");
                json.push_str(&json_escape(&lbl.id));
                json.push_str(",\"style\":");
                json.push_str(&json_escape(lbl.style));
                json.push_str(&format!(
                    ",\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1},\"fs\":{:.1},\"text\":",
                    lbl.x, lbl.y, lbl.w, lbl.h, lbl.font_px
                ));
                json.push_str(&json_escape(&lbl.text));
                json.push('}');
            }
            json.push_str("]}");
            if json != self.last_room_unicode_json {
                emit_status(&self.on_status, "room_unicode_ui", &json);
                self.last_room_unicode_json = json;
            }
        }

        fn sync_room_chat_ui(&mut self) {
            self.sync_room_unicode_ui();
            let visible = self.session.as_ref().is_some_and(|s| {
                s.menu.open
                    && s.menu.screen == MenuScreen::Room
                    && s.menu.modal == RoomModal::None
                    && !s.is_award_podium_open()
            }) && !self.campaign_overlay_open
                && self.race_transition.is_none();

            if !visible {
                const HIDDEN_JSON: &str = "{\"visible\":false}";
                if self.last_room_chat_json != HIDDEN_JSON {
                    self.last_room_chat_json.clear();
                    self.last_room_chat_json.push_str(HIDDEN_JSON);
                    emit_status(&self.on_status, "room_chat_ui", HIDDEN_JSON);
                }
                return;
            }
            let Some(sess) = &self.session else {
                return;
            };
            let bubbles = sess.menu.active_chat_bubble_anchors();
            let mut json = String::with_capacity(128 + bubbles.len() * 80);
            json.push_str("{\"visible\":true,\"lang\":");
            json.push_str(&json_escape(&sess.menu.lang));
            json.push_str(",\"error\":");
            if let Some(ref err) = sess.menu.status_error {
                json.push_str(&json_escape(err));
            } else {
                json.push_str("null");
            }
            json.push_str(",\"bubbles\":[");
            for (i, (id, slot, ax, ay, text)) in bubbles.iter().enumerate() {
                if i > 0 {
                    json.push(',');
                }
                json.push_str(&format!(
                    "{{\"id\":{id},\"slot\":{slot},\"x\":{ax:.1},\"y\":{ay:.1},\"text\":{}}}",
                    json_escape(text)
                ));
            }
            json.push_str("]}");
            if json != self.last_room_chat_json {
                emit_status(&self.on_status, "room_chat_ui", &json);
                self.last_room_chat_json = json;
            }
        }

        fn ensure_menu_char_packs(&mut self) {
            if self.loading_char_packs {
                return;
            }
            let Some(sess) = &self.session else {
                return;
            };
            if !sess.menu.open {
                return;
            }
            let manifest: Vec<String> = sess
                .vfs
                .manifest()
                .archives
                .iter()
                .map(|a| a.file_name.clone())
                .collect();
            let mut missing: Vec<String> = Vec::new();
            for (ch, _) in sess.menu.visible_preview_rider_combos() {
                let want = format!("character_{ch}.rho");
                if let Some(real) = manifest.iter().find(|f| f.eq_ignore_ascii_case(&want)) {
                    if !sess.vfs.has_pack(real) && !missing.iter().any(|x| x == real) {
                        missing.push(real.clone());
                    }
                }
            }
            if missing.is_empty() {
                return;
            }
            self.loading_char_packs = true;
            spawn_local(async move {
                match js_fetch_packs(missing).await {
                    Ok(packs) => {
                        send_web_event(WebEvent::CharPacksReady(packs));
                    }
                    Err(_) => {
                        send_web_event(WebEvent::CharPacksReady(Vec::new()));
                    }
                }
            });
        }

        fn ensure_menu_track_previews(&mut self) {
            if self.loading_track_previews {
                return;
            }
            let Some(sess) = &self.session else {
                return;
            };
            if !sess.menu.open {
                return;
            }
            let mut missing: Vec<String> = Vec::new();
            for folder in sess.missing_preview_track_folders() {
                let key = folder.to_ascii_lowercase();
                if self.requested_track_previews.insert(key) {
                    missing.push(folder);
                }
            }
            if missing.is_empty() {
                return;
            }
            self.loading_track_previews = true;
            spawn_local(async move {
                match js_fetch_track_previews(missing).await {
                    Ok(items) => {
                        send_web_event(WebEvent::TrackPreviewsReady(items));
                    }
                    Err(_) => {
                        send_web_event(WebEvent::TrackPreviewsReady(Vec::new()));
                    }
                }
            });
        }

        fn emit_ready_status(&self) {
            if let Some(sess) = &self.session {
                let kart_dir = sess
                    .world
                    .config
                    .kart_folder
                    .as_deref()
                    .unwrap_or("practice0");
                let info = format!(
                    "{{\"backend\":{},\"track\":{},\"kart\":{},\"mode\":{},\"speedType\":{},\"aiCount\":{},\"localSlot\":{},\"remoteCount\":{}}}",
                    json_escape(self.backend_name),
                    json_escape(&sess.world.config.track_id),
                    json_escape(kart_dir),
                    json_escape(mode_to_key(sess.world.config.mode)),
                    sess.world.config.speed_type,
                    sess.world.config.ai_count,
                    sess.world.config.local_slot,
                    sess.world.remote_karts.len(),
                );
                emit_status(&self.on_status, "ready", &info);
            }
        }

        fn notify_ready(&mut self) {
            // Render 2 warm-up GPU frames before starting post-load clock calibration and
            // signaling `ReportLoaded` so WebGPU/WebGL2 shader pipeline compilation & texture
            // uploads never stall after the room countdown begins!
            self.warm_frames_remaining = 2;
            if let Some(sess) = &mut self.session {
                sess.mixer.cancel_tagged_sfx(COUNTDOWN_SFX_TAG);
                let in_room = ROOM_CLIENT.with(|c| {
                    c.borrow()
                        .as_ref()
                        .and_then(|rc| rc.snap.as_ref())
                        .is_some_and(|s| matches!(s.phase, NetRoomPhase::Loading | NetRoomPhase::Racing))
                });
                if in_room {
                    sess.world.hold_for_network_sync();
                }
            }
            if !self.initial_boot_ready_pending {
                self.emit_ready_status();
            }
        }

        /// Streams missing track/mission BGM packs asynchronously AFTER critical 3D track & rider
        /// packs have finished downloading, keeping loading bandwidth 100% dedicated to 3D assets.
        fn spawn_lazy_bgm_packs(&self, cfg: &RaceConfig) {
            let Some(sess) = &self.session else {
                return;
            };
            let bgm_missing = sess.missing_bgm_packs_for_race(cfg);
            if bgm_missing.is_empty() {
                return;
            }
            let my_gen = self.launch_gen;
            spawn_local(async move {
                if let Ok(packs) = js_fetch_packs(bgm_missing).await {
                    send_web_event(WebEvent::BgmPacksReady {
                        launch_gen: my_gen,
                        packs,
                    });
                }
            });
        }

        fn race_transition_art_for_track(track_id: &str, fallback: u8) -> u8 {
            let low = track_id.trim().to_ascii_lowercase();
            let prefix = low.split('_').next().unwrap_or("");
            match prefix {
                "desert" | "mine" | "factory" | "northeu" | "china" | "gold" | "moonhill"
                | "tomb" | "pirate" | "castle" | "camelot" | "jurassic" | "wkc" | "olympus"
                | "abyss" | "sword" => 1,
                "village" | "forest" | "ice" | "fairy" | "beach" | "nemo" | "mabi" | "maple"
                | "world" | "korea" | "brodi" | "mechanic" => 0,
                _ => fallback % 2,
            }
        }

        fn emit_race_transition_msg(
            on_status: &js_sys::Function,
            active: bool,
            art_index: u8,
            pct: u8,
            track: &str,
            mode: &str,
            step: &str,
        ) {
            let payload = format!(
                "{{\"active\":{},\"art\":{},\"pct\":{},\"track\":{},\"mode\":{},\"step\":{}}}",
                if active { "true" } else { "false" },
                art_index % 2,
                pct.min(100),
                json_escape(track),
                json_escape(mode),
                json_escape(step),
            );
            emit_status(on_status, "race_transition", &payload);
        }

        fn dismiss_race_transition(
            on_status: &js_sys::Function,
            pending_compile: &mut Option<RaceConfig>,
            slot: &mut Option<RaceTransitionState>,
        ) {
            *pending_compile = None;
            if let Some(tr) = slot.take() {
                Self::emit_race_transition_msg(
                    on_status,
                    false,
                    tr.art_index,
                    100,
                    &tr.track_id,
                    tr.mode_label,
                    "",
                );
            }
        }

        fn clear_race_transition(&mut self) {
            Self::dismiss_race_transition(
                &self.on_status,
                &mut self.pending_compile_cfg,
                &mut self.race_transition,
            );
        }

        fn step_race_transition(&mut self) {
            let Some(elapsed_ms) = self
                .race_transition
                .as_ref()
                .map(|tr| tr.started_at.elapsed().as_millis() as u64)
            else {
                return;
            };

            // Deferred 3D scene compilation (runs 1 frame after the transition art has painted!)
            let mut need_notify_ready = false;
            let mut lazy_bgm_cfg: Option<RaceConfig> = None;
            let mut compile_err: Option<String> = None;
            if elapsed_ms >= 50 && self.pending_compile_cfg.is_some() {
                if let (Some(gpu), Some(sess), Some(tr)) = (
                    &self.gpu,
                    &mut self.session,
                    &mut self.race_transition,
                ) {
                    if let Some(cfg) = self.pending_compile_cfg.take() {
                        tr.last_emitted_stage = tr.last_emitted_stage.max(1);
                        Self::emit_race_transition_msg(
                            &self.on_status,
                            true,
                            tr.art_index,
                            56,
                            &tr.track_id,
                            tr.mode_label,
                            "Compiling 3D circuit geometry, road colliders & textures...",
                        );
                        let aspect = sess.camera.aspect;
                        let bgm_cfg = cfg.clone();
                        match sess.reload_race(gpu, cfg, aspect) {
                            Ok(()) => {
                                sess.menu.open = false;
                                sess.menu.race_loaded = true;
                                sess.menu.status_error = None;
                                sess.world.hold_for_network_sync();
                                // Keep BGM strictly silenced while the loading overlay is active!
                                sess.set_bgm_suppressed(true);
                                if let Some(scfg) = &self.surface_cfg {
                                    gpu.ensure_blur_target(scfg.width, scfg.height);
                                }
                                tr.scene_compiled = true;
                                need_notify_ready = true;
                                lazy_bgm_cfg = Some(bgm_cfg);
                            }
                            Err(err) => {
                                sess.world.mission = None;
                                sess.menu.open = true;
                                sess.menu.status_error = Some(err.clone());
                                if !self.campaign_overlay_open {
                                    sess.set_bgm_suppressed(false);
                                }
                                compile_err = Some(err);
                            }
                        }
                    }
                }
            }
            if let Some(err) = compile_err {
                self.clear_race_transition();
                emit_status(&self.on_status, "mission_hud", "{\"active\":false}");
                emit_status(&self.on_status, "error", &err);
                return;
            }
            if need_notify_ready {
                self.reset_race_input();
                self.notify_ready();
            }
            if let Some(ref bcfg) = lazy_bgm_cfg {
                self.spawn_lazy_bgm_packs(bcfg);
            }

            let Some(ref mut tr) = self.race_transition else {
                return;
            };
            if tr.scene_compiled {
                if elapsed_ms >= 420 && tr.last_emitted_stage < 2 {
                    tr.last_emitted_stage = 2;
                    Self::emit_race_transition_msg(
                        &self.on_status,
                        true,
                        tr.art_index,
                        76,
                        &tr.track_id,
                        tr.mode_label,
                        "Assembling karts, 24-bone character rigs & audio banks...",
                    );
                } else if elapsed_ms >= 820 && tr.last_emitted_stage < 3 {
                    tr.last_emitted_stage = 3;
                    Self::emit_race_transition_msg(
                        &self.on_status,
                        true,
                        tr.art_index,
                        91,
                        &tr.track_id,
                        tr.mode_label,
                        "Synchronizing starting grid & race countdown lights...",
                    );
                }
            }

            if tr.scene_compiled && self.warm_frames_remaining == 0 {
                if tr.net_race_id > 0 {
                    // Start clean post-load clock calibration IMMEDIATELY once GPU warm-up finishes
                    // (never blocked by `min_hold_ms`!), and dismiss the loading overlay the instant
                    // the server switches to `Racing` so high-latency players never miss `3-2-1-GO!`.
                    if !tr.calibration_started {
                        tr.calibration_started = true;
                        begin_post_load_clock_calibration();
                    }
                    let room_state = ROOM_CLIENT.with(|cell| {
                        let b = cell.borrow();
                        let rc = b.as_ref()?;
                        let snap = rc.snap.as_ref()?;
                        let loaded = snap
                            .members
                            .iter()
                            .filter(|m| m.in_race && m.loaded)
                            .count();
                        let total = snap.active_racer_count();
                        Some((snap.phase, snap.race_id, loaded, total))
                    });
                    match room_state {
                        Some((NetRoomPhase::Loading, rid, loaded, total)) if rid == tr.net_race_id => {
                            let note = format!(
                                "Waiting for all racers to finish loading ({loaded}/{total})..."
                            );
                            if tr.last_emitted_note != note {
                                tr.last_emitted_note = note.clone();
                                Self::emit_race_transition_msg(
                                    &self.on_status,
                                    true,
                                    tr.art_index,
                                    96,
                                    &tr.track_id,
                                    tr.mode_label,
                                    &note,
                                );
                            }
                        }
                        _ => {
                            let art = tr.art_index;
                            let track = tr.track_id.clone();
                            let mode = tr.mode_label;
                            self.race_transition = None;
                            if let Some(sess) = &mut self.session {
                                sess.set_bgm_suppressed(false);
                            }
                            Self::emit_race_transition_msg(
                                &self.on_status,
                                false,
                                art,
                                100,
                                &track,
                                mode,
                                "All racers loaded — 3, 2, 1, GO!",
                            );
                        }
                    }
                } else if elapsed_ms >= tr.min_hold_ms {
                    if let Some(sess) = &mut self.session {
                        sess.world.release_solo_countdown_from_transition();
                        sess.set_bgm_suppressed(false);
                    }
                    let art = tr.art_index;
                    let track = tr.track_id.clone();
                    let mode = tr.mode_label;
                    self.race_transition = None;
                    Self::emit_race_transition_msg(
                        &self.on_status,
                        false,
                        art,
                        100,
                        &track,
                        mode,
                        "Starting grid ready — 3, 2, 1, GO!",
                    );
                }
            }
        }

        fn launch_race_config(&mut self, cfg: RaceConfig) {
            self.launch_race_config_with_watch(cfg, None);
        }

        fn launch_race_config_with_watch(&mut self, mut cfg: RaceConfig, watch_run_id: Option<i64>) {
            self.launch_gen = self.launch_gen.wrapping_add(1);
            self.pending_bgm_decode = None;
            self.mission_result_emitted = false;
            self.mission_hud_last_emit_ms = 0;
            let Some(sess) = &mut self.session else {
                return;
            };
            // Attach persistent DB Personal Best strictly for this `(track_id, speed_type)` level
            // so L1/L2/Rookie records never bleed across speed channels!
            let canon_speed = kr_store::canonical_speed_type(cfg.speed_type);
            if cfg.mission.is_none() {
                cfg.speed_type = canon_speed;
            }
            if cfg.db_best_time_ms.is_none() && cfg.mission.is_none() {
                cfg.db_best_time_ms = sess
                    .menu
                    .profile
                    .as_ref()
                    .and_then(|p| p.best_for_track(&cfg.track_id, canon_speed))
                    .map(|r| r.best_time_ms)
                    .or_else(|| {
                        sess.menu
                            .active_leaderboard
                            .as_ref()
                            .filter(|lb| {
                                lb.track_id.eq_ignore_ascii_case(&cfg.track_id)
                                    && kr_store::canonical_speed_type(lb.speed_type) == canon_speed
                            })
                            .and_then(|lb| lb.personal_best.as_ref())
                            .map(|pb| pb.best_time_ms)
                    });
            }

            let mode_label = if cfg.replay_watch_mode {
                "REPLAY WATCH"
            } else if let Some(ref m) = cfg.mission {
                if m.source_kind == "license" {
                    "LICENSE EXAM"
                } else {
                    "STORY MODE"
                }
            } else {
                match cfg.mode {
                    GameMode::TimeAttack => "TIME ATTACK",
                    GameMode::SpeedIndi => "SPEED SOLO",
                    GameMode::ItemIndi => "ITEM SOLO",
                    GameMode::SpeedTeam => "SPEED TEAM",
                    GameMode::ItemTeam => "ITEM TEAM",
                }
            };
            let net_race_id = ROOM_CLIENT.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .and_then(|rc| rc.snap.as_ref())
                    .filter(|s| s.local_in_active_race())
                    .map(|s| s.race_id)
                    .unwrap_or(0)
            });
            let art_index =
                Self::race_transition_art_for_track(&cfg.track_id, self.transition_counter);
            self.transition_counter = self.transition_counter.wrapping_add(1);
            let track_upper = cfg.track_id.to_ascii_uppercase();
            let missing = sess.missing_packs_for_race(&cfg);
            let min_hold_ms = if net_race_id > 0 {
                // Multiplayer transition dismisses immediately once the server enters `Racing`!
                0
            } else if cfg.mission.is_some() {
                if missing.is_empty() { 450 } else { 750 }
            } else if missing.is_empty() {
                550
            } else {
                900
            };
            self.race_transition = Some(RaceTransitionState {
                track_id: track_upper.clone(),
                mode_label,
                art_index,
                started_at: Instant::now(),
                min_hold_ms,
                scene_compiled: false,
                calibration_started: false,
                net_race_id,
                last_emitted_stage: 0,
                last_emitted_note: String::new(),
            });
            sess.menu.open = false;
            sess.menu.status_error = None;
            sess.world.mission = None;
            // Silence lobby/room BGM immediately during loading so no music plays until countdown!
            sess.set_bgm_suppressed(true);
            sess.reset_bgm_state();
            sess.world.hold_for_network_sync();

            // Shadow / Ghost racing is exclusively enabled in Time Attack (`计时赛`), never normal rooms.
            // Watch Replay explicitly requests `run:<run_id>` without altering `sess.menu.shadow_mode`.
            let shadow_target = if let Some(run_id) = watch_run_id {
                Some(format!("run:{run_id}"))
            } else if cfg.mission.is_none()
                && cfg.ghost_track.is_none()
                && cfg.mode == GameMode::TimeAttack
                && cfg.remote_racers.is_empty()
                && !cfg.replay_watch_mode
            {
                sess.menu.shadow_mode.api_target()
            } else {
                None
            };
            if missing.is_empty() && shadow_target.is_none() {
                Self::emit_race_transition_msg(
                    &self.on_status,
                    true,
                    art_index,
                    22,
                    &track_upper,
                    mode_label,
                    "Preparing race grid & verifying cached track artifacts...",
                );
                self.pending_compile_cfg = Some(cfg);
                return;
            }

            if self.loading_packs {
                self.pending_room_cfg = Some((cfg, watch_run_id));
                return;
            }
            self.loading_packs = true;
            let my_gen = self.launch_gen;
            let step_msg = if missing.is_empty() {
                "Fetching track ghost & preparing circuit assets...".to_string()
            } else {
                format!(
                    "Downloading {} track & rider artifact pack(s)...",
                    missing.len()
                )
            };
            Self::emit_race_transition_msg(
                &self.on_status,
                true,
                art_index,
                30,
                &track_upper,
                mode_label,
                &step_msg,
            );
            let vfs_manifest_archives: Vec<String> = sess
                .vfs
                .manifest()
                .archives
                .iter()
                .map(|a| a.file_name.clone())
                .collect();
            let already_has_pack: Vec<String> = vfs_manifest_archives
                .iter()
                .filter(|f| sess.vfs.has_pack(f))
                .cloned()
                .collect();

            spawn_local(async move {
                let mut missing_all = missing;
                if let Some(target) = shadow_target {
                    let is_rival_shadow = target != "pb";
                    let fetched =
                        js_fetch_track_ghost(cfg.track_id.clone(), canon_speed, target).await;
                    if cfg.replay_watch_mode {
                        let Some(gt) = fetched.filter(|g| !g.samples.is_empty()) else {
                            send_web_event(WebEvent::PacksFailed {
                                launch_gen: my_gen,
                                err: "REPLAY DATA UNAVAILABLE".to_string(),
                            });
                            return;
                        };
                        let g_pack =
                            format!("character_{}.rho", gt.char_name.to_ascii_lowercase());
                        if let Some(real_name) = vfs_manifest_archives
                            .iter()
                            .find(|f| f.eq_ignore_ascii_case(&g_pack))
                        {
                            if !already_has_pack
                                .iter()
                                .any(|x| x.eq_ignore_ascii_case(real_name))
                                && !missing_all
                                    .iter()
                                    .any(|x| x.eq_ignore_ascii_case(real_name))
                            {
                                missing_all.push(real_name.clone());
                            }
                        }
                        cfg.kart_id = gt.kart_id;
                        cfg.kart_folder = Some(gt.kart_folder.clone());
                        cfg.char_name = gt.char_name.clone();
                        cfg.player_name = gt.rider_name.clone();
                        cfg.db_best_time_ms = Some(gt.finish_time_ms);
                        cfg.ghost_is_server_record = false;
                        cfg.ghost_track = Some(gt);
                    } else if let Some(gt) = fetched {
                        if gt.track_id.eq_ignore_ascii_case(&cfg.track_id)
                            && kr_store::canonical_speed_type(gt.speed_type) == canon_speed
                        {
                            let g_pack =
                                format!("character_{}.rho", gt.char_name.to_ascii_lowercase());
                            if let Some(real_name) = vfs_manifest_archives
                                .iter()
                                .find(|f| f.eq_ignore_ascii_case(&g_pack))
                            {
                                if !already_has_pack
                                    .iter()
                                    .any(|x| x.eq_ignore_ascii_case(real_name))
                                    && !missing_all
                                        .iter()
                                        .any(|x| x.eq_ignore_ascii_case(real_name))
                                {
                                    missing_all.push(real_name.clone());
                                }
                            }
                            cfg.ghost_is_server_record = is_rival_shadow;
                            cfg.ghost_track = Some(gt);
                        }
                    }
                }
                if missing_all.is_empty() {
                    send_web_event(WebEvent::PacksReady {
                        launch_gen: my_gen,
                        cfg,
                        packs: Vec::new(),
                    });
                    return;
                }
                match js_fetch_packs(missing_all).await {
                    Ok(packs) => {
                        send_web_event(WebEvent::PacksReady {
                            launch_gen: my_gen,
                            cfg,
                            packs,
                        });
                    }
                    Err(err) => {
                        send_web_event(WebEvent::PacksFailed {
                            launch_gen: my_gen,
                            err,
                        });
                    }
                }
            });
        }

        fn effective_input(&self) -> InputState {
            let mut inp = self.input;
            inp.throttle |= self.touch_input.throttle;
            inp.brake |= self.touch_input.brake;
            inp.drift |= self.touch_input.drift;
            inp.item_or_boost |= self.touch_input.item_or_boost;
            inp.reset |= self.touch_input.reset;
            if self.touch_input.left && !inp.left && !inp.right {
                inp.left = true;
                inp.last_steer_dir = -1;
            }
            if self.touch_input.right && !inp.left && !inp.right {
                inp.right = true;
                inp.last_steer_dir = 1;
            }
            inp
        }
        fn on_display_change(&mut self) {
            self.display_clock.reset();
            self.frame_divider.reset();
            let (rw, rh) = self.raw_size;
            self.apply_surface_resize(rw, rh);
        }

        fn apply_surface_resize(&mut self, width: u32, height: u32) {
            if width <= 8 || height <= 8 {
                return;
            }
            self.raw_size = (width, height);
            let is_webgl2 = self.backend_name == "WebGL2";
            let (w, h) = self.render_scale.cap_dimensions(
                width,
                height,
                is_webgl2,
                self.is_macos,
                self.is_amd_gpu,
                self.is_intel_gpu,
            );
            self.pending_size = (w, h);
            if let (Some(gpu), Some(surface), Some(cfg), Some(sess)) = (
                &self.gpu,
                &self.surface,
                &mut self.surface_cfg,
                &mut self.session,
            ) {
                let max_dim = gpu.device.limits().max_texture_dimension_2d.max(16);
                let (w, h) = (w.min(max_dim), h.min(max_dim));
                if cfg.width != w || cfg.height != h {
                    self.resize_count = self.resize_count.saturating_add(1);
                    self.canvas_target.set_size(w, h);
                    cfg.width = w;
                    cfg.height = h;
                    surface.configure(&gpu.device, cfg);
                    let dt = gpu.create_depth_texture(w, h);
                    self.depth_view = Some(dt.create_view(&wgpu::TextureViewDescriptor::default()));
                    gpu.ensure_blur_target(w, h);
                    sess.camera.aspect = CLASSIC_ASPECT;
                }
                sess.menu.update_graphics_active_summary(format!(
                    "{} · {}x{} · {}xAA · {}xAF",
                    self.backend_name, cfg.width, cfg.height, gpu.msaa_samples, gpu.anisotropy_clamp
                ));
            }
        }

        fn ensure_raf(&mut self) {
            if !self.raf_pending && self.session.is_some() {
                self.raf_pending = true;
                request_next_frame_tick(self.fps_mode == FpsMode::Unlocked);
            }
        }

        #[inline]
        fn apply_sab_key_bit(input: &mut InputState, bit: u32, down: bool) {
            match bit {
                0 => input.set_throttle_bit(1, down),
                1 => input.set_throttle_bit(2, down),
                2 => input.set_brake_bit(1, down),
                3 => input.set_brake_bit(2, down),
                4 => input.set_left_bit(1, down),
                5 => input.set_left_bit(2, down),
                6 => input.set_right_bit(1, down),
                7 => input.set_right_bit(2, down),
                8 => input.set_drift_bit(1, down),
                9 => input.set_drift_bit(2, down),
                10 => input.set_item_bit(1, down),
                11 => input.set_item_bit(2, down),
                12 => input.set_item_bit(4, down),
                13 => input.reset = down,
                _ => {}
            }
        }

        fn reset_race_input(&mut self) {
            self.input = InputState::default();
            self.touch_input = InputState::default();
            INPUT_SAB.with(|cell| {
                if let Some(sab) = cell.borrow().as_ref() {
                    let _ = js_sys::Atomics::store(sab, 0, 0);
                    let _ = js_sys::Atomics::store(sab, 1, 0);
                    let write_idx = js_sys::Atomics::load(sab, 2).unwrap_or(0);
                    let _ = js_sys::Atomics::store(sab, 4, write_idx);
                    let prev_gen = js_sys::Atomics::add(sab, 5, 1).unwrap_or(0);
                    self.last_input_sab_read_idx = write_idx;
                    self.last_input_sab_resync_gen = prev_gen.wrapping_add(1);
                }
            });
            emit_status(&self.on_status, "clear_input", "");
        }

        fn seed_input_from_sab_mask(&mut self, bits: u32, steer_dir: i8) {
            self.input = InputState::default();
            for bit in 0..=13u32 {
                if (bits & (1u32 << bit)) != 0 {
                    Self::apply_sab_key_bit(&mut self.input, bit, true);
                }
            }
            if self.input.left || self.input.right {
                self.input.last_steer_dir = steer_dir.clamp(-1, 1);
            }
            // Seeding held keys across UI->Race entry should not emit phantom transition events.
            self.input.clear_events();
        }

        fn poll_input_sab(&mut self) {
            INPUT_SAB.with(|cell| {
                let borrow = cell.borrow();
                let Some(sab) = borrow.as_ref() else {
                    return;
                };
                let ui_active = self.campaign_overlay_open
                    || self.session.as_ref().is_none_or(|s| {
                        s.menu.open || s.menu.race_pause_open || s.is_award_podium_open()
                    });
                if ui_active != self.last_input_sab_ui_active {
                    self.last_input_sab_ui_active = ui_active;
                    let _ = js_sys::Atomics::store(sab, 3, if ui_active { 1 } else { 0 });
                    if !ui_active {
                        // Entering active racing: snap ring cursor to current producer head and
                        // seed `self.input` cleanly from held keys + lastSteerDir so keys held
                        // through countdown/GO engage immediately without phantom replay!
                        let write_idx = js_sys::Atomics::load(sab, 2).unwrap_or(0);
                        let resync_gen = js_sys::Atomics::load(sab, 5).unwrap_or(0);
                        let bits = js_sys::Atomics::load(sab, 0).unwrap_or(0) as u32;
                        let steer_dir = js_sys::Atomics::load(sab, 1).unwrap_or(0) as i8;
                        self.last_input_sab_read_idx = write_idx;
                        self.last_input_sab_resync_gen = resync_gen;
                        let _ = js_sys::Atomics::store(sab, 4, write_idx);
                        self.seed_input_from_sab_mask(bits, steer_dir);
                    }
                }
                if ui_active {
                    return;
                }
                let resync_gen = js_sys::Atomics::load(sab, 5).unwrap_or(0);
                if resync_gen != self.last_input_sab_resync_gen {
                    self.last_input_sab_resync_gen = resync_gen;
                    let write_idx = js_sys::Atomics::load(sab, 2).unwrap_or(0);
                    self.last_input_sab_read_idx = write_idx;
                    let _ = js_sys::Atomics::store(sab, 4, write_idx);
                    self.input = InputState::default();
                    return;
                }
                let write_idx = js_sys::Atomics::load(sab, 2).unwrap_or(0);
                let pending = write_idx.wrapping_sub(self.last_input_sab_read_idx);
                if pending == 0 {
                    return;
                }
                if pending < 0 || pending > 32 {
                    self.last_input_sab_read_idx = write_idx.wrapping_sub(32);
                }
                // Replay every non-repeat make/break transition in EXACT chronological order
                // (mirroring `kartrider_unpacked.exe` `0x5aa680` DirectInput 32-entry event FIFO!).
                // Preserves sub-frame `<16 ms` taps (`点拉`/`小喷`/`点漂`) and prevents Left/Right ordering bugs!
                while self.last_input_sab_read_idx != write_idx {
                    let slot = 8 + (self.last_input_sab_read_idx & 31) as u32;
                    let ev = js_sys::Atomics::load(sab, slot).unwrap_or(0) as u32;
                    self.last_input_sab_read_idx = self.last_input_sab_read_idx.wrapping_add(1);
                    let bit = ev >> 1;
                    let down = (ev & 1) != 0;
                    Self::apply_sab_key_bit(&mut self.input, bit, down);
                }
                let _ = js_sys::Atomics::store(sab, 4, self.last_input_sab_read_idx);
            });
        }

        fn step_and_render_frame(&mut self) {
            let frame_start = Instant::now();
            // Prefer the browser compositor's monotonic `requestAnimationFrame(ts)` timestamp,
            // falling back to local monotonic elapsed ms if RAF hasn't supplied `ts` yet.
            let cur_raf_ts = LAST_RAF_TS_MS.with(|c| c.get());
            let raf_ts_active = cur_raf_ts > 0.0;
            let ts_ms = if self.fps_mode != FpsMode::Unlocked && raf_ts_active {
                cur_raf_ts
            } else {
                (frame_start - self.boot_instant).as_secs_f64() * 1000.0
            };

            let mut refreshes_per_frame = 1u32;
            let paced_us = if self.fps_mode == FpsMode::Unlocked {
                let since_last_frame_ms = (frame_start - self.last_tick).as_secs_f64() * 1000.0;
                self.last_tick = frame_start;
                (since_last_frame_ms.clamp(0.5, 100.0) * 1000.0).round() as u64
            } else {
                let tick = self.display_clock.tick(ts_ms);
                // Lobby/garage/podium screens are 2D UI + small 3D previews: in automatic modes
                // they never need more than 60 FPS, avoiding unnecessary GPU load/heat on 120 Hz
                // ProMotion displays before a race starts.
                let menu_like = self
                    .session
                    .as_ref()
                    .is_none_or(|s| s.menu.open || s.is_award_podium_open());
                let mut cap_ms = self.fps_mode.effective_cap_period_ms(self.backend_name);
                if self.fps_mode.is_auto() && cap_ms.is_none() && menu_like {
                    cap_ms = Some(1000.0 / 60.0);
                }
                if let Some(cap_ms) = cap_ms {
                    refreshes_per_frame = self.display_clock.refreshes_per_frame(cap_ms);
                }
                let Some(paced_us) = self.frame_divider.frame_due(tick, refreshes_per_frame) else {
                    PERF_TELEMETRY.with(|c| {
                        let mut t = c.borrow_mut();
                        t.skipped_frames = t.skipped_frames.saturating_add(1);
                    });
                    return;
                };
                self.last_tick = frame_start;
                paced_us
            };
            self.accum_us = self.accum_us.saturating_add(paced_us);
            let sim_steps = self.accum_us / 2_000;
            let sim_dt_ms = (sim_steps * 2).min(100) as u32;
            self.accum_us %= 2_000;
            let interp_alpha = (self.accum_us as f32 / 2_000.0).clamp(0.0, 1.0);
            let render_dt_s = paced_us.min(100_000) as f32 * 1e-6;

            self.step_race_transition();
            let hold_transition = self.race_transition.is_some();
            let eff_input = self.effective_input();
            if sim_dt_ms > 0 {
                self.input.clear_events();
            }
            let mut emit_boot_ready = false;
            if let (
                Some(gpu),
                Some(sess),
                Some(surface),
                Some(cfg),
                Some(depth_view),
            ) = (
                &self.gpu,
                &mut self.session,
                &self.surface,
                &self.surface_cfg,
                &self.depth_view,
            ) {
                let warming_gpu = self.warm_frames_remaining > 0;
                let t_step0 = Instant::now();
                room_pre_step(sess, warming_gpu, hold_transition);
                // Pause simulation & race SFX dispatch while Result Modal / Cutscene / Campaign Hub
                // covers a finished mission race (camera still orbits smoothly via `render_dt_s`).
                let effective_sim_dt = if self.campaign_overlay_open && !sess.menu.open {
                    0
                } else {
                    sim_dt_ms
                };
                sess.step_frame_paced(effective_sim_dt, render_dt_s, interp_alpha, eff_input, gpu);
                room_post_step(&mut sess.world);
                let step_us = t_step0.elapsed().as_micros() as u64;
                self.max_step_us = self.max_step_us.max(step_us);
                let is_mission_run = sess.world.mission.is_some();
                if let Some(gt) = sess.world.pending_finished_ghost.take() {
                    if !is_mission_run && !sess.world.config.replay_watch_mode {
                        let ghost_b64 = gt
                            .encode_compressed()
                            .ok()
                            .map(|b| kr_store::base64_encode(&b))
                            .unwrap_or_default();
                        let splits = sess
                            .world
                            .lap_splits_ms
                            .iter()
                            .map(|v| v.to_string())
                            .collect::<Vec<_>>()
                            .join(",");
                        let rank = sess.world.rank_of(0).clamp(1, 8);
                        let payload = format!(
                            "{{\"trackId\":{},\"mode\":{},\"speedType\":{},\"kartId\":{},\"kartFolder\":{},\"charName\":{},\"finishTimeMs\":{},\"lapSplitsMs\":[{splits}],\"rank\":{rank},\"ghostB64\":{}}}",
                            json_escape(&gt.track_id),
                            json_escape(mode_to_key(sess.world.config.mode)),
                            gt.speed_type,
                            gt.kart_id,
                            json_escape(&gt.kart_folder),
                            json_escape(&gt.char_name),
                            gt.finish_time_ms,
                            json_escape(&ghost_b64),
                        );
                        emit_status(&self.on_status, "race_finished", &payload);
                    }
                }
                let mission_transitioning = self.race_transition.is_some()
                    || self.pending_compile_cfg.is_some()
                    || self.loading_packs;
                if let Some(ref mission) = sess.world.mission {
                    if !sess.menu.open && !mission_transitioning {
                        // Active in-race Mission HUD is rendered natively in WebGPU `OverlayRenderer`
                        // (zero 20 Hz DOM mutations over `<canvas>`). Emit JSON ONLY once when the
                        // mission ends so the DOM Result / License Issuance modal opens cleanly.
                        let finished_now = mission.outcome != kr_game::MissionOutcome::Active;
                        if finished_now && !self.mission_result_emitted {
                            self.mission_result_emitted = true;
                            self.campaign_overlay_open = true;
                            self.input = InputState::default();
                            sess.mixer.stop_engine();
                            sess.mixer.stop_drift();
                            sess.mixer.stop_booster();
                            emit_status(&self.on_status, "mission_hud", &mission.to_hud_json());
                        }
                    }
                }
                if sess.is_award_podium_open() {
                    if sess.podium_auto_return_ready() {
                        self.input = InputState::default();
                        sess.exit_award_podium_to_room(gpu);
                    }
                } else if !is_mission_run && sess.world.phase == RacePhase::Finished && !sess.menu.open {
                    let is_mp = ROOM_CLIENT.with(|c| {
                        c.borrow().as_ref().is_some_and(|rc| {
                            rc.ws.ready_state() == WebSocket::OPEN && rc.snap.is_some()
                        })
                    });
                    let waiting_on_server_room = ROOM_CLIENT.with(|c| {
                        c.borrow().as_ref().is_some_and(|rc| {
                            rc.ws.ready_state() == WebSocket::OPEN
                                && rc.snap.as_ref().is_some_and(|s| {
                                    s.phase == NetRoomPhase::Racing && s.local_in_active_race()
                                })
                        })
                    });
                    let timed_out_waiting = sess.finish_cam_elapsed_ms >= 13_500.0;
                    let retire_hold_done =
                        sess.world.player_finished || sess.finish_cam_elapsed_ms >= 2_400.0;
                    if (!waiting_on_server_room && retire_hold_done) || timed_out_waiting {
                        if timed_out_waiting && waiting_on_server_room {
                            ROOM_CLIENT.with(|c| {
                                if let Some(rc) = c.borrow_mut().as_mut() {
                                    rc.launched_race_id = 0;
                                    let _ = rc.send_cmd(&RoomCmd::ReturnToLobby);
                                }
                            });
                        }
                        self.input = InputState::default();
                        sess.enter_award_podium(gpu, is_mp);
                    }
                }
                let t_acq0 = Instant::now();
                let tex_res = surface.get_current_texture();
                let acq_us = t_acq0.elapsed().as_micros() as u64;
                self.max_acq_us = self.max_acq_us.max(acq_us);
                let mut ren_us = 0u64;
                let mut pres_us = 0u64;
                match tex_res {
                    wgpu::CurrentSurfaceTexture::Success(frame)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                        let t_ren0 = Instant::now();
                        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
                            format: self.view_format,
                            ..Default::default()
                        });
                        sess.render_to_view(
                            gpu,
                            &view,
                            depth_view,
                            cfg.width,
                            cfg.height,
                        );
                        ren_us = t_ren0.elapsed().as_micros() as u64;
                        self.max_ren_us = self.max_ren_us.max(ren_us);
                        let t_pres0 = Instant::now();
                        gpu.queue.present(frame);
                        pres_us = t_pres0.elapsed().as_micros() as u64;
                        self.max_pres_us = self.max_pres_us.max(pres_us);
                        if self.warm_frames_remaining > 0 {
                            self.warm_frames_remaining -= 1;
                            if self.warm_frames_remaining == 0 {
                                if self.initial_boot_ready_pending {
                                    self.initial_boot_ready_pending = false;
                                    if !self.campaign_overlay_open && self.race_transition.is_none() {
                                        sess.set_bgm_suppressed(false);
                                    }
                                    emit_boot_ready = true;
                                }
                                if self.race_transition.is_none() {
                                    begin_post_load_clock_calibration();
                                }
                            }
                        }

                        let work_ms = frame_start.elapsed().as_secs_f32() * 1000.0;
                        let ema_alpha =
                            (paced_us.max(500) as f32 * 1e-6 * 6.0).clamp(0.01, 0.25);
                        self.ema_work_ms += (work_ms - self.ema_work_ms) * ema_alpha;
                        sess.live_frame_ms = self.ema_work_ms;
                        self.fps_window_frames += 1;
                        let win_s = self.fps_window_start.elapsed().as_secs_f32();
                        if win_s >= 0.35 {
                            sess.live_fps = self.fps_window_frames as f32 / win_s;
                            self.max_step_us = 0;
                            self.max_acq_us = 0;
                            self.max_ren_us = 0;
                            self.max_pres_us = 0;
                            self.fps_window_frames = 0;
                            self.fps_window_start = Instant::now();
                        }
                        // Step any late-arriving cold-network Ogg Vorbis BGM decode incrementally
                        // AFTER `present()` and AFTER `ema_work_ms`, gated on remaining frame
                        // headroom so 450 KB–4.2 MB BGM tracks never drop a live race frame!
                        if let Some(mut job) = self.pending_bgm_decode.take() {
                            let still_valid = job.launch_gen == self.launch_gen
                                && !sess.menu.open
                                && !sess.bgm_suppressed
                                && sess.award_podium.is_none()
                                && !sess.world.player_finished
                                && sess.world.phase != RacePhase::Finished
                                && sess.world.config.track_id == job.expected_track_id;
                            if still_valid {
                                if frame_start.elapsed().as_micros() < 8_000 {
                                    let dec_t0 = Instant::now();
                                    let mut done_clip = None;
                                    let mut failed = false;
                                    while dec_t0.elapsed().as_micros() < 1_500 {
                                        match job.decoder.step_packets(8) {
                                            Ok(Some(clip)) => {
                                                done_clip = Some(Arc::new(clip));
                                                break;
                                            }
                                            Ok(None) => {}
                                            Err(_) => {
                                                failed = true;
                                                break;
                                            }
                                        }
                                    }
                                    if let Some(clip) = done_clip {
                                        sess.apply_decoded_race_bgm(
                                            &job.path,
                                            &job.expected_track_id,
                                            clip,
                                        );
                                    } else if !failed {
                                        self.pending_bgm_decode = Some(job);
                                    }
                                } else {
                                    self.pending_bgm_decode = Some(job);
                                }
                            }
                        }
                    }
                    wgpu::CurrentSurfaceTexture::Lost
                    | wgpu::CurrentSurfaceTexture::Outdated => {
                        self.outdated_count = self.outdated_count.saturating_add(1);
                        surface.configure(&gpu.device, cfg);
                        gpu.ensure_blur_target(cfg.width, cfg.height);
                    }
                    wgpu::CurrentSurfaceTexture::Timeout
                    | wgpu::CurrentSurfaceTexture::Occluded => {
                        self.timeout_count = self.timeout_count.saturating_add(1);
                        if self.warm_frames_remaining > 0 {
                            self.warm_frames_remaining = 0;
                            if self.initial_boot_ready_pending {
                                self.initial_boot_ready_pending = false;
                                if !self.campaign_overlay_open && self.race_transition.is_none() {
                                    sess.set_bgm_suppressed(false);
                                }
                                emit_boot_ready = true;
                            }
                            if self.race_transition.is_none() {
                                begin_post_load_clock_calibration();
                            }
                        }
                    }
                    other => {
                        web_sys::console::warn_1(&JsValue::from_str(&format!(
                            "kr-web skipped frame: {other:?}"
                        )));
                    }
                }
                // Audio ring refills are driven by a dedicated 20 ms timer in JS/Worker so audio
                // never underruns during lobby/loading/frame-skips and adds zero overhead to rAF!
                let pump_us = 0u64;
                let clock_stats = self.display_clock.stats();
                let (ws_connected, ws_rtt_ms, ws_sync_hz) = ROOM_CLIENT.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .map(|rc| {
                            let open = rc.ws.ready_state() == WebSocket::OPEN;
                            let rtt = if rc.clock.samples > 0 { rc.clock.rtt_ms } else { 0 };
                            let shz = rc.snap.as_ref().map(|s| s.sync_hz).unwrap_or(0);
                            (open, rtt, shz)
                        })
                        .unwrap_or((false, 0, 0))
                });
                PERF_TELEMETRY.with(|c| {
                    let mut t = c.borrow_mut();
                    t.ready = true;
                    t.backend = self.backend_name;
                    t.msaa = gpu.msaa_samples;
                    t.aniso = gpu.anisotropy_clamp;
                    t.w = cfg.width;
                    t.h = cfg.height;
                    t.raw_w = self.raw_size.0;
                    t.raw_h = self.raw_size.1;
                    t.render_scale = self.render_scale.as_str();
                    t.fps_mode = self.fps_mode.as_str();
                    t.menu_open = sess.menu.open;
                    // Reuse the telemetry String instead of allocating a fresh copy every frame.
                    let cur_track: &str = if sess.menu.open {
                        sess.menu.current_track_id()
                    } else {
                        &sess.world.config.track_id
                    };
                    if t.track_id != cur_track {
                        t.track_id.clear();
                        t.track_id.push_str(cur_track);
                    }
                    t.game_mode = mode_to_key(sess.world.config.mode);
                    t.fps = sess.live_fps;
                    t.pacer_hz = if self.fps_mode == FpsMode::Unlocked {
                        0
                    } else {
                        self.display_clock.target_hz(refreshes_per_frame)
                    };
                    // Report whether offscreen VRAM composition is actually active for the current
                    // frame: menus always compose when enabled, whereas 3D scenes only compose at 1x MSAA.
                    t.compose = gpu.offscreen_compose && (sess.menu.open || gpu.msaa_samples <= 1);
                    t.display_hz = self.display_clock.display_hz();
                    t.display_period_ms = self.display_clock.period_ms().unwrap_or(0.0);
                    t.rpf = refreshes_per_frame;
                    t.raf_ts_active = raf_ts_active;
                    t.work_ms = self.ema_work_ms;
                    t.rendered_frames = t.rendered_frames.saturating_add(1);
                    t.clock_stalls = clock_stats.stalls;
                    t.clock_reanchors = clock_stats.reanchors;
                    t.clock_switches = clock_stats.monitor_switches;
                    t.clock_dups = clock_stats.dup_ticks;
                    t.clock_multi = clock_stats.multi_refresh_ticks;
                    t.max_step_us = t.max_step_us.max(step_us);
                    t.max_acq_us = t.max_acq_us.max(acq_us);
                    t.max_ren_us = t.max_ren_us.max(ren_us);
                    t.max_pres_us = t.max_pres_us.max(pres_us);
                    t.max_pump_us = t.max_pump_us.max(pump_us);
                    t.resizes = self.resize_count;
                    t.outdated = self.outdated_count;
                    t.timeouts = self.timeout_count;
                    t.ws_connected = ws_connected;
                    t.ws_rtt_ms = ws_rtt_ms;
                    t.ws_sync_hz = ws_sync_hz;
                });
            }
            if emit_boot_ready {
                self.emit_ready_status();
            }
            self.sync_room_chat_ui();
        }

        fn handle_event(&mut self, event: WebEvent) {
            match event {
                WebEvent::SessionReady(Ok(mut ready)) => {
                    let now = Instant::now();
                    ACTIVE_MIXER.with(|cell| {
                        *cell.borrow_mut() = Some(ready.session.mixer.clone());
                    });
                    // Sync any already-arrived room snapshot / room directory into the native
                    // in-canvas KartRider Waiting Room UI and open directly into the room unless
                    // a multiplayer race is already loading/active!
                    ROOM_CLIENT.with(|cell| {
                        if let Some(rc) = cell.borrow().as_ref() {
                            ready.session.menu.server_connected =
                                rc.ws.ready_state() == WebSocket::OPEN;
                            if !rc.rooms.is_empty() {
                                ready.session.menu.apply_room_list(rc.rooms.clone());
                            }
                            if let Some(ref snap) = rc.snap {
                                let in_race = snap.local_in_active_race();
                                ready.session.menu.apply_room_snapshot(snap.clone());
                                ready.session.menu.open = !in_race;
                                ready.session.menu.race_loaded = in_race;
                            } else {
                                ready.session.menu.open = true;
                                ready.session.menu.screen = MenuScreen::Lobby;
                                ready.session.menu.race_loaded = false;
                            }
                        } else {
                            ready.session.menu.open = true;
                            ready.session.menu.screen = MenuScreen::Lobby;
                            ready.session.menu.race_loaded = false;
                        }
                    });
                    INITIAL_PROFILE.with(|cell| {
                        if let Some(prof) = cell.borrow().clone() {
                            ready.session.menu.apply_profile(prof);
                        }
                    });
                    ready.session.menu.lang = INITIAL_LANG.with(|c| c.borrow().clone());
                    ready.session.menu.web_dom_chat = true;
                    ready.session.menu.tz_offset_secs =
                        -(js_sys::Date::new_0().get_timezone_offset() as i32) * 60;
                    let init_audio = format!(
                        "{{\"enabled\":{},\"master\":{:.3},\"bgm\":{:.3},\"sfx\":{:.3},\"bgmMuted\":{},\"sfxMuted\":{}}}",
                        if ready.session.menu.audio_enabled { "true" } else { "false" },
                        ready.session.menu.master_volume,
                        ready.session.menu.bgm_volume,
                        ready.session.menu.sfx_volume,
                        if ready.session.menu.bgm_muted { "true" } else { "false" },
                        if ready.session.menu.sfx_muted { "true" } else { "false" },
                    );
                    emit_status(&self.on_status, "audio_state", &init_audio);
                    if let Some(blocked) = SESSION_BLOCKED_REASON.with(|c| c.borrow().clone()) {
                        self.session_blocked_reason = Some(blocked.clone());
                        ready.session.menu.open = true;
                        ready.session.menu.screen = MenuScreen::Lobby;
                        ready.session.menu.room_snapshot = None;
                        ready.session.menu.server_connected = false;
                        ready.session.menu.status_error = Some(blocked.to_ascii_uppercase());
                        emit_status(&self.on_status, "session_blocked", &blocked);
                    }
                    // Keep BGM muted until the first rendered Lobby frames have presented to GPU
                    // so the login overlay never reveals a blank canvas or premature lobby audio.
                    ready.session.set_bgm_suppressed(true);
                    ready.session.ensure_menu_preview(&ready.gpu);

                    self.gpu = Some(ready.gpu);
                    self.surface = Some(ready.surface);
                    self.surface_cfg = Some(ready.surface_cfg);
                    self.view_format = ready.view_format;
                    self.depth_view = Some(ready.depth_view);
                    self.session = Some(ready.session);
                    self.backend_name = ready.backend_name;
                    self.is_amd_gpu = ready.is_amd_gpu;
                    self.is_intel_gpu = ready.is_intel_gpu;
                    PERF_TELEMETRY.with(|c| {
                        let mut t = c.borrow_mut();
                        t.adapter_name = ready.adapter_name;
                        t.adapter_type = ready.adapter_type;
                        t.adapter_driver = ready.adapter_driver;
                        t.adapter_driver_info = ready.adapter_driver_info;
                        t.gl_diag_json = ready.gl_diag_json;
                    });
                    let (rw, rh) = self.raw_size;
                    self.apply_surface_resize(rw, rh);
                    if let (Some(gpu), Some(cfg), Some(sess)) =
                        (&self.gpu, &self.surface_cfg, &mut self.session)
                    {
                        let req_msaa = REQUESTED_MAX_MSAA.with(|c| c.get()) as u8;
                        let req_aniso = REQUESTED_MAX_ANISO.with(|c| c.get()) as u8;
                        let req_gpu = REQUESTED_GPU_PREF.with(|c| c.borrow().clone());
                        let req_worker = REQUESTED_WORKER_PREF.with(|c| c.borrow().clone());
                        let req_diag = REQUESTED_DIAG_PREF.with(|c| c.get());
                        let req_drift = REQUESTED_DRIFT_KEY.with(|c| c.borrow().clone());
                        let req_item = REQUESTED_ITEM_KEY.with(|c| c.borrow().clone());
                        let summary = format!(
                            "{} · {}x{} · {}xAA · {}xAF",
                            self.backend_name,
                            cfg.width,
                            cfg.height,
                            gpu.msaa_samples,
                            gpu.anisotropy_clamp
                        );
                        sess.menu.sync_graphics_boot(
                            true,
                            self.render_scale.as_str(),
                            self.fps_mode.as_str(),
                            req_msaa,
                            req_aniso,
                            &req_gpu,
                            &req_worker,
                            req_diag,
                            summary,
                        );
                        sess.menu.sync_controls_boot(&req_drift, &req_item);
                    }
                    self.last_tick = now;
                    self.fps_window_start = now;
                    self.fps_window_frames = 0;
                    self.accum_us = 0;
                    self.display_clock.reset();
                    self.frame_divider.reset();
                    // Defer emitting `"ready"` until 2 rendered frames have presented to GPU!
                    self.initial_boot_ready_pending = true;
                    self.notify_ready();
                    self.ensure_menu_char_packs();
                    self.ensure_menu_track_previews();
                    self.ensure_raf();
                }
                WebEvent::SessionReady(Err(err)) => {
                    emit_status(&self.on_status, "error", &err);
                }
                WebEvent::RequestConfig {
                    track_id,
                    mode_str,
                    speed_type,
                    kart_query,
                    ai_count,
                } => {
                    let Some(sess) = &self.session else {
                        return;
                    };
                    let (kart_id, kart_folder) = resolve_kart(&sess.kart_catalog, &kart_query);
                    let cfg = RaceConfig {
                        track_id,
                        mode: parse_mode_str(&mode_str),
                        speed_type,
                        kart_id,
                        kart_folder: Some(kart_folder),
                        kart_override: None,
                        ai_count,
                        ai_difficulty_pt: 75,
                        laps_override: None,
                        skip_countdown: false,
                        ..Default::default()
                    };
                    self.launch_race_config(cfg);
                }
                WebEvent::LaunchRoomConfig(cfg) => {
                    self.launch_race_config(cfg);
                }
                WebEvent::PacksReady {
                    launch_gen,
                    cfg,
                    packs,
                } => {
                    if launch_gen == self.launch_gen {
                        self.loading_packs = false;
                    }
                    let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) else {
                        return;
                    };
                    for (name, bytes) in packs {
                        if let Err(err) = sess.mount_pack_bytes(&name, bytes) {
                            if launch_gen == self.launch_gen {
                                sess.menu.status_error = Some(err.clone());
                                emit_status(&self.on_status, "error", &err);
                            }
                            return;
                        }
                    }
                    // Discard stale launch if user cancelled/exited or started a newer mission!
                    if launch_gen != self.launch_gen {
                        return;
                    }
                    if let Some((newer_cfg, newer_watch)) = self.pending_room_cfg.take() {
                        self.launch_race_config_with_watch(newer_cfg, newer_watch);
                        return;
                    }
                    if let Some(ref mut tr) = self.race_transition {
                        tr.last_emitted_stage = tr.last_emitted_stage.max(1);
                        Self::emit_race_transition_msg(
                            &self.on_status,
                            true,
                            tr.art_index,
                            58,
                            &tr.track_id,
                            tr.mode_label,
                            "Compiling 3D circuit geometry, road colliders & textures...",
                        );
                    }
                    let aspect = sess.camera.aspect;
                    let bgm_cfg = cfg.clone();
                    let mut start_lazy_bgm = false;
                    match sess.reload_race(gpu, cfg, aspect) {
                        Ok(()) => {
                            sess.menu.open = false;
                            sess.menu.race_loaded = true;
                            sess.menu.status_error = None;
                            if self.race_transition.is_some() {
                                sess.world.hold_for_network_sync();
                                // Keep BGM silenced until the loading overlay dismisses!
                                sess.set_bgm_suppressed(true);
                            } else {
                                sess.set_bgm_suppressed(false);
                            }
                            if let Some(scfg) = &self.surface_cfg {
                                gpu.ensure_blur_target(scfg.width, scfg.height);
                            }
                            if let Some(ref mut tr) = self.race_transition {
                                tr.scene_compiled = true;
                            }
                            self.reset_race_input();
                            self.notify_ready();
                            start_lazy_bgm = true;
                        }
                        Err(err) => {
                            sess.world.mission = None;
                            sess.menu.open = true;
                            sess.menu.status_error = Some(err.clone());
                            if !self.campaign_overlay_open {
                                sess.set_bgm_suppressed(false);
                            }
                            Self::dismiss_race_transition(
                                &self.on_status,
                                &mut self.pending_compile_cfg,
                                &mut self.race_transition,
                            );
                            emit_status(&self.on_status, "mission_hud", "{\"active\":false}");
                            emit_status(&self.on_status, "error", &err);
                        }
                    }
                    if start_lazy_bgm {
                        self.spawn_lazy_bgm_packs(&bgm_cfg);
                    }
                }
                WebEvent::BgmPacksReady { launch_gen, packs } => {
                    if let Some(sess) = &mut self.session {
                        for (name, bytes) in packs {
                            let _ = sess.mount_pack_bytes(&name, bytes);
                        }
                        if launch_gen == self.launch_gen && !sess.menu.open {
                            if sess.bgm_suppressed {
                                // Still behind `#race-transition` overlay: decode synchronously so
                                // BGM starts immediately with zero stall on `3-2-1-GO!`.
                                sess.prewarm_race_bgm();
                            } else if let Some(path) = sess.resolve_active_race_bgm_path() {
                                if sess.bank.is_cached(&path) {
                                    sess.sync_bgm_for_stage();
                                } else if let Ok((resolved, decoder)) =
                                    sess.bank.open_incremental(&sess.vfs, &path)
                                {
                                    // Cold-network mid-race arrival: decode incrementally across
                                    // frames (~1.5 ms/frame after `present()`) for zero frame drops!
                                    self.pending_bgm_decode = Some(PendingBgmDecode {
                                        launch_gen,
                                        expected_track_id: sess.world.config.track_id.clone(),
                                        path: resolved,
                                        decoder,
                                    });
                                }
                            }
                        }
                    }
                }
                WebEvent::CharPacksReady(packs) => {
                    self.loading_char_packs = false;
                    if let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) {
                        for (name, bytes) in packs {
                            let _ = sess.mount_pack_bytes(&name, bytes);
                        }
                        sess.ensure_menu_preview(gpu);
                    }
                    self.ensure_menu_char_packs();
                    self.ensure_menu_track_previews();
                }
                WebEvent::TrackPreviewsReady(items) => {
                    self.loading_track_previews = false;
                    if let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) {
                        for (folder, bytes) in items {
                            sess.register_track_preview_bytes(gpu, &folder, &bytes);
                        }
                    }
                    self.ensure_menu_track_previews();
                }
                WebEvent::PacksFailed { launch_gen, err } => {
                    if launch_gen != self.launch_gen {
                        return;
                    }
                    self.loading_packs = false;
                    self.pending_room_cfg = None;
                    self.clear_race_transition();
                    if let Some(sess) = &mut self.session {
                        sess.world.mission = None;
                        sess.menu.open = true;
                        sess.menu.status_error = Some(err.clone());
                        if !self.campaign_overlay_open {
                            sess.set_bgm_suppressed(false);
                        }
                    }
                    emit_status(&self.on_status, "mission_hud", "{\"active\":false}");
                    emit_status(&self.on_status, "error", &err);
                }
                WebEvent::ToggleMenu => {
                    if let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) {
                        sess.menu.open = !sess.menu.open;
                        sess.menu.status_error = None;
                        if sess.menu.open {
                            sess.ensure_menu_preview(gpu);
                        }
                    }
                    self.ensure_menu_track_previews();
                }
                WebEvent::TouchInput(inp) => {
                    self.touch_input = inp;
                }
                WebEvent::SetPerf { fps, scale } => {
                    self.fps_mode = fps;
                    self.display_clock.reset();
                    self.frame_divider.reset();
                    if self.render_scale != scale {
                        self.render_scale = scale;
                        let (rw, rh) = self.raw_size;
                        self.apply_surface_resize(rw, rh);
                    }
                    if let Some(sess) = &mut self.session {
                        sess.menu.graphics.scale = scale.as_str().to_string();
                        sess.menu.graphics.fps_mode = match fps {
                            FpsMode::Auto | FpsMode::AutoPrefer60 => "auto",
                            FpsMode::LowLat | FpsMode::Vsync => "vsync",
                            FpsMode::Cap120 => "cap120",
                            FpsMode::Cap60 => "cap60",
                            FpsMode::Cap30 => "cap30",
                            FpsMode::Unlocked => "unlocked",
                        }
                        .to_string();
                    }
                    self.fps_window_frames = 0;
                    self.fps_window_start = Instant::now();
                }
                WebEvent::WsConnected(connected) => {
                    if let Some(sess) = &mut self.session {
                        sess.menu.server_connected = connected;
                        if !connected && sess.menu.open {
                            sess.menu.room_snapshot = None;
                        }
                    }
                }
                WebEvent::RoomSnapshot(snap) => {
                    let back_to_room = snap.phase == NetRoomPhase::Lobby;
                    let is_waiting = snap.is_waiting_for_match();
                    if back_to_room {
                        self.input = InputState::default();
                    }
                    if let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) {
                        let was_racing = !sess.menu.open && !sess.is_award_podium_open();
                        let race_had_started = sess.world.player_finished
                            || matches!(
                                sess.world.phase,
                                RacePhase::Racing | RacePhase::FinishHold | RacePhase::Finished
                            )
                            || sess.world.elapsed_race_ms() > 0;
                        let keep_podium = sess.is_award_podium_open();
                        let was_in_room_menu =
                            sess.menu.open && sess.menu.screen == MenuScreen::Room;
                        sess.menu.apply_room_snapshot(snap);
                        if is_waiting && sess.menu.open {
                            sess.menu.race_loaded = false;
                        }
                        if back_to_room {
                            if keep_podium {
                                // Stay on the 3D Award Podium while room snapshot updates silently!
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
                                sess.release_race_scene(gpu);
                                if !self.campaign_overlay_open {
                                    sess.set_bgm_suppressed(false);
                                }
                            }
                        }
                        if sess.menu.open {
                            sess.ensure_menu_preview(gpu);
                        }
                    }
                    self.ensure_menu_char_packs();
                    self.ensure_menu_track_previews();
                }
                WebEvent::RoomList { rooms } => {
                    if let Some(sess) = &mut self.session {
                        sess.menu.apply_room_list(rooms);
                    }
                }
                WebEvent::RoomChat { slot, text } => {
                    if let Some(sess) = &mut self.session {
                        sess.menu.push_chat_bubble(slot, text);
                    }
                }
                WebEvent::RoomError(msg) => {
                    let not_in_room = self
                        .session
                        .as_ref()
                        .is_some_and(|s| s.menu.room_snapshot.is_none());
                    if let Some(sess) = &mut self.session {
                        sess.menu.apply_room_error(msg);
                    }
                    if not_in_room {
                        emit_status(&self.on_status, "room_left", "");
                    }
                }
                WebEvent::KickedFromRoom(reason) => {
                    self.pending_bgm_decode = None;
                    self.input = InputState::default();
                    if let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) {
                        sess.mixer.stop_engine();
                        sess.mixer.stop_drift();
                        sess.mixer.stop_booster();
                        sess.menu.open = true;
                        sess.menu.race_pause_open = false;
                        sess.menu.race_pause_is_mp = false;
                        sess.menu.screen = MenuScreen::Lobby;
                        sess.menu.modal = RoomModal::None;
                        sess.menu.room_snapshot = None;
                        sess.menu.race_loaded = false;
                        sess.release_race_scene(gpu);
                        sess.menu.status_error = Some(reason.to_ascii_uppercase());
                        if !self.campaign_overlay_open {
                            sess.set_bgm_suppressed(false);
                        }
                        sess.ensure_menu_preview(gpu);
                    }
                    emit_status(&self.on_status, "room_left", "");
                }
                WebEvent::SessionBlocked(reason) => {
                    self.pending_bgm_decode = None;
                    self.session_blocked_reason = Some(reason.clone());
                    self.input = InputState::default();
                    if let Some(sess) = &mut self.session {
                        sess.mixer.stop_engine();
                        sess.mixer.stop_drift();
                        sess.mixer.stop_booster();
                        sess.menu.open = true;
                        sess.menu.race_pause_open = false;
                        sess.menu.screen = MenuScreen::Lobby;
                        sess.menu.modal = RoomModal::None;
                        sess.menu.room_snapshot = None;
                        sess.menu.server_connected = false;
                        sess.menu.race_loaded = false;
                        sess.menu.status_error = Some(reason.to_ascii_uppercase());
                        sess.sync_bgm_for_stage();
                    }
                    emit_status(&self.on_status, "session_blocked", &reason);
                }
                WebEvent::ProfileUpdated(prof) => {
                    let mut lb_sync_json: Option<String> = None;
                    if let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) {
                        sess.menu.apply_profile(prof);
                        sess.menu.status_error = None;
                        let lucci_s = sess.menu.lucci.to_string();
                        sess.menu.status_notice = Some(kr_ui::ui_i18n::t_fmt(
                            &sess.menu.lang,
                            "ui.notice.profile_synced",
                            &[("lucci", &lucci_s)],
                        ));
                        let tid = sess.menu.current_track_id();
                        if !tid.is_empty() && !tid.eq_ignore_ascii_case("random") {
                            lb_sync_json = Some(format!(
                                "{{\"trackId\":{},\"speedType\":{}}}",
                                json_escape(tid),
                                kr_store::canonical_speed_type(sess.menu.speed_type)
                            ));
                        }
                        sess.ensure_menu_preview(gpu);
                    }
                    if let Some(j) = lb_sync_json {
                        emit_status(&self.on_status, "track_selected", &j);
                    }
                    self.ensure_menu_char_packs();
                    self.ensure_menu_track_previews();
                }
                WebEvent::LeaderboardUpdated(lb) => {
                    if let Some(sess) = &mut self.session {
                        sess.menu.active_leaderboard = Some(lb);
                    }
                }
                WebEvent::StartMission(mcfg) => {
                    self.launch_gen = self.launch_gen.wrapping_add(1);
                    self.pending_bgm_decode = None;
                    self.campaign_overlay_open = false;
                    self.loading_packs = false;
                    self.pending_room_cfg = None;
                    self.pending_compile_cfg = None;
                    self.mission_result_emitted = false;
                    self.input = InputState::default();
                    let launch_cfg = self.session.as_mut().map(|sess| {
                        // CRITICAL: Clear old finished mission immediately so it can NEVER re-emit
                        // `Passed`/`Failed` during `race_transition` before `reload_race` finishes!
                        sess.world.mission = None;
                        sess.menu.race_pause_open = false;
                        sess.menu.race_pause_is_mp = false;
                        sess.menu.room_snapshot = None;
                        sess.mixer.stop_engine();
                        sess.mixer.stop_drift();
                        sess.mixer.stop_booster();
                        // Keep BGM strictly suppressed during pack fetch / compile so Lobby BGM
                        // NEVER bleeds in before the mission track starts!
                        sess.set_bgm_suppressed(true);
                        sess.race_config_from_mission(mcfg)
                    });
                    emit_status(&self.on_status, "mission_hud", "{\"active\":false}");
                    if let Some(cfg) = launch_cfg {
                        self.launch_race_config(cfg);
                    }
                }
                WebEvent::ReturnToLobby => {
                    self.launch_gen = self.launch_gen.wrapping_add(1);
                    self.pending_bgm_decode = None;
                    self.loading_packs = false;
                    self.pending_room_cfg = None;
                    Self::dismiss_race_transition(
                        &self.on_status,
                        &mut self.pending_compile_cfg,
                        &mut self.race_transition,
                    );
                    self.input = InputState::default();
                    self.mission_result_emitted = false;
                    if let (Some(gpu), Some(sess)) = (&self.gpu, &mut self.session) {
                        if sess.is_award_podium_open() {
                            sess.exit_award_podium_to_room(gpu);
                        }
                        sess.world.mission = None;
                        sess.mixer.stop_engine();
                        sess.mixer.stop_drift();
                        sess.mixer.stop_booster();
                        sess.mixer.stop_bgm();
                        sess.reset_bgm_state();
                        sess.menu.open = true;
                        sess.menu.race_pause_open = false;
                        sess.menu.race_pause_is_mp = false;
                        sess.menu.screen = MenuScreen::Lobby;
                        sess.menu.modal = RoomModal::None;
                        sess.menu.race_loaded = false;
                        sess.release_race_scene(gpu);
                        // Only resumes Lobby BGM when `campaign_overlay_open == false` (returns to
                        // Lobby); stays silent when returning to Story/License Hub!
                        sess.set_bgm_suppressed(self.campaign_overlay_open);
                        sess.ensure_menu_preview(gpu);
                    }
                    emit_status(&self.on_status, "mission_hud", "{\"active\":false}");
                }
                WebEvent::SetCampaignOverlayOpen(open) => {
                    self.campaign_overlay_open = open;
                    if open {
                        self.pending_bgm_decode = None;
                        self.input = InputState::default();
                        if let Some(sess) = &mut self.session {
                            sess.mixer.stop_engine();
                            sess.mixer.stop_drift();
                            sess.mixer.stop_booster();
                            sess.set_bgm_suppressed(true);
                        }
                    } else if let Some(sess) = &mut self.session {
                        let race_launching = self.race_transition.is_some()
                            || self.pending_compile_cfg.is_some()
                            || self.loading_packs;
                        if sess.menu.open && !race_launching {
                            sess.set_bgm_suppressed(false);
                        }
                    }
                }
                WebEvent::SetLang(lang) => {
                    if let Some(sess) = &mut self.session {
                        sess.menu.lang = lang;
                    }
                    self.sync_room_chat_ui();
                }
                WebEvent::SendDomChat(text) => {
                    let act = self
                        .session
                        .as_mut()
                        .and_then(|sess| sess.menu.send_chat_text(&text));
                    if let Some(a) = act {
                        self.execute_menu_action(a);
                    } else {
                        self.sync_room_chat_ui();
                    }
                }
                WebEvent::SetChatFocused(focused) => {
                    if let Some(sess) = &mut self.session {
                        sess.menu.chat_focused = focused;
                        if focused {
                            sess.menu.chat_caret_s = 0.0;
                            self.input = InputState::default();
                        }
                    }
                }
                WebEvent::SetRoomModalFields {
                    name,
                    password,
                    focus_password,
                } => {
                    if let Some(sess) = &mut self.session {
                        sess.menu.set_room_modal_fields(name, password, focus_password);
                    }
                    self.sync_room_unicode_ui();
                }
                WebEvent::SubmitRoomModal => {
                    let act = self
                        .session
                        .as_mut()
                        .and_then(|sess| sess.menu.handle_key_enter());
                    if let Some(a) = act {
                        self.execute_menu_action(a);
                    } else {
                        self.sync_room_unicode_ui();
                    }
                }
                WebEvent::CancelRoomModal => {
                    let act = self
                        .session
                        .as_mut()
                        .and_then(|sess| sess.menu.handle_key_escape());
                    if let Some(a) = act {
                        self.execute_menu_action(a);
                    } else {
                        self.sync_room_unicode_ui();
                    }
                }
            }
        }

        fn handle_cursor_moved(&mut self, x: f64, y: f64) {
            if self.campaign_overlay_open {
                return;
            }
            self.cursor_pos = (x, y);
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

        fn handle_left_mouse_button(&mut self, pressed: bool) {
            if !pressed {
                self.left_mouse_down = false;
                if let Some(sess) = &mut self.session {
                    sess.menu.handle_mouse_release();
                    sess.replay_bar_pointer_up();
                }
                return;
            }
            if self.campaign_overlay_open {
                return;
            }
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
            let mut mission_hud_act = None;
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
                    mission_hud_act = sess.mission_hud_click(mx, my, vp_w, vp_h);
                    None
                }
            } else {
                None
            };
            if replay_bar_consumed {
                return;
            }
            if let Some(ma) = mission_hud_act {
                match ma {
                    MissionHudAction::Retry => {
                        emit_status(&self.on_status, "mission_action", "retry");
                    }
                    MissionHudAction::Exit => {
                        emit_status(&self.on_status, "mission_action", "exit");
                    }
                }
            } else if let Some(pa) = podium_act {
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
            } else {
                self.ensure_menu_char_packs();
                self.ensure_menu_track_previews();
                self.sync_room_chat_ui();
            }
        }

        fn handle_keyboard_input(
            &mut self,
            code_str: &str,
            code: KeyCode,
            text_str: &str,
            down: bool,
            repeat: bool,
        ) {
            if self.campaign_overlay_open || is_dom_text_input_focused() {
                return;
            }
            let text = if text_str.is_empty() { None } else { Some(text_str) };
            let menu_open = self.session.as_ref().is_some_and(|s| s.menu.open);
            if menu_open && down && !repeat && self.session.as_ref().is_some_and(|s| s.menu.is_rebinding()) {
                let act = self
                    .session
                    .as_mut()
                    .and_then(|s| s.menu.handle_key_rebind(code_str));
                if let Some(action) = act {
                    self.execute_menu_action(action);
                }
                return;
            }
            let (drift_key, item_key) = self
                .session
                .as_ref()
                .map(|s| (s.menu.graphics.drift_key.clone(), s.menu.graphics.item_key.clone()))
                .unwrap_or_else(|| {
                    (
                        kr_ui::menu_ui::DEFAULT_DRIFT_KEY.to_string(),
                        kr_ui::menu_ui::DEFAULT_ITEM_KEY.to_string(),
                    )
                });
            let podium_open = self
                .session
                .as_ref()
                .is_some_and(|s| s.is_award_podium_open());
            let ui_blocks_input = menu_open
                || podium_open
                || self.session.as_ref().is_some_and(|s| s.menu.race_pause_open);
            if !down && ui_blocks_input {
                if code != KeyCode::Escape {
                    if let Some(action) =
                        kr_ui::menu_ui::match_racing_key(code_str, &drift_key, &item_key)
                    {
                        match action {
                            kr_ui::menu_ui::RacingKeyAction::Drift(bit) => {
                                self.input.set_drift_bit(bit, false);
                            }
                            kr_ui::menu_ui::RacingKeyAction::Item(bit) => {
                                self.input.set_item_bit(bit, false);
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
                }
                return;
            }
            let bound_action = if !ui_blocks_input && code != KeyCode::Escape {
                kr_ui::menu_ui::match_racing_key(code_str, &drift_key, &item_key)
            } else {
                None
            };
                    if bound_action.is_none()
                        && down
                        && !repeat
                        && matches!(code, KeyCode::Tab | KeyCode::AltLeft | KeyCode::AltRight)
                    {
                        if let Some(sess) = &mut self.session {
                            if !sess.menu.open && sess.world.config.mode.is_item_mode() {
                                if sess.world.swap_player_item_slots() {
                                    let _ = kr_audio::trigger_cue(
                                        &mut sess.bank,
                                        &sess.vfs,
                                        &sess.mixer,
                                        "sound/fx/etc/slot_changer",
                                        0.88,
                                        0.0,
                                    );
                                }
                                return;
                            }
                        }
                    }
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
                    let podium_open = self
                        .session
                        .as_ref()
                        .is_some_and(|s| s.is_award_podium_open());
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
                        } else if let Some(sess) = &mut self.session {
                            if sess.menu.race_pause_open {
                                sess.menu.race_pause_open = false;
                                sess.menu.race_pause_is_mp = false;
                            } else if sess.world.phase != RacePhase::Finished {
                                let is_solo = sess.is_single_player_race();
                                sess.menu.race_pause_is_mp = !is_solo;
                                sess.menu.race_pause_open = true;
                                if is_solo {
                                    sess.mixer.stop_engine();
                                    sess.mixer.stop_drift();
                                    sess.mixer.stop_booster();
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
                        } else {
                            self.ensure_menu_track_previews();
                        }
                        return;
                    }

                    if down && self.session.as_ref().is_some_and(|s| s.menu.race_pause_open) {
                        return;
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
    }
}
