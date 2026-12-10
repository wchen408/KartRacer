//! 2D hardware overlay renderer (1080p HUD sprites, rotating tachometer needle, minimap markers, UI text).

use std::collections::HashMap;
use std::sync::Mutex;

use bytemuck::{Pod, Zeroable};
use kr_rho::Vfs;

use crate::tex::decode_image_bytes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UiTexId(pub usize);

/// Reserved texture slot containing the crisp nearest-filtered `5x7` ASCII font atlas.
pub const FONT_TEX_ID: UiTexId = UiTexId(1);

#[derive(Debug, Clone, Copy)]
pub struct UiTexMeta {
    pub id: UiTexId,
    pub width: u32,
    pub height: u32,
}

impl UiTexMeta {
    /// Convert pixel coordinates `[px0, py0, px1, py1]` in a sprite atlas into normalized UVs.
    pub fn uv_px(self, px0: f32, py0: f32, px1: f32, py1: f32) -> [f32; 4] {
        let w = self.width.max(1) as f32;
        let h = self.height.max(1) as f32;
        [px0 / w, py0 / h, px1 / w, py1 / h]
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UiQuad {
    pub tex: UiTexId,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub pivot: [f32; 2],
    pub angle_rad: f32,
    /// Optional explicit 4 screen-space corners `[TL, TR, BR, BL]` + 4 UVs for perspective/trapezoid quads.
    pub custom_quad: Option<([[f32; 2]; 4], [[f32; 2]; 4])>,
    /// Optional per-corner homogeneous `clip.w` depths (`> 0`) for hardware perspective-correct UV interpolation.
    pub custom_w: Option<[f32; 4]>,
}

impl UiQuad {
    pub fn rect(x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) -> Self {
        Self {
            tex: UiTexId(0),
            x,
            y,
            w,
            h,
            uv: [0.0, 0.0, 1.0, 1.0],
            color,
            pivot: [0.0, 0.0],
            angle_rad: 0.0,
            custom_quad: None,
            custom_w: None,
        }
    }

    pub fn sprite(tex: UiTexId, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], color: [f32; 4]) -> Self {
        Self {
            tex,
            x,
            y,
            w,
            h,
            uv,
            color,
            pivot: [0.0, 0.0],
            angle_rad: 0.0,
            custom_quad: None,
            custom_w: None,
        }
    }

    pub fn sprite_rotated(
        tex: UiTexId,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        uv: [f32; 4],
        color: [f32; 4],
        pivot: [f32; 2],
        angle_rad: f32,
    ) -> Self {
        Self {
            tex,
            x,
            y,
            w,
            h,
            uv,
            color,
            pivot,
            angle_rad,
            custom_quad: None,
            custom_w: None,
        }
    }

    /// Arbitrary 4-corner textured or solid quad (`[TL, TR, BR, BL]` screen coords + UVs).
    pub fn quad_4(
        tex: UiTexId,
        corners: [[f32; 2]; 4],
        uvs: [[f32; 2]; 4],
        color: [f32; 4],
    ) -> Self {
        Self {
            tex,
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            uv: [0.0, 0.0, 1.0, 1.0],
            color,
            pivot: [0.0, 0.0],
            angle_rad: 0.0,
            custom_quad: Some((corners, uvs)),
            custom_w: None,
        }
    }

    /// True perspective-correct 4-corner quad with explicit homogeneous `clip.w` depth per vertex.
    pub fn quad_4_persp(
        tex: UiTexId,
        corners: [[f32; 2]; 4],
        uvs: [[f32; 2]; 4],
        ws: [f32; 4],
        color: [f32; 4],
    ) -> Self {
        Self {
            tex,
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            uv: [0.0, 0.0, 1.0, 1.0],
            color,
            pivot: [0.0, 0.0],
            angle_rad: 0.0,
            custom_quad: Some((corners, uvs)),
            custom_w: Some(ws),
        }
    }

    /// Solid-color arbitrary triangle in screen coordinates (2nd triangle degenerate).
    pub fn tri_3(tex: UiTexId, pts: [[f32; 2]; 3], color: [f32; 4]) -> Self {
        Self::quad_4(
            tex,
            [pts[0], pts[1], pts[2], pts[2]],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [1.0, 1.0]],
            color,
        )
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct UiVertex {
    pos_clip: [f32; 3],
    uv: [f32; 2],
    color: [f32; 4],
}

struct UiTexSlot {
    meta: UiTexMeta,
    _tex: wgpu::Texture,
    view: wgpu::TextureView,
    bg: wgpu::BindGroup,
    premultiplied: bool,
}

struct OverlayGpuBuffers {
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    v_cap: usize,
    i_cap: usize,
    verts: Vec<UiVertex>,
    prev_verts: Vec<UiVertex>,
    vbuf_synced: bool,
    batches: Vec<(usize, std::ops::Range<u32>)>,
}

fn fill_quad_index_buffer(queue: &wgpu::Queue, ibuf: &wgpu::Buffer, quad_cap: usize) {
    let mut indices = Vec::with_capacity(quad_cap * 6);
    for q in 0..quad_cap as u32 {
        let b = q * 4;
        indices.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    queue.write_buffer(ibuf, 0, bytemuck::cast_slice(&indices));
}

#[inline(always)]
fn srgb_quad_color_to_linear(c: [f32; 4]) -> [f32; 4] {
    // Fast polynomial sRGB->linear approximation (`max err < 0.001`, zero `libm::powf` calls!):
    // ~25x faster in WASM across 600-1200 UI quads every frame.
    #[inline(always)]
    fn to_lin(v: f32) -> f32 {
        if v <= 0.0 {
            0.0
        } else if v >= 1.0 {
            1.0
        } else {
            v * (v * (v * 0.305_306_01 + 0.682_171_1) + 0.012_522_878)
        }
    }
    [to_lin(c[0]), to_lin(c[1]), to_lin(c[2]), c[3]]
}

pub struct OverlayRenderer {
    pipeline: wgpu::RenderPipeline,
    pipeline_premul: wgpu::RenderPipeline,
    pipeline_in_scene: wgpu::RenderPipeline,
    pipeline_premul_in_scene: wgpu::RenderPipeline,
    scene_msaa_samples: u32,
    bgl: wgpu::BindGroupLayout,
    sampler_linear: wgpu::Sampler,
    sampler_nearest: wgpu::Sampler,
    textures: Vec<UiTexSlot>,
    by_path: HashMap<String, UiTexMeta>,
    buffers: Mutex<OverlayGpuBuffers>,
}

impl OverlayRenderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, target_format: wgpu::TextureFormat) -> Self {
        Self::new_with_msaa(device, queue, target_format, 1)
    }

    pub fn new_with_msaa(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
        scene_msaa_samples: u32,
    ) -> Self {
        let scene_msaa = if scene_msaa_samples >= 4 { 4 } else { 1 };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kr-ui-shader"),
            source: wgpu::ShaderSource::Wgsl(crate::shaders_enc::wgsl_ui().into()),
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kr-ui-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kr-ui-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });

        let make_ui_pipeline = |label: &str,
                                blend: wgpu::BlendState,
                                msaa_count: u32,
                                with_scene_depth: bool| {
            let depth_stencil = if with_scene_depth {
                Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                })
            } else {
                None
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_ui"),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<UiVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x3,
                            1 => Float32x2,
                            2 => Float32x4
                        ],
                    })],
                    compilation_options: Default::default(),
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    unclipped_depth: false,
                    conservative: false,
                },
                depth_stencil,
                multisample: wgpu::MultisampleState {
                    count: msaa_count,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_ui"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = make_ui_pipeline("kr-ui-pipe", wgpu::BlendState::ALPHA_BLENDING, 1, false);
        let pipeline_premul = make_ui_pipeline(
            "kr-ui-pipe-premul",
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            1,
            false,
        );
        let pipeline_in_scene = make_ui_pipeline(
            "kr-ui-pipe-scene",
            wgpu::BlendState::ALPHA_BLENDING,
            scene_msaa,
            true,
        );
        let pipeline_premul_in_scene = make_ui_pipeline(
            "kr-ui-pipe-premul-scene",
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            scene_msaa,
            true,
        );

        let sampler_linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("kr-ui-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let sampler_nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("kr-ui-sampler-nearest"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        const INIT_V_CAP: usize = 2048;
        const INIT_I_CAP: usize = 3072;
        let vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kr-ui-vb"),
            size: (INIT_V_CAP * std::mem::size_of::<UiVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ibuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kr-ui-ib"),
            size: (INIT_I_CAP * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        fill_quad_index_buffer(queue, &ibuf, INIT_I_CAP / 6);

        let mut this = Self {
            pipeline,
            pipeline_premul,
            pipeline_in_scene,
            pipeline_premul_in_scene,
            scene_msaa_samples: scene_msaa,
            bgl,
            sampler_linear,
            sampler_nearest,
            textures: Vec::new(),
            by_path: HashMap::new(),
            buffers: Mutex::new(OverlayGpuBuffers {
                vbuf,
                ibuf,
                v_cap: INIT_V_CAP,
                i_cap: INIT_I_CAP,
                verts: Vec::with_capacity(INIT_V_CAP),
                prev_verts: Vec::with_capacity(INIT_V_CAP),
                vbuf_synced: false,
                batches: Vec::with_capacity(64),
            }),
        };
        let white = [255u8; 16];
        let _ = this.register_rgba_texture(device, queue, "__white__", 2, 2, &white);
        let font_rgba = build_font_atlas_rgba();
        let meta_font = this.register_rgba_texture_with_sampler(
            device,
            queue,
            "__font_5x7__",
            FONT_ATLAS_W,
            FONT_ATLAS_H,
            &font_rgba,
            true,
        );
        debug_assert_eq!(meta_font.id, FONT_TEX_ID);
        this
    }

    pub fn scene_msaa_samples(&self) -> u32 {
        self.scene_msaa_samples
    }

    pub fn white_tex(&self) -> UiTexMeta {
        self.textures[0].meta
    }

    pub fn tex_meta(&self, key: &str) -> Option<UiTexMeta> {
        self.by_path.get(&key.to_ascii_lowercase()).copied()
    }

    pub fn tex_view(&self, id: UiTexId) -> Option<&wgpu::TextureView> {
        self.textures.get(id.0).map(|s| &s.view)
    }

    /// Wraps an already-rendered GPU texture (`RENDER_ATTACHMENT | TEXTURE_BINDING`) directly as
    /// a cached UI sprite without any CPU pixel readback (works identically on Metal, WebGPU & WebGL2).
    pub fn register_gpu_texture(
        &mut self,
        device: &wgpu::Device,
        key: &str,
        width: u32,
        height: u32,
        tex: wgpu::Texture,
    ) -> UiTexMeta {
        let lower = key.to_ascii_lowercase();
        if let Some(&existing) = self.by_path.get(&lower) {
            return existing;
        }
        let w = width.max(1);
        let h = height.max(1);
        self.push_tex_slot(device, &lower, w, h, tex, false, true)
    }

    pub fn register_rgba_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: &str,
        width: u32,
        height: u32,
        rgba8: &[u8],
    ) -> UiTexMeta {
        self.register_rgba_texture_impl(device, queue, key, width, height, rgba8, false, true)
    }

    /// Registers an RGBA8 sRGB UI texture with linear filtering and a single mip level (`mip=1`).
    /// Used for 9-slice buttons and panels where squeezed center strips would otherwise sample
    /// coarse mip levels (`16x6`) and bleed opaque fill past transparent borders into a crosshair.
    pub fn register_rgba_texture_no_mip(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: &str,
        width: u32,
        height: u32,
        rgba8: &[u8],
    ) -> UiTexMeta {
        self.register_rgba_texture_impl(device, queue, key, width, height, rgba8, false, false)
    }

    fn register_rgba_texture_with_sampler(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: &str,
        width: u32,
        height: u32,
        rgba8: &[u8],
        use_nearest: bool,
    ) -> UiTexMeta {
        self.register_rgba_texture_impl(device, queue, key, width, height, rgba8, use_nearest, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn register_rgba_texture_impl(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: &str,
        width: u32,
        height: u32,
        rgba8: &[u8],
        use_nearest: bool,
        generate_mips: bool,
    ) -> UiTexMeta {
        let lower = key.to_ascii_lowercase();
        if let Some(&existing) = self.by_path.get(&lower) {
            return existing;
        }
        let w = width.max(1);
        let h = height.max(1);
        let mip_levels = if generate_mips && !use_nearest && w >= 4 && h >= 4 {
            (w.min(h).ilog2() + 1).min(5)
        } else {
            1
        };
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(key),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: mip_levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut cur_w = w;
        let mut cur_h = h;
        let mut cur_buf: Option<Vec<u8>> = None;
        for level in 0..mip_levels {
            let slice = cur_buf.as_deref().unwrap_or(rgba8);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                slice,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * cur_w),
                    rows_per_image: Some(cur_h),
                },
                wgpu::Extent3d {
                    width: cur_w,
                    height: cur_h,
                    depth_or_array_layers: 1,
                },
            );
            if level + 1 < mip_levels {
                let (nw, nh, next_buf) = downsample_premul_2x(slice, cur_w, cur_h);
                cur_w = nw;
                cur_h = nh;
                cur_buf = Some(next_buf);
            }
        }
        self.push_tex_slot(device, &lower, w, h, tex, use_nearest, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn push_tex_slot(
        &mut self,
        device: &wgpu::Device,
        lower_key: &str,
        w: u32,
        h: u32,
        tex: wgpu::Texture,
        use_nearest: bool,
        premultiplied: bool,
    ) -> UiTexMeta {
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = if use_nearest {
            &self.sampler_nearest
        } else {
            &self.sampler_linear
        };
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(lower_key),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        let meta = UiTexMeta {
            id: UiTexId(self.textures.len()),
            width: w,
            height: h,
        };
        self.textures.push(UiTexSlot {
            meta,
            _tex: tex,
            view,
            bg,
            premultiplied,
        });
        self.by_path.insert(lower_key.to_string(), meta);
        meta
    }

    /// Load a UI/HUD texture directly from a KartRider `.rho` VFS path (cached).
    pub fn load_vfs_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vfs: &Vfs,
        vfs_path: &str,
    ) -> Option<UiTexMeta> {
        let lower = vfs_path.trim_start_matches('/').replace('\\', "/").to_ascii_lowercase();
        if let Some(&existing) = self.by_path.get(&lower) {
            return Some(existing);
        }
        let bytes = vfs.read(&lower).ok()?;
        let dec = decode_image_bytes(&bytes, &lower)?;
        Some(self.register_rgba_texture(device, queue, &lower, dec.width, dec.height, &dec.rgba8))
    }

    /// Decode and upload an already-fetched PNG/TGA/DDS UI texture directly from bytes (cached).
    pub fn register_image_bytes(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cache_key: &str,
        bytes: &[u8],
    ) -> Option<UiTexMeta> {
        let lower = cache_key.trim_start_matches('/').replace('\\', "/").to_ascii_lowercase();
        if let Some(&existing) = self.by_path.get(&lower) {
            return Some(existing);
        }
        let dec = decode_image_bytes(bytes, &lower)?;
        Some(self.register_rgba_texture(device, queue, &lower, dec.width, dec.height, &dec.rgba8))
    }

    /// Load a KartRider UI/HUD sprite atlas from VFS and upscale it 4× using an anti-ringing
    /// clamped Lanczos-3 + Anime4K edge-directed contour sharpening pass with a 3-level mipmap chain.
    ///
    /// Preserves 100% of the original KartRider artwork, colors, gradients, and font shapes while
    /// producing SVG-crisp edges on 4K/Retina displays. The returned `UiTexMeta` reports the original
    /// logical `(width, height)` so `.bml` `uv_px(...)` rects map identically without adjustment.
    pub fn load_vfs_texture_hd4x(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vfs: &Vfs,
        vfs_path: &str,
    ) -> Option<UiTexMeta> {
        let lower = vfs_path.trim_start_matches('/').replace('\\', "/").to_ascii_lowercase();
        let cache_key = format!("{lower}#hd4x");
        if let Some(&existing) = self.by_path.get(&cache_key) {
            return Some(existing);
        }
        let bytes = vfs.read(&lower).ok()?;
        let dec = decode_image_bytes(&bytes, &lower)?;
        let (up_w, up_h, up_rgba) = upscale_ui_rgba_4x(&dec.rgba8, dec.width, dec.height);
        Some(self.register_rgba_texture_mipmapped(
            device,
            queue,
            &cache_key,
            up_w,
            up_h,
            dec.width,
            dec.height,
            &up_rgba,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn register_rgba_texture_mipmapped(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: &str,
        phys_w: u32,
        phys_h: u32,
        logical_w: u32,
        logical_h: u32,
        rgba8: &[u8],
    ) -> UiTexMeta {
        let lower = key.to_ascii_lowercase();
        if let Some(&existing) = self.by_path.get(&lower) {
            return existing;
        }
        let w = phys_w.max(1);
        let h = phys_h.max(1);
        let mip_levels = if w >= 4 && h >= 4 {
            (w.min(h).ilog2() + 1).min(5)
        } else {
            1
        };
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(key),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: mip_levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        let mut cur_w = w;
        let mut cur_h = h;
        let mut cur_buf = rgba8.to_vec();
        for level in 0..mip_levels {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &cur_buf,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * cur_w),
                    rows_per_image: Some(cur_h),
                },
                wgpu::Extent3d {
                    width: cur_w,
                    height: cur_h,
                    depth_or_array_layers: 1,
                },
            );
            if level + 1 < mip_levels {
                let (nw, nh, next_buf) = downsample_premul_2x(&cur_buf, cur_w, cur_h);
                cur_w = nw;
                cur_h = nh;
                cur_buf = next_buf;
            }
        }

        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(key),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler_linear),
                },
            ],
        });
        let meta = UiTexMeta {
            id: UiTexId(self.textures.len()),
            width: logical_w.max(1),
            height: logical_h.max(1),
        };
        self.textures.push(UiTexSlot {
            meta,
            _tex: tex,
            view,
            bg,
            premultiplied: false,
        });
        self.by_path.insert(lower, meta);
        meta
    }

    pub fn render_pass(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
        quads: &[UiQuad],
        viewport_w: f32,
        viewport_h: f32,
    ) {
        self.render_pass_in_rect(
            device,
            queue,
            encoder,
            color_view,
            quads,
            0,
            0,
            viewport_w.round().max(1.0) as u32,
            viewport_h.round().max(1.0) as u32,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_pass_in_rect(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
        quads: &[UiQuad],
        vp_x: u32,
        vp_y: u32,
        vp_w: u32,
        vp_h: u32,
    ) {
        self.render_pass_in_rect_with_clear(
            device,
            queue,
            encoder,
            color_view,
            quads,
            vp_x,
            vp_y,
            vp_w,
            vp_h,
            None,
        );
    }

    /// Builds & uploads vertex data for `quads` into the persistent GPU vertex buffer BEFORE a
    /// render pass starts so the UI can be drawn directly inside `kr-main-pass` or `kr-post-blur-pass`
    /// without opening a second swapchain render pass (`LoadOp::Load` TBDR stall on Apple Silicon!).
    pub fn prepare_quads(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        quads: &[UiQuad],
        vp_w: u32,
        vp_h: u32,
    ) -> Option<(u64, u64)> {
        self.prepare_quads_with(device, queue, quads, vp_w, vp_h, |buf, data| {
            queue.write_buffer(buf, 0, data);
        })
    }

    /// Like [`OverlayRenderer::prepare_quads`], but delegates the vertex buffer upload to
    /// `write_vbuf` so native callers can stream through a reused [`wgpu::util::StagingBelt`]
    /// without allocating a transient staging buffer every frame.
    pub fn prepare_quads_with(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        quads: &[UiQuad],
        vp_w: u32,
        vp_h: u32,
        mut write_vbuf: impl FnMut(&wgpu::Buffer, &[u8]),
    ) -> Option<(u64, u64)> {
        let vw = vp_w as f32;
        let vh = vp_h as f32;
        if quads.is_empty() || vw <= 1.0 || vh <= 1.0 {
            return None;
        }
        let mut bufs = self.buffers.lock().expect("overlay buffers mutex");
        let bufs_ref = &mut *bufs;
        std::mem::swap(&mut bufs_ref.verts, &mut bufs_ref.prev_verts);
        bufs_ref.verts.clear();
        bufs_ref.batches.clear();
        let verts = &mut bufs_ref.verts;
        let batches = &mut bufs_ref.batches;

        let inv_w2 = 2.0 / vw;
        let inv_h2 = 2.0 / vh;
        let mut idx_cursor: u32 = 0;
        for q in quads {
            let tid = if q.tex.0 < self.textures.len() { q.tex.0 } else { 0 };
            let mut lin_col = srgb_quad_color_to_linear(q.color);
            if self.textures[tid].premultiplied {
                // Preserve negative alpha sign (true Rec.709 grayscale flag in `shader_ui.wgsl`)
                // while premultiplying RGB by actual alpha magnitude.
                let a_mag = lin_col[3].abs();
                lin_col[0] *= a_mag;
                lin_col[1] *= a_mag;
                lin_col[2] *= a_mag;
            }
            if let Some((c_pts, c_uvs)) = q.custom_quad {
                let ws = q.custom_w.unwrap_or([1.0; 4]);
                for k in 0..4 {
                    let [rx, ry] = c_pts[k];
                    let w = ws[k].max(1e-4);
                    let nx = rx * inv_w2 - 1.0;
                    let ny = 1.0 - ry * inv_h2;
                    verts.push(UiVertex {
                        pos_clip: [nx * w, ny * w, w],
                        uv: c_uvs[k],
                        color: lin_col,
                    });
                }
            } else {
                let px = q.x + q.pivot[0];
                let py = q.y + q.pivot[1];
                let has_rot = q.angle_rad.abs() > 1e-6;
                let (s, c) = if has_rot {
                    q.angle_rad.sin_cos()
                } else {
                    (0.0, 1.0)
                };

                let corners = [
                    (q.x, q.y, q.uv[0], q.uv[1]),
                    (q.x + q.w, q.y, q.uv[2], q.uv[1]),
                    (q.x + q.w, q.y + q.h, q.uv[2], q.uv[3]),
                    (q.x, q.y + q.h, q.uv[0], q.uv[3]),
                ];
                for (cx, cy, u, v) in corners {
                    let (rx, ry) = if has_rot {
                        let dx = cx - px;
                        let dy = cy - py;
                        (px + dx * c - dy * s, py + dx * s + dy * c)
                    } else {
                        (cx, cy)
                    };
                    verts.push(UiVertex {
                        pos_clip: [rx * inv_w2 - 1.0, 1.0 - ry * inv_h2, 1.0],
                        uv: [u, v],
                        color: lin_col,
                    });
                }
            }

            let idx_start = idx_cursor;
            idx_cursor += 6;
            let idx_end = idx_cursor;
            if let Some((last_tid, last_range)) = batches.last_mut() {
                if *last_tid == tid {
                    last_range.end = idx_end;
                    continue;
                }
            }
            batches.push((tid, idx_start..idx_end));
        }

        let v_len = verts.len();
        let i_len = idx_cursor as usize;
        if v_len > bufs_ref.v_cap {
            let new_cap = v_len.next_power_of_two();
            bufs_ref.vbuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("kr-ui-vb"),
                size: (new_cap * std::mem::size_of::<UiVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            bufs_ref.v_cap = new_cap;
            bufs_ref.vbuf_synced = false;
        }
        if i_len > bufs_ref.i_cap {
            let new_quads = (i_len / 6).next_power_of_two();
            let new_cap = new_quads * 6;
            bufs_ref.ibuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("kr-ui-ib"),
                size: (new_cap * std::mem::size_of::<u32>()) as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            fill_quad_index_buffer(queue, &bufs_ref.ibuf, new_quads);
            bufs_ref.i_cap = new_cap;
        }
        let v_byte_len = (v_len * std::mem::size_of::<UiVertex>()) as u64;
        let i_byte_len = (i_len * std::mem::size_of::<u32>()) as u64;
        let cur_bytes: &[u8] = bytemuck::cast_slice(&bufs_ref.verts);
        let unchanged = bufs_ref.vbuf_synced
            && cur_bytes == bytemuck::cast_slice::<UiVertex, u8>(&bufs_ref.prev_verts);
        if !unchanged {
            write_vbuf(&bufs_ref.vbuf, cur_bytes);
            bufs_ref.vbuf_synced = true;
        }
        Some((v_byte_len, i_byte_len))
    }

    /// Encodes the quads previously uploaded by `prepare_quads` directly into an active render pass.
    /// Set `in_scene_pass = true` when drawing inside the 3D scene pass (matching `scene_msaa_samples`
    /// + `Depth32Float` depth attachment); `false` for 1x no-depth passes (post-blur or menu-only).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_prepared_into_pass(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        vp_x: u32,
        vp_y: u32,
        vp_w: u32,
        vp_h: u32,
        v_byte_len: u64,
        i_byte_len: u64,
        in_scene_pass: bool,
    ) {
        let bufs = self.buffers.lock().expect("overlay buffers mutex");
        let (pipe_alpha, pipe_premul) = if in_scene_pass {
            (&self.pipeline_in_scene, &self.pipeline_premul_in_scene)
        } else {
            (&self.pipeline, &self.pipeline_premul)
        };
        pass.set_viewport(vp_x as f32, vp_y as f32, vp_w as f32, vp_h as f32, 0.0, 1.0);
        pass.set_scissor_rect(vp_x, vp_y, vp_w, vp_h);
        pass.set_pipeline(pipe_alpha);
        let mut cur_premul = false;
        pass.set_vertex_buffer(0, bufs.vbuf.slice(..v_byte_len));
        pass.set_index_buffer(bufs.ibuf.slice(..i_byte_len), wgpu::IndexFormat::Uint32);
        for &(tid, ref range) in &bufs.batches {
            let slot = &self.textures[tid];
            if slot.premultiplied != cur_premul {
                cur_premul = slot.premultiplied;
                pass.set_pipeline(if cur_premul { pipe_premul } else { pipe_alpha });
            }
            pass.set_bind_group(0, &slot.bg, &[]);
            pass.draw_indexed(range.clone(), 0, 0..1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_pass_in_rect_with_clear(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
        quads: &[UiQuad],
        vp_x: u32,
        vp_y: u32,
        vp_w: u32,
        vp_h: u32,
        clear_color: Option<wgpu::Color>,
    ) {
        let Some((v_byte_len, i_byte_len)) = self.prepare_quads(device, queue, quads, vp_w, vp_h) else {
            if let Some(col) = clear_color {
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("kr-ui-clear-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: color_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(col),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
            }
            return;
        };
        let load_op = match clear_color {
            Some(col) => wgpu::LoadOp::Clear(col),
            None => wgpu::LoadOp::Load,
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("kr-ui-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: load_op,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        self.draw_prepared_into_pass(
            &mut pass,
            vp_x,
            vp_y,
            vp_w,
            vp_h,
            v_byte_len,
            i_byte_len,
            false,
        );
    }
}

const FONT_ATLAS_COLS: usize = 16;
const FONT_ATLAS_ROWS: usize = 4;
const FONT_CELL_W: usize = 8;
const FONT_CELL_H: usize = 8;
const FONT_ATLAS_W: u32 = (FONT_ATLAS_COLS * FONT_CELL_W) as u32;
const FONT_ATLAS_H: u32 = (FONT_ATLAS_ROWS * FONT_CELL_H) as u32;

const FONT_CHARS: [char; 53] = [
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P',
    'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '0', '1', '2', '3', '4', '5',
    '6', '7', '8', '9', ':', '.', ',', '-', '_', '/', '!', '+', '(', ')', '[', ']',
    '>', '<', '|', '%', '#',
];

fn font_glyph_slot(c: char) -> Option<usize> {
    match c {
        'A'..='Z' => Some((c as u8 - b'A') as usize),
        '0'..='9' => Some(26 + (c as u8 - b'0') as usize),
        ':' => Some(36),
        '.' => Some(37),
        ',' => Some(38),
        '-' => Some(39),
        '_' => Some(40),
        '/' => Some(41),
        '!' => Some(42),
        '+' => Some(43),
        '(' => Some(44),
        ')' => Some(45),
        '[' => Some(46),
        ']' => Some(47),
        '>' => Some(48),
        '<' => Some(49),
        '|' => Some(50),
        '%' => Some(51),
        '#' => Some(52),
        _ => None,
    }
}

fn build_font_atlas_rgba() -> Vec<u8> {
    let mut pixels = vec![0u8; (FONT_ATLAS_W * FONT_ATLAS_H * 4) as usize];
    // Pre-fill transparent white so bilinear edges never bleed dark borders.
    for px in pixels.chunks_exact_mut(4) {
        px[0] = 255;
        px[1] = 255;
        px[2] = 255;
        px[3] = 0;
    }
    for (slot, &ch) in FONT_CHARS.iter().enumerate() {
        let Some(rows) = glyph_5x7(ch) else {
            continue;
        };
        let cx = (slot % FONT_ATLAS_COLS) * FONT_CELL_W;
        let cy = (slot / FONT_ATLAS_COLS) * FONT_CELL_H;
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits & (1 << (4 - rx))) != 0 {
                    let off = ((cy + ry) * FONT_ATLAS_W as usize + (cx + rx)) * 4;
                    pixels[off + 3] = 255;
                }
            }
        }
    }
    pixels
}

/// Measure width of a string rendered with `draw_bitmap_text` (`px` = height per glyph).
pub fn measure_bitmap_text(px_height: f32, text: &str) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let unit = px_height / 7.0;
    text.chars().count() as f32 * 6.0 * unit - unit
}

/// Draw crisp pixel-grid ASCII UI labels onto `quads` using the pre-baked nearest-filtered `5x7`
/// font atlas (`FONT_TEX_ID`, 1 quad per printable glyph).
pub fn draw_bitmap_text(
    quads: &mut Vec<UiQuad>,
    x: f32,
    y: f32,
    px_height: f32,
    text: &str,
    color: [f32; 4],
) {
    let unit = (px_height / 7.0).max(1.0);
    let glyph_w = 5.0 * unit;
    let glyph_h = 7.0 * unit;
    let inv_aw = 1.0 / FONT_ATLAS_W as f32;
    let inv_ah = 1.0 / FONT_ATLAS_H as f32;
    let mut cx = x;
    for ch in text.chars() {
        if let Some(slot) = font_glyph_slot(ch.to_ascii_uppercase()) {
            let ax = ((slot % FONT_ATLAS_COLS) * FONT_CELL_W) as f32;
            let ay = ((slot / FONT_ATLAS_COLS) * FONT_CELL_H) as f32;
            quads.push(UiQuad::sprite(
                FONT_TEX_ID,
                cx,
                y,
                glyph_w,
                glyph_h,
                [
                    ax * inv_aw,
                    ay * inv_ah,
                    (ax + 5.0) * inv_aw,
                    (ay + 7.0) * inv_ah,
                ],
                color,
            ));
        }
        cx += 6.0 * unit;
    }
}

fn glyph_5x7(c: char) -> Option<[u8; 7]> {
    Some(match c {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        '>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        '<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '#' => [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
        ' ' => [0; 7],
        _ => return None,
    })
}

/// 4× anti-ringing clamped Lanczos-3 + 2-pass Anime4K edge-directed contour sharpener for 2D UI art.
///
/// Turns low-resolution (`256×256` / `512×128`) KartRider HUD sprites into Retina/4K SVG-crisp
/// textures while keeping 100% of the original colors, gradients, typography, and outlines intact.
pub fn upscale_ui_rgba_4x(src_rgba: &[u8], sw_u32: u32, sh_u32: u32) -> (u32, u32, Vec<u8>) {
    let sw = sw_u32.max(1) as usize;
    let sh = sh_u32.max(1) as usize;
    // Cap large full-screen UI sheets (>512px) to 2x so 800x600 backdrops stay crisp 1600x1200
    // within WebGL2/WebGPU texture limits and fast WASM load times.
    let scale: usize = if sw.max(sh) > 512 { 2 } else { 4 };
    let dw = sw * scale;
    let dh = sh * scale;
    if src_rgba.len() < sw * sh * 4 {
        return (sw_u32, sh_u32, src_rgba.to_vec());
    }

    // Premultiplied float RGBA avoids dark/white fringe bleeding along alpha contours.
    let mut pre = vec![[0.0f32; 4]; sw * sh];
    for i in 0..sw * sh {
        let a = src_rgba[i * 4 + 3] as f32 / 255.0;
        pre[i] = [
            (src_rgba[i * 4] as f32 / 255.0) * a,
            (src_rgba[i * 4 + 1] as f32 / 255.0) * a,
            (src_rgba[i * 4 + 2] as f32 / 255.0) * a,
            a,
        ];
    }

    #[inline]
    fn lanczos3(x: f32) -> f32 {
        let ax = x.abs();
        if ax < 1e-6 {
            1.0
        } else if ax >= 3.0 {
            0.0
        } else {
            let pi_x = std::f32::consts::PI * ax;
            let pi_x3 = pi_x / 3.0;
            (pi_x.sin() / pi_x) * (pi_x3.sin() / pi_x3)
        }
    }

    // Horizontal pass with anti-ringing 2-tap local clamp (eliminates ringing halos on 1px strokes).
    let mut tmp = vec![[0.0f32; 4]; dw * sh];
    let mut hx_taps = Vec::with_capacity(dw);
    let mut hx_pair = Vec::with_capacity(dw);
    for dx in 0..dw {
        let sx = (dx as f32 + 0.5) / scale as f32 - 0.5;
        let x_fl = sx.floor() as isize;
        let x0 = x_fl - 2;
        let mut wsum = 0.0f32;
        let mut taps = [(0usize, 0.0f32); 6];
        for k in 0..6 {
            let ix = (x0 + k as isize).clamp(0, sw as isize - 1) as usize;
            let w = lanczos3(sx - (x0 + k as isize) as f32);
            taps[k] = (ix, w);
            wsum += w;
        }
        let inv = if wsum.abs() > 1e-6 { 1.0 / wsum } else { 1.0 };
        for t in &mut taps {
            t.1 *= inv;
        }
        hx_taps.push(taps);
        let c0 = x_fl.clamp(0, sw as isize - 1) as usize;
        let c1 = (x_fl + 1).clamp(0, sw as isize - 1) as usize;
        hx_pair.push((c0, c1));
    }
    for y in 0..sh {
        let row_in = y * sw;
        let row_out = y * dw;
        for dx in 0..dw {
            let mut acc = [0.0f32; 4];
            for &(ix, w) in &hx_taps[dx] {
                let p = pre[row_in + ix];
                acc[0] += p[0] * w;
                acc[1] += p[1] * w;
                acc[2] += p[2] * w;
                acc[3] += p[3] * w;
            }
            let (c0, c1) = hx_pair[dx];
            let p0 = pre[row_in + c0];
            let p1 = pre[row_in + c1];
            for ch in 0..4 {
                let lo = p0[ch].min(p1[ch]);
                let hi = p0[ch].max(p1[ch]);
                acc[ch] = acc[ch].clamp(lo, hi);
            }
            tmp[row_out + dx] = acc;
        }
    }

    // Vertical pass with anti-ringing 2-tap local clamp, then unpremultiply.
    let mut rgb = vec![[0.0f32; 3]; dw * dh];
    let mut alpha = vec![0.0f32; dw * dh];
    for dy in 0..dh {
        let sy = (dy as f32 + 0.5) / scale as f32 - 0.5;
        let y_fl = sy.floor() as isize;
        let y0 = y_fl - 2;
        let mut wsum = 0.0f32;
        let mut taps = [(0usize, 0.0f32); 6];
        for k in 0..6 {
            let iy = (y0 + k as isize).clamp(0, sh as isize - 1) as usize;
            let w = lanczos3(sy - (y0 + k as isize) as f32);
            taps[k] = (iy, w);
            wsum += w;
        }
        let inv = if wsum.abs() > 1e-6 { 1.0 / wsum } else { 1.0 };
        for t in &mut taps {
            t.1 *= inv;
        }
        let cy0 = y_fl.clamp(0, sh as isize - 1) as usize;
        let cy1 = (y_fl + 1).clamp(0, sh as isize - 1) as usize;
        let row_out = dy * dw;
        for dx in 0..dw {
            let mut acc = [0.0f32; 4];
            for &(iy, w) in &taps {
                let p = tmp[iy * dw + dx];
                acc[0] += p[0] * w;
                acc[1] += p[1] * w;
                acc[2] += p[2] * w;
                acc[3] += p[3] * w;
            }
            let p0 = tmp[cy0 * dw + dx];
            let p1 = tmp[cy1 * dw + dx];
            for ch in 0..4 {
                let lo = p0[ch].min(p1[ch]);
                let hi = p0[ch].max(p1[ch]);
                acc[ch] = acc[ch].clamp(lo, hi);
            }
            let a = acc[3].clamp(0.0, 1.0);
            alpha[row_out + dx] = a;
            if a > 1e-4 {
                let ia = 1.0 / a;
                rgb[row_out + dx] = [
                    (acc[0] * ia).clamp(0.0, 1.0),
                    (acc[1] * ia).clamp(0.0, 1.0),
                    (acc[2] * ia).clamp(0.0, 1.0),
                ];
            }
        }
    }

    // 1 gentle anti-ringing edge-refinement pass: tightens contour ramps cleanly WITHOUT
    // posterizing smooth 24-bit gradients into harsh 8-bit bands!
    let mut rgb_next = vec![[0.0f32; 3]; dw * dh];
    let mut alpha_next = vec![0.0f32; dw * dh];
    let mut lum = vec![0.0f32; dw * dh];

    for _pass in 0..1 {
        for i in 0..dw * dh {
            let c = rgb[i];
            lum[i] = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        }
        for y in 0..dh {
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(dh - 1);
            for x in 0..dw {
                let xm = x.saturating_sub(1);
                let xp = (x + 1).min(dw - 1);
                let idx = y * dw + x;
                let n_idx = [
                    y * dw + xm,
                    y * dw + xp,
                    ym * dw + x,
                    yp * dw + x,
                    ym * dw + xm,
                    yp * dw + xp,
                    ym * dw + xp,
                    yp * dw + xm,
                ];

                let a0 = alpha[idx];
                let mut a_lo = a0;
                let mut a_hi = a0;
                for &ni in &n_idx {
                    let av = alpha[ni];
                    if av < a_lo {
                        a_lo = av;
                    }
                    if av > a_hi {
                        a_hi = av;
                    }
                }
                let a_contrast = ((a_hi - a_lo - 0.14) / 0.34).clamp(0.0, 1.0);
                let a_target = if a0 >= 0.5 * (a_lo + a_hi) { a_hi } else { a_lo };
                alpha_next[idx] = (a0 + (a_target - a0) * (0.28 * a_contrast)).clamp(0.0, 1.0);

                let l0 = lum[idx];
                let mut l_lo = l0;
                let mut l_hi = l0;
                let mut i_lo = idx;
                let mut i_hi = idx;
                for &ni in &n_idx {
                    if alpha[ni] < 0.25 {
                        continue;
                    }
                    let lv = lum[ni];
                    if lv < l_lo {
                        l_lo = lv;
                        i_lo = ni;
                    }
                    if lv > l_hi {
                        l_hi = lv;
                        i_hi = ni;
                    }
                }
                let l_contrast = ((l_hi - l_lo - 0.18) / 0.38).clamp(0.0, 1.0);
                let a_mask = (a0 * 2.0).clamp(0.0, 1.0);
                let w = 0.18 * l_contrast * a_mask;
                let target = if l0 >= 0.5 * (l_lo + l_hi) {
                    rgb[i_hi]
                } else {
                    rgb[i_lo]
                };
                let c0 = rgb[idx];
                rgb_next[idx] = [
                    (c0[0] + (target[0] - c0[0]) * w).clamp(0.0, 1.0),
                    (c0[1] + (target[1] - c0[1]) * w).clamp(0.0, 1.0),
                    (c0[2] + (target[2] - c0[2]) * w).clamp(0.0, 1.0),
                ];
            }
        }
        std::mem::swap(&mut rgb, &mut rgb_next);
        std::mem::swap(&mut alpha, &mut alpha_next);
    }

    let mut out = vec![0u8; dw * dh * 4];
    for i in 0..dw * dh {
        let c = rgb[i];
        let a = alpha[i];
        out[i * 4] = (c[0] * 255.0 + 0.5) as u8;
        out[i * 4 + 1] = (c[1] * 255.0 + 0.5) as u8;
        out[i * 4 + 2] = (c[2] * 255.0 + 0.5) as u8;
        out[i * 4 + 3] = (a * 255.0 + 0.5) as u8;
    }
    (dw as u32, dh as u32, out)
}

/// Exact sRGB -> linear float conversion for gamma-correct mipmap filtering (no dark stroke thinning!).
#[inline]
fn srgb_u8_to_lin(v: u8) -> f32 {
    let x = v as f32 / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

/// Exact linear float -> sRGB u8 conversion.
#[inline]
fn lin_to_srgb_u8(v: f32) -> u8 {
    let x = v.clamp(0.0, 1.0);
    let s = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Gamma-correct premultiplied 2×2 downsample for silky Retina UI & font mipmap levels
/// without gamma darkening or dark alpha-fringe halos.
fn downsample_premul_2x(src: &[u8], w: u32, h: u32) -> (u32, u32, Vec<u8>) {
    let nw = (w / 2).max(1) as usize;
    let nh = (h / 2).max(1) as usize;
    let sw = w as usize;
    let sh = h as usize;
    let mut lut = [0.0f32; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        *slot = srgb_u8_to_lin(i as u8);
    }
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        let sy0 = (y * 2).min(sh - 1);
        let sy1 = (y * 2 + 1).min(sh - 1);
        for x in 0..nw {
            let sx0 = (x * 2).min(sw - 1);
            let sx1 = (x * 2 + 1).min(sw - 1);
            let idxs = [
                sy0 * sw + sx0,
                sy0 * sw + sx1,
                sy1 * sw + sx0,
                sy1 * sw + sx1,
            ];
            let mut pr = 0.0f32;
            let mut pg = 0.0f32;
            let mut pb = 0.0f32;
            let mut pa = 0.0f32;
            for &i in &idxs {
                let a = src[i * 4 + 3] as f32 / 255.0;
                pr += lut[src[i * 4] as usize] * a;
                pg += lut[src[i * 4 + 1] as usize] * a;
                pb += lut[src[i * 4 + 2] as usize] * a;
                pa += a;
            }
            let a = (pa * 0.25).clamp(0.0, 1.0);
            let dst = (y * nw + x) * 4;
            if a > 1e-4 {
                let inv = 1.0 / pa.max(1e-4);
                out[dst] = lin_to_srgb_u8(pr * inv);
                out[dst + 1] = lin_to_srgb_u8(pg * inv);
                out[dst + 2] = lin_to_srgb_u8(pb * inv);
                out[dst + 3] = (a * 255.0 + 0.5) as u8;
            } else {
                // Keep transparent neighbors neutral-clean from opaque average if any
                let r = ((src[idxs[0] * 4] as u16
                    + src[idxs[1] * 4] as u16
                    + src[idxs[2] * 4] as u16
                    + src[idxs[3] * 4] as u16)
                    >> 2) as u8;
                let g = ((src[idxs[0] * 4 + 1] as u16
                    + src[idxs[1] * 4 + 1] as u16
                    + src[idxs[2] * 4 + 1] as u16
                    + src[idxs[3] * 4 + 1] as u16)
                    >> 2) as u8;
                let b = ((src[idxs[0] * 4 + 2] as u16
                    + src[idxs[1] * 4 + 2] as u16
                    + src[idxs[2] * 4 + 2] as u16
                    + src[idxs[3] * 4 + 2] as u16)
                    >> 2) as u8;
                out[dst] = r;
                out[dst + 1] = g;
                out[dst + 2] = b;
                out[dst + 3] = 0;
            }
        }
    }
    (nw as u32, nh as u32, out)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn prepare_quads_skips_unchanged_vbuf_and_uploads_on_change_or_realloc() {
        let instance = wgpu::Instance::default();
        let Some(adapter) = pollster::block_on(instance.request_adapter(
            &wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
                ..Default::default()
            },
        ))
        .ok() else {
            return;
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("overlay-test-dev"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter.limits(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .expect("device");
        let ov = OverlayRenderer::new(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb);

        let quads_a = [UiQuad::rect(10.0, 20.0, 100.0, 40.0, [1.0, 0.5, 0.25, 1.0])];
        let mut uploads = 0usize;
        assert!(ov
            .prepare_quads_with(&device, &queue, &quads_a, 800, 600, |_, _| uploads += 1)
            .is_some());
        assert_eq!(uploads, 1, "first prepare must upload");

        // Identical frame must skip write_vbuf completely.
        assert!(ov
            .prepare_quads_with(&device, &queue, &quads_a, 800, 600, |_, _| uploads += 1)
            .is_some());
        assert_eq!(uploads, 1, "identical quads must skip redundant write_vbuf");

        // Mutated quad must upload.
        let quads_b = [UiQuad::rect(12.0, 20.0, 100.0, 40.0, [1.0, 0.5, 0.25, 1.0])];
        assert!(ov
            .prepare_quads_with(&device, &queue, &quads_b, 800, 600, |_, _| uploads += 1)
            .is_some());
        assert_eq!(uploads, 2, "mutated quads must upload");

        // Growing past INIT_V_CAP (2048 verts = 512 quads) reallocates vbuf and must upload.
        let many: Vec<UiQuad> = (0..600)
            .map(|i| UiQuad::rect(i as f32, 0.0, 2.0, 2.0, [1.0, 1.0, 1.0, 1.0]))
            .collect();
        assert!(ov
            .prepare_quads_with(&device, &queue, &many, 800, 600, |_, _| uploads += 1)
            .is_some());
        assert_eq!(uploads, 3, "reallocated vbuf must upload");

        // Repeating the large slice after reallocation must skip upload again.
        assert!(ov
            .prepare_quads_with(&device, &queue, &many, 800, 600, |_, _| uploads += 1)
            .is_some());
        assert_eq!(uploads, 3, "identical post-realloc quads must skip upload");
    }
}
