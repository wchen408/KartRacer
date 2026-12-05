//! Interactive 1920x1080 native Metal/wgpu viewport window for tracks and karts.

use std::sync::Arc;
use web_time::Instant;

use glam::Vec3;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::camera::{Camera, RENDER_HEIGHT, RENDER_WIDTH};
use crate::renderer::{GpuScene, KrGpu, RenderOptions};

#[cfg(not(target_arch = "wasm32"))]
pub struct ViewerApp<F>
where
    F: FnOnce(&KrGpu) -> (GpuScene, Camera, RenderOptions),
{
    title: String,
    loader: Option<F>,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    surface_cfg: Option<wgpu::SurfaceConfiguration>,
    depth_view: Option<wgpu::TextureView>,
    gpu: Option<KrGpu>,
    scene: Option<GpuScene>,
    camera: Camera,
    opts: RenderOptions,
    keys: [bool; 6], // W, S, A, D, Space, Shift
    dragging: bool,
    last_cursor: Option<(f64, f64)>,
    last_frame: Instant,
}

#[cfg(not(target_arch = "wasm32"))]
impl<F> ViewerApp<F>
where
    F: FnOnce(&KrGpu) -> (GpuScene, Camera, RenderOptions),
{
    pub fn run(title: impl Into<String>, loader: F) {
        let event_loop = EventLoop::new().expect("event loop");
        let mut app = Self {
            title: title.into(),
            loader: Some(loader),
            window: None,
            surface: None,
            surface_cfg: None,
            depth_view: None,
            gpu: None,
            scene: None,
            camera: Camera::default(),
            opts: RenderOptions::default(),
            keys: [false; 6],
            dragging: false,
            last_cursor: None,
            last_frame: Instant::now(),
        };
        let _ = event_loop.run_app(&mut app);
    }

    fn update_camera(&mut self, dt: f32) {
        let speed = 55.0 * dt;
        let forward = self.camera.forward();
        let right = self.camera.right_rh();
        let mut delta = Vec3::ZERO;
        if self.keys[0] {
            delta += forward;
        }
        if self.keys[1] {
            delta -= forward;
        }
        if self.keys[2] {
            delta -= right;
        }
        if self.keys[3] {
            delta += right;
        }
        if self.keys[4] {
            delta += Vec3::Z;
        }
        if self.keys[5] {
            delta -= Vec3::Z;
        }
        if delta != Vec3::ZERO {
            delta = delta.normalize() * speed;
            self.camera.eye += delta;
            self.camera.target += delta;
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl<F> ApplicationHandler for ViewerApp<F>
where
    F: FnOnce(&KrGpu) -> (GpuScene, Camera, RenderOptions),
{
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));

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
        let w = size.width.max(1);
        let h = size.height.max(1);
        let gpu = KrGpu::from_adapter(&adapter, format, false);
        let cfg = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: w,
            height: h,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&gpu.device, &cfg);
        let depth_tex = gpu.create_depth_texture(w, h);
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let loader = self.loader.take().expect("loader");
        let (scene, mut cam, opts) = loader(&gpu);
        cam.aspect = RENDER_WIDTH as f32 / RENDER_HEIGHT as f32;
        if w > 0 && h > 0 {
            cam.aspect = w as f32 / h as f32;
        }
        self.camera = cam;
        self.opts = opts;
        self.gpu = Some(gpu);
        self.scene = Some(scene);
        self.surface = Some(surface);
        self.surface_cfg = Some(cfg);
        self.depth_view = Some(depth_view);
        self.window = Some(window);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let (Some(gpu), Some(surface), Some(cfg)) =
                    (&self.gpu, &self.surface, &mut self.surface_cfg)
                {
                    if new_size.width > 0 && new_size.height > 0 {
                        cfg.width = new_size.width;
                        cfg.height = new_size.height;
                        surface.configure(&gpu.device, cfg);
                        let dt = gpu.create_depth_texture(cfg.width, cfg.height);
                        self.depth_view = Some(dt.create_view(&wgpu::TextureViewDescriptor::default()));
                        self.camera.aspect = cfg.width as f32 / cfg.height as f32;
                    }
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        ..
                    },
                ..
            } => {
                let down = state == ElementState::Pressed;
                match code {
                    KeyCode::KeyW | KeyCode::ArrowUp => self.keys[0] = down,
                    KeyCode::KeyS | KeyCode::ArrowDown => self.keys[1] = down,
                    KeyCode::KeyA | KeyCode::ArrowLeft => self.keys[2] = down,
                    KeyCode::KeyD | KeyCode::ArrowRight => self.keys[3] = down,
                    KeyCode::Space => self.keys[4] = down,
                    KeyCode::ShiftLeft | KeyCode::ShiftRight => self.keys[5] = down,
                    KeyCode::Escape if down => event_loop.exit(),
                    _ => {}
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                self.dragging = state == ElementState::Pressed;
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some((lx, ly)) = self.last_cursor {
                    if self.dragging {
                        let dx = (position.x - lx) as f32 * 0.004;
                        let dy = (position.y - ly) as f32 * 0.004;
                        let dist = (self.camera.target - self.camera.eye).length().max(1.0);
                        let f = self.camera.forward();
                        let yaw = f.y.atan2(f.x) - dx;
                        let pitch = (f.z.clamp(-0.99, 0.99).asin() - dy).clamp(-1.45, 1.45);
                        let new_f = Vec3::new(
                            pitch.cos() * yaw.cos(),
                            pitch.cos() * yaw.sin(),
                            pitch.sin(),
                        );
                        self.camera.target = self.camera.eye + new_f * dist;
                    }
                }
                self.last_cursor = Some((position.x, position.y));
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().clamp(0.0, 0.1);
                self.last_frame = now;
                self.update_camera(dt);

                if let (Some(gpu), Some(scene), Some(surface), Some(depth_view)) =
                    (&self.gpu, &self.scene, &self.surface, &self.depth_view)
                {
                    if let wgpu::CurrentSurfaceTexture::Success(frame)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(frame) =
                        surface.get_current_texture()
                    {
                        let view = frame
                            .texture
                            .create_view(&wgpu::TextureViewDescriptor::default());
                        gpu.render_to_view(scene, &self.camera, &self.opts, &view, depth_view);
                        gpu.queue.present(frame);
                    }
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }
}
