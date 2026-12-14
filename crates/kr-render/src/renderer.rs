//! Native Metal/WebGPU 1080p renderer (supports both headless PNG capture and live winit surfaces).

use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::sync::Mutex;

use glam::{Mat4, Vec3, Vec4};
#[cfg(not(target_arch = "wasm32"))]
use image::{ImageBuffer, Rgba};
use kr_rho::Vfs;
use wgpu::util::DeviceExt;

use crate::camera::{Camera, fit_classic_4_3_viewport};
#[cfg(not(target_arch = "wasm32"))]
use crate::camera::{RENDER_HEIGHT, RENDER_WIDTH};
use crate::overlay::{OverlayRenderer, UiQuad, UiTexMeta};
use crate::scene::{CompiledScene, DrawBatch, MaterialState, MeshVertex, ToonOutlineBatch};
use crate::tex::{
    BcFormat, BcTextureData, DecodedTexture, TextureResolver, build_mip_chain, decode_image_bytes,
};
use crate::upscale::{GpuVillageUpscaler, UpscaleBatch};

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    sun_dir: [f32; 4],
    fog_color: [f32; 4],
    fog_params: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct DrawUniforms {
    model: [[f32; 4]; 4],
    tint: [f32; 4],
    flags: [f32; 4],
    uv_u: [f32; 4],
    uv_v: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PostUniforms {
    params: [f32; 4], // x = strength, y = center_x, z = center_y, w = unused
}

#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    pub left_handed_world: bool,
    pub front_face_cw: bool,
    pub clear_color: [f64; 4],
    pub sun_dir: [f32; 3],
    pub ambient: f32,
    /// Radial boost motion blur intensity `[0.0, 1.0]` (`0x7e2080`, active on N2O & `小喷`).
    pub boost_blur_strength: f32,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            left_handed_world: false,
            front_face_cw: false,
            clear_color: [0.44, 0.72, 0.96, 1.0],
            sun_dir: [0.42, 0.55, 0.72],
            ambient: 0.78,
            boost_blur_strength: 0.0,
        }
    }
}

pub struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    pub fn from_view_proj(vp: Mat4) -> Self {
        let r0 = vp.row(0);
        let r1 = vp.row(1);
        let r2 = vp.row(2);
        let r3 = vp.row(3);
        let norm = |p: Vec4| -> Vec4 {
            let len = p.truncate().length();
            if len > 1e-6 { p / len } else { p }
        };
        Self {
            planes: [
                norm(r3 + r0), // Left
                norm(r3 - r0), // Right
                norm(r3 + r1), // Bottom
                norm(r3 - r1), // Top
                norm(r2),      // Far (Reverse-Z WebGPU [0..1]: z >= 0)
                norm(r3 - r2), // Near (Reverse-Z WebGPU [0..1]: z <= w)
            ],
        }
    }

    #[inline]
    pub fn intersects_sphere(&self, center: Vec3, radius: f32) -> bool {
        if !radius.is_finite() {
            return true;
        }
        for p in &self.planes {
            if p.truncate().dot(center) + p.w < -radius {
                return false;
            }
        }
        true
    }
}

struct GpuMesh {
    name: String,
    /// `Some(base_vertex)` for dynamic streaming meshes (`character_body`, `fx_skid_marks`,
    /// `fx_drift_smoke`, etc.) packed into `GpuScene::dyn_vbuf`; `None` when static vertices live
    /// in `GpuScene::mega_vbuf`. All static/quad indices live in `GpuScene::mega_ibuf` with
    /// `base_vertex` baked in for full WebGPU/WebGL2 parity.
    dyn_vert_offset: Option<u32>,
    own_ibuf: Option<wgpu::Buffer>,
    index_first: u32,
    index_count: u32,
    hull_index_first: u32,
    hull_index_count: u32,
    slot_offset: u32,
    max_vertices: usize,
    max_indices: usize,
    bind_group: wgpu::BindGroup,
    transparent: bool,
    draw_hull_outline: bool,
    is_sky_dome: bool,
    pipe_id: u8,
    tex_sort_id: u32,
    z_write: bool,
    depth_prepass: bool,
    is_decal: bool,
    /// Translucent drivable road piece (`<road>`-tagged, flat): drawn before every other translucent mesh
    /// so boost/jump pads, their chevrons, decals and shadows on it are never painted over.
    alpha_road: bool,
    /// Translucent road-surface pad/marking overlay (boost / jump pad assembly incl. the `B` cube,
    /// chevrons): drawn after every other translucent layer so it always paints on top of the road.
    surface_overlay: bool,
    sort_bias: f32,
    visible: bool,
    local_center: Vec3,
    center: Vec3,
    local_radius: f32,
    radius: f32,
}

struct GpuOutline {
    index_first: u32,
    index_count: u32,
    slot_offset: u32,
    bind_group: wgpu::BindGroup,
    visible: bool,
    local_center: Vec3,
    center: Vec3,
    local_radius: f32,
    radius: f32,
}

#[derive(Debug, Clone)]
pub struct SceneGroup {
    pub name: String,
    pub opaque: std::ops::Range<usize>,
    pub transparent: std::ops::Range<usize>,
    pub outlines: std::ops::Range<usize>,
    pub visible: bool,
    pub model: Mat4,
    pub tint: [f32; 4],
    pub uv_mat: [[f32; 4]; 2],
}


const DRAW_U_BLOCK_BYTES: usize = 4096;
#[cfg(target_arch = "wasm32")]
const DRAW_U_MERGE_GAP_BLOCKS: usize = 4;
#[cfg(not(target_arch = "wasm32"))]
const DRAW_U_MERGE_GAP_BLOCKS: usize = 0;
#[cfg(target_arch = "wasm32")]
const DYN_V_MERGE_GAP_BYTES: usize = 16384;
#[cfg(not(target_arch = "wasm32"))]
const DYN_V_MERGE_GAP_BYTES: usize = 2048;

/// CPU-side shadow mirror of every dynamic mesh's vertex slice inside one single shared GPU vertex
/// buffer (`GpuScene::dyn_vbuf`). Coalesces all per-frame skinned-rider + FX quad uploads (~15-25
/// individual `queue.write_buffer` IPC hops/frame) into 1-3 tight byte-exact transfers before draw.
struct DynamicVertexPool {
    cpu: Vec<MeshVertex>,
    dirty_ranges: Vec<(usize, usize)>,
}

impl DynamicVertexPool {
    fn new(cpu: Vec<MeshVertex>) -> Self {
        Self {
            cpu,
            dirty_ranges: Vec::with_capacity(32),
        }
    }

    #[inline]
    fn write_verts(&mut self, base_vert: usize, verts: &[MeshVertex]) {
        if verts.is_empty() {
            return;
        }
        let end_vert = (base_vert + verts.len()).min(self.cpu.len());
        if end_vert <= base_vert {
            return;
        }
        let count = end_vert - base_vert;
        let dst_slice = &mut self.cpu[base_vert..end_vert];
        let src_slice = &verts[..count];
        // Fast skip only for small batches so stationary FX/lobby meshes skip GPU upload,
        // without double-scanning large moving skinned characters.
        if count <= 192 {
            let dst_bytes: &[u8] = bytemuck::cast_slice(dst_slice);
            let src_bytes: &[u8] = bytemuck::cast_slice(src_slice);
            if dst_bytes == src_bytes {
                return;
            }
        }
        dst_slice.copy_from_slice(src_slice);
        let vsz = std::mem::size_of::<MeshVertex>();
        self.dirty_ranges.push((base_vert * vsz, end_vert * vsz));
    }
}

/// CPU-side shadow mirror of every mesh's `DrawUniforms` slot inside one single GPU uniform
/// buffer (`GpuScene::draw_u_buf`). Mutating group transforms/tints updates only changed CPU bytes
/// and flags their 4 KB blocks so `flush_draw_uniforms` uploads ONLY mutated blocks cleanly.
struct DrawUniformPool {
    cpu: Vec<u8>,
    dirty_blocks: Vec<u8>,
    any_dirty: bool,
}

impl DrawUniformPool {
    fn new(cpu: Vec<u8>) -> Self {
        let blocks = cpu.len().div_ceil(DRAW_U_BLOCK_BYTES).max(1);
        Self {
            cpu,
            dirty_blocks: vec![0; blocks],
            any_dirty: false,
        }
    }

    #[inline]
    fn write_bytes(&mut self, offset: usize, bytes: &[u8]) {
        let end = offset + bytes.len();
        if self.cpu[offset..end] == *bytes {
            return;
        }
        self.cpu[offset..end].copy_from_slice(bytes);
        if end > offset {
            let b0 = offset / DRAW_U_BLOCK_BYTES;
            let b1 = (end - 1) / DRAW_U_BLOCK_BYTES;
            for b in b0..=b1.min(self.dirty_blocks.len().saturating_sub(1)) {
                self.dirty_blocks[b] = 1;
            }
            self.any_dirty = true;
        }
    }
}

pub struct GpuScene {
    opaque: Vec<GpuMesh>,
    transparent: Vec<GpuMesh>,
    outlines: Vec<GpuOutline>,
    /// Shared static vertex buffer for all non-streaming meshes & toon outlines.
    mega_vbuf: wgpu::Buffer,
    /// Shared dynamic vertex buffer for all streaming meshes (skinned riders + FX quad pools).
    dyn_vbuf: wgpu::Buffer,
    dyn_vbuf_pool: Mutex<DynamicVertexPool>,
    /// Shared static index buffer (base-vertex baked into `u32` indices for full WebGL2/WebGPU parity).
    mega_ibuf: wgpu::Buffer,
    /// Pre-recorded WebGPU/Metal render bundle for immutable static world opaque batches,
    /// static outlines, and static skybox (ordered non-sky track -> cutouts -> outlines -> skybox
    /// so hardware Early-Z rejects occluded cutouts and sky pixels).
    static_opaque_bundle: Option<wgpu::RenderBundle>,
    /// First index in `outlines` that is NOT already recorded in `static_opaque_bundle`.
    outline_draw_start: usize,
    /// Pre-sorted dynamic non-sky opaque mesh draw order (karts, riders, animated props;
    /// drawn BEFORE `static_opaque_bundle` so foreground karts populate Z for Early-Z rejection).
    opaque_draw_order: Vec<usize>,
    /// Pre-sorted dynamic skybox opaque mesh draw order (animated skydomes, or all sky meshes
    /// when `static_opaque_bundle` is `None`; drawn LAST after all opaque world geometry).
    sky_draw_order: Vec<usize>,
    /// Pre-filtered list of opaque toon meshes that draw an inverted-hull outline.
    hull_draw_order: Vec<usize>,
    /// Reusable scratch buffer for back-to-front transparent mesh sorting (zero per-frame allocs).
    alpha_order_scratch: Mutex<Vec<(usize, f32)>>,
    pub groups: Vec<SceneGroup>,
    draw_u_buf: wgpu::Buffer,
    draw_u_pool: Mutex<DrawUniformPool>,
    _fallback_tex: wgpu::Texture,
    _textures: Vec<wgpu::Texture>,
    tex_stats: TextureVramStats,
}

impl Drop for GpuScene {
    fn drop(&mut self) {
        LIVE_SCENE_TEXTURES.sub_assign(&self.tex_stats);
    }
}

/// VRAM footprint of a set of sampled scene textures (full mip chains).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextureVramStats {
    /// Bytes allocated across all mip levels and array layers.
    pub bytes: u64,
    /// Number of sampled textures tracked.
    pub textures: u32,
}

impl TextureVramStats {
    fn add(&mut self, tex: &wgpu::Texture) {
        let fmt = tex.format();
        let size = tex.size();
        let mips = tex.mip_level_count();
        let (bw, bh) = fmt.block_dimensions();
        let block_bytes = fmt.block_copy_size(None).unwrap_or(4) as u64;
        let (mut w, mut h) = (size.width.max(1), size.height.max(1));
        let mut actual = 0u64;
        for _ in 0..mips {
            actual += (w.div_ceil(bw) as u64) * (h.div_ceil(bh) as u64) * block_bytes;
            w = (w / 2).max(1);
            h = (h / 2).max(1);
        }
        let layers = size.depth_or_array_layers.max(1) as u64;
        self.bytes += actual * layers;
        self.textures += 1;
    }
}

struct LiveTextureCounters {
    bytes: std::sync::atomic::AtomicU64,
    textures: std::sync::atomic::AtomicU32,
}

impl LiveTextureCounters {
    fn add_assign(&self, s: &TextureVramStats) {
        use std::sync::atomic::Ordering::Relaxed;
        self.bytes.fetch_add(s.bytes, Relaxed);
        self.textures.fetch_add(s.textures, Relaxed);
    }

    fn sub_assign(&self, s: &TextureVramStats) {
        use std::sync::atomic::Ordering::Relaxed;
        let mut cur = self.bytes.load(Relaxed);
        while let Err(next) = self.bytes.compare_exchange_weak(
            cur,
            cur.saturating_sub(s.bytes),
            Relaxed,
            Relaxed,
        ) {
            cur = next;
        }
        let mut cur_t = self.textures.load(Relaxed);
        while let Err(next) = self.textures.compare_exchange_weak(
            cur_t,
            cur_t.saturating_sub(s.textures),
            Relaxed,
            Relaxed,
        ) {
            cur_t = next;
        }
    }
}

static LIVE_SCENE_TEXTURES: LiveTextureCounters = LiveTextureCounters {
    bytes: std::sync::atomic::AtomicU64::new(0),
    textures: std::sync::atomic::AtomicU32::new(0),
};

/// Texture VRAM held by every live [`GpuScene`] (race world, karts, riders, menu previews).
pub fn live_scene_texture_stats() -> TextureVramStats {
    use std::sync::atomic::Ordering::Relaxed;
    TextureVramStats {
        bytes: LIVE_SCENE_TEXTURES.bytes.load(Relaxed),
        textures: LIVE_SCENE_TEXTURES.textures.load(Relaxed),
    }
}

impl GpuScene {
    pub fn group_count(&self) -> usize {
        self.groups.len()
    }

    /// Tests whether any mesh or outline inside `group_idx` intersects `frustum`, using `model`
    /// (for moving animated groups whose new transform hasn't been uploaded yet) or the group's
    /// current static world bounding spheres (`model == None`).
    pub fn group_bounds_in_frustum(
        &self,
        group_idx: usize,
        model: Option<Mat4>,
        frustum: &Frustum,
    ) -> bool {
        let Some(g) = self.groups.get(group_idx) else {
            return false;
        };
        if let Some(m) = model {
            let scale_max = m
                .x_axis
                .truncate()
                .length()
                .max(m.y_axis.truncate().length())
                .max(m.z_axis.truncate().length())
                .max(1.0);
            for mesh in &self.opaque[g.opaque.clone()] {
                if mesh.index_count > 0
                    && frustum.intersects_sphere(
                        m.transform_point3(mesh.local_center),
                        mesh.local_radius * scale_max,
                    )
                {
                    return true;
                }
            }
            for mesh in &self.transparent[g.transparent.clone()] {
                if mesh.index_count > 0
                    && frustum.intersects_sphere(
                        m.transform_point3(mesh.local_center),
                        mesh.local_radius * scale_max,
                    )
                {
                    return true;
                }
            }
            for ol in &self.outlines[g.outlines.clone()] {
                if ol.index_count > 0
                    && frustum.intersects_sphere(
                        m.transform_point3(ol.local_center),
                        ol.local_radius * scale_max,
                    )
                {
                    return true;
                }
            }
        } else {
            for mesh in &self.opaque[g.opaque.clone()] {
                if mesh.index_count > 0 && frustum.intersects_sphere(mesh.center, mesh.radius) {
                    return true;
                }
            }
            for mesh in &self.transparent[g.transparent.clone()] {
                if mesh.index_count > 0 && frustum.intersects_sphere(mesh.center, mesh.radius) {
                    return true;
                }
            }
            for ol in &self.outlines[g.outlines.clone()] {
                if ol.index_count > 0 && frustum.intersects_sphere(ol.center, ol.radius) {
                    return true;
                }
            }
        }
        false
    }

    pub fn set_group_visible(&mut self, group_idx: usize, visible: bool) {
        let Some(g) = self.groups.get_mut(group_idx) else {
            return;
        };
        if g.visible == visible {
            return;
        }
        g.visible = visible;
        for m in &mut self.opaque[g.opaque.clone()] {
            m.visible = visible;
        }
        for m in &mut self.transparent[g.transparent.clone()] {
            m.visible = visible;
        }
        for o in &mut self.outlines[g.outlines.clone()] {
            o.visible = visible;
        }
    }

    pub fn set_group_transform(&mut self, _queue: &wgpu::Queue, group_idx: usize, model: Mat4) {
        let Some(g) = self.groups.get_mut(group_idx) else {
            return;
        };
        if g.model == model {
            return;
        }
        g.model = model;
        let scale_max = model
            .x_axis
            .truncate()
            .length()
            .max(model.y_axis.truncate().length())
            .max(model.z_axis.truncate().length())
            .max(1.0);
        let cols = model.to_cols_array_2d();
        let raw_bytes = bytemuck::bytes_of(&cols);
        let pool = self.draw_u_pool.get_mut().expect("draw_u_pool mutex");
        for m in &mut self.opaque[g.opaque.clone()] {
            m.center = model.transform_point3(m.local_center);
            m.radius = m.local_radius * scale_max;
            pool.write_bytes(m.slot_offset as usize, raw_bytes);
        }
        for m in &mut self.transparent[g.transparent.clone()] {
            m.center = model.transform_point3(m.local_center);
            m.radius = m.local_radius * scale_max;
            pool.write_bytes(m.slot_offset as usize, raw_bytes);
        }
        for o in &mut self.outlines[g.outlines.clone()] {
            o.center = model.transform_point3(o.local_center);
            o.radius = o.local_radius * scale_max;
            pool.write_bytes(o.slot_offset as usize, raw_bytes);
        }
    }

    pub fn set_group_tint(&mut self, _queue: &wgpu::Queue, group_idx: usize, tint: [f32; 4]) {
        let Some(g) = self.groups.get_mut(group_idx) else {
            return;
        };
        if g.tint == tint {
            return;
        }
        g.tint = tint;
        let raw_bytes = bytemuck::bytes_of(&tint);
        let pool = self.draw_u_pool.get_mut().expect("draw_u_pool mutex");
        for m in &mut self.opaque[g.opaque.clone()] {
            pool.write_bytes(m.slot_offset as usize + 64, raw_bytes);
        }
        for m in &mut self.transparent[g.transparent.clone()] {
            pool.write_bytes(m.slot_offset as usize + 64, raw_bytes);
        }
    }

    /// Updates the full 2x3 affine UV transform matrix (`uv_u = [m00, m10, m20, 0]`,
    /// `uv_v = [m01, m11, m21, 0]`, matching native KartRider `TexProperty::apply` at `0x887051`)
    /// for every batch in `group_idx` with zero allocations.
    pub fn set_group_uv_matrix(
        &mut self,
        group_idx: usize,
        uv_u: [f32; 4],
        uv_v: [f32; 4],
    ) {
        let Some(g) = self.groups.get_mut(group_idx) else {
            return;
        };
        let uv_mat = [uv_u, uv_v];
        if g.uv_mat == uv_mat {
            return;
        }
        g.uv_mat = uv_mat;
        let raw_bytes = bytemuck::bytes_of(&uv_mat);
        let pool = self.draw_u_pool.get_mut().expect("draw_u_pool mutex");
        for m in &self.opaque[g.opaque.clone()] {
            pool.write_bytes(m.slot_offset as usize + 96, raw_bytes);
        }
        for m in &self.transparent[g.transparent.clone()] {
            pool.write_bytes(m.slot_offset as usize + 96, raw_bytes);
        }
    }

    /// Updates axis-aligned UV scale+offset (`u' = u * scale.x + offset.x`, `v' = v * scale.y + offset.y`)
    /// for every batch in `group_idx` (powers 30Hz booster 2x2 sprite animation).
    pub fn set_group_uv_xform(
        &mut self,
        group_idx: usize,
        uv_offset: [f32; 2],
        uv_scale: [f32; 2],
    ) {
        self.set_group_uv_matrix(
            group_idx,
            [uv_scale[0], 0.0, uv_offset[0], 0.0],
            [0.0, uv_scale[1], uv_offset[1], 0.0],
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn flush_draw_uniforms(&self, queue: &wgpu::Queue) {
        self.flush_draw_uniforms_with(|buf, offset, data| queue.write_buffer(buf, offset, data));
    }

    fn flush_draw_uniforms_with(&self, mut write_fn: impl FnMut(&wgpu::Buffer, u64, &[u8])) {
        let mut pool = self.draw_u_pool.lock().expect("draw_u_pool mutex");
        if !pool.any_dirty {
            return;
        }
        let cpu_len = pool.cpu.len();
        let nb = pool.dirty_blocks.len();
        let mut i = 0usize;
        while i < nb {
            if pool.dirty_blocks[i] == 0 {
                i += 1;
                continue;
            }
            let start_b = i;
            let mut end_b = i;
            let mut clean_run = 0usize;
            while i < nb {
                if pool.dirty_blocks[i] != 0 {
                    pool.dirty_blocks[i] = 0;
                    end_b = i + 1;
                    clean_run = 0;
                    i += 1;
                } else if clean_run < DRAW_U_MERGE_GAP_BLOCKS {
                    clean_run += 1;
                    i += 1;
                } else {
                    break;
                }
            }
            let start = start_b * DRAW_U_BLOCK_BYTES;
            let end = (end_b * DRAW_U_BLOCK_BYTES).min(cpu_len);
            if start < end {
                write_fn(&self.draw_u_buf, start as u64, &pool.cpu[start..end]);
            }
        }
        pool.any_dirty = false;
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn flush_dynamic_vertices(&self, queue: &wgpu::Queue) {
        self.flush_dynamic_vertices_with(|buf, offset, data| queue.write_buffer(buf, offset, data));
    }

    fn flush_dynamic_vertices_with(&self, mut write_fn: impl FnMut(&wgpu::Buffer, u64, &[u8])) {
        let mut pool_guard = self.dyn_vbuf_pool.lock().expect("dyn_vbuf_pool mutex");
        let DynamicVertexPool { cpu, dirty_ranges } = &mut *pool_guard;
        if dirty_ranges.is_empty() {
            return;
        }
        if dirty_ranges.len() > 1 {
            dirty_ranges.sort_unstable_by_key(|&(s, _)| s);
        }
        let raw_bytes: &[u8] = bytemuck::cast_slice(cpu);
        let byte_len = raw_bytes.len();
        let mut cur_s = dirty_ranges[0].0.min(byte_len);
        let mut cur_e = dirty_ranges[0].1.min(byte_len);
        for &(ns, ne) in &dirty_ranges[1..] {
            let ns = ns.min(byte_len);
            let ne = ne.min(byte_len);
            if ns <= cur_e.saturating_add(DYN_V_MERGE_GAP_BYTES) {
                cur_e = cur_e.max(ne);
            } else {
                if cur_s < cur_e {
                    write_fn(&self.dyn_vbuf, cur_s as u64, &raw_bytes[cur_s..cur_e]);
                }
                cur_s = ns;
                cur_e = ne;
            }
        }
        if cur_s < cur_e {
            write_fn(&self.dyn_vbuf, cur_s as u64, &raw_bytes[cur_s..cur_e]);
        }
        dirty_ranges.clear();
    }

    /// Streams updated vertices into an opaque batch of `group_idx` (used for live CPU-skinned Dao).
    pub fn update_group_opaque_vertices(
        &mut self,
        _queue: &wgpu::Queue,
        group_idx: usize,
        batch_offset: usize,
        verts: &[MeshVertex],
    ) {
        let Some(g) = self.groups.get(group_idx) else {
            return;
        };
        let target = g.opaque.start + batch_offset;
        if target >= g.opaque.end {
            return;
        }
        let mesh = &self.opaque[target];
        let count = verts.len().min(mesh.max_vertices);
        if count > 0 {
            if let Some(base_vert) = mesh.dyn_vert_offset {
                let pool = self.dyn_vbuf_pool.get_mut().expect("dyn_vbuf_pool mutex");
                pool.write_verts(base_vert as usize, &verts[..count]);
            }
        }
    }

    /// Streams dynamic geometry into the first transparent batch of `group_idx` (skid marks & smoke).
    pub fn update_group_transparent_mesh(
        &mut self,
        queue: &wgpu::Queue,
        group_idx: usize,
        verts: &[MeshVertex],
        indices: &[u32],
    ) {
        let Some(g) = self.groups.get(group_idx) else {
            return;
        };
        if g.transparent.is_empty() {
            return;
        }
        let mesh = &mut self.transparent[g.transparent.start];
        let v_count = verts.len().min(mesh.max_vertices);
        let i_count = indices.len().min(mesh.max_indices);
        if v_count > 0 {
            if let Some(base_vert) = mesh.dyn_vert_offset {
                let pool = self.dyn_vbuf_pool.get_mut().expect("dyn_vbuf_pool mutex");
                pool.write_verts(base_vert as usize, &verts[..v_count]);
            }
        }
        if i_count > 0 {
            if let Some(ibuf) = &mesh.own_ibuf {
                queue.write_buffer(ibuf, 0, bytemuck::cast_slice(&indices[..i_count]));
            }
        }
        mesh.index_count = i_count as u32;
        mesh.visible = g.visible && i_count >= 3;
    }

    /// Streams dynamic quad vertices into the first transparent batch of `group_idx` WITHOUT
    /// re-uploading its pre-filled static quad index buffer (`0,1,2,0,2,3,...`).
    pub fn update_group_transparent_quad_verts(
        &mut self,
        _queue: &wgpu::Queue,
        group_idx: usize,
        verts: &[MeshVertex],
        index_count: usize,
    ) {
        let Some(g) = self.groups.get(group_idx) else {
            return;
        };
        if g.transparent.is_empty() {
            return;
        }
        let mesh = &mut self.transparent[g.transparent.start];
        let v_count = verts.len().min(mesh.max_vertices);
        let i_count = index_count.min(mesh.max_indices);
        if v_count > 0 {
            if let Some(base_vert) = mesh.dyn_vert_offset {
                let pool = self.dyn_vbuf_pool.get_mut().expect("dyn_vbuf_pool mutex");
                pool.write_verts(base_vert as usize, &verts[..v_count]);
            }
        }
        mesh.index_count = i_count as u32;
        mesh.visible = g.visible && i_count >= 3;
    }
}

const MAX_BATCHED_PREVIEWS: usize = 16;

struct BlurPostState {
    mask_tex: wgpu::Texture,
    mask_view: wgpu::TextureView,
    offscreen: Option<(u32, u32, wgpu::Texture, wgpu::TextureView, wgpu::BindGroup)>,
    last_post_strength: f32,
}

pub struct KrGpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub target_format: wgpu::TextureFormat,
    pub msaa_samples: u32,
    pub anisotropy_clamp: u16,
    /// Render the 3D scene + HUD into a VRAM offscreen target and finish each frame with a single
    /// full-screen copy into the canvas texture, instead of drawing (and alpha-blending) straight
    /// into the swapchain.
    ///
    /// On Intel/AMD (dual-GPU) Macs Chrome's WebGPU canvas texture is an `IOSurface` shared with
    /// the compositor, where repeated overdraw/alpha blending is much slower than into private
    /// VRAM. Off by default; the web client enables it on Intel/AMD macOS WebGPU whenever the
    /// scene is not rendered through MSAA (an MSAA color target already lives in VRAM and only
    /// its resolve touches the canvas).
    pub offscreen_compose: bool,
    /// True when the active GPU device enabled `TEXTURE_COMPRESSION_BC` for direct BC1/BC2/BC3
    /// compressed DDS uploads (4–8× smaller VRAM and zero CPU decompression on non-village tracks).
    pub supports_bc: bool,
    uniform_align: u32,
    frame_buf: wgpu::Buffer,
    preview_frame_staging: wgpu::Buffer,
    frame_bg: wgpu::BindGroup,
    draw_bgl: wgpu::BindGroupLayout,
    pipe_opaque_cw: wgpu::RenderPipeline,
    pipe_opaque_ccw: wgpu::RenderPipeline,
    pipe_opaque_nocull: wgpu::RenderPipeline,
    pipe_cutout_cw: wgpu::RenderPipeline,
    pipe_cutout_ccw: wgpu::RenderPipeline,
    pipe_cutout_nocull: wgpu::RenderPipeline,
    pipe_alpha: wgpu::RenderPipeline,
    pipe_alpha_ccw: wgpu::RenderPipeline,
    pipe_alpha_nocull: wgpu::RenderPipeline,
    pipe_decal_alpha: wgpu::RenderPipeline,
    pipe_decal_alpha_ccw: wgpu::RenderPipeline,
    pipe_decal_alpha_nocull: wgpu::RenderPipeline,
    pipe_depth_prepass_cw: wgpu::RenderPipeline,
    pipe_depth_prepass_ccw: wgpu::RenderPipeline,
    pipe_depth_prepass_nocull: wgpu::RenderPipeline,
    pipe_additive_nocull: wgpu::RenderPipeline,
    pipe_multiply_nocull: wgpu::RenderPipeline,
    pipe_outline: wgpu::RenderPipeline,
    pipe_toon_hull: wgpu::RenderPipeline,
    pipe_post_blur: wgpu::RenderPipeline,
    post_bgl: wgpu::BindGroupLayout,
    post_ubuf: wgpu::Buffer,
    post_sampler: wgpu::Sampler,
    blur_post: Mutex<BlurPostState>,
    msaa_targets: Mutex<HashMap<(u32, u32), (wgpu::Texture, wgpu::TextureView)>>,
    pipelines_prewarmed: std::sync::atomic::AtomicBool,
    #[cfg(not(target_arch = "wasm32"))]
    staging_belt: Mutex<wgpu::util::StagingBelt>,
    pub upscaler: GpuVillageUpscaler,
}

#[cfg(not(target_arch = "wasm32"))]
#[inline]
fn belt_write_bytes(
    belt: &mut wgpu::util::StagingBelt,
    encoder: &mut wgpu::CommandEncoder,
    queue: &wgpu::Queue,
    target: &wgpu::Buffer,
    offset: u64,
    bytes: &[u8],
) {
    if bytes.is_empty() {
        return;
    }
    let align = wgpu::COPY_BUFFER_ALIGNMENT;
    if offset % align == 0 && (bytes.len() as u64) % align == 0 {
        if let Some(size) = wgpu::BufferSize::new(bytes.len() as u64) {
            belt.write_buffer(encoder, target, offset, size)
                .copy_from_slice(bytes);
            return;
        }
    }
    queue.write_buffer(target, offset, bytes);
}

impl KrGpu {
    /// Picks the best surface configuration and sRGB render target format/view across Metal, WebGPU, and WebGL2.
    pub fn configure_surface_srgb(
        adapter: &wgpu::Adapter,
        surface: &wgpu::Surface<'_>,
        width: u32,
        height: u32,
        present_mode: wgpu::PresentMode,
    ) -> (
        wgpu::SurfaceConfiguration,
        wgpu::TextureFormat,
        Option<wgpu::TextureFormat>,
    ) {
        let caps = surface.get_capabilities(adapter);
        let can_view_srgb = adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::SURFACE_VIEW_FORMATS);
        let (surface_format, target_format, view_formats, view_format) = if let Some(fmt) =
            caps.formats.iter().copied().find(|f| f.is_srgb())
        {
            (fmt, fmt, vec![], None)
        } else {
            let base = caps.formats[0];
            let srgb = base.add_srgb_suffix();
            if can_view_srgb && srgb != base {
                (base, srgb, vec![srgb], Some(srgb))
            } else {
                (base, base, vec![], None)
            }
        };
        // Request `COPY_DST` on swapchain surfaces that support it so `offscreen_compose` can
        // finish non-blur frames with a hardware DMA blit (`copy_texture_to_texture`) instead of a
        // full-screen shader render pass. Note: `wgpu 30`'s `WebSurface::get_capabilities` hardcodes
        // `RENDER_ATTACHMENT` even though Chrome's WebGPU canvas supports `COPY_DST` natively
        // (and forwards `config.usage` directly to `GPUCanvasContext.configure`), while WebGL2
        // rejects `COPY_DST` with `UnsupportedUsage` — so gate the override strictly on `BrowserWebGpu`.
        let allow_copy_dst = caps.usages.contains(wgpu::TextureUsages::COPY_DST)
            || adapter.get_info().backend == wgpu::Backend::BrowserWebGpu;
        let usage = if allow_copy_dst {
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_DST
        } else {
            wgpu::TextureUsages::RENDER_ATTACHMENT
        };
        let cfg = wgpu::SurfaceConfiguration {
            usage,
            format: surface_format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: width.max(1),
            height: height.max(1),
            present_mode,
            alpha_mode: caps
                .alpha_modes
                .iter()
                .copied()
                .find(|m| *m == wgpu::CompositeAlphaMode::Opaque)
                .unwrap_or(caps.alpha_modes[0]),
            view_formats,
            desired_maximum_frame_latency: 2,
        };
        (cfg, target_format, view_format)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless() -> Self {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .expect("no GPU adapter available");
        Self::from_adapter(&adapter, wgpu::TextureFormat::Rgba8UnormSrgb, false)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_adapter(
        adapter: &wgpu::Adapter,
        target_format: wgpu::TextureFormat,
        front_face_cw: bool,
    ) -> Self {
        Self::from_adapter_with_msaa(adapter, target_format, front_face_cw, 4)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_adapter_with_msaa(
        adapter: &wgpu::Adapter,
        target_format: wgpu::TextureFormat,
        front_face_cw: bool,
        max_msaa: u32,
    ) -> Self {
        let default_aniso = if cfg!(target_os = "macos") || max_msaa <= 1 {
            4
        } else {
            8
        };
        Self::from_adapter_with_quality(
            adapter,
            target_format,
            front_face_cw,
            max_msaa,
            default_aniso,
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_adapter_with_quality(
        adapter: &wgpu::Adapter,
        target_format: wgpu::TextureFormat,
        front_face_cw: bool,
        max_msaa: u32,
        max_anisotropy: u16,
    ) -> Self {
        pollster::block_on(Self::from_adapter_async_with_quality(
            adapter,
            target_format,
            front_face_cw,
            max_msaa,
            max_anisotropy,
        ))
        .expect("failed to open GPU device")
    }

    pub async fn from_adapter_async(
        adapter: &wgpu::Adapter,
        target_format: wgpu::TextureFormat,
        front_face_cw: bool,
    ) -> Result<Self, String> {
        Self::from_adapter_async_with_msaa(adapter, target_format, front_face_cw, 4).await
    }

    pub async fn from_adapter_async_with_msaa(
        adapter: &wgpu::Adapter,
        target_format: wgpu::TextureFormat,
        front_face_cw: bool,
        max_msaa: u32,
    ) -> Result<Self, String> {
        let default_aniso = if cfg!(target_os = "macos") || max_msaa <= 1 {
            4
        } else {
            8
        };
        Self::from_adapter_async_with_quality(
            adapter,
            target_format,
            front_face_cw,
            max_msaa,
            default_aniso,
        )
        .await
    }

    pub async fn from_adapter_async_with_quality(
        adapter: &wgpu::Adapter,
        target_format: wgpu::TextureFormat,
        front_face_cw: bool,
        max_msaa: u32,
        max_anisotropy: u16,
    ) -> Result<Self, String> {
        let required_limits = if cfg!(target_arch = "wasm32") {
            wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
        } else {
            wgpu::Limits::default()
        };
        let optional_features = adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("kr-render-device"),
                required_features: optional_features,
                required_limits,
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(|e| format!("failed to open GPU device: {e}"))?;
        let supports_bc = device
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kr-shader"),
            source: wgpu::ShaderSource::Wgsl(crate::shaders_enc::wgsl_main().into()),
        });

        let frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let uniform_align = device
            .limits()
            .min_uniform_buffer_offset_alignment
            .max(256);

        let draw_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("draw-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: std::num::NonZeroU64::new(
                            std::mem::size_of::<DrawUniforms>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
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

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kr-pipeline-layout"),
            bind_group_layouts: &[Some(&frame_bgl), Some(&draw_bgl)],
            immediate_size: 0,
        });

        let frame_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame-uniforms"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let preview_frame_staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("preview-frame-staging"),
            size: (MAX_BATCHED_PREVIEWS * std::mem::size_of::<FrameUniforms>()) as u64,
            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame-bg"),
            layout: &frame_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_buf.as_entire_binding(),
            }],
        });

        let front_face = if front_face_cw {
            wgpu::FrontFace::Cw
        } else {
            wgpu::FrontFace::Ccw
        };
        let other_front = if front_face_cw {
            wgpu::FrontFace::Ccw
        } else {
            wgpu::FrontFace::Cw
        };

        let color_feats = adapter.get_texture_format_features(target_format).flags;
        let depth_feats = adapter
            .get_texture_format_features(wgpu::TextureFormat::Depth32Float)
            .flags;
        let can_msaa4 = color_feats.contains(
            wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4
                | wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE,
        ) && depth_feats.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4);
        let msaa_samples: u32 = if max_msaa >= 4 && can_msaa4 { 4 } else { 1 };
        let supports_anisotropy = adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::ANISOTROPIC_FILTERING);
        let anisotropy_clamp = if supports_anisotropy {
            max_anisotropy.clamp(1, 16)
        } else {
            1
        };

        let no_bias = wgpu::DepthBiasState::default();
        // Reverse-Z (`GreaterEqual`, near=1.0, far=0.0): positive bias pulls projected surface
        // shadows (`ShadowCollection`, skid marks, kart ground shadows) slightly closer to the
        // camera, eliminating curved-rock & grazing-angle Z-fighting on both WebGPU and WebGL2.
        let decal_bias = wgpu::DepthBiasState {
            constant: 8,
            slope_scale: 2.0,
            clamp: 0.0,
        };

        let pipe_opaque_cw = create_mesh_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            "fs_opaque",
            target_format,
            front_face,
            Some(wgpu::Face::Back),
            true,
            false,
            msaa_samples,
            false,
            no_bias,
        );
        let pipe_opaque_ccw = create_mesh_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            "fs_opaque",
            target_format,
            other_front,
            Some(wgpu::Face::Back),
            true,
            false,
            msaa_samples,
            false,
            no_bias,
        );
        let pipe_opaque_nocull = create_mesh_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            "fs_opaque",
            target_format,
            front_face,
            None,
            true,
            false,
            msaa_samples,
            false,
            no_bias,
        );
        let cutout_frag = if msaa_samples > 1 { "fs_cutout" } else { "fs_main" };
        let pipe_cutout_cw = create_mesh_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            cutout_frag,
            target_format,
            front_face,
            Some(wgpu::Face::Back),
            true,
            false,
            msaa_samples,
            msaa_samples > 1,
            no_bias,
        );
        let pipe_cutout_ccw = create_mesh_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            cutout_frag,
            target_format,
            other_front,
            Some(wgpu::Face::Back),
            true,
            false,
            msaa_samples,
            msaa_samples > 1,
            no_bias,
        );
        let pipe_cutout_nocull = create_mesh_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            cutout_frag,
            target_format,
            front_face,
            None,
            true,
            false,
            msaa_samples,
            msaa_samples > 1,
            no_bias,
        );
        let pipe_alpha = create_mesh_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            "fs_main",
            target_format,
            front_face,
            Some(wgpu::Face::Back),
            false,
            true,
            msaa_samples,
            false,
            no_bias,
        );
        let pipe_alpha_ccw = create_mesh_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            "fs_main",
            target_format,
            other_front,
            Some(wgpu::Face::Back),
            false,
            true,
            msaa_samples,
            false,
            no_bias,
        );
        let pipe_alpha_nocull = create_mesh_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            "fs_main",
            target_format,
            front_face,
            None,
            false,
            true,
            msaa_samples,
            false,
            no_bias,
        );
        let pipe_decal_alpha = create_mesh_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            "fs_main",
            target_format,
            front_face,
            Some(wgpu::Face::Back),
            false,
            true,
            msaa_samples,
            false,
            decal_bias,
        );
        let pipe_decal_alpha_ccw = create_mesh_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            "fs_main",
            target_format,
            other_front,
            Some(wgpu::Face::Back),
            false,
            true,
            msaa_samples,
            false,
            decal_bias,
        );
        let pipe_decal_alpha_nocull = create_mesh_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            "fs_main",
            target_format,
            front_face,
            None,
            false,
            true,
            msaa_samples,
            false,
            decal_bias,
        );
        let pipe_depth_prepass_cw = create_depth_prepass_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            target_format,
            front_face,
            Some(wgpu::Face::Back),
            msaa_samples,
        );
        let pipe_depth_prepass_ccw = create_depth_prepass_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            target_format,
            other_front,
            Some(wgpu::Face::Back),
            msaa_samples,
        );
        let pipe_depth_prepass_nocull = create_depth_prepass_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            target_format,
            front_face,
            None,
            msaa_samples,
        );
        let pipe_additive_nocull = create_additive_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            target_format,
            front_face,
            msaa_samples,
        );
        let pipe_multiply_nocull = create_multiply_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            target_format,
            front_face,
            msaa_samples,
            decal_bias,
        );
        let pipe_outline = create_outline_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            target_format,
            msaa_samples,
        );
        let pipe_toon_hull = create_toon_hull_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            target_format,
            front_face,
            msaa_samples,
        );

        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kr-post-shader"),
            source: wgpu::ShaderSource::Wgsl(crate::shaders_enc::wgsl_post().into()),
        });
        let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kr-post-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let post_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kr-post-pl"),
            bind_group_layouts: &[Some(&post_bgl)],
            immediate_size: 0,
        });
        let pipe_post_blur =
            create_post_blur_pipeline(&device, &post_pl, &post_shader, target_format);
        let post_ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("kr-post-u"),
            contents: bytemuck::bytes_of(&PostUniforms {
                params: [0.0, 0.5, 0.52, 0.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let post_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("kr-post-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // Default white fallback mask until `load_boost_blur_mask(vfs)` uploads `effect/boosterBlur/blurMask.png`.
        let mask_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kr-blur-mask-default"),
            size: wgpu::Extent3d {
                width: 2,
                height: 2,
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
                texture: &mask_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[255u8; 16],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8),
                rows_per_image: Some(2),
            },
            wgpu::Extent3d {
                width: 2,
                height: 2,
                depth_or_array_layers: 1,
            },
        );
        let mask_view = mask_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let upscaler = GpuVillageUpscaler::new(&adapter, &device, uniform_align);
        #[cfg(not(target_arch = "wasm32"))]
        let staging_belt = Mutex::new(wgpu::util::StagingBelt::new(device.clone(), 512 * 1024));

        Ok(Self {
            device,
            queue,
            target_format,
            msaa_samples,
            anisotropy_clamp,
            offscreen_compose: false,
            supports_bc,
            uniform_align,
            frame_buf,
            preview_frame_staging,
            frame_bg,
            draw_bgl,
            pipe_opaque_cw,
            pipe_opaque_ccw,
            pipe_opaque_nocull,
            pipe_cutout_cw,
            pipe_cutout_ccw,
            pipe_cutout_nocull,
            pipe_alpha,
            pipe_alpha_ccw,
            pipe_alpha_nocull,
            pipe_decal_alpha,
            pipe_decal_alpha_ccw,
            pipe_decal_alpha_nocull,
            pipe_depth_prepass_cw,
            pipe_depth_prepass_ccw,
            pipe_depth_prepass_nocull,
            pipe_additive_nocull,
            pipe_multiply_nocull,
            pipe_outline,
            pipe_toon_hull,
            pipe_post_blur,
            post_bgl,
            post_ubuf,
            post_sampler,
            blur_post: Mutex::new(BlurPostState {
                mask_tex,
                mask_view,
                offscreen: None,
                last_post_strength: 0.0,
            }),
            msaa_targets: Mutex::new(HashMap::new()),
            pipelines_prewarmed: std::sync::atomic::AtomicBool::new(false),
            #[cfg(not(target_arch = "wasm32"))]
            staging_belt,
            upscaler,
        })
    }

    /// Loads KartRider's shipped `effect/boosterBlur/blurMask.png` for the radial boost blur pass.
    pub fn load_boost_blur_mask(&self, vfs: &Vfs) {
        let Ok(bytes) = vfs.read("KartRider/effect/boosterBlur/blurMask.png") else {
            return;
        };
        let Some(dec) = decode_image_bytes(&bytes, "blurMask.png") else {
            return;
        };
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kr-blur-mask"),
            size: wgpu::Extent3d {
                width: dec.width.max(1),
                height: dec.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &dec.rgba8,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * dec.width.max(1)),
                rows_per_image: Some(dec.height.max(1)),
            },
            wgpu::Extent3d {
                width: dec.width.max(1),
                height: dec.height.max(1),
                depth_or_array_layers: 1,
            },
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        if let Ok(mut st) = self.blur_post.lock() {
            st.mask_tex = tex;
            st.mask_view = view;
            // Invalidate cached offscreen bind group so it rebinds with the new mask texture.
            st.offscreen = None;
        }
    }

    pub fn upload_scenes(
        &self,
        vfs: &Vfs,
        scenes: &[(&CompiledScene, Option<&str>, Option<&str>, Vec<&str>)],
    ) -> GpuScene {
        self.upload_scenes_with_static_world(vfs, scenes, 0)
    }

    /// Uploads compiled scenes into shared static mega-buffers (`mega_vbuf`/`mega_ibuf`) and
    /// pre-records opaque batches from immutable world groups `0..static_world_groups` (e.g. sky +
    /// track) into a single `wgpu::RenderBundle` so WebGPU submits them in ONE IPC call per frame.
    pub fn upload_scenes_with_static_world(
        &self,
        vfs: &Vfs,
        scenes: &[(&CompiledScene, Option<&str>, Option<&str>, Vec<&str>)],
        static_world_groups: usize,
    ) -> GpuScene {
        self.upload_scenes_with_static_world_and_sky(vfs, scenes, static_world_groups, &[])
    }

    /// Like [`Self::upload_scenes_with_static_world`], additionally marking the specified scene
    /// group indices (`sky_group_indices`, e.g. `skydome.1s` static + animated groups) as sky
    /// geometry drawn LAST among opaque passes so hardware Early-Z skips occluded sky pixels even
    /// when a track's skydome textures/nodes do not contain `"sky"` (e.g. `V_backs`, `night_bg`).
    pub fn upload_scenes_with_static_world_and_sky(
        &self,
        vfs: &Vfs,
        scenes: &[(&CompiledScene, Option<&str>, Option<&str>, Vec<&str>)],
        static_world_groups: usize,
        sky_group_indices: &[usize],
    ) -> GpuScene {
        let mut resolver = TextureResolver::new(vfs);
        let fallback_dec = DecodedTexture {
            width: 2,
            height: 2,
            rgba8: vec![255; 16],
            has_alpha: false,
            source_path: "<fallback-white>".to_string(),
            bc: None,
        };
        let (fallback_tex, fallback_view) = self.upload_texture(&fallback_dec);

        let mut tex_views: HashMap<String, (u32, wgpu::Texture, wgpu::TextureView, bool)> =
            HashMap::new();
        let mut next_tex_sort_id: u32 = 1;
        let mut samplers: HashMap<(u32, u32), wgpu::Sampler> = HashMap::new();

        let stride = self.uniform_align as usize;
        // Outlines only read `draw_u.model`, so whenever a scene has at least one mesh batch they
        // share that mesh's uniform slot & bind group (saving ~32 KB of `draw_u_buf` dirty bytes
        // per frame and ~100+ BindGroup allocations without dynamic-offset JS/WASM overhead).
        let total_slots: usize = scenes
            .iter()
            .map(|(s, ..)| {
                if s.batches.is_empty() {
                    s.toon_outlines.len()
                } else {
                    s.batches.len()
                }
            })
            .sum::<usize>()
            .max(1);
        let mut draw_u_cpu = vec![0u8; total_slots * stride];
        let draw_u_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kr-scene-draw-u-pool"),
            size: draw_u_cpu.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut next_slot: usize = 0;

        let mut mega_verts: Vec<MeshVertex> = Vec::new();
        let mut dyn_verts: Vec<MeshVertex> = Vec::new();
        let mut mega_indices: Vec<u32> = Vec::new();

        let mut opaque = Vec::new();
        let mut transparent = Vec::new();
        let mut outlines = Vec::new();
        let mut groups = Vec::with_capacity(scenes.len());

        #[cfg(not(target_arch = "wasm32"))]
        let village_hd_enabled =
            self.upscaler.can_render_srgb && std::env::var_os("KR_DISABLE_VILLAGE_HD").is_none();
        #[cfg(target_arch = "wasm32")]
        let village_hd_enabled = self.upscaler.can_render_srgb;

        // Pre-scan wrap modes for Village world/skydome scenes so tiling textures (roads, curbs,
        // brick walls, fences) upscale seamlessly across tile edges without bleeding billboards.
        let mut village_repeat_hints: HashMap<String, (bool, bool)> = HashMap::new();
        if village_hd_enabled {
            for (scene, track_id, theme, extra_dirs) in scenes {
                let is_village_world = extra_dirs.is_empty()
                    && (theme.is_some_and(|th| th.eq_ignore_ascii_case("village"))
                        || track_id.is_some_and(|tid| tid.to_ascii_lowercase().starts_with("village_")));
                if !is_village_world {
                    continue;
                }
                for batch in &scene.batches {
                    if let Some(ref tname) = batch.material.texture_name {
                        let key = format!(
                            "{}|{}||{}",
                            track_id.unwrap_or(""),
                            theme.unwrap_or(""),
                            tname.to_ascii_lowercase(),
                        );
                        let rep_u = matches!(batch.material.wrap_u, 0 | 1 | 2);
                        let rep_v = matches!(batch.material.wrap_v, 0 | 1 | 2);
                        let entry = village_repeat_hints.entry(key).or_insert((false, false));
                        entry.0 |= rep_u;
                        entry.1 |= rep_v;
                    }
                }
            }
        }
        let mut upscale_batch: Option<UpscaleBatch> = None;

        for (scene_idx, (scene, track_id, theme, extra_dirs)) in scenes.iter().enumerate() {
            let explicit_sky_group = sky_group_indices.contains(&scene_idx);
            let op_start = opaque.len();
            let tr_start = transparent.len();
            let ol_start = outlines.len();
            let is_village_world = village_hd_enabled
                && extra_dirs.is_empty()
                && (theme.is_some_and(|th| th.eq_ignore_ascii_case("village"))
                    || track_id.is_some_and(|tid| tid.to_ascii_lowercase().starts_with("village_")));

            for batch in &scene.batches {
                let mut mat = batch.material.clone();
                // Kart parts in `kart/<id>/model.1s` often carry UVs with empty TexProperty (`1.png` by convention).
                if mat.texture_name.is_none() && batch.is_toon && !extra_dirs.is_empty() {
                    mat.texture_name = Some("1.png".to_string());
                }

                let mut tex_has_alpha = false;
                let mut tex_sort_id: u32 = 0;
                let view_ref: &wgpu::TextureView = if let Some(tname) = &mat.texture_name {
                    let paint_tag = if mat.paint_blend {
                        format!(
                            "|p:{:02x}{:02x}{:02x}",
                            (mat.diffuse_color[0] * 255.0) as u8,
                            (mat.diffuse_color[1] * 255.0) as u8,
                            (mat.diffuse_color[2] * 255.0) as u8,
                        )
                    } else {
                        String::new()
                    };
                    let key = format!(
                        "{}|{}|{}|{}{}",
                        track_id.unwrap_or(""),
                        theme.unwrap_or(""),
                        extra_dirs.join(","),
                        tname.to_ascii_lowercase(),
                        paint_tag,
                    );
                    if !tex_views.contains_key(&key) {
                        let allow_bc = self.supports_bc && !is_village_world && !mat.paint_blend;
                        let loaded = if mat.paint_blend {
                            resolver.load_paint_masked(
                                tname,
                                *track_id,
                                *theme,
                                extra_dirs,
                                mat.diffuse_color,
                            )
                        } else {
                            resolver.load_with_bc(tname, *track_id, *theme, extra_dirs, allow_bc)
                        };
                        if let Some(dec) = loaded {
                            let ha = dec.has_alpha;
                            let (t, v) = if is_village_world && !mat.paint_blend {
                                let (rep_u, rep_v) = village_repeat_hints
                                    .get(&key)
                                    .copied()
                                    .unwrap_or((false, false));
                                let ub = upscale_batch
                                    .get_or_insert_with(|| UpscaleBatch::new(&self.device));
                                self.upscaler.upscale_texture(
                                    &self.device,
                                    &self.queue,
                                    ub,
                                    &dec,
                                    rep_u,
                                    rep_v,
                                )
                            } else if let Some(ref bc) = dec.bc {
                                self.upload_bc_texture(bc, &dec.source_path)
                            } else {
                                self.upload_texture(&dec)
                            };
                            let tid = next_tex_sort_id;
                            next_tex_sort_id += 1;
                            tex_views.insert(key.clone(), (tid, t, v, ha));
                        }
                    }
                    if let Some(&(tid, _, ref v, ha)) = tex_views.get(&key) {
                        tex_has_alpha = ha;
                        tex_sort_id = tid;
                        v
                    } else {
                        &fallback_view
                    }
                } else {
                    &fallback_view
                };

                let skey = (mat.wrap_u, mat.wrap_v);
                let sampler = samplers
                    .entry(skey)
                    .or_insert_with(|| self.create_sampler(mat.wrap_u, mat.wrap_v));

                let is_dynamic_mesh = scene.name == "character_body"
                    || batch.name == "fx_skid_marks"
                    || batch.name == "fx_drift_smoke"
                    || batch.name == "fx_heart_spray"
                    || batch.name == "fx_heart_glow"
                    || batch.name == "fx_heart_team"
                    || batch.name == "fx_award_confetti"
                    || batch.name == "fx_award_confetti_star"
                    || batch.name == "fx_award_confetti_tri";

                let is_sky_dome = explicit_sky_group
                    || scene.name.to_ascii_lowercase().contains("sky")
                    || batch.name.to_ascii_lowercase().contains("sky")
                    || mat.texture_name.as_deref().is_some_and(|t| {
                        let tl = t.to_ascii_lowercase();
                        tl.contains("skydome") || tl.starts_with("sky")
                    });
                let is_sky = scene.name.contains("sky")
                    || batch.name.contains("sky")
                    || batch.name.starts_with("fx_");

                let slot_offset = (next_slot * stride) as u32;
                next_slot += 1;
                let mut gpu_mesh = self.create_gpu_mesh(
                    batch,
                    &mat,
                    view_ref,
                    sampler,
                    tex_has_alpha,
                    is_sky,
                    is_dynamic_mesh,
                    &draw_u_buf,
                    slot_offset,
                    &mut draw_u_cpu,
                    &mut mega_verts,
                    &mut dyn_verts,
                    &mut mega_indices,
                );
                gpu_mesh.is_sky_dome = is_sky_dome;
                gpu_mesh.tex_sort_id = tex_sort_id;
                if gpu_mesh.transparent {
                    transparent.push(gpu_mesh);
                } else {
                    opaque.push(gpu_mesh);
                }
            }

            let shared_ol_slot_bg = if op_start < opaque.len() {
                Some((opaque[op_start].slot_offset, opaque[op_start].bind_group.clone()))
            } else if tr_start < transparent.len() {
                Some((
                    transparent[tr_start].slot_offset,
                    transparent[tr_start].bind_group.clone(),
                ))
            } else {
                None
            };
            for ol in &scene.toon_outlines {
                if let Some((slot_offset, ref shared_bg)) = shared_ol_slot_bg {
                    outlines.push(self.create_gpu_outline_shared(
                        ol,
                        slot_offset,
                        shared_bg.clone(),
                        &mut mega_verts,
                        &mut mega_indices,
                    ));
                } else {
                    let sampler = samplers
                        .entry((1, 1))
                        .or_insert_with(|| self.create_sampler(1, 1));
                    let slot_offset = (next_slot * stride) as u32;
                    next_slot += 1;
                    outlines.push(self.create_gpu_outline(
                        ol,
                        &fallback_view,
                        sampler,
                        &draw_u_buf,
                        slot_offset,
                        &mut draw_u_cpu,
                        &mut mega_verts,
                        &mut mega_indices,
                    ));
                }
            }

            groups.push(SceneGroup {
                name: scene.name.clone(),
                opaque: op_start..opaque.len(),
                transparent: tr_start..transparent.len(),
                outlines: ol_start..outlines.len(),
                visible: true,
                model: Mat4::IDENTITY,
                tint: [1.0, 1.0, 1.0, 1.0],
                uv_mat: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]],
            });
        }

        if let Some(ub) = upscale_batch {
            ub.finish(&self.device, &self.queue);
        }

        if mega_verts.is_empty() {
            mega_verts.push(MeshVertex {
                pos: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
                uv: [0.0; 2],
                color: [1.0; 4],
            });
        }
        if dyn_verts.is_empty() {
            dyn_verts.push(MeshVertex {
                pos: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
                uv: [0.0; 2],
                color: [1.0; 4],
            });
        }
        if mega_indices.is_empty() {
            mega_indices.push(0);
        }
        let mega_vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("kr-scene-mega-vb"),
            contents: bytemuck::cast_slice(&mega_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let dyn_vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("kr-scene-dyn-vb"),
            contents: bytemuck::cast_slice(&dyn_verts),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let mega_ibuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("kr-scene-mega-ib"),
            contents: bytemuck::cast_slice(&mega_indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        self.queue.write_buffer(&draw_u_buf, 0, &draw_u_cpu);

        let sw_limit = static_world_groups.min(groups.len());
        let static_opaque_end = if sw_limit > 0 {
            groups[sw_limit - 1].opaque.end
        } else {
            0
        };
        let static_outline_end = if sw_limit > 0 {
            groups[sw_limit - 1].outlines.end
        } else {
            0
        };
        // Partition static world opaque batches into non-sky world geometry (drawn first: solid
        // `fs_opaque` 0..=2 then cutouts 3..=5) and static skybox meshes (drawn LAST inside the
        // same pre-recorded bundle so hardware Early-Z rejects occluded cutouts & sky pixels).
        let mut static_world_indices: Vec<usize> = (0..static_opaque_end)
            .filter(|&i| {
                opaque[i].dyn_vert_offset.is_none()
                    && opaque[i].index_count > 0
                    && !opaque[i].is_sky_dome
            })
            .collect();
        static_world_indices.sort_by_key(|&i| (opaque[i].pipe_id, opaque[i].tex_sort_id));
        let mut static_sky_indices: Vec<usize> = (0..static_opaque_end)
            .filter(|&i| {
                opaque[i].dyn_vert_offset.is_none()
                    && opaque[i].index_count > 0
                    && opaque[i].is_sky_dome
            })
            .collect();
        static_sky_indices.sort_by_key(|&i| (opaque[i].pipe_id, opaque[i].tex_sort_id));
        let has_static_outlines = (0..static_outline_end).any(|i| outlines[i].index_count > 0);

        let static_opaque_bundle = if !static_world_indices.is_empty()
            || !static_sky_indices.is_empty()
            || has_static_outlines
        {
            let mut b_enc = self
                .device
                .create_render_bundle_encoder(&wgpu::RenderBundleEncoderDescriptor {
                    label: Some("kr-static-opaque-bundle"),
                    color_formats: &[Some(self.target_format)],
                    depth_stencil: Some(wgpu::RenderBundleDepthStencil {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_read_only: false,
                        // WebGPU/Dawn treats `stencil_ops: None` on depth-only `Depth32Float`
                        // render passes as `stencilReadOnly = true`; must match strictly!
                        stencil_read_only: true,
                    }),
                    sample_count: self.msaa_samples,
                    multiview: None,
                });
            b_enc.set_bind_group(0, &self.frame_bg, &[]);
            b_enc.set_vertex_buffer(0, mega_vbuf.slice(..));
            b_enc.set_index_buffer(mega_ibuf.slice(..), wgpu::IndexFormat::Uint32);
            let mut last_pipe = u8::MAX;
            for &idx in &static_world_indices {
                let mesh = &opaque[idx];
                if mesh.pipe_id != last_pipe {
                    b_enc.set_pipeline(self.opaque_pipeline(mesh.pipe_id));
                    last_pipe = mesh.pipe_id;
                }
                b_enc.set_bind_group(1, &mesh.bind_group, &[]);
                b_enc.draw_indexed(
                    mesh.index_first..mesh.index_first + mesh.index_count,
                    0,
                    0..1,
                );
            }
            if has_static_outlines {
                b_enc.set_pipeline(&self.pipe_outline);
                for ol in &outlines[..static_outline_end] {
                    if ol.index_count == 0 {
                        continue;
                    }
                    b_enc.set_bind_group(1, &ol.bind_group, &[]);
                    b_enc.draw_indexed(ol.index_first..ol.index_first + ol.index_count, 0, 0..1);
                }
                last_pipe = u8::MAX;
            }
            for &idx in &static_sky_indices {
                let mesh = &opaque[idx];
                if mesh.pipe_id != last_pipe {
                    b_enc.set_pipeline(self.opaque_pipeline(mesh.pipe_id));
                    last_pipe = mesh.pipe_id;
                }
                b_enc.set_bind_group(1, &mesh.bind_group, &[]);
                b_enc.draw_indexed(
                    mesh.index_first..mesh.index_first + mesh.index_count,
                    0,
                    0..1,
                );
            }
            Some(b_enc.finish(&wgpu::RenderBundleDescriptor {
                label: Some("kr-static-opaque-bundle"),
            }))
        } else {
            None
        };
        let outline_draw_start = if static_opaque_bundle.is_some() {
            static_outline_end
        } else {
            0
        };

        let mut opaque_draw_order: Vec<usize> = if static_opaque_bundle.is_some() {
            (0..opaque.len())
                .filter(|&i| {
                    (i >= static_opaque_end || opaque[i].dyn_vert_offset.is_some())
                        && !opaque[i].is_sky_dome
                })
                .collect()
        } else {
            (0..opaque.len())
                .filter(|&i| !opaque[i].is_sky_dome)
                .collect()
        };
        opaque_draw_order.sort_by_key(|&i| {
            (
                opaque[i].pipe_id,
                opaque[i].dyn_vert_offset.is_some() as u8,
                opaque[i].tex_sort_id,
            )
        });
        let mut sky_draw_order: Vec<usize> = if static_opaque_bundle.is_some() {
            (0..opaque.len())
                .filter(|&i| {
                    (i >= static_opaque_end || opaque[i].dyn_vert_offset.is_some())
                        && opaque[i].is_sky_dome
                })
                .collect()
        } else {
            (0..opaque.len())
                .filter(|&i| opaque[i].is_sky_dome)
                .collect()
        };
        sky_draw_order.sort_by_key(|&i| {
            (
                opaque[i].pipe_id,
                opaque[i].dyn_vert_offset.is_some() as u8,
                opaque[i].tex_sort_id,
            )
        });
        let mut hull_draw_order: Vec<usize> = (0..opaque.len())
            .filter(|&i| opaque[i].draw_hull_outline)
            .collect();
        hull_draw_order.sort_by_key(|&i| opaque[i].dyn_vert_offset.is_some() as u8);
        let alpha_cap = transparent.len().max(16);
        let textures: Vec<wgpu::Texture> = tex_views.into_values().map(|(_, t, _, _)| t).collect();
        let mut tex_stats = TextureVramStats::default();
        for t in &textures {
            tex_stats.add(t);
        }
        tex_stats.add(&fallback_tex);
        LIVE_SCENE_TEXTURES.add_assign(&tex_stats);
        GpuScene {
            opaque,
            transparent,
            outlines,
            mega_vbuf,
            dyn_vbuf,
            dyn_vbuf_pool: Mutex::new(DynamicVertexPool::new(dyn_verts)),
            mega_ibuf,
            static_opaque_bundle,
            outline_draw_start,
            opaque_draw_order,
            sky_draw_order,
            hull_draw_order,
            alpha_order_scratch: Mutex::new(Vec::with_capacity(alpha_cap)),
            groups,
            draw_u_buf,
            draw_u_pool: Mutex::new(DrawUniformPool::new(draw_u_cpu)),
            _fallback_tex: fallback_tex,
            _textures: textures,
            tex_stats,
        }
    }

    fn upload_bc_texture(
        &self,
        bc: &BcTextureData,
        source_path: &str,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let format = match bc.format {
            BcFormat::Bc1Srgb => wgpu::TextureFormat::Bc1RgbaUnormSrgb,
            BcFormat::Bc2Srgb => wgpu::TextureFormat::Bc2RgbaUnormSrgb,
            BcFormat::Bc3Srgb => wgpu::TextureFormat::Bc3RgbaUnormSrgb,
        };
        let mip_count = bc.mips.len() as u32;
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(source_path),
            size: wgpu::Extent3d {
                width: bc.width,
                height: bc.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let block_bytes = bc.format.block_bytes();
        for (level, (mw, mh, data)) in bc.mips.iter().enumerate() {
            // WebGPU & wgpu-core require block-aligned physical copy extents on BC mips (including
            // 2×2 and 1×1 tail mips, whose physical block extent is 4×4!).
            let bx = mw.div_ceil(4);
            let by = mh.div_ceil(4);
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bx * block_bytes),
                    rows_per_image: Some(by),
                },
                wgpu::Extent3d {
                    width: bx * 4,
                    height: by * 4,
                    depth_or_array_layers: 1,
                },
            );
        }
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        (tex, view)
    }

    fn upload_texture(&self, dec: &DecodedTexture) -> (wgpu::Texture, wgpu::TextureView) {
        let mips = build_mip_chain(dec.width, dec.height, &dec.rgba8);
        let mip_count = mips.len() as u32;
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&dec.source_path),
            size: wgpu::Extent3d {
                width: dec.width,
                height: dec.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, (mw, mh, data)) in mips.iter().enumerate() {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * *mw),
                    rows_per_image: Some(*mh),
                },
                wgpu::Extent3d {
                    width: *mw,
                    height: *mh,
                    depth_or_array_layers: 1,
                },
            );
        }
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        (tex, view)
    }

    #[inline]
    fn opaque_pipeline(&self, pipe_id: u8) -> &wgpu::RenderPipeline {
        match pipe_id {
            5 => &self.pipe_cutout_nocull,
            4 => &self.pipe_cutout_ccw,
            3 => &self.pipe_cutout_cw,
            2 => &self.pipe_opaque_nocull,
            1 => &self.pipe_opaque_ccw,
            _ => &self.pipe_opaque_cw,
        }
    }

    fn create_sampler(&self, wrap_u: u32, wrap_v: u32) -> wgpu::Sampler {
        let to_addr = |mode: u32| match mode {
            2 => wgpu::AddressMode::MirrorRepeat,
            3 | 4 | 5 => wgpu::AddressMode::ClampToEdge,
            _ => wgpu::AddressMode::Repeat,
        };
        self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("kr-sampler"),
            address_mode_u: to_addr(wrap_u),
            address_mode_v: to_addr(wrap_v),
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            lod_min_clamp: 0.0,
            lod_max_clamp: 16.0,
            anisotropy_clamp: self.anisotropy_clamp,
            ..Default::default()
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn create_gpu_mesh(
        &self,
        batch: &DrawBatch,
        mat: &MaterialState,
        tex_view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        tex_has_alpha: bool,
        is_sky: bool,
        is_dynamic: bool,
        draw_u_buf: &wgpu::Buffer,
        slot_offset: u32,
        draw_u_cpu: &mut [u8],
        mega_verts: &mut Vec<MeshVertex>,
        dyn_verts: &mut Vec<MeshVertex>,
        mega_indices: &mut Vec<u32>,
    ) -> GpuMesh {
        // Preserve explicit `mat.alpha_test` cutouts (e.g. `#FF00FF` floor padding on bikes) even
        // when `mat.ignore_tex_alpha` is set for translucent ghost opacity!
        let alpha_test = mat.alpha_test || (!mat.ignore_tex_alpha && !mat.alpha_blend && tex_has_alpha);
        let alpha_ref = if !alpha_test {
            0.0
        } else if mat.alpha_test {
            // D3DRS_ALPHAFUNC defaults to GREATER; ensure alpha_ref=0 still discards alpha=0.
            (mat.alpha_ref as f32).max(1.0) / 255.0
        } else {
            0.45
        };
        let transparent = mat.alpha_blend;
        let flags_z = (if is_sky { 1.0 } else { 0.0 })
            + (if transparent { 2.0 } else { 0.0 })
            + (if mat.ignore_tex_alpha { 4.0 } else { 0.0 });
        let draw_u = DrawUniforms {
            model: Mat4::IDENTITY.to_cols_array_2d(),
            tint: [1.0, 1.0, 1.0, 1.0],
            flags: [
                alpha_ref,
                if batch.is_toon { 1.0 } else { 0.0 },
                flags_z,
                if alpha_test { 1.0 } else { 0.0 },
            ],
            uv_u: [1.0, 0.0, 0.0, 0.0],
            uv_v: [0.0, 1.0, 0.0, 0.0],
        };
        let u_bytes = bytemuck::bytes_of(&draw_u);
        let off = slot_offset as usize;
        draw_u_cpu[off..off + u_bytes.len()].copy_from_slice(u_bytes);
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&batch.name),
            layout: &self.draw_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: draw_u_buf,
                        offset: slot_offset as u64,
                        size: std::num::NonZeroU64::new(std::mem::size_of::<DrawUniforms>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(tex_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });

        // Blend-enabled materials (including soft shadows & light shafts with alpha_test=true, ref=0)
        // must remain in the transparent pass so they blend instead of writing solid black/white quads.
        // (`transparent` was computed above alongside `flags_z`.)
        // D3DBLEND_ONE == 2 -> additive glow (booster flames, flares, sparks).
        let additive = transparent && mat.dst_blend == 2;
        // D3DBLEND_ZERO (1) + D3DBLEND_SRCCOLOR (3) -> multiplicative shadow (`shadow.png`).
        let multiply = transparent && mat.src_blend == 1 && mat.dst_blend == 3;
        // Draw smooth inverted-hull silhouette ink outlines ONLY on single-sided opaque toon faces!
        // `batch.hull_indices` excludes `two_sided` faces so thin/two-sided parts like Cotton SR-X9's
        // yellow+green `mod6` rear pods are never painted over by backface extrusion.
        let want_hull = batch.is_toon
            && !transparent
            && !is_sky
            && batch.name != "item_cube"
            && !batch.hull_indices.is_empty();

        let (dyn_vert_offset, own_ibuf, index_first, hull_index_first) = if is_dynamic {
            let base_v = dyn_verts.len() as u32;
            dyn_verts.extend_from_slice(&batch.vertices);
            let idx_first = mega_indices.len() as u32;
            mega_indices.extend(batch.indices.iter().map(|&i| i + base_v));
            let hull_first = if want_hull {
                let hf = mega_indices.len() as u32;
                mega_indices.extend(batch.hull_indices.iter().map(|&i| i + base_v));
                hf
            } else {
                0
            };
            (Some(base_v), None, idx_first, hull_first)
        } else {
            let base_v = mega_verts.len() as u32;
            mega_verts.extend_from_slice(&batch.vertices);
            let idx_first = mega_indices.len() as u32;
            mega_indices.extend(batch.indices.iter().map(|&i| i + base_v));
            let hull_first = if want_hull {
                let hf = mega_indices.len() as u32;
                mega_indices.extend(batch.hull_indices.iter().map(|&i| i + base_v));
                hf
            } else {
                0
            };
            (None, None, idx_first, hull_first)
        };
        let hull_index_count = if want_hull {
            batch.hull_indices.len() as u32
        } else {
            0
        };
        let draw_hull_outline = want_hull;

        // Compute tight bounding sphere for fast per-frame frustum culling; leave sky & dynamic
        // world-space pools (`fx_skid_marks`, `fx_drift_smoke`, `fx_heart_*`, `fx_award_confetti`) uncullable (`INFINITY`).
        let local_radius = if is_sky
            || batch.name == "fx_skid_marks"
            || batch.name == "fx_drift_smoke"
            || batch.name == "fx_heart_spray"
            || batch.name == "fx_heart_glow"
            || batch.name == "fx_heart_team"
            || batch.name == "fx_award_confetti"
            || batch.name == "fx_award_confetti_star"
            || batch.name == "fx_award_confetti_tri"
            || batch.vertices.is_empty()
        {
            f32::INFINITY
        } else {
            let mut max_r2 = 0.0f32;
            for v in &batch.vertices {
                let d = Vec3::from_array(v.pos) - batch.center;
                max_r2 = max_r2.max(d.length_squared());
            }
            max_r2.sqrt().max(0.25)
        };
        let no_cull = mat.cull_mode == 1;
        let cull_front = mat.cull_mode == 3;
        let is_decal = transparent
            && !mat.depth_prepass
            && !additive
            && (mat.is_decal
                || multiply
                || batch.name == "fx_skid_marks"
                || batch.name.to_ascii_lowercase().contains("shadow"));
        let alpha_road = transparent && !is_decal && crate::scene::is_translucent_road_floor(batch);
        let surface_overlay =
            transparent && !is_decal && crate::scene::is_translucent_surface_overlay(batch);
        let pipe_id = if transparent {
            if multiply {
                3
            } else if additive {
                2
            } else if is_decal {
                if no_cull {
                    6
                } else if cull_front {
                    7
                } else {
                    5
                }
            } else if no_cull {
                1
            } else if cull_front {
                4
            } else {
                0
            }
        } else {
            let base = if no_cull {
                2
            } else if cull_front {
                1
            } else {
                0
            };
            // Always route alpha-test cutouts to `pipe_cutout_*` (uses `fs_cutout` + A2C at 4x MSAA,
            // `fs_main` discard at 1x MSAA) so `pipe_opaque_*` (`fs_opaque`, zero `discard`) keeps
            // hardware Early-Z / Hi-Z rejection enabled across all non-cutout opaque meshes!
            if alpha_test {
                base + 3
            } else {
                base
            }
        };

        GpuMesh {
            name: batch.name.clone(),
            dyn_vert_offset,
            own_ibuf,
            index_first,
            index_count: batch.indices.len() as u32,
            hull_index_first,
            hull_index_count,
            slot_offset,
            max_vertices: batch.vertices.len(),
            max_indices: batch.indices.len(),
            bind_group,
            transparent,
            draw_hull_outline,
            is_sky_dome: false,
            pipe_id,
            tex_sort_id: 0,
            z_write: mat.z_write,
            depth_prepass: mat.depth_prepass,
            is_decal,
            alpha_road,
            surface_overlay,
            sort_bias: mat.sort_bias,
            visible: true,
            local_center: batch.center,
            center: batch.center,
            local_radius,
            radius: local_radius,
        }
    }

    fn create_gpu_outline_shared(
        &self,
        ol: &ToonOutlineBatch,
        slot_offset: u32,
        bind_group: wgpu::BindGroup,
        mega_verts: &mut Vec<MeshVertex>,
        mega_indices: &mut Vec<u32>,
    ) -> GpuOutline {
        let base_v = mega_verts.len() as u32;
        mega_verts.extend_from_slice(&ol.vertices);
        let index_first = mega_indices.len() as u32;
        mega_indices.extend(ol.indices.iter().map(|&i| i + base_v));
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        for v in &ol.vertices {
            let p = Vec3::from_array(v.pos);
            bmin = bmin.min(p);
            bmax = bmax.max(p);
        }
        let (local_center, local_radius) = if bmin.x.is_finite() {
            let c = 0.5 * (bmin + bmax);
            let mut max_r2 = 0.0f32;
            for v in &ol.vertices {
                max_r2 = max_r2.max((Vec3::from_array(v.pos) - c).length_squared());
            }
            (c, max_r2.sqrt().max(0.25))
        } else {
            (Vec3::ZERO, f32::INFINITY)
        };
        GpuOutline {
            index_first,
            index_count: ol.indices.len() as u32,
            slot_offset,
            bind_group,
            visible: true,
            local_center,
            center: local_center,
            local_radius,
            radius: local_radius,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn create_gpu_outline(
        &self,
        ol: &ToonOutlineBatch,
        fallback_view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        draw_u_buf: &wgpu::Buffer,
        slot_offset: u32,
        draw_u_cpu: &mut [u8],
        mega_verts: &mut Vec<MeshVertex>,
        mega_indices: &mut Vec<u32>,
    ) -> GpuOutline {
        let base_v = mega_verts.len() as u32;
        mega_verts.extend_from_slice(&ol.vertices);
        let index_first = mega_indices.len() as u32;
        mega_indices.extend(ol.indices.iter().map(|&i| i + base_v));
        let draw_u = DrawUniforms {
            model: Mat4::IDENTITY.to_cols_array_2d(),
            tint: ol.color,
            flags: [0.0, 0.0, 1.0, 0.0],
            uv_u: [1.0, 0.0, 0.0, 0.0],
            uv_v: [0.0, 1.0, 0.0, 0.0],
        };
        let u_bytes = bytemuck::bytes_of(&draw_u);
        let off = slot_offset as usize;
        draw_u_cpu[off..off + u_bytes.len()].copy_from_slice(u_bytes);
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&ol.name),
            layout: &self.draw_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: draw_u_buf,
                        offset: slot_offset as u64,
                        size: std::num::NonZeroU64::new(std::mem::size_of::<DrawUniforms>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(fallback_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        for v in &ol.vertices {
            let p = Vec3::from_array(v.pos);
            bmin = bmin.min(p);
            bmax = bmax.max(p);
        }
        let (local_center, local_radius) = if bmin.x.is_finite() {
            let c = 0.5 * (bmin + bmax);
            let r = (bmax - c).length().max(0.25);
            (c, r)
        } else {
            (Vec3::ZERO, f32::INFINITY)
        };
        GpuOutline {
            index_first,
            index_count: ol.indices.len() as u32,
            slot_offset,
            bind_group,
            visible: true,
            local_center,
            center: local_center,
            local_radius,
            radius: local_radius,
        }
    }

    /// Pre-allocates the cached `msaa_samples`x MSAA color target for `(width, height)` so live
    /// race frames and window resizes never stall allocating multisampled VRAM mid-frame.
    pub fn ensure_msaa_target(&self, width: u32, height: u32) {
        if self.msaa_samples <= 1 {
            return;
        }
        let w = width.max(1);
        let h = height.max(1);
        let Ok(mut map) = self.msaa_targets.lock() else {
            return;
        };
        if map.contains_key(&(w, h)) {
            return;
        }
        if map.len() >= 6 {
            map.clear();
        }
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kr-msaa-color"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: self.msaa_samples,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        map.insert((w, h), (tex, view));
    }

    /// Pre-allocates the offscreen radial boost blur target for `(width, height)` on boot or
    /// window resize so pressing Nitro mid-race incurs ZERO GPU texture allocation hitch!
    pub fn ensure_blur_target(&self, width: u32, height: u32) {
        self.ensure_msaa_target(width, height);
        let bw = width.max(1);
        let bh = height.max(1);
        let Ok(mut st) = self.blur_post.lock() else {
            return;
        };
        let needs_alloc = match &st.offscreen {
            Some((ow, oh, _, _, _)) => *ow != bw || *oh != bh,
            None => true,
        };
        if !needs_alloc {
            return;
        }
        let off_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kr-scene-blur-offscreen"),
            size: wgpu::Extent3d {
                width: bw,
                height: bh,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let off_view = off_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let off_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("kr-post-bg"),
            layout: &self.post_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.post_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&off_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&st.mask_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.post_sampler),
                },
            ],
        });
        // Immediately fault & clear the newly allocated Metal VRAM pages during load/resize so
        // the very first Nitro frame never stalls ~25ms on demand-paged texture initialization!
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("kr-blur-vram-commit"),
        });
        {
            let _clear_pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kr-blur-vram-clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &off_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }
        self.queue.submit(Some(enc.finish()));
        #[cfg(not(target_arch = "wasm32"))]
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());

        st.offscreen = Some((bw, bh, off_tex, off_view, off_bg));
    }

    /// Pre-warms all Metal render pipelines (including the Nitro radial blur pass) into a tiny
    /// offscreen target during loading so frame 1 and the first Nitro activation have zero stutter.
    pub fn prewarm_pipelines(
        &self,
        scene: &GpuScene,
        camera: &Camera,
        opts: &RenderOptions,
        overlay: &OverlayRenderer,
        viewport_w: u32,
        viewport_h: u32,
    ) {
        if !self
            .pipelines_prewarmed
            .swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            // Preserve any already-allocated full-viewport offscreen compose/blur target across
            // the tiny 64x64 pipeline warm-up so Race #1 never destroys & reallocates VRAM.
            let saved_offscreen = self
                .blur_post
                .lock()
                .ok()
                .and_then(|mut st| st.offscreen.take());
            let mut warm_opts = *opts;
            warm_opts.boost_blur_strength = 0.5;
            let w = 64u32;
            let h = 64u32;
            let color_tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("kr-prewarm-color"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.target_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
            let depth_tex = self.create_depth_texture(w, h);
            let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());
            let dummy_quad = [UiQuad::rect(0.0, 0.0, 8.0, 8.0, [1.0, 1.0, 1.0, 0.0])];
            self.render_to_view_with_overlay(
                scene,
                camera,
                &warm_opts,
                &color_view,
                &depth_view,
                Some((overlay, &dummy_quad, w, h)),
            );
            #[cfg(not(target_arch = "wasm32"))]
            let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
            // Drop temporary 64x64 MSAA/offscreen targets and restore the saved viewport target.
            if let Ok(mut msaa) = self.msaa_targets.lock() {
                msaa.remove(&(w, h));
            }
            if let Ok(mut st) = self.blur_post.lock() {
                st.offscreen = saved_offscreen;
            }
        }
        // Pre-allocate the real viewport's Nitro blur target so live Nitro never allocates mid-race.
        // Callers managing their own canvas size (e.g. wasm32) pass `(0, 0)` and call
        // `ensure_blur_target(scfg.width, scfg.height)` directly.
        if viewport_w > 0 && viewport_h > 0 {
            self.ensure_blur_target(viewport_w, viewport_h);
        }
    }

    pub fn render_to_view(
        &self,
        scene: &GpuScene,
        camera: &Camera,
        opts: &RenderOptions,
        color_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
    ) {
        self.render_to_view_with_overlay(
            scene,
            camera,
            opts,
            color_view,
            depth_view,
            None,
        );
    }

    /// Renders a 3D preview `GpuScene` (e.g., kart or seated character + kart) directly into a
    /// transparent-backed GPU texture and caches it inside `ov` under `key`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_depth_texture_view(&self, width: u32, height: u32) -> wgpu::TextureView {
        self.create_depth_texture(width.max(16), height.max(16))
            .create_view(&wgpu::TextureViewDescriptor::default())
    }

    pub fn render_preview_in_place(
        &self,
        ov: &OverlayRenderer,
        tex: UiTexMeta,
        scene: &GpuScene,
        camera: &Camera,
        opts: &RenderOptions,
        depth_view: &wgpu::TextureView,
    ) {
        let Some(color_view) = ov.tex_view(tex.id) else {
            return;
        };
        let mut clean_opts = opts.clone();
        clean_opts.boost_blur_strength = 0.0;
        self.render_to_view_with_overlay(scene, camera, &clean_opts, color_view, depth_view, None);
    }

    /// Renders multiple animated 3D menu previews in a single `CommandEncoder` + single `queue.submit()`,
    /// slashing Waiting Room & Picker WebGPU submission overhead from up to 8 submits/frame to 1!
    pub fn render_previews_batched(
        &self,
        ov: &OverlayRenderer,
        items: &[(UiTexMeta, &GpuScene, &Camera, &RenderOptions, &wgpu::TextureView)],
    ) {
        if items.is_empty() {
            return;
        }
        let frame_u_size = std::mem::size_of::<FrameUniforms>() as u64;
        let mut staging_cpu: Vec<FrameUniforms> = Vec::with_capacity(MAX_BATCHED_PREVIEWS);
        for chunk in items.chunks(MAX_BATCHED_PREVIEWS) {
            staging_cpu.clear();
            for &(_, scene, camera, opts, _) in chunk {
                let vp = camera.view_proj(opts.left_handed_world);
                let sun = Vec3::from_array(opts.sun_dir).normalize_or(Vec3::Z);
                staging_cpu.push(FrameUniforms {
                    view_proj: vp.to_cols_array_2d(),
                    camera_pos: [camera.eye.x, camera.eye.y, camera.eye.z, 1.0],
                    sun_dir: [sun.x, sun.y, sun.z, opts.ambient],
                    fog_color: [0.64, 0.80, 0.96, 0.0],
                    fog_params: [180.0, 1400.0, 1.0, camera.aspect.max(0.25)],
                });
                scene.flush_draw_uniforms(&self.queue);
                scene.flush_dynamic_vertices(&self.queue);
            }
            self.queue.write_buffer(
                &self.preview_frame_staging,
                0,
                bytemuck::cast_slice(&staging_cpu),
            );
            let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("kr-previews-batched-enc"),
            });
            for (i, &(tex, scene, camera, opts, depth_view)) in chunk.iter().enumerate() {
                let Some(color_view) = ov.tex_view(tex.id) else {
                    continue;
                };
                encoder.copy_buffer_to_buffer(
                    &self.preview_frame_staging,
                    (i as u64) * frame_u_size,
                    &self.frame_buf,
                    0,
                    frame_u_size,
                );
                let clear_col = wgpu::Color {
                    r: opts.clear_color[0],
                    g: opts.clear_color[1],
                    b: opts.clear_color[2],
                    a: opts.clear_color[3],
                };
                self.encode_scene_pass(
                    &mut encoder,
                    scene,
                    camera,
                    opts,
                    color_view,
                    depth_view,
                    None,
                    clear_col,
                    None,
                );
            }
            self.queue.submit(Some(encoder.finish()));
        }
    }

    /// Renders ONLY the 2D overlay (clearing the swapchain to black first) without running the 3D
    /// world pass — used when opaque fullscreen menus (Lobby / Waiting Room / Pickers) cover the view.
    pub fn render_overlay_only_to_view(
        &self,
        color_view: &wgpu::TextureView,
        overlay: &OverlayRenderer,
        quads: &[UiQuad],
        sw: u32,
        sh: u32,
    ) {
        let (vx, vy, vw, vh) = fit_classic_4_3_viewport(sw.max(1), sh.max(1));
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("kr-overlay-only-enc"),
        });
        if self.offscreen_compose {
            // Lobby/garage/Time Attack screens are dozens of overlapping alpha-blended panels:
            // blend them in VRAM, then copy the finished 4:3 frame into the canvas texture once.
            self.ensure_blur_target(sw.max(1), sh.max(1));
            let mut guard = self.blur_post.lock().ok();
            let dma_dims = guard
                .as_ref()
                .and_then(|st| st.offscreen.as_ref())
                .and_then(|(ow, oh, off_tex, _, _)| {
                    let dst_tex = color_view.texture();
                    let sz = dst_tex.size();
                    let ok = dst_tex.usage().contains(wgpu::TextureUsages::COPY_DST)
                        && dst_tex.sample_count() == 1
                        && sz.width == *ow
                        && sz.height == *oh
                        && dst_tex.format().remove_srgb_suffix()
                            == off_tex.format().remove_srgb_suffix();
                    ok.then_some((*ow, *oh))
                });
            if let Some(BlurPostState {
                offscreen: Some((_, _, off_tex, off_view, off_bg)),
                last_post_strength,
                ..
            }) = guard.as_deref_mut()
            {
                if dma_dims.is_none() && last_post_strength.to_bits() != 0.0f32.to_bits() {
                    let post_u = PostUniforms {
                        params: [0.0, 0.5, 0.52, 0.0],
                    };
                    self.queue
                        .write_buffer(&self.post_ubuf, 0, bytemuck::bytes_of(&post_u));
                    *last_post_strength = 0.0;
                }
                overlay.render_pass_in_rect_with_clear(
                    &self.device,
                    &self.queue,
                    &mut encoder,
                    off_view,
                    quads,
                    vx,
                    vy,
                    vw,
                    vh,
                    Some(wgpu::Color::BLACK),
                );
                if let Some((ow, oh)) = dma_dims {
                    // `off_view` cleared the full `(ow, oh)` texture to pure black before drawing
                    // quads inside `(vx, vy, vw, vh)`, so a hardware DMA blit preserves pillarbox
                    // bars while avoiding a full-screen fragment shader pass.
                    encoder.copy_texture_to_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: off_tex,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::TexelCopyTextureInfo {
                            texture: color_view.texture(),
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::Extent3d {
                            width: ow,
                            height: oh,
                            depth_or_array_layers: 1,
                        },
                    );
                } else {
                    self.encode_compose_blit(
                        &mut encoder,
                        color_view,
                        off_bg,
                        Some((vx, vy, vw, vh)),
                    );
                }
                drop(guard);
                self.queue.submit(Some(encoder.finish()));
                return;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut belt = self.staging_belt.lock().expect("staging_belt mutex");
            let prepared = overlay.prepare_quads_with(&self.device, &self.queue, quads, vw, vh, |buf, data| {
                belt_write_bytes(&mut belt, &mut encoder, &self.queue, buf, 0, data);
            });
            belt.finish_and_recall_on_submit(&encoder);
            drop(belt);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kr-ui-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some((v_bytes, i_bytes)) = prepared {
                overlay.draw_prepared_into_pass(&mut pass, vx, vy, vw, vh, v_bytes, i_bytes, false);
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            overlay.render_pass_in_rect_with_clear(
                &self.device,
                &self.queue,
                &mut encoder,
                color_view,
                quads,
                vx,
                vy,
                vw,
                vh,
                Some(wgpu::Color::BLACK),
            );
        }
        self.queue.submit(Some(encoder.finish()));
    }

    /// Single full-screen pass copying the VRAM offscreen frame into the canvas texture (the
    /// post shader returns the unblurred texel when `post_ubuf.strength == 0`).
    fn encode_compose_blit(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
        off_bg: &wgpu::BindGroup,
        scissor: Option<(u32, u32, u32, u32)>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("kr-compose-blit-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipe_post_blur);
        if let Some((x, y, w, h)) = scissor {
            pass.set_scissor_rect(x, y, w, h);
        }
        pass.set_bind_group(0, off_bg, &[]);
        pass.draw(0..3, 0..1);
    }

    pub fn render_preview_to_overlay(
        &self,
        ov: &mut OverlayRenderer,
        key: &str,
        scene: &GpuScene,
        camera: &Camera,
        opts: &RenderOptions,
        width: u32,
        height: u32,
    ) -> UiTexMeta {
        if let Some(existing) = ov.tex_meta(key) {
            return existing;
        }
        let w = width.max(16);
        let h = height.max(16);
        let color_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(key),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_tex = self.create_depth_texture(w, h);
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let mut clean_opts = opts.clone();
        clean_opts.boost_blur_strength = 0.0;
        self.render_to_view_with_overlay(scene, camera, &clean_opts, &color_view, &depth_view, None);
        ov.register_gpu_texture(&self.device, key, w, h, color_tex)
    }

    #[allow(clippy::too_many_arguments)]
    fn encode_scene_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        scene: &GpuScene,
        camera: &Camera,
        opts: &RenderOptions,
        scene_target_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        vp_rect: Option<(u32, u32, u32, u32)>,
        clear_col: wgpu::Color,
        inline_overlay: Option<(&OverlayRenderer, u32, u32, u32, u32, u64, u64)>,
    ) {
        let vp = camera.view_proj(opts.left_handed_world);
        let frustum = Frustum::from_view_proj(vp);

        let mut alpha_order = scene
            .alpha_order_scratch
            .lock()
            .expect("alpha_order_scratch mutex");
        alpha_order.clear();
        for (i, mesh) in scene.transparent.iter().enumerate() {
            if mesh.visible
                && mesh.index_count > 0
                && !(!mesh.z_write && mesh.name.contains("sky"))
                && frustum.intersects_sphere(mesh.center, mesh.radius)
            {
                // Authentic KartRider `ReVisual +0x180` transparent sort key (`0x8915b5`):
                // `-dist + sort_bias` ascending (farther draws first; waterfalls +9000 draw
                // before splash drops +9500 and water pools +10000). Computed once per mesh
                // instead of twice per comparison (`O(n log n)` square roots).
                let key = -mesh.center.distance(camera.eye) + mesh.sort_bias;
                alpha_order.push((i, key));
            }
        }
        alpha_order.sort_by(|&(a, ka), &(b, kb)| {
            let ma = &scene.transparent[a];
            let mb = &scene.transparent[b];
            // Projected surface decals (`ShadowCollection`, skid marks, ground shadows) always
            // render first directly onto opaque rock/road surfaces in deterministic state order
            // so they never pop in front of waterfalls/water/fog or flip order when overlapping.
            // Translucent road pieces draw first: they are the floor. On northeu_R01 the boost pads sit
            // 0.04-0.35 above nearly opaque `noi04_road_d` / `no_r01_road_k-3` pieces with
            // `alphaBias` 6000, which otherwise always sorted after the pads (bias 0) and, with no
            // depth write on translucent meshes, painted over the footplates and chevrons.
            let rank = |m: &GpuMesh| {
                crate::scene::translucent_draw_rank(m.alpha_road, m.is_decal, m.surface_overlay)
            };
            match rank(ma).cmp(&rank(mb)) {
                std::cmp::Ordering::Equal if ma.is_decal => {
                    (ma.pipe_id, ma.tex_sort_id, a).cmp(&(mb.pipe_id, mb.tex_sort_id, b))
                }
                std::cmp::Ordering::Equal => ka
                    .partial_cmp(&kb)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.cmp(&b)),
                ord => ord,
            }
        });
        let msaa_guard = if self.msaa_samples > 1 {
            let ext = scene_target_view.texture().size();
            let key = (ext.width.max(1), ext.height.max(1));
            self.ensure_msaa_target(key.0, key.1);
            Some((key, self.msaa_targets.lock().expect("msaa_targets mutex")))
        } else {
            None
        };
        let (color_attach_view, resolve_target, color_store) = match &msaa_guard {
            Some((key, map)) => match map.get(key) {
                Some((_, msaa_view)) => (msaa_view, Some(scene_target_view), wgpu::StoreOp::Discard),
                None => (scene_target_view, None, wgpu::StoreOp::Store),
            },
            None => (scene_target_view, None, wgpu::StoreOp::Store),
        };

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("kr-main-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color_attach_view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear_col),
                    store: color_store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        if let Some((vx, vy, vw, vh)) = vp_rect {
            pass.set_viewport(vx as f32, vy as f32, vw as f32, vh as f32, 0.0, 1.0);
            pass.set_scissor_rect(vx, vy, vw, vh);
        }

        // Early-Z front-to-back opaque ordering:
        // 1) Dynamic foreground opaque meshes FIRST (player kart, rival karts, drivers, animated
        //    props) so hardware Early-Z skips shading track/buildings/sky hidden behind karts.
        // 2) Pre-recorded static world bundle SECOND (solid track/buildings -> cutouts -> static
        //    outlines -> static skybox LAST, all in ONE GPU bundle call).
        // 3) Toon silhouettes, dynamic outlines, animated skybox (LAST opaque), then transparents.
        // 0 = unbound, 1 = scene.mega_vbuf, 2 = scene.dyn_vbuf
        let mut frame_bg_bound = false;
        let mut bound_vb: u8 = 0;
        let mut bound_mega_ib = false;

        if !scene.opaque_draw_order.is_empty() {
            pass.set_bind_group(0, &self.frame_bg, &[]);
            frame_bg_bound = true;
            let mut last_opaque_pipe = u8::MAX;
            for &idx in &scene.opaque_draw_order {
                let mesh = &scene.opaque[idx];
                if !mesh.visible
                    || mesh.index_count == 0
                    || !frustum.intersects_sphere(mesh.center, mesh.radius)
                {
                    continue;
                }
                if mesh.pipe_id != last_opaque_pipe {
                    pass.set_pipeline(self.opaque_pipeline(mesh.pipe_id));
                    last_opaque_pipe = mesh.pipe_id;
                }
                pass.set_bind_group(1, &mesh.bind_group, &[]);
                if mesh.dyn_vert_offset.is_some() {
                    if bound_vb != 2 {
                        pass.set_vertex_buffer(0, scene.dyn_vbuf.slice(..));
                        bound_vb = 2;
                    }
                } else if bound_vb != 1 {
                    pass.set_vertex_buffer(0, scene.mega_vbuf.slice(..));
                    bound_vb = 1;
                }
                if let Some(ib) = &mesh.own_ibuf {
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    bound_mega_ib = false;
                } else if !bound_mega_ib {
                    pass.set_index_buffer(scene.mega_ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    bound_mega_ib = true;
                }
                pass.draw_indexed(
                    mesh.index_first..mesh.index_first + mesh.index_count,
                    0,
                    0..1,
                );
            }
        }

        // Execute pre-recorded static world (track -> cutouts -> static outlines -> skybox)
        // opaque render bundle in ONE GPU call. Per WebGPU spec, `execute_bundles` inherits
        // viewport/scissor and resets pipeline/BGs/VBs/IB afterwards.
        if let Some(bundle) = &scene.static_opaque_bundle {
            pass.execute_bundles(std::iter::once(bundle));
            frame_bg_bound = false;
            bound_vb = 0;
            bound_mega_ib = false;
        }

        if !frame_bg_bound {
            pass.set_bind_group(0, &self.frame_bg, &[]);
        }

        // Smooth inverted-hull silhouette outlines on single-sided toon faces (`0x8a4340`).
        // Cull distant sub-pixel outlines beyond 75 m (+ bounding radius), matching `vs_outline`'s
        // smooth 48..75 m fade-out so distant rival karts save draw calls without popping.
        const OUTLINE_CULL_DIST: f32 = 75.0;
        let cam_eye = camera.eye;
        if !scene.hull_draw_order.is_empty() {
            pass.set_pipeline(&self.pipe_toon_hull);
            for &idx in &scene.hull_draw_order {
                let mesh = &scene.opaque[idx];
                if !mesh.visible
                    || mesh.hull_index_count == 0
                    || !frustum.intersects_sphere(mesh.center, mesh.radius)
                {
                    continue;
                }
                if mesh.radius.is_finite() {
                    let max_d = OUTLINE_CULL_DIST + mesh.radius;
                    if mesh.center.distance_squared(cam_eye) > max_d * max_d {
                        continue;
                    }
                }
                pass.set_bind_group(1, &mesh.bind_group, &[]);
                if mesh.dyn_vert_offset.is_some() {
                    if bound_vb != 2 {
                        pass.set_vertex_buffer(0, scene.dyn_vbuf.slice(..));
                        bound_vb = 2;
                    }
                } else if bound_vb != 1 {
                    pass.set_vertex_buffer(0, scene.mega_vbuf.slice(..));
                    bound_vb = 1;
                }
                if !bound_mega_ib {
                    pass.set_index_buffer(scene.mega_ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    bound_mega_ib = true;
                }
                pass.draw_indexed(
                    mesh.hull_index_first..mesh.hull_index_first + mesh.hull_index_count,
                    0,
                    0..1,
                );
            }
        }

        let dynamic_outlines = &scene.outlines[scene.outline_draw_start..];
        if !dynamic_outlines.is_empty() {
            pass.set_pipeline(&self.pipe_outline);
            for ol in dynamic_outlines {
                if !ol.visible
                    || ol.index_count == 0
                    || !frustum.intersects_sphere(ol.center, ol.radius)
                {
                    continue;
                }
                if ol.radius.is_finite() {
                    let max_d = OUTLINE_CULL_DIST + ol.radius;
                    if ol.center.distance_squared(cam_eye) > max_d * max_d {
                        continue;
                    }
                }
                pass.set_bind_group(1, &ol.bind_group, &[]);
                if bound_vb != 1 {
                    pass.set_vertex_buffer(0, scene.mega_vbuf.slice(..));
                    bound_vb = 1;
                }
                if !bound_mega_ib {
                    pass.set_index_buffer(scene.mega_ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    bound_mega_ib = true;
                }
                pass.draw_indexed(ol.index_first..ol.index_first + ol.index_count, 0, 0..1);
            }
        }

        // Dynamic/animated skydome meshes (or unbundled sky) draw LAST among opaque geometry so
        // Early-Z rejects every sky pixel covered by foreground karts, track, and buildings.
        if !scene.sky_draw_order.is_empty() {
            let mut last_sky_pipe = u8::MAX;
            for &idx in &scene.sky_draw_order {
                let mesh = &scene.opaque[idx];
                if !mesh.visible
                    || mesh.index_count == 0
                    || !frustum.intersects_sphere(mesh.center, mesh.radius)
                {
                    continue;
                }
                if mesh.pipe_id != last_sky_pipe {
                    pass.set_pipeline(self.opaque_pipeline(mesh.pipe_id));
                    last_sky_pipe = mesh.pipe_id;
                }
                pass.set_bind_group(1, &mesh.bind_group, &[]);
                if mesh.dyn_vert_offset.is_some() {
                    if bound_vb != 2 {
                        pass.set_vertex_buffer(0, scene.dyn_vbuf.slice(..));
                        bound_vb = 2;
                    }
                } else if bound_vb != 1 {
                    pass.set_vertex_buffer(0, scene.mega_vbuf.slice(..));
                    bound_vb = 1;
                }
                if let Some(ib) = &mesh.own_ibuf {
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    bound_mega_ib = false;
                } else if !bound_mega_ib {
                    pass.set_index_buffer(scene.mega_ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    bound_mega_ib = true;
                }
                pass.draw_indexed(
                    mesh.index_first..mesh.index_first + mesh.index_count,
                    0,
                    0..1,
                );
            }
        }

        let mut has_depth_prepass = false;
        let mut last_alpha_pipe = u8::MAX;
        for &(idx, _) in alpha_order.iter() {
            let mesh = &scene.transparent[idx];
            if mesh.depth_prepass {
                has_depth_prepass = true;
                continue;
            }
            if mesh.pipe_id != last_alpha_pipe {
                let pipe = match mesh.pipe_id {
                    7 => &self.pipe_decal_alpha_ccw,
                    6 => &self.pipe_decal_alpha_nocull,
                    5 => &self.pipe_decal_alpha,
                    4 => &self.pipe_alpha_ccw,
                    3 => &self.pipe_multiply_nocull,
                    2 => &self.pipe_additive_nocull,
                    1 => &self.pipe_alpha_nocull,
                    _ => &self.pipe_alpha,
                };
                pass.set_pipeline(pipe);
                last_alpha_pipe = mesh.pipe_id;
            }
            pass.set_bind_group(1, &mesh.bind_group, &[]);
            if mesh.dyn_vert_offset.is_some() {
                if bound_vb != 2 {
                    pass.set_vertex_buffer(0, scene.dyn_vbuf.slice(..));
                    bound_vb = 2;
                }
            } else if bound_vb != 1 {
                pass.set_vertex_buffer(0, scene.mega_vbuf.slice(..));
                bound_vb = 1;
            }
            if let Some(ib) = &mesh.own_ibuf {
                pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                bound_mega_ib = false;
            } else if !bound_mega_ib {
                pass.set_index_buffer(scene.mega_ibuf.slice(..), wgpu::IndexFormat::Uint32);
                bound_mega_ib = true;
            }
            pass.draw_indexed(
                mesh.index_first..mesh.index_first + mesh.index_count,
                0,
                0..1,
            );
        }

        // Two-pass translucent ghost rendering (depth-only outer shell prepass -> single alpha blend):
        // Prevents interior kart polygons, backfaces, and Dao's front face/gloves/shoes from bleeding
        // through the back of the ghost when viewed from behind!
        if has_depth_prepass {
            let mut last_dp_pipe = u8::MAX;
            for &(idx, _) in alpha_order.iter() {
                let mesh = &scene.transparent[idx];
                if !mesh.depth_prepass {
                    continue;
                }
                if mesh.pipe_id != last_dp_pipe {
                    let pipe = match mesh.pipe_id {
                        4 => &self.pipe_depth_prepass_ccw,
                        1 => &self.pipe_depth_prepass_nocull,
                        _ => &self.pipe_depth_prepass_cw,
                    };
                    pass.set_pipeline(pipe);
                    last_dp_pipe = mesh.pipe_id;
                }
                pass.set_bind_group(1, &mesh.bind_group, &[]);
                if mesh.dyn_vert_offset.is_some() {
                    if bound_vb != 2 {
                        pass.set_vertex_buffer(0, scene.dyn_vbuf.slice(..));
                        bound_vb = 2;
                    }
                } else if bound_vb != 1 {
                    pass.set_vertex_buffer(0, scene.mega_vbuf.slice(..));
                    bound_vb = 1;
                }
                if let Some(ib) = &mesh.own_ibuf {
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    bound_mega_ib = false;
                } else if !bound_mega_ib {
                    pass.set_index_buffer(scene.mega_ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    bound_mega_ib = true;
                }
                pass.draw_indexed(
                    mesh.index_first..mesh.index_first + mesh.index_count,
                    0,
                    0..1,
                );
            }

            last_alpha_pipe = u8::MAX;
            for &(idx, _) in alpha_order.iter() {
                let mesh = &scene.transparent[idx];
                if !mesh.depth_prepass {
                    continue;
                }
                if mesh.pipe_id != last_alpha_pipe {
                    let pipe = match mesh.pipe_id {
                        4 => &self.pipe_alpha_ccw,
                        1 => &self.pipe_alpha_nocull,
                        _ => &self.pipe_alpha,
                    };
                    pass.set_pipeline(pipe);
                    last_alpha_pipe = mesh.pipe_id;
                }
                pass.set_bind_group(1, &mesh.bind_group, &[]);
                if mesh.dyn_vert_offset.is_some() {
                    if bound_vb != 2 {
                        pass.set_vertex_buffer(0, scene.dyn_vbuf.slice(..));
                        bound_vb = 2;
                    }
                } else if bound_vb != 1 {
                    pass.set_vertex_buffer(0, scene.mega_vbuf.slice(..));
                    bound_vb = 1;
                }
                if let Some(ib) = &mesh.own_ibuf {
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    bound_mega_ib = false;
                } else if !bound_mega_ib {
                    pass.set_index_buffer(scene.mega_ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    bound_mega_ib = true;
                }
                pass.draw_indexed(
                    mesh.index_first..mesh.index_first + mesh.index_count,
                    0,
                    0..1,
                );
            }
        }

        // Draw 2D HUD directly inside `kr-main-pass` before MSAA resolve so Apple Silicon TBDR
        // never opens a second `LoadOp::Load` swapchain pass!
        if let Some((ov, vx, vy, vw, vh, v_bytes, i_bytes)) = inline_overlay {
            ov.draw_prepared_into_pass(&mut pass, vx, vy, vw, vh, v_bytes, i_bytes, true);
        }
    }

    pub fn render_to_view_with_overlay(
        &self,
        scene: &GpuScene,
        camera: &Camera,
        opts: &RenderOptions,
        color_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        overlay: Option<(&OverlayRenderer, &[UiQuad], u32, u32)>,
    ) {
        let vp = camera.view_proj(opts.left_handed_world);
        let sun = Vec3::from_array(opts.sun_dir).normalize_or(Vec3::Z);
        let frame_u = FrameUniforms {
            view_proj: vp.to_cols_array_2d(),
            camera_pos: [camera.eye.x, camera.eye.y, camera.eye.z, 1.0],
            sun_dir: [sun.x, sun.y, sun.z, opts.ambient],
            fog_color: [0.64, 0.80, 0.96, 0.0],
            fog_params: [180.0, 1400.0, 1.0, camera.aspect.max(0.25)],
        };

        // Compute centered classic 4:3 sub-viewport inside the surface so fullscreen/maximized
        // widescreen displays preserve exact 4:3 proportions with crisp black pillarboxes!
        let surface_dims = overlay.map(|(_, _, sw, sh)| (sw.max(1), sh.max(1)));
        let (vp_rect, is_pillarboxed) = match surface_dims {
            Some((sw, sh)) => {
                let r = fit_classic_4_3_viewport(sw, sh);
                (Some(r), r.0 > 0 || r.1 > 0 || r.2 < sw || r.3 < sh)
            }
            None => (None, false),
        };

        // Decide whether to render the 3D world into an offscreen buffer for radial boost blur (`0x7e2080`)
        // or single-blit VRAM composition (`offscreen_compose`).
        let blur_strength = opts.boost_blur_strength.clamp(0.0, 1.0);
        let blur_active = blur_strength > 0.005;
        // Zero out sub-threshold decay values so `shader_post.wgsl` (`strength <= 0.002`) never
        // runs the 6-tap radial blur over the inline HUD during `(0.002, 0.005]` decay.
        let post_strength = if blur_active { blur_strength } else { 0.0 };
        // MSAA scenes already render into a VRAM target (only the resolve touches the canvas).
        let compose_offscreen = self.offscreen_compose && self.msaa_samples <= 1;
        let use_blur_pass = (blur_active || compose_offscreen) && surface_dims.is_some();

        if use_blur_pass {
            if let Some((bw, bh)) = surface_dims {
                self.ensure_blur_target(bw, bh);
            }
        }
        let mut blur_guard = self.blur_post.lock().ok();
        let has_blur_bg = use_blur_pass
            && blur_guard
                .as_ref()
                .and_then(|st| st.offscreen.as_ref())
                .is_some();
        let use_blur_pass = has_blur_bg;
        // Hardware DMA blit (`copy_texture_to_texture`) replaces the full-screen shader blit on
        // non-blur, non-pillarboxed frames whenever the swapchain texture supports `COPY_DST` and
        // has a copy-compatible format (e.g. `Bgra8UnormSrgb` -> `Bgra8Unorm` on WebGPU/Metal).
        let dma_target_dims = if use_blur_pass && !blur_active && !is_pillarboxed {
            blur_guard
                .as_ref()
                .and_then(|st| st.offscreen.as_ref())
                .and_then(|(ow, oh, off_tex, _, _)| {
                    let dst_tex = color_view.texture();
                    let sz = dst_tex.size();
                    let ok = dst_tex.usage().contains(wgpu::TextureUsages::COPY_DST)
                        && dst_tex.sample_count() == 1
                        && sz.width == *ow
                        && sz.height == *oh
                        && dst_tex.format().remove_srgb_suffix()
                            == off_tex.format().remove_srgb_suffix();
                    ok.then_some((*ow, *oh))
                })
        } else {
            None
        };

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("kr-render-enc"),
        });

        // Upload frame uniforms, dirty draw uniforms, dynamic vertices, overlay vertices, and
        // optional blur uniforms upfront before opening any render pass. On native Metal/Vulkan/DX12,
        // stream everything through the persistent `StagingBelt` directly into `encoder` to eliminate
        // per-frame `MTLBuffer` (`IOAccelResourceCreate`/`Finalize`) allocations and separate
        // `(wgpu internal) PendingWrites` command buffers!
        #[cfg(not(target_arch = "wasm32"))]
        let prepared_overlay = {
            let mut belt = self.staging_belt.lock().expect("staging_belt mutex");
            belt_write_bytes(
                &mut belt,
                &mut encoder,
                &self.queue,
                &self.frame_buf,
                0,
                bytemuck::bytes_of(&frame_u),
            );
            scene.flush_draw_uniforms_with(|buf, offset, data| {
                belt_write_bytes(&mut belt, &mut encoder, &self.queue, buf, offset, data);
            });
            scene.flush_dynamic_vertices_with(|buf, offset, data| {
                belt_write_bytes(&mut belt, &mut encoder, &self.queue, buf, offset, data);
            });
            let ov_res = overlay.and_then(|(ov, quads, sw, sh)| {
                let (vx, vy, vw, vh) = vp_rect.unwrap_or((0, 0, sw, sh));
                ov.prepare_quads_with(&self.device, &self.queue, quads, vw, vh, |buf, data| {
                    belt_write_bytes(&mut belt, &mut encoder, &self.queue, buf, 0, data);
                })
                .map(|(vb, ib)| (ov, vx, vy, vw, vh, vb, ib))
            });
            let inline_overlay_ok = !blur_active
                && ov_res
                    .as_ref()
                    .is_none_or(|&(ov, ..)| ov.scene_msaa_samples() == self.msaa_samples);
            let will_dma = dma_target_dims.is_some() && inline_overlay_ok;
            if use_blur_pass && !will_dma {
                if let Some(st) = blur_guard.as_deref_mut() {
                    if st.last_post_strength.to_bits() != post_strength.to_bits() {
                        let post_u = PostUniforms {
                            params: [post_strength, 0.5, 0.52, 0.0],
                        };
                        belt_write_bytes(
                            &mut belt,
                            &mut encoder,
                            &self.queue,
                            &self.post_ubuf,
                            0,
                            bytemuck::bytes_of(&post_u),
                        );
                        st.last_post_strength = post_strength;
                    }
                }
            }
            belt.finish_and_recall_on_submit(&encoder);
            ov_res
        };
        #[cfg(target_arch = "wasm32")]
        let prepared_overlay = {
            self.queue
                .write_buffer(&self.frame_buf, 0, bytemuck::bytes_of(&frame_u));
            scene.flush_draw_uniforms(&self.queue);
            scene.flush_dynamic_vertices(&self.queue);
            let ov_res = overlay.and_then(|(ov, quads, sw, sh)| {
                let (vx, vy, vw, vh) = vp_rect.unwrap_or((0, 0, sw, sh));
                ov.prepare_quads(&self.device, &self.queue, quads, vw, vh)
                    .map(|(vb, ib)| (ov, vx, vy, vw, vh, vb, ib))
            });
            let inline_overlay_ok = !blur_active
                && ov_res
                    .as_ref()
                    .is_none_or(|&(ov, ..)| ov.scene_msaa_samples() == self.msaa_samples);
            let will_dma = dma_target_dims.is_some() && inline_overlay_ok;
            if use_blur_pass && !will_dma {
                if let Some(st) = blur_guard.as_deref_mut() {
                    if st.last_post_strength.to_bits() != post_strength.to_bits() {
                        let post_u = PostUniforms {
                            params: [post_strength, 0.5, 0.52, 0.0],
                        };
                        self.queue
                            .write_buffer(&self.post_ubuf, 0, bytemuck::bytes_of(&post_u));
                        st.last_post_strength = post_strength;
                    }
                }
            }
            ov_res
        };

        let scene_target_view: &wgpu::TextureView = if use_blur_pass {
            blur_guard
                .as_ref()
                .and_then(|st| st.offscreen.as_ref().map(|o| &o.3))
                .unwrap_or(color_view)
        } else {
            color_view
        };

        let clear_col = if is_pillarboxed && !use_blur_pass {
            wgpu::Color::BLACK
        } else {
            wgpu::Color {
                r: opts.clear_color[0],
                g: opts.clear_color[1],
                b: opts.clear_color[2],
                a: opts.clear_color[3],
            }
        };

        // The HUD may share the scene pass unless the radial blur is active (the HUD must stay
        // sharp, so it is drawn after the blur in the post pass). Pure offscreen composition
        // keeps the HUD inline so all alpha-blended UI overdraw also lands in VRAM.
        let inline_in_main = if !blur_active || !use_blur_pass {
            prepared_overlay.filter(|&(ov, ..)| ov.scene_msaa_samples() == self.msaa_samples)
        } else {
            None
        };
        let mut overlay_drawn = inline_in_main.is_some();

        self.encode_scene_pass(
            &mut encoder,
            scene,
            camera,
            opts,
            scene_target_view,
            depth_view,
            vp_rect,
            clear_col,
            inline_in_main,
        );

        let use_dma_copy =
            dma_target_dims.is_some() && (overlay_drawn || prepared_overlay.is_none());
        if use_blur_pass {
            if use_dma_copy {
                if let (Some((ow, oh)), Some(off_tex)) = (
                    dma_target_dims,
                    blur_guard
                        .as_ref()
                        .and_then(|st| st.offscreen.as_ref().map(|o| &o.2)),
                ) {
                    encoder.copy_texture_to_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: off_tex,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::TexelCopyTextureInfo {
                            texture: color_view.texture(),
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::Extent3d {
                            width: ow,
                            height: oh,
                            depth_or_array_layers: 1,
                        },
                    );
                }
            } else if let Some(bg) = blur_guard
                .as_ref()
                .and_then(|st| st.offscreen.as_ref().map(|o| &o.4))
            {
                let mut post_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("kr-post-blur-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: color_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                post_pass.set_pipeline(&self.pipe_post_blur);
                if let Some((vx, vy, vw, vh)) = vp_rect {
                    post_pass.set_scissor_rect(vx, vy, vw, vh);
                }
                post_pass.set_bind_group(0, bg, &[]);
                post_pass.draw(0..3, 0..1);
                if !overlay_drawn {
                    if let Some((ov, vx, vy, vw, vh, v_bytes, i_bytes)) = prepared_overlay {
                        ov.draw_prepared_into_pass(&mut post_pass, vx, vy, vw, vh, v_bytes, i_bytes, false);
                        overlay_drawn = true;
                    }
                }
            }
        }
        drop(blur_guard);

        if !overlay_drawn {
            if let Some((ov, vx, vy, vw, vh, v_bytes, i_bytes)) = prepared_overlay {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("kr-ui-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: color_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                ov.draw_prepared_into_pass(&mut pass, vx, vy, vw, vh, v_bytes, i_bytes, false);
            }
        }

        self.queue.submit(Some(encoder.finish()));
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn capture_rgba(
        &self,
        scene: &GpuScene,
        camera: &Camera,
        opts: &RenderOptions,
        width: u32,
        height: u32,
    ) -> Vec<u8> {
        self.capture_rgba_with_overlay(scene, camera, opts, width, height, None)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn capture_rgba_with_overlay(
        &self,
        scene: &GpuScene,
        camera: &Camera,
        opts: &RenderOptions,
        width: u32,
        height: u32,
        overlay: Option<(&OverlayRenderer, &[UiQuad])>,
    ) -> Vec<u8> {
        let color_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen-color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_tex = self.create_depth_texture(width, height);
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let ov = overlay.map(|(r, q)| (r, q, width, height));
        self.render_to_view_with_overlay(scene, camera, opts, &color_view, &depth_view, ov);

        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let unpadded = width * 4;
        let padded = ((unpadded + align - 1) / align) * align;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("copy-enc"),
        });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &color_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(enc.finish()));

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv().expect("map recv").expect("map failed");

        let mapped = slice.get_mapped_range().expect("mapped range");
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height as usize {
            let start = row * padded as usize;
            rgba.extend_from_slice(&mapped[start..start + unpadded as usize]);
        }
        drop(mapped);
        readback.unmap();
        rgba
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn capture_png_with_overlay(
        &self,
        scene: &GpuScene,
        camera: &Camera,
        opts: &RenderOptions,
        width: u32,
        height: u32,
        overlay: Option<(&OverlayRenderer, &[UiQuad])>,
        out_path: &Path,
    ) {
        let rgba = self.capture_rgba_with_overlay(scene, camera, opts, width, height, overlay);
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_raw(width, height, rgba).expect("rgba image");
        img.save(out_path).expect("save png");
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn capture_png(
        &self,
        scene: &GpuScene,
        camera: &Camera,
        opts: &RenderOptions,
        width: u32,
        height: u32,
        out_path: &Path,
    ) {
        self.capture_png_with_overlay(scene, camera, opts, width, height, None, out_path);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn capture_1080p(
        &self,
        scene: &GpuScene,
        camera: &Camera,
        opts: &RenderOptions,
        out_path: &Path,
    ) {
        self.capture_png(scene, camera, opts, RENDER_WIDTH, RENDER_HEIGHT, out_path);
    }

    pub fn create_depth_texture(&self, width: u32, height: u32) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kr-depth"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: self.msaa_samples,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn create_depth_prepass_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    front_face: wgpu::FrontFace,
    cull_mode: Option<wgpu::Face>,
    msaa_samples: u32,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("kr-depth-prepass-pipe"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::empty(),
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face,
            cull_mode,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: msaa_samples,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}

#[allow(clippy::too_many_arguments)]
fn create_mesh_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    frag_entry: &str,
    format: wgpu::TextureFormat,
    front_face: wgpu::FrontFace,
    cull_mode: Option<wgpu::Face>,
    depth_write: bool,
    alpha_blend: bool,
    msaa_samples: u32,
    alpha_to_coverage: bool,
    depth_bias: wgpu::DepthBiasState,
) -> wgpu::RenderPipeline {
    let blend = if alpha_blend {
        Some(wgpu::BlendState::ALPHA_BLENDING)
    } else if alpha_to_coverage {
        Some(wgpu::BlendState {
            color: wgpu::BlendComponent::REPLACE,
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        })
    } else {
        Some(wgpu::BlendState::REPLACE)
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("kr-mesh-pipe"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(frag_entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face,
            cull_mode,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(depth_write),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: depth_bias,
        }),
        multisample: wgpu::MultisampleState {
            count: msaa_samples,
            mask: !0,
            alpha_to_coverage_enabled: alpha_to_coverage,
        },
        multiview_mask: None,
        cache: None,
    })
}

fn create_outline_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    msaa_samples: u32,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("kr-outline-pipe"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_outline"),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_outline"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: msaa_samples,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}

fn create_additive_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    front_face: wgpu::FrontFace,
    msaa_samples: u32,
) -> wgpu::RenderPipeline {
    let blend = Some(wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("kr-additive-pipe"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: msaa_samples,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}

fn create_multiply_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    front_face: wgpu::FrontFace,
    msaa_samples: u32,
    depth_bias: wgpu::DepthBiasState,
) -> wgpu::RenderPipeline {
    let blend = Some(wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::Src,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("kr-multiply-pipe"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: depth_bias,
        }),
        multisample: wgpu::MultisampleState {
            count: msaa_samples,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}

fn create_toon_hull_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    front_face: wgpu::FrontFace,
    msaa_samples: u32,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("kr-toon-hull-pipe"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_toon_hull"),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_toon_hull"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face,
            cull_mode: Some(wgpu::Face::Front),
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: msaa_samples,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}

fn create_post_blur_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("kr-post-blur-pipe"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_post"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_post"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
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
}

fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x2,
        3 => Float32x4
    ];
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<MeshVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{compile_scene, local_matrix};
    use glam::Mat4;
    use kr_rho::parse_reobject;

    #[test]
    fn renders_village_and_castle_without_magenta_or_blank_frame() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        let gpu = KrGpu::new_headless();
        let kart_bytes = vfs.read("KartRider/kart/Brutus_Z7/model.1s").expect("kart");
        let kart_obj = parse_reobject(&kart_bytes).expect("parse kart");
        let w = 640u32;
        let h = 360u32;

        for (track_id, theme, track_file) in [
            ("village_R01", "village", "track_cn.1s"),
            ("castle_S01", "castle", "track.1s"),
        ] {
            let track_bytes = vfs.read(&format!("KartRider/track/{track_id}/{track_file}")).expect("track");
            let track_scene = compile_scene(&parse_reobject(&track_bytes).expect("parse"), Mat4::IDENTITY);
            let sky_scene = ["skydome.1s", "skydome_cn.1s"]
                .iter()
                .find_map(|f| vfs.read(&format!("KartRider/track/{track_id}/{f}")).ok())
                .and_then(|b| parse_reobject(&b).ok())
                .map(|o| compile_scene(&o, Mat4::IDENTITY));

            let start = track_scene
                .dummies
                .iter()
                .find(|d| d.name.eq_ignore_ascii_case("start"))
                .expect("start dummy");
            let r = start.rot_3x3;
            let kart_rot = [-r[0], -r[1], r[2], -r[3], -r[4], r[5], r[6], r[7], r[8]];
            let kart_scene = compile_scene(&kart_obj, local_matrix(kart_rot, start.pos, [1.0, 1.0, 1.0]));
            let cam = Camera::behind_kart(start.pos, kart_rot, w as f32 / h as f32);

            let mut list = Vec::new();
            if let Some(ref sky) = sky_scene {
                list.push((sky, Some(track_id), Some(theme), vec![]));
            }
            list.push((&track_scene, Some(track_id), Some(theme), vec![]));
            list.push((&kart_scene, Some(track_id), Some(theme), vec!["KartRider/kart/Brutus_Z7"]));

            let scene = gpu.upload_scenes(&vfs, &list);
            let rgba = gpu.capture_rgba(&scene, &cam, &RenderOptions::default(), w, h);
            assert_eq!(rgba.len(), (w * h * 4) as usize);

            // Ensure non-blank diversity and zero pure magenta chroma-key leaks.
            let mut magenta_leaks = 0usize;
            let mut warm_pixels = 0usize;
            let mut distinct_buckets = std::collections::HashSet::new();
            for px in rgba.chunks_exact(4) {
                if px[0] >= 240 && px[1] <= 20 && px[2] >= 240 {
                    magenta_leaks += 1;
                }
                if px[0] > px[1].saturating_add(40) && px[0] > 140 {
                    warm_pixels += 1;
                }
                distinct_buckets.insert((px[0] / 32, px[1] / 32, px[2] / 32));
            }
            assert_eq!(magenta_leaks, 0, "{track_id} leaked chroma-key magenta pixels");
            assert!(distinct_buckets.len() >= 24, "{track_id} frame lacks color diversity");
            assert!(warm_pixels >= 500, "{track_id} missing warm red/gold start gate or carpet tones");
        }
    }

    #[test]
    fn dynamic_group_transform_and_2d_overlay_work() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        let gpu = KrGpu::new_headless();
        let mut overlay = OverlayRenderer::new(&gpu.device, &gpu.queue, gpu.target_format);

        let track_bytes = vfs.read("KartRider/track/village_R01/track_cn.1s").expect("track");
        let track_scene = compile_scene(&parse_reobject(&track_bytes).expect("parse"), Mat4::IDENTITY);
        let start = track_scene
            .dummies
            .iter()
            .find(|d| d.name.eq_ignore_ascii_case("start"))
            .expect("start");
        let kart_bytes = vfs.read("KartRider/kart/Brutus_Z7/model.1s").expect("kart");
        // Upload kart at identity local coords so `set_group_transform` places it cleanly in world space.
        let kart_scene = compile_scene(&parse_reobject(&kart_bytes).expect("kart"), Mat4::IDENTITY);
        let r = start.rot_3x3;
        let kart_rot = [-r[0], -r[1], r[2], -r[3], -r[4], r[5], r[6], r[7], r[8]];
        let cam = Camera::behind_kart(start.pos, kart_rot, 640.0 / 360.0);

        let mut gpu_scene = gpu.upload_scenes(
            &vfs,
            &[
                (&track_scene, Some("village_R01"), Some("village"), vec![]),
                (&kart_scene, Some("village_R01"), Some("village"), vec!["KartRider/kart/Brutus_Z7"]),
            ],
        );
        assert_eq!(gpu_scene.group_count(), 2);

        let m_a = local_matrix(kart_rot, start.pos, [1.0, 1.0, 1.0]);
        gpu_scene.set_group_transform(&gpu.queue, 1, m_a);
        let img_a = gpu.capture_rgba(&gpu_scene, &cam, &RenderOptions::default(), 640, 360);

        // Shift kart 3 meters forward -> rendered frame must differ substantially cleanly around kart.
        let fwd = Vec3::new(r[0], r[1], r[2]);
        let shifted = (Vec3::from_array(start.pos) + fwd * 3.0).to_array();
        let m_b = local_matrix(kart_rot, shifted, [1.0, 1.0, 1.0]);
        gpu_scene.set_group_transform(&gpu.queue, 1, m_b);
        let img_b = gpu.capture_rgba(&gpu_scene, &cam, &RenderOptions::default(), 640, 360);
        let diff_px: usize = img_a
            .chunks_exact(4)
            .zip(img_b.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(diff_px > 400, "set_group_transform only changed {diff_px} pixels");

        // Render VFS HUD sprite (`aw_01@zz.png`) + crisp bitmap label via `OverlayRenderer`.
        let aw01 = overlay
            .load_vfs_texture(&gpu.device, &gpu.queue, &vfs, "KartRider/stage/common/aw_01@zz.png")
            .expect("aw_01@zz.png");
        let mut quads = Vec::new();
        quads.push(UiQuad::rect(16.0, 16.0, 180.0, 36.0, [0.05, 0.08, 0.14, 0.85]));
        crate::overlay::draw_bitmap_text(&mut quads, 24.0, 24.0, 21.0, "1080P HUD", [1.0, 0.9, 0.2, 1.0]);
        quads.push(UiQuad::sprite(
            aw01.id,
            400.0,
            180.0,
            225.0,
            175.0,
            aw01.uv_px(0.0, 0.0, 225.0, 175.0),
            [1.0, 1.0, 1.0, 1.0],
        ));
        let img_ov = gpu.capture_rgba_with_overlay(
            &gpu_scene,
            &cam,
            &RenderOptions::default(),
            640,
            360,
            Some((&overlay, &quads)),
        );
        let ov_diff: usize = img_b
            .chunks_exact(4)
            .zip(img_ov.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(ov_diff > 10_000, "overlay only altered {ov_diff} pixels");
    }

    #[test]
    fn sustained_500_frames_no_gpu_hang_or_leak() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        let gpu = KrGpu::new_headless();
        let overlay = OverlayRenderer::new(&gpu.device, &gpu.queue, gpu.target_format);
        let kart_bytes = vfs.read("KartRider/kart/cotton7/model.1s").expect("cotton7");
        let kart_scene = compile_scene(&parse_reobject(&kart_bytes).expect("parse"), Mat4::IDENTITY);
        let mut gpu_scene = gpu.upload_scenes(
            &vfs,
            &[(&kart_scene, None, None, vec!["KartRider/kart/cotton7"])],
        );
        let cam = Camera::behind_kart([0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], 16.0 / 9.0);
        let color_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stress-color"),
            size: wgpu::Extent3d { width: 320, height: 180, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: gpu.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_tex = gpu.create_depth_texture(320, 180);
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let mut quads = Vec::new();
        for f in 0..500u32 {
            let ang = f as f32 * 0.03;
            gpu_scene.set_group_transform(&gpu.queue, 0, Mat4::from_rotation_z(ang));
            gpu_scene.set_group_tint(&gpu.queue, 0, [1.0, 1.0, 0.9 + 0.1 * ang.sin(), 1.0]);
            quads.clear();
            quads.push(UiQuad::rect(10.0, 10.0, 80.0, 20.0, [0.2, 0.4, 0.9, 0.8]));
            gpu.render_to_view_with_overlay(
                &gpu_scene,
                &cam,
                &RenderOptions::default(),
                &color_view,
                &depth_view,
                Some((&overlay, &quads, 320, 180)),
            );
            let _ = gpu.device.poll(wgpu::PollType::Poll);
        }
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    }

    #[test]
    fn early_z_draw_order_separates_sky_and_matches_static_bundle_output() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        let gpu = KrGpu::new_headless();
        let kart_bytes = vfs.read("KartRider/kart/Brutus_Z7/model.1s").expect("kart");
        let kart_obj = parse_reobject(&kart_bytes).expect("parse kart");
        let w = 320u32;
        let h = 180u32;

        for (track_id, theme, track_file) in [
            ("village_R01", "village", "track_cn.1s"),
            ("castle_S01", "castle", "track.1s"),
        ] {
            let track_bytes = vfs
                .read(&format!("KartRider/track/{track_id}/{track_file}"))
                .expect("track");
            let track_scene =
                compile_scene(&parse_reobject(&track_bytes).expect("parse"), Mat4::IDENTITY);
            let sky_scene = ["skydome.1s", "skydome_cn.1s"]
                .iter()
                .find_map(|f| vfs.read(&format!("KartRider/track/{track_id}/{f}")).ok())
                .and_then(|b| parse_reobject(&b).ok())
                .map(|o| compile_scene(&o, Mat4::IDENTITY))
                .expect("skydome");

            let start = track_scene
                .dummies
                .iter()
                .find(|d| d.name.eq_ignore_ascii_case("start"))
                .expect("start dummy");
            let r = start.rot_3x3;
            let kart_rot = [-r[0], -r[1], r[2], -r[3], -r[4], r[5], r[6], r[7], r[8]];
            let kart_scene =
                compile_scene(&kart_obj, local_matrix(kart_rot, start.pos, [1.0, 1.0, 1.0]));
            let cam = Camera::behind_kart(start.pos, kart_rot, w as f32 / h as f32);

            let list = vec![
                (&sky_scene, Some(track_id), Some(theme), vec![]),
                (&track_scene, Some(track_id), Some(theme), vec![]),
                (
                    &kart_scene,
                    Some(track_id),
                    Some(theme),
                    vec!["KartRider/kart/Brutus_Z7"],
                ),
            ];

            let unbundled = gpu.upload_scenes(&vfs, &list);
            assert!(
                !unbundled.sky_draw_order.is_empty(),
                "{track_id}: sky_scene batches should be routed to sky_draw_order (sky scene.name={:?})",
                sky_scene.name
            );
            assert!(
                unbundled
                    .opaque_draw_order
                    .iter()
                    .all(|&i| !unbundled.opaque[i].is_sky_dome),
                "{track_id}: opaque_draw_order must exclude sky dome meshes"
            );

            let bundled = gpu.upload_scenes_with_static_world_and_sky(&vfs, &list, 2, &[0]);
            assert!(bundled.static_opaque_bundle.is_some());
            assert!(
                bundled.groups[0]
                    .opaque
                    .clone()
                    .all(|i| bundled.opaque[i].is_sky_dome),
                "{track_id}: every batch in explicit sky group 0 must be tagged is_sky_dome"
            );
            assert!(
                !bundled.opaque_draw_order.is_empty(),
                "{track_id}: dynamic kart must stay in foreground opaque_draw_order"
            );
            assert!(
                bundled.sky_draw_order.is_empty(),
                "{track_id}: static sky should live inside static_opaque_bundle"
            );

            let rgba_unbundled = gpu.capture_rgba(&unbundled, &cam, &RenderOptions::default(), w, h);
            let rgba_bundled = gpu.capture_rgba(&bundled, &cam, &RenderOptions::default(), w, h);
            assert_eq!(
                rgba_unbundled, rgba_bundled,
                "{track_id}: foreground-kart + sky-last bundled render must match unbundled render"
            );
        }
    }

    #[test]
    fn live_texture_counters_saturating_sub_and_add() {
        let c = LiveTextureCounters {
            bytes: std::sync::atomic::AtomicU64::new(0),
            textures: std::sync::atomic::AtomicU32::new(0),
        };
        let a = TextureVramStats {
            bytes: 1024,
            textures: 3,
        };
        let b = TextureVramStats {
            bytes: 2048,
            textures: 5,
        };
        c.add_assign(&a);
        assert_eq!(c.bytes.load(std::sync::atomic::Ordering::Relaxed), 1024);
        assert_eq!(c.textures.load(std::sync::atomic::Ordering::Relaxed), 3);
        c.sub_assign(&b);
        assert_eq!(c.bytes.load(std::sync::atomic::Ordering::Relaxed), 0);
        assert_eq!(c.textures.load(std::sync::atomic::Ordering::Relaxed), 0);
    }

    #[test]
    fn offscreen_compose_draws_hud_once_and_preserves_sharpness() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .expect("no GPU adapter available");
        let mut gpu =
            KrGpu::from_adapter_with_msaa(&adapter, wgpu::TextureFormat::Rgba8UnormSrgb, false, 1);
        let overlay = OverlayRenderer::new(&gpu.device, &gpu.queue, gpu.target_format);
        let kart_bytes = vfs.read("KartRider/kart/cotton7/model.1s").expect("cotton7");
        let kart_scene =
            compile_scene(&parse_reobject(&kart_bytes).expect("parse"), Mat4::IDENTITY);

        let before = live_scene_texture_stats();
        let gpu_scene = gpu.upload_scenes(
            &vfs,
            &[(&kart_scene, None, None, vec!["KartRider/kart/cotton7"])],
        );
        let during = live_scene_texture_stats();
        assert!(
            during.bytes > before.bytes && during.textures > before.textures,
            "live_scene_texture_stats should grow while GpuScene is alive"
        );

        let w = 320u32;
        let h = 180u32;
        let cam = Camera::behind_kart(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            w as f32 / h as f32,
        );
        // Semi-transparent red HUD quad inside the active 4:3 region; if drawn twice it would
        // double-blend (~0.75 instead of ~0.50), and if blurred near the edge it would smear.
        let quads = vec![UiQuad::rect(10.0, 10.0, 80.0, 80.0, [1.0, 0.0, 0.0, 0.5])];
        let base_opts = RenderOptions {
            clear_color: [0.0, 0.0, 0.0, 1.0],
            boost_blur_strength: 0.0,
            ..RenderOptions::default()
        };

        gpu.offscreen_compose = false;
        let direct =
            gpu.capture_rgba_with_overlay(&gpu_scene, &cam, &base_opts, w, h, Some((&overlay, &quads)));

        gpu.offscreen_compose = true;
        let composed =
            gpu.capture_rgba_with_overlay(&gpu_scene, &cam, &base_opts, w, h, Some((&overlay, &quads)));
        assert_eq!(
            direct, composed,
            "offscreen_compose=true must match direct rendering pixel-for-pixel when blur is off"
        );

        // Sub-threshold blur decay `(0.002, 0.005]` must zero `post_ubuf.strength` so `shader_post`
        // never runs the 6-tap blur over the inline HUD.
        let decay_opts = RenderOptions {
            boost_blur_strength: 0.004,
            ..base_opts.clone()
        };
        let composed_decay = gpu.capture_rgba_with_overlay(
            &gpu_scene,
            &cam,
            &decay_opts,
            w,
            h,
            Some((&overlay, &quads)),
        );
        assert_eq!(
            direct, composed_decay,
            "sub-threshold boost_blur_strength=0.004 must not blur the inline HUD"
        );

        // Active boost blur (`> 0.005`): HUD must be deferred to `post_pass` and drawn once
        // (sharp and single-blended), matching `offscreen_compose = false` pixel-for-pixel.
        let blur_opts = RenderOptions {
            boost_blur_strength: 0.4,
            ..base_opts
        };
        gpu.offscreen_compose = false;
        let direct_blur = gpu.capture_rgba_with_overlay(
            &gpu_scene,
            &cam,
            &blur_opts,
            w,
            h,
            Some((&overlay, &quads)),
        );
        gpu.offscreen_compose = true;
        let composed_blur = gpu.capture_rgba_with_overlay(
            &gpu_scene,
            &cam,
            &blur_opts,
            w,
            h,
            Some((&overlay, &quads)),
        );
        assert_eq!(
            direct_blur, composed_blur,
            "active boost blur with offscreen_compose must match direct blur pixel-for-pixel"
        );
        let (vx, vy, _, _) = fit_classic_4_3_viewport(w, h);
        let sample_px = |buf: &[u8], x: u32, y: u32| -> [u8; 4] {
            let i = ((y * w + x) * 4) as usize;
            [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
        };
        // Double-drawing a 0.5-alpha red quad would yield sRGB ~224; single draw yields ~188.
        let hud_direct = sample_px(&direct, vx + 20, vy + 20);
        let hud_blur = sample_px(&composed_blur, vx + 20, vy + 20);
        assert!(
            hud_direct[0] < 200 && hud_blur[0] < 200 && hud_direct[0] > 170,
            "HUD quad must be blended exactly once (direct={hud_direct:?}, blur={hud_blur:?})"
        );

        // Verify `render_overlay_only_to_view` matches direct rendering and keeps pillarbox bars black.
        let render_menu = |gpu: &KrGpu| -> Vec<u8> {
            let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("menu-test-color"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: gpu.target_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            gpu.render_overlay_only_to_view(&view, &overlay, &quads, w, h);
            let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
            let unpadded = w * 4;
            let padded = ((unpadded + align - 1) / align) * align;
            let rb = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("menu-readback"),
                size: (padded * h) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut enc = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("menu-copy"),
                });
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &rb,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(padded),
                        rows_per_image: Some(h),
                    },
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
            gpu.queue.submit(Some(enc.finish()));
            let slice = rb.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            rx.recv().unwrap().unwrap();
            let mapped = slice.get_mapped_range().expect("mapped");
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for row in 0..h {
                let s = (row * padded) as usize;
                out.extend_from_slice(&mapped[s..s + unpadded as usize]);
            }
            out
        };
        gpu.offscreen_compose = false;
        let menu_direct = render_menu(&gpu);
        gpu.offscreen_compose = true;
        let menu_composed = render_menu(&gpu);
        assert_eq!(
            menu_direct, menu_composed,
            "render_overlay_only_to_view with offscreen_compose must match direct render"
        );
        assert_eq!(
            sample_px(&menu_composed, 4, h / 2),
            [0, 0, 0, 255],
            "pillarbox margins outside 4:3 menu viewport must stay pure black"
        );

        // Verify hardware DMA blit (`copy_texture_to_texture`) when the destination texture
        // supports `COPY_DST` (both 4:3 3D+HUD and 16:9 pillarboxed menu-only), AND verify that
        // `last_post_strength` does not leak stale blur after `blur=0.4 -> DMA 0.0 -> fallback 0.0`.
        let render_to_copy_dst = |gpu: &KrGpu,
                                  rw: u32,
                                  rh: u32,
                                  menu_only: bool,
                                  opts: &RenderOptions,
                                  cam_in: &Camera|
         -> Vec<u8> {
            let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("dma-test-color"),
                size: wgpu::Extent3d {
                    width: rw,
                    height: rh,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: gpu.target_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            if menu_only {
                gpu.render_overlay_only_to_view(&view, &overlay, &quads, rw, rh);
            } else {
                let depth_tex = gpu.create_depth_texture(rw, rh);
                let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());
                gpu.render_to_view_with_overlay(
                    &gpu_scene,
                    cam_in,
                    opts,
                    &view,
                    &depth_view,
                    Some((&overlay, &quads, rw, rh)),
                );
            }
            let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
            let unpadded = rw * 4;
            let padded = ((unpadded + align - 1) / align) * align;
            let rb = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("dma-readback"),
                size: (padded * rh) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut enc = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("dma-copy"),
                });
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &rb,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(padded),
                        rows_per_image: Some(rh),
                    },
                },
                wgpu::Extent3d {
                    width: rw,
                    height: rh,
                    depth_or_array_layers: 1,
                },
            );
            gpu.queue.submit(Some(enc.finish()));
            let slice = rb.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            rx.recv().unwrap().unwrap();
            let mapped = slice.get_mapped_range().expect("mapped");
            let mut out = Vec::with_capacity((rw * rh * 4) as usize);
            for row in 0..rh {
                let s = (row * padded) as usize;
                out.extend_from_slice(&mapped[s..s + unpadded as usize]);
            }
            out
        };
        let w43 = 320u32;
        let h43 = 240u32;
        let cam43 = Camera::behind_kart(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            w43 as f32 / h43 as f32,
        );
        let clear_opts = RenderOptions {
            clear_color: [0.0, 0.0, 0.0, 1.0],
            boost_blur_strength: 0.0,
            ..RenderOptions::default()
        };
        gpu.offscreen_compose = false;
        let direct_43 = render_to_copy_dst(&gpu, w43, h43, false, &clear_opts, &cam43);
        gpu.offscreen_compose = true;
        // 1) Render a blurred frame (sets post_ubuf = 0.4),
        let _ = render_to_copy_dst(&gpu, w43, h43, false, &blur_opts, &cam43);
        // 2) Immediately follow with a non-blur 4:3 DMA frame (skips post_ubuf write),
        let dma_43 = render_to_copy_dst(&gpu, w43, h43, false, &clear_opts, &cam43);
        assert_eq!(
            direct_43, dma_43,
            "4:3 hardware DMA compose blit must match direct rendering pixel-for-pixel"
        );
        // 3) Immediately follow with a pillarboxed non-COPY_DST fallback frame: `last_post_strength`
        //    must still reflect 0.4 so `post_ubuf` gets rewritten to 0.0 cleanly (no stale blur!).
        let after_dma_fallback = gpu.capture_rgba_with_overlay(
            &gpu_scene,
            &cam,
            &clear_opts,
            w,
            h,
            Some((&overlay, &quads)),
        );
        assert_eq!(
            direct, after_dma_fallback,
            "fallback compose blit after blur->DMA must rewrite post_ubuf to 0.0 (no stale blur)"
        );
        // 4) Menu-only DMA blit on 16:9 pillarboxed surface keeps black margins and matches direct.
        let menu_dma = render_to_copy_dst(&gpu, w, h, true, &clear_opts, &cam);
        assert_eq!(
            menu_direct, menu_dma,
            "menu-only DMA compose blit must match direct render and preserve pillarbox bars"
        );
        // 5) `prewarm_pipelines` must run once and preserve an existing offscreen target.
        gpu.ensure_blur_target(w43, h43);
        gpu.prewarm_pipelines(&gpu_scene, &cam43, &clear_opts, &overlay, 0, 0);
        {
            let st = gpu.blur_post.lock().expect("blur_post lock");
            assert!(
                st.offscreen.as_ref().is_some_and(|o| o.0 == w43 && o.1 == h43),
                "prewarm_pipelines must preserve existing full-viewport offscreen target"
            );
        }

        drop(gpu_scene);
        let after = live_scene_texture_stats();
        assert!(
            after.bytes <= during.bytes && after.textures <= during.textures,
            "dropping GpuScene must release its tracked texture VRAM"
        );
    }
}
