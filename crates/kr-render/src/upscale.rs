//! GPU-accelerated 5-stage super-resolution & linear-space mipmap generator for Village theme maps.
//!
//! Runs once per unique Village world/skydome texture on scene upload using standard `wgpu` fragment
//! render passes (compatible with Metal, Vulkan, DX12, WebGPU, and WebGL2), delivering:
//! - 4× progressive edge-directed super-resolution (`1× → 2× → 4×`, capped at `1024 px`)
//! - DXT1/DXT5 4×4 block-artifact deblocking
//! - Wrap-aware seamless tiling (zero seams on roads, curbs, brick walls, fences)
//! - Palette-locked Anime4K contour restoration & AMD FidelityFX CAS sharpening
//! - Zero-mean tileable micro-grain on opaque asphalt/stone surfaces
//! - Hardware linear-light mipmaps (`sRGB → Linear → 2×2 alpha-weighted box → sRGB`)
//! - 0.00 ms/frame runtime overhead & zero changes to track collision/physics geometry.

use wgpu::util::DeviceExt;

use crate::shaders_enc;
use crate::tex::DecodedTexture;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct UpscaleUniforms {
    src_texel: [f32; 2],
    dst_texel: [f32; 2],
    params: [f32; 4], // x=strength, y=is_sky, z=grain_amp, w=has_alpha
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VillageTexClass {
    Sky,
    RoadMasonry,
    SignBillboard,
    GlowTiny,
    StandardVillage,
}

impl VillageTexClass {
    pub fn classify(source_path: &str, width: u32, height: u32, has_alpha: bool) -> Self {
        let low = source_path.to_ascii_lowercase();
        let file = low.rsplit('/').next().unwrap_or(&low);

        if file.contains("skydome") || file.starts_with("sky") {
            return Self::Sky;
        }
        if (width <= 32 && height <= 32)
            || file.contains("v_light")
            || file.contains("glow")
            || file.contains("flare")
        {
            return Self::GlowTiny;
        }
        if file.contains("ad_board")
            || file.contains("ad_fence")
            || file.starts_with("ad")
            || file.contains("sign")
            || file.contains("stop")
            || file.contains("ranktower")
            || file.contains("flag")
            || file.contains("banner")
        {
            return Self::SignBillboard;
        }
        if !has_alpha
            && (file.contains("cement")
                || file.contains("road")
                || file.contains("asphalt")
                || file.contains("b_side")
                || file.contains("v_wall")
                || file.contains("brick")
                || file.contains("stone")
                || file.contains("block"))
        {
            return Self::RoadMasonry;
        }
        Self::StandardVillage
    }

    /// Target upscale factor (`2` or `4`) respecting `max_dim` (`<= 1024`).
    pub fn target_scale(self, width: u32, height: u32, max_dim: u32) -> u32 {
        let max_side = width.max(height).max(1);
        let desired = match self {
            Self::Sky | Self::GlowTiny => 2,
            Self::RoadMasonry | Self::SignBillboard | Self::StandardVillage => 4,
        };
        if max_side * desired <= max_dim {
            desired
        } else if max_side * 2 <= max_dim {
            2
        } else {
            1
        }
    }
}

/// Detect per-axis seamless tiling from both material wrap hints AND actual opposite-border pixel
/// continuity so roads/curbs/brick walls wrap seamlessly without bleeding billboard borders.
pub fn detect_tile_axes(
    dec: &DecodedTexture,
    uses_repeat_u: bool,
    uses_repeat_v: bool,
) -> (bool, bool) {
    let w = dec.width as usize;
    let h = dec.height as usize;
    if w < 4 || h < 4 || dec.rgba8.len() < w * h * 4 {
        return (uses_repeat_u, uses_repeat_v);
    }
    let tile_u = if uses_repeat_u {
        let mut diff_sum = 0u64;
        for y in 0..h {
            let l = (y * w) * 4;
            let r = (y * w + (w - 1)) * 4;
            for c in 0..4 {
                diff_sum += (dec.rgba8[l + c] as i32 - dec.rgba8[r + c] as i32).unsigned_abs() as u64;
            }
        }
        (diff_sum as f32 / (h * 4) as f32) < 34.0
    } else {
        false
    };
    let tile_v = if uses_repeat_v {
        let mut diff_sum = 0u64;
        for x in 0..w {
            let t = x * 4;
            let b = ((h - 1) * w + x) * 4;
            for c in 0..4 {
                diff_sum += (dec.rgba8[t + c] as i32 - dec.rgba8[b + c] as i32).unsigned_abs() as u64;
            }
        }
        (diff_sum as f32 / (w * 4) as f32) < 34.0
    } else {
        false
    };
    (tile_u, tile_v)
}

pub struct GpuVillageUpscaler {
    bgl: wgpu::BindGroupLayout,
    pipe_deblock: wgpu::RenderPipeline,
    pipe_upscale_2x: wgpu::RenderPipeline,
    pipe_refine: wgpu::RenderPipeline,
    pipe_cas_srgb: wgpu::RenderPipeline,
    pipe_mip_srgb: wgpu::RenderPipeline,
    nearest_samplers: [wgpu::Sampler; 4],
    linear_samplers: [wgpu::Sampler; 4],
    uniform_align: u32,
    pub can_render_srgb: bool,
    pub max_dim: u32,
}

pub struct UpscaleBatch {
    encoder: wgpu::CommandEncoder,
    keep_tex: Vec<wgpu::Texture>,
    keep_buf: Vec<wgpu::Buffer>,
    queued_pixels: u64,
}

impl UpscaleBatch {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            encoder: device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("kr-village-upscale-enc"),
            }),
            keep_tex: Vec::with_capacity(32),
            keep_buf: Vec::with_capacity(16),
            queued_pixels: 0,
        }
    }

    pub fn flush(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.queued_pixels == 0 {
            return;
        }
        let next = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("kr-village-upscale-enc"),
        });
        let finished = std::mem::replace(&mut self.encoder, next).finish();
        queue.submit(std::iter::once(finished));
        self.keep_tex.clear();
        self.keep_buf.clear();
        self.queued_pixels = 0;
    }

    pub fn finish(mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.flush(device, queue);
    }
}

impl GpuVillageUpscaler {
    pub fn new(adapter: &wgpu::Adapter, device: &wgpu::Device, uniform_align: u32) -> Self {
        let srgb_feats = adapter.get_texture_format_features(wgpu::TextureFormat::Rgba8UnormSrgb);
        let can_render_srgb = srgb_feats
            .allowed_usages
            .contains(wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let max_dim = device.limits().max_texture_dimension_2d.min(1024);

        let src = shaders_enc::wgsl_upscale();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kr-village-upscale-wgsl"),
            source: wgpu::ShaderSource::Wgsl(src.into()),
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kr-upscale-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<UpscaleUniforms>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kr-upscale-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });

        let make_pipe = |label: &str, entry: &str, fmt: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_fullscreen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: fmt,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };

        let pipe_deblock = make_pipe("kr-up-deblock", "fs_deblock", wgpu::TextureFormat::Rgba8Unorm);
        let pipe_upscale_2x =
            make_pipe("kr-up-2x", "fs_upscale_2x", wgpu::TextureFormat::Rgba8Unorm);
        let pipe_refine = make_pipe(
            "kr-up-refine",
            "fs_refine_contour",
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let pipe_cas_srgb = make_pipe(
            "kr-up-cas-srgb",
            "fs_cas_finalize",
            wgpu::TextureFormat::Rgba8UnormSrgb,
        );
        let pipe_mip_srgb = make_pipe(
            "kr-up-mip-srgb",
            "fs_mip_downsample",
            wgpu::TextureFormat::Rgba8UnormSrgb,
        );

        let make_samp = |tile_u: bool, tile_v: bool, filter: wgpu::FilterMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("kr-upscale-samp"),
                address_mode_u: if tile_u {
                    wgpu::AddressMode::Repeat
                } else {
                    wgpu::AddressMode::ClampToEdge
                },
                address_mode_v: if tile_v {
                    wgpu::AddressMode::Repeat
                } else {
                    wgpu::AddressMode::ClampToEdge
                },
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: filter,
                min_filter: filter,
                mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                ..Default::default()
            })
        };

        let nearest_samplers = [
            make_samp(false, false, wgpu::FilterMode::Nearest),
            make_samp(true, false, wgpu::FilterMode::Nearest),
            make_samp(false, true, wgpu::FilterMode::Nearest),
            make_samp(true, true, wgpu::FilterMode::Nearest),
        ];
        let linear_samplers = [
            make_samp(false, false, wgpu::FilterMode::Linear),
            make_samp(true, false, wgpu::FilterMode::Linear),
            make_samp(false, true, wgpu::FilterMode::Linear),
            make_samp(true, true, wgpu::FilterMode::Linear),
        ];

        Self {
            bgl,
            pipe_deblock,
            pipe_upscale_2x,
            pipe_refine,
            pipe_cas_srgb,
            pipe_mip_srgb,
            nearest_samplers,
            linear_samplers,
            uniform_align: uniform_align.max(256),
            can_render_srgb,
            max_dim,
        }
    }

    /// Upscale one Village world/skydome texture on the GPU and generate its full linear-space
    /// mipmap chain into an `Rgba8UnormSrgb` texture ready for 16× anisotropic sampling.
    pub fn upscale_texture(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        batch: &mut UpscaleBatch,
        dec: &DecodedTexture,
        uses_repeat_u: bool,
        uses_repeat_v: bool,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let sw = dec.width.max(1);
        let sh = dec.height.max(1);
        let class = VillageTexClass::classify(&dec.source_path, sw, sh, dec.has_alpha);
        let scale = class.target_scale(sw, sh, self.max_dim);
        let dw = (sw * scale).min(self.max_dim).max(1);
        let dh = (sh * scale).min(self.max_dim).max(1);

        let (tile_u, tile_v) = detect_tile_axes(dec, uses_repeat_u, uses_repeat_v);
        let samp_idx = (tile_u as usize) | ((tile_v as usize) << 1);
        let samp_nearest = &self.nearest_samplers[samp_idx];
        let samp_linear = &self.linear_samplers[samp_idx];
        let samp_mip = &self.nearest_samplers[0];

        let is_sky = if class == VillageTexClass::Sky { 1.0 } else { 0.0 };
        let has_alpha = if dec.has_alpha { 1.0 } else { 0.0 };
        let (deblock_str, refine_2x, refine_4x, cas_sharp, grain_amp) = match class {
            VillageTexClass::Sky => (0.68, 0.0, 0.0, 0.0, 0.0),
            VillageTexClass::GlowTiny => (0.30, 0.0, 0.0, 0.0, 0.0),
            VillageTexClass::RoadMasonry => (0.48, 0.14, 0.22, 0.44, 0.014),
            VillageTexClass::SignBillboard => (0.44, 0.16, 0.26, 0.48, 0.0),
            VillageTexClass::StandardVillage => (0.46, 0.15, 0.22, 0.42, 0.0),
        };

        // 1) Upload mip-0 source pixels into transient Rgba8Unorm texture.
        let src_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kr-up-src"),
            size: wgpu::Extent3d {
                width: sw,
                height: sh,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &src_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &dec.rgba8,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(sw * 4),
                rows_per_image: Some(sh),
            },
            wgpu::Extent3d {
                width: sw,
                height: sh,
                depth_or_array_layers: 1,
            },
        );
        let src_view = src_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let make_tmp = |label: &str, w: u32, h: u32| -> (wgpu::Texture, wgpu::TextureView) {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let v = t.create_view(&wgpu::TextureViewDescriptor::default());
            (t, v)
        };

        // Final output HD Rgba8UnormSrgb texture with full mip chain.
        let mip_count = (dw.max(dh) as f32).log2().floor() as u32 + 1;
        let out_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&dec.source_path),
            size: wgpu::Extent3d {
                width: dw,
                height: dh,
                depth_or_array_layers: 1,
            },
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });

        // Pre-pack all pass uniforms for this texture into ONE dynamic-offset uniform buffer!
        let stride = self.uniform_align as usize;
        let mut uniforms_list: Vec<UpscaleUniforms> = Vec::with_capacity(20);
        let mut push_u = |in_w: u32, in_h: u32, out_w: u32, out_h: u32, strength: f32, grain: f32| -> u32 {
            let off = (uniforms_list.len() * stride) as u32;
            uniforms_list.push(UpscaleUniforms {
                src_texel: [1.0 / in_w.max(1) as f32, 1.0 / in_h.max(1) as f32],
                dst_texel: [1.0 / out_w.max(1) as f32, 1.0 / out_h.max(1) as f32],
                params: [strength, is_sky, grain, has_alpha],
            });
            off
        };

        // Plan pass uniforms
        let off_deblock = push_u(sw, sh, sw, sh, deblock_str, 0.0);
        let (w2, h2) = if scale >= 2 {
            ((sw * 2).min(dw), (sh * 2).min(dh))
        } else {
            (sw, sh)
        };
        let off_up2 = if scale >= 2 {
            Some(push_u(sw, sh, w2, h2, 1.0, 0.0))
        } else {
            None
        };
        let off_ref2 = if scale >= 2 && refine_2x > 0.001 {
            Some(push_u(w2, h2, w2, h2, refine_2x, 0.0))
        } else {
            None
        };
        let off_up4 = if scale >= 4 && (dw > w2 || dh > h2) {
            Some(push_u(w2, h2, dw, dh, 1.0, 0.0))
        } else {
            None
        };
        let off_ref4 = if off_up4.is_some() && refine_4x > 0.001 {
            Some(push_u(dw, dh, dw, dh, refine_4x, 0.0))
        } else {
            None
        };
        let off_cas = push_u(dw, dh, dw, dh, cas_sharp, grain_amp);

        // Mip downsample uniforms (mip 1..mip_count)
        let mut mip_offs = Vec::with_capacity(mip_count.saturating_sub(1) as usize);
        let mut mw = dw;
        let mut mh = dh;
        for _ in 1..mip_count {
            let nw = (mw / 2).max(1);
            let nh = (mh / 2).max(1);
            mip_offs.push(push_u(mw, mh, nw, nh, 0.0, 0.0));
            mw = nw;
            mh = nh;
        }

        let mut u_bytes = vec![0u8; uniforms_list.len() * stride];
        for (i, u) in uniforms_list.iter().enumerate() {
            let raw = bytemuck::bytes_of(u);
            u_bytes[i * stride..i * stride + raw.len()].copy_from_slice(raw);
        }
        let u_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("kr-up-ubuf"),
            contents: &u_bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });

        let run_pass = |enc: &mut wgpu::CommandEncoder,
                        pipe: &wgpu::RenderPipeline,
                        in_view: &wgpu::TextureView,
                        samp: &wgpu::Sampler,
                        out_view: &wgpu::TextureView,
                        dyn_off: u32| {
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("kr-up-bg"),
                layout: &self.bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &u_buf,
                            offset: 0,
                            size: wgpu::BufferSize::new(
                                std::mem::size_of::<UpscaleUniforms>() as u64,
                            ),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(in_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(samp),
                    },
                ],
            });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kr-up-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: out_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &bg, &[dyn_off]);
            pass.draw(0..3, 0..1);
        };

        // Stage 1: DXT deblocking (1x)
        let (t_deb, v_deb) = make_tmp("kr-up-deb", sw, sh);
        run_pass(
            &mut batch.encoder,
            &self.pipe_deblock,
            &src_view,
            samp_nearest,
            &v_deb,
            off_deblock,
        );
        batch.keep_tex.push(src_tex);

        let mut cur_tex = t_deb;
        let mut cur_view = v_deb;

        // Stage 2: 1x -> 2x EASU edge-directed super-resolution
        if let Some(off) = off_up2 {
            let (t2, v2) = make_tmp("kr-up-2x", w2, h2);
            run_pass(
                &mut batch.encoder,
                &self.pipe_upscale_2x,
                &cur_view,
                samp_nearest,
                &v2,
                off,
            );
            batch.keep_tex.push(cur_tex);
            cur_tex = t2;
            cur_view = v2;
        }

        // Stage 3: Anime4K contour restoration at 2x
        if let Some(off) = off_ref2 {
            let (tr2, vr2) = make_tmp("kr-up-ref2", w2, h2);
            run_pass(
                &mut batch.encoder,
                &self.pipe_refine,
                &cur_view,
                samp_linear,
                &vr2,
                off,
            );
            batch.keep_tex.push(cur_tex);
            cur_tex = tr2;
            cur_view = vr2;
        }

        // Stage 4a: 2x -> 4x EASU edge-directed super-resolution
        if let Some(off) = off_up4 {
            let (t4, v4) = make_tmp("kr-up-4x", dw, dh);
            run_pass(
                &mut batch.encoder,
                &self.pipe_upscale_2x,
                &cur_view,
                samp_nearest,
                &v4,
                off,
            );
            batch.keep_tex.push(cur_tex);
            cur_tex = t4;
            cur_view = v4;
        }

        // Stage 4b: Anime4K final contour refinement at 4x
        if let Some(off) = off_ref4 {
            let (tr4, vr4) = make_tmp("kr-up-ref4", dw, dh);
            run_pass(
                &mut batch.encoder,
                &self.pipe_refine,
                &cur_view,
                samp_linear,
                &vr4,
                off,
            );
            batch.keep_tex.push(cur_tex);
            cur_tex = tr4;
            cur_view = vr4;
        }

        // Stage 4c: AMD FidelityFX CAS + zero-mean road grain -> mip 0 of final Rgba8UnormSrgb!
        let mip0_view = out_tex.create_view(&wgpu::TextureViewDescriptor {
            base_mip_level: 0,
            mip_level_count: Some(1),
            ..Default::default()
        });
        run_pass(
            &mut batch.encoder,
            &self.pipe_cas_srgb,
            &cur_view,
            samp_nearest,
            &mip0_view,
            off_cas,
        );
        batch.keep_tex.push(cur_tex);

        // Stage 5: Linear-light alpha-weighted GPU mipmap chain (mip 1..mip_count)
        let mut prev_mip_view = mip0_view;
        for (idx, &off) in mip_offs.iter().enumerate() {
            let level = (idx + 1) as u32;
            let dst_mip_view = out_tex.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            });
            run_pass(
                &mut batch.encoder,
                &self.pipe_mip_srgb,
                &prev_mip_view,
                samp_mip,
                &dst_mip_view,
                off,
            );
            prev_mip_view = dst_mip_view;
        }

        batch.keep_buf.push(u_buf);
        batch.queued_pixels += (dw as u64) * (dh as u64);
        // Keep peak transient VRAM under ~32 MB by flushing periodically on huge tracks.
        if batch.queued_pixels >= 8_000_000 {
            batch.flush(device, queue);
        }

        let full_view = out_tex.create_view(&wgpu::TextureViewDescriptor::default());
        (out_tex, full_view)
    }
}
