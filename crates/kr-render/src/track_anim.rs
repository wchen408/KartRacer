//! Native KartRider `.1s` scene animation compiler and runtime GPU animator.
//!
//! Reverse-engineered directly from `kartrider_unpacked.exe`:
//! - `Tontroller::computeTime` (`0x8840f0..0x8842f0`): `LOOP` (0), `PING_PONG` (1), `CLAMP` (2),
//!   frequency multiplier (`header[4]`), and phase offset (`header[5]`).
//! - `FloatTontroller::setTrack` (`0x5715a0`) & `PRSTontroller::setPos/setRot/setScale`
//!   (`0x70c580`, `0x876ca0`): per-track `[start_ms, end_ms]` keyframe bounds.
//! - `TexProperty::update` (`0x886990`) & `TexProperty::apply` (`0x886dd9..0x887266`):
//!   - 5 UV `FloatTontroller`s (`u_off`, `v_off`, `u_scale`, `v_scale`, `angle`) combined into the
//!     exact 2x3 D3D9 texture coordinate affine matrix (`0x887051..0x8871cf`), driving escalator
//!     jump pads (`점프존발판`), booster pads (`부스터존발판`), waterfalls (`fountionwater_128`,
//!     `wp_water_`), drifting mountain fog (`f_precipice_fog`), and scrolling/flipbook neon signs.
//!   - `last_controller` (`FloatTontroller`): texture opacity (`D3DRS_TEXTUREFACTOR` alpha,
//!     e.g. `hs_tdropwater` waterfall splashes).
//! - `Relement::updateControllers` (`0x88a6b0..0x88a940`, `0x88ad1c..0x88ad90`):
//!   - `PRSTontroller` (`pos`, `rot`, `scale` replacing local node TRS — e.g. rotating green `B`
//!     booster signs, flying birds, floating lanterns, spinning windmills, moving `ToMovableObject`s).
//!   - `VisTontroller` (hierarchical subtree visibility toggle).
//! - `MtlProperty` `ColorTontroller`: animated tint/emissive color.

use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use glam::{Mat3, Mat4, Quat, Vec3};
use kr_rho::{KeyTrack, ReNode, ReObject, TontrollerKey, reobject::ReObjectKind};

use crate::renderer::GpuScene;
use crate::scene::{
    CompiledScene, DummyMarker, MaterialState, SceneBuilder, apply_property, eval_color_track,
    eval_float_track, eval_quat_track, eval_vec3_track, eval_vis_track, local_matrix,
    movable_root_trans, should_render_visual,
};

/// Evaluates native KartRider `Tontroller::computeTime` (`0x8840f0..0x8842f0`).
pub fn eval_tontroller_time(header: [u32; 8], start_ms: f32, end_ms: f32, elapsed_ms: f32) -> f32 {
    let duration = end_ms - start_ms;
    if !duration.is_finite() || duration <= 1e-3 {
        return start_ms;
    }
    let raw_freq = f32::from_bits(header[4]);
    let freq = if raw_freq.is_finite() && raw_freq > 1e-4 && raw_freq < 1000.0 {
        raw_freq
    } else {
        1.0
    };
    let phase = if header[5] < 10_000_000 {
        header[5] as f32
    } else {
        0.0
    };
    let raw = (elapsed_ms.max(0.0) + phase) * freq;
    match header[1] {
        // 0 = LOOP (`0x884224`)
        0 => start_ms + raw.rem_euclid(duration),
        // 1 = PING_PONG (`0x88427d`)
        1 => {
            let cycle = (raw / duration).floor() as i64;
            let rem = raw.rem_euclid(duration);
            if (cycle & 1) == 0 {
                start_ms + rem
            } else {
                end_ms - rem
            }
        }
        // 2 = CLAMP (`0x884240`)
        2 => raw.clamp(start_ms, end_ms),
        _ => start_ms + raw.rem_euclid(duration),
    }
}

/// Computes the exact native D3D9 2x3 affine UV transform matrix from `TexProperty::apply`
/// (`0x887051..0x8871cf`), returning `(uv_u, uv_v)` rows:
/// - `u' = u * uv_u[0] + v * uv_u[1] + uv_u[2]`
/// - `v' = u * uv_v[0] + v * uv_v[1] + uv_v[2]`
pub fn compute_tex_uv_matrix(
    u_off: f32,
    v_off: f32,
    u_scale: f32,
    v_scale: f32,
    angle: f32,
) -> ([f32; 4], [f32; 4]) {
    let uo = if u_off.is_finite() { u_off } else { 0.0 };
    let vo = if v_off.is_finite() { v_off } else { 0.0 };
    let us = if u_scale.is_finite() { u_scale } else { 1.0 };
    let vs = if v_scale.is_finite() { v_scale } else { 1.0 };
    let ang = if angle.is_finite() { angle } else { 0.0 };
    let c = ang.cos();
    let s = ang.sin();
    let m00 = c * us;
    let m01 = -s * us;
    let m10 = -s * vs;
    let m11 = -c * vs;
    let m20 = (-0.5 - uo) * c * us + 0.5 - (-0.5 - vo) * s * vs;
    let m21 = 0.5 - (-0.5 - uo) * s * us - (-0.5 - vo) * c * vs;
    ([m00, m10, m20, 0.0], [m01, m11, m21, 0.0])
}

#[derive(Debug, Clone)]
pub struct FloatChannel {
    pub header: [u32; 8],
    pub start_ms: f32,
    pub end_ms: f32,
    pub track: KeyTrack,
    pub varies: bool,
    pub default_val: f32,
}

impl FloatChannel {
    fn from_reobject(obj: &ReObject, default_val: f32) -> Option<Self> {
        let ReObjectKind::FloatTontroller { base, keys: track } = &obj.kind else {
            return None;
        };
        let (start_ms, end_ms) = key_track_time_range(track).unwrap_or((0.0, 0.0));
        let varies = float_track_varies(track);
        Some(Self {
            header: base.header,
            start_ms,
            end_ms,
            track: track.clone(),
            varies,
            default_val,
        })
    }

    pub fn eval(&self, elapsed_ms: f32) -> f32 {
        if !self.varies {
            return eval_float_track(&self.track, self.start_ms).unwrap_or(self.default_val);
        }
        let t = eval_tontroller_time(self.header, self.start_ms, self.end_ms, elapsed_ms);
        eval_float_track(&self.track, t).unwrap_or(self.default_val)
    }

    fn min_value(&self) -> f32 {
        let mut mn = f32::INFINITY;
        for k in &self.track.keys {
            if let TontrollerKey::Float { val, .. } | TontrollerKey::FloatTcb { val, .. } = *k {
                if val.is_finite() {
                    mn = mn.min(val);
                }
            }
        }
        if mn.is_finite() { mn } else { self.default_val }
    }
}

#[derive(Debug, Clone)]
pub struct TrackUvAnim {
    pub u_off: FloatChannel,
    pub v_off: FloatChannel,
    pub u_scale: FloatChannel,
    pub v_scale: FloatChannel,
    pub angle: FloatChannel,
}

impl TrackUvAnim {
    pub fn any_varies(&self) -> bool {
        self.u_off.varies
            || self.v_off.varies
            || self.u_scale.varies
            || self.v_scale.varies
            || self.angle.varies
    }

    pub fn eval_matrix(&self, elapsed_ms: f32) -> ([f32; 4], [f32; 4]) {
        compute_tex_uv_matrix(
            self.u_off.eval(elapsed_ms),
            self.v_off.eval(elapsed_ms),
            self.u_scale.eval(elapsed_ms),
            self.v_scale.eval(elapsed_ms),
            self.angle.eval(elapsed_ms),
        )
    }
}

#[derive(Debug, Clone)]
pub struct ColorChannel {
    pub header: [u32; 8],
    pub start_ms: f32,
    pub end_ms: f32,
    pub track: KeyTrack,
    pub varies: bool,
}

impl ColorChannel {
    fn from_reobject(obj: &ReObject) -> Option<Self> {
        let ReObjectKind::ColorTontroller {
            base,
            keys: Some(track),
        } = &obj.kind
        else {
            return None;
        };
        let (start_ms, end_ms) = key_track_time_range(track).unwrap_or((0.0, 0.0));
        let varies = color_track_varies(track);
        Some(Self {
            header: base.header,
            start_ms,
            end_ms,
            track: track.clone(),
            varies,
        })
    }

    pub fn eval(&self, elapsed_ms: f32) -> [f32; 4] {
        let t = if self.varies {
            eval_tontroller_time(self.header, self.start_ms, self.end_ms, elapsed_ms)
        } else {
            self.start_ms
        };
        eval_color_track(&self.track, t).unwrap_or([1.0, 1.0, 1.0, 1.0])
    }
}

#[derive(Debug, Clone)]
pub struct SubTrackAnim {
    pub start_ms: f32,
    pub end_ms: f32,
    pub track: KeyTrack,
}

#[derive(Debug, Clone)]
pub struct TrackPrsAnim {
    pub header: [u32; 8],
    pub pos: Option<SubTrackAnim>,
    pub rot: Option<SubTrackAnim>,
    pub scale: Option<SubTrackAnim>,
}

#[derive(Debug, Clone)]
pub struct TrackVisAnim {
    pub header: [u32; 8],
    pub start_ms: f32,
    pub end_ms: f32,
    pub track: KeyTrack,
}

#[derive(Debug, Clone)]
pub struct TrackAnimNode {
    pub name: String,
    pub parent: Option<usize>,
    /// Accumulated static transform from nearest animated ancestor (or root) down to this node's parent.
    pub pre_xf: Mat4,
    pub rest_rot_3x3: [f32; 9],
    pub rest_trans: [f32; 3],
    pub rest_scale: [f32; 3],
    pub prs: Option<TrackPrsAnim>,
    pub vis: Option<TrackVisAnim>,
    /// True for animated `ReBillboard` nodes (e.g. `item/rocket/item02.1s` `Plane01` explosion comic burst)
    /// whose local `XY` plane faces the live camera when evaluated via `apply_with_parent`.
    pub is_billboard: bool,
}

impl TrackAnimNode {
    pub fn eval_local_trs(&self, elapsed_ms: f32) -> Option<([f32; 9], [f32; 3], [f32; 3])> {
        let vis = if let Some(ref v) = self.vis {
            let t = eval_tontroller_time(v.header, v.start_ms, v.end_ms, elapsed_ms);
            eval_vis_track(&v.track, t).unwrap_or(true)
        } else {
            true
        };
        if !vis {
            return None;
        }
        let mut rot_3x3 = self.rest_rot_3x3;
        let mut trans = self.rest_trans;
        let mut scale = self.rest_scale;
        if let Some(ref prs) = self.prs {
            if let Some(ref pos) = prs.pos {
                let t = eval_tontroller_time(prs.header, pos.start_ms, pos.end_ms, elapsed_ms);
                if let Some(p) = eval_vec3_track(&pos.track, t) {
                    trans = p.to_array();
                }
            }
            if let Some(ref rot) = prs.rot {
                let t = eval_tontroller_time(prs.header, rot.start_ms, rot.end_ms, elapsed_ms);
                if let Some(q) = eval_quat_track(&rot.track, t) {
                    rot_3x3 = mat3_to_row_major(Mat3::from_quat(q));
                }
            }
            if let Some(ref scl) = prs.scale {
                let t = eval_tontroller_time(prs.header, scl.start_ms, scl.end_ms, elapsed_ms);
                if let Some(s) = eval_vec3_track(&scl.track, t) {
                    scale = s.to_array();
                }
            }
        }
        Some((rot_3x3, trans, scale))
    }

    pub fn eval_local(&self, elapsed_ms: f32) -> (Mat4, bool) {
        let Some((rot_3x3, trans, scale)) = self.eval_local_trs(elapsed_ms) else {
            return (Mat4::IDENTITY, false);
        };
        (self.pre_xf * local_matrix(rot_3x3, trans, scale), true)
    }
}

#[derive(Debug, Clone)]
pub struct TrackAnimGroup {
    pub name: String,
    /// Relative dynamic group index (`0..dynamic_scenes.len()`); converted to GPU group index via `base_group + local_idx`.
    pub local_idx: usize,
    pub node_idx: Option<usize>,
    pub uv_anim: Option<TrackUvAnim>,
    pub alpha_anim: Option<FloatChannel>,
    pub color_anim: Option<ColorChannel>,
}

/// Evaluates all animated `.1s` nodes, UV transforms, alpha fades, and color tracks onto a `GpuScene`.
#[derive(Debug, Clone, Default)]
pub struct TrackAnimator {
    pub nodes: Vec<TrackAnimNode>,
    pub groups: Vec<TrackAnimGroup>,
    base_group: usize,
    node_worlds_scratch: Vec<(Mat4, bool)>,
}

impl TrackAnimator {
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Binds this animator to the starting group index where its `dynamic_scenes` were uploaded in `GpuScene`.
    pub fn bind_base_group(&mut self, base_group: usize) {
        self.base_group = base_group;
    }

    pub fn base_group(&self) -> usize {
        self.base_group
    }

    pub fn group_range(&self) -> std::ops::Range<usize> {
        self.base_group..self.base_group + self.groups.len()
    }

    /// Sets visibility of all dynamic groups owned by this animator (e.g. hiding track props when
    /// switching scenes, or keeping them visible alongside the static track during awards).
    pub fn set_all_visible(&self, gpu_scene: &mut GpuScene, visible: bool) {
        for g in &self.groups {
            gpu_scene.set_group_visible(self.base_group + g.local_idx, visible);
        }
    }

    /// Evaluates every animated node and material channel at `elapsed_ms` and pushes dirty GPU uniforms.
    pub fn apply(&mut self, queue: &wgpu::Queue, gpu_scene: &mut GpuScene, elapsed_ms: f32) {
        self.apply_with_parent(queue, gpu_scene, Mat4::IDENTITY, None, elapsed_ms);
    }

    /// Evaluates every animated node and material channel under an arbitrary `parent_world` root
    /// transform (used for animated 3D projectiles/effects like `item/rocket/item01.1s` &
    /// `item02.1s`). When `cam_eye_up` is provided, animated `ReBillboard` nodes automatically
    /// orient their local `XY` plane toward the camera eye while preserving PRS translation/scale.
    pub fn apply_with_parent(
        &mut self,
        queue: &wgpu::Queue,
        gpu_scene: &mut GpuScene,
        parent_world: Mat4,
        cam_eye_up: Option<(Vec3, Vec3)>,
        elapsed_ms: f32,
    ) {
        if self.groups.is_empty() {
            return;
        }
        let has_parent = parent_world != Mat4::IDENTITY;
        let n = self.nodes.len();
        self.node_worlds_scratch.clear();
        self.node_worlds_scratch.reserve(n);
        for i in 0..n {
            let node = &self.nodes[i];
            let (parent_m, parent_vis) = match node.parent {
                Some(pi) if pi < self.node_worlds_scratch.len() => self.node_worlds_scratch[pi],
                _ => (parent_world, true),
            };
            if !parent_vis {
                self.node_worlds_scratch.push((Mat4::IDENTITY, false));
                continue;
            }
            let Some((rot_3x3, trans, scale)) = node.eval_local_trs(elapsed_ms) else {
                self.node_worlds_scratch.push((Mat4::IDENTITY, false));
                continue;
            };
            let world_m = if node.is_billboard {
                if let Some((cam_eye, cam_up)) = cam_eye_up {
                    let base_m = parent_m * node.pre_xf;
                    let world_pos = base_m.transform_point3(Vec3::from_array(trans));
                    let sx = base_m.x_axis.truncate().length().max(1e-4) * scale[0];
                    let sy = base_m.y_axis.truncate().length().max(1e-4) * scale[1];
                    let sz = base_m.z_axis.truncate().length().max(1e-4) * scale[2];
                    let to_cam = (cam_eye - world_pos).normalize_or(Vec3::Y);
                    let right = cam_up.cross(to_cam).normalize_or(Vec3::X);
                    let up = to_cam.cross(right).normalize_or(Vec3::Z);
                    Mat4::from_cols(
                        (right * sx).extend(0.0),
                        (up * sy).extend(0.0),
                        (to_cam * sz).extend(0.0),
                        world_pos.extend(1.0),
                    )
                } else {
                    parent_m * node.pre_xf * local_matrix(rot_3x3, trans, scale)
                }
            } else {
                parent_m * node.pre_xf * local_matrix(rot_3x3, trans, scale)
            };
            if world_m.is_finite() {
                self.node_worlds_scratch.push((world_m, true));
            } else {
                self.node_worlds_scratch.push((Mat4::IDENTITY, false));
            }
        }

        for g in &self.groups {
            let grp = self.base_group + g.local_idx;
            let (world_m, vis) = match g.node_idx {
                Some(ni) if ni < self.node_worlds_scratch.len() => self.node_worlds_scratch[ni],
                _ => (parent_world, true),
            };
            gpu_scene.set_group_visible(grp, vis);
            if !vis {
                continue;
            }
            if g.node_idx.is_some() || has_parent {
                gpu_scene.set_group_transform(queue, grp, world_m);
            }
            if let Some(ref uv) = g.uv_anim {
                let (uv_u, uv_v) = uv.eval_matrix(elapsed_ms);
                gpu_scene.set_group_uv_matrix(grp, uv_u, uv_v);
            }
            if g.alpha_anim.is_some() || g.color_anim.is_some() {
                let mut tint = if let Some(ref col) = g.color_anim {
                    col.eval(elapsed_ms)
                } else {
                    [1.0, 1.0, 1.0, 1.0]
                };
                if let Some(ref alpha) = g.alpha_anim {
                    tint[3] = (tint[3] * alpha.eval(elapsed_ms)).clamp(0.0, 1.0);
                }
                gpu_scene.set_group_tint(queue, grp, tint);
            }
        }
    }

    /// Returns the world transform of a named animated/attachment node (e.g. `"firedkart"` in
    /// `item/waterBomb/fired02.1s`) from the most recent `apply` / `apply_with_parent` evaluation.
    pub fn node_world_by_name(&self, name: &str) -> Option<Mat4> {
        self.nodes
            .iter()
            .enumerate()
            .find(|(_, n)| n.name.eq_ignore_ascii_case(name))
            .and_then(|(i, _)| {
                self.node_worlds_scratch
                    .get(i)
                    .and_then(|&(m, vis)| vis.then_some(m))
            })
    }

    /// Pure-math evaluation of a named non-billboard node's world transform under `parent_world`
    /// at `elapsed_ms` (zero allocations; used to mount trapped karts and targets onto `"firedkart"`
    /// in `item/waterBomb/fired02.1s` before camera finalization).
    pub fn eval_node_world_by_name(
        &self,
        name: &str,
        parent_world: Mat4,
        elapsed_ms: f32,
    ) -> Option<Mat4> {
        let idx = self
            .nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case(name))?;
        let mut chain = [0usize; 32];
        let mut len = 0usize;
        let mut cur = Some(idx);
        while let Some(ci) = cur {
            if len >= chain.len() {
                break;
            }
            chain[len] = ci;
            len += 1;
            cur = self.nodes[ci].parent;
        }
        let mut world = parent_world;
        for k in (0..len).rev() {
            let (loc, vis) = self.nodes[chain[k]].eval_local(elapsed_ms);
            if !vis || !loc.is_finite() {
                return None;
            }
            world *= loc;
        }
        world.is_finite().then_some(world)
    }

    /// Evaluates node world transforms/visibility at `elapsed_ms` for headless inspection & tests.
    pub fn eval_node_worlds(&self, elapsed_ms: f32) -> Vec<(Mat4, bool)> {
        let mut out: Vec<(Mat4, bool)> = Vec::with_capacity(self.nodes.len());
        for node in &self.nodes {
            let (parent_m, parent_vis) = match node.parent {
                Some(pi) if pi < out.len() => out[pi],
                _ => (Mat4::IDENTITY, true),
            };
            if !parent_vis {
                out.push((Mat4::IDENTITY, false));
                continue;
            }
            let (loc, loc_vis) = node.eval_local(elapsed_ms);
            if loc_vis && loc.is_finite() {
                out.push((parent_m * loc, true));
            } else {
                out.push((Mat4::IDENTITY, false));
            }
        }
        out
    }
}

/// Output of [`compile_animated_scene`]: static merged world scene + dynamic animated scenes + animator.
#[derive(Debug, Clone)]
pub struct CompiledAnimatedScene {
    pub static_scene: CompiledScene,
    pub dynamic_scenes: Vec<CompiledScene>,
    pub animator: TrackAnimator,
}

/// Compiles a KartRider `.1s` scene (`track.1s` or `skydome.1s`), separating immutable static
/// geometry (which stays eligible for `static_opaque_bundle`) from animated props, rotating signs,
/// scrolling jump/booster pads, waterfalls, drifting mist, fading splashes, and blinking lights.
pub fn compile_animated_scene(root: &ReObject, base_transform: Mat4) -> CompiledAnimatedScene {
    let mut compiler = AnimatedSceneCompiler {
        static_builder: SceneBuilder {
            name: String::new(),
            batches: Vec::new(),
            toon_outlines: Vec::new(),
            dummies: Vec::new(),
            bounds_min: Vec3::splat(f32::INFINITY),
            bounds_max: Vec3::splat(f32::NEG_INFINITY),
            fog: None,
        },
        nodes: Vec::new(),
        dynamic_builders: Vec::new(),
        groups: Vec::new(),
        group_lookup: HashMap::new(),
    };
    let inherited_mat = Rc::new(MaterialState::default());
    let inherited_anim = Rc::new(InheritedAnimMat::default());
    compiler.walk_obj(root, base_transform, base_transform, None, &inherited_mat, &inherited_anim);

    if compiler.static_builder.bounds_min.x.is_infinite() {
        compiler.static_builder.bounds_min = Vec3::ZERO;
        compiler.static_builder.bounds_max = Vec3::ZERO;
    }

    // Filter out any dynamic group that produced zero draw batches & outlines, then prune unused nodes!
    let mut dynamic_scenes: Vec<CompiledScene> = Vec::new();
    let mut live_groups: Vec<TrackAnimGroup> = Vec::new();
    let mut node_used = vec![false; compiler.nodes.len()];

    for (builder, mut group) in compiler.dynamic_builders.into_iter().zip(compiler.groups.into_iter()) {
        if builder.batches.is_empty() && builder.toon_outlines.is_empty() {
            continue;
        }
        let mut sc = CompiledScene {
            name: builder.name,
            batches: builder.batches,
            toon_outlines: builder.toon_outlines,
            dummies: Vec::new(),
            bounds_min: if builder.bounds_min.x.is_finite() {
                builder.bounds_min
            } else {
                Vec3::ZERO
            },
            bounds_max: if builder.bounds_max.x.is_finite() {
                builder.bounds_max
            } else {
                Vec3::ZERO
            },
            fog: None,
        };
        sc.merge_static_batches();
        if sc.batches.is_empty() && sc.toon_outlines.is_empty() {
            continue;
        }
        if let Some(ni) = group.node_idx {
            let mut cur = Some(ni);
            while let Some(idx) = cur {
                if node_used[idx] {
                    break;
                }
                node_used[idx] = true;
                cur = compiler.nodes[idx].parent;
            }
        }
        group.local_idx = dynamic_scenes.len();
        dynamic_scenes.push(sc);
        live_groups.push(group);
    }

    // Keep named attachment bones (such as `"firedkart"` in `item/waterBomb/fired02.1s`) alive
    // alongside their ancestor chain even when they carry no direct geometry of their own.
    for (idx, node) in compiler.nodes.iter().enumerate() {
        if node.name.eq_ignore_ascii_case("firedkart") {
            let mut cur = Some(idx);
            while let Some(ci) = cur {
                if node_used[ci] {
                    break;
                }
                node_used[ci] = true;
                cur = compiler.nodes[ci].parent;
            }
        }
    }

    // Compact `nodes` to only nodes that actually drive live geometry (keeping topological order!).
    let mut old_to_new: Vec<Option<usize>> = vec![None; compiler.nodes.len()];
    let mut live_nodes: Vec<TrackAnimNode> = Vec::new();
    for (old_i, mut node) in compiler.nodes.into_iter().enumerate() {
        if !node_used[old_i] {
            continue;
        }
        node.parent = node.parent.and_then(|p| old_to_new[p]);
        let new_i = live_nodes.len();
        old_to_new[old_i] = Some(new_i);
        live_nodes.push(node);
    }
    for g in &mut live_groups {
        g.node_idx = g.node_idx.and_then(|old_i| old_to_new[old_i]);
    }

    let static_scene = CompiledScene {
        name: compiler.static_builder.name,
        batches: compiler.static_builder.batches,
        toon_outlines: compiler.static_builder.toon_outlines,
        dummies: compiler.static_builder.dummies,
        bounds_min: compiler.static_builder.bounds_min,
        bounds_max: compiler.static_builder.bounds_max,
        fog: compiler.static_builder.fog,
    };

    CompiledAnimatedScene {
        static_scene,
        dynamic_scenes,
        animator: TrackAnimator {
            nodes: live_nodes,
            groups: live_groups,
            base_group: 0,
            node_worlds_scratch: Vec::new(),
        },
    }
}

#[derive(Debug, Clone, Default)]
struct InheritedAnimMat {
    uv_anim: Option<TrackUvAnim>,
    static_uv_mat: Option<([f32; 4], [f32; 4])>,
    alpha_anim: Option<FloatChannel>,
    static_alpha: Option<f32>,
    color_anim: Option<ColorChannel>,
}

impl InheritedAnimMat {
    fn has_dynamic(&self) -> bool {
        self.uv_anim.is_some() || self.alpha_anim.is_some() || self.color_anim.is_some()
    }
}

/// Collision-free structural equality key for deduplicating dynamic material animations
/// (e.g. collapsing 100 identical scrolling jump pads or booster pads into a single GPU group!).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct GroupKey {
    node_idx: Option<usize>,
    mat_sig: Option<MatAnimSig>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct MatAnimSig {
    uv: Option<[FloatChanSig; 5]>,
    alpha: Option<FloatChanSig>,
    color: Option<ColorChanSig>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct FloatChanSig {
    header: [u32; 8],
    start_bits: u32,
    end_bits: u32,
    interp: u32,
    keys: Vec<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ColorChanSig {
    header: [u32; 8],
    start_bits: u32,
    end_bits: u32,
    interp: u32,
    keys: Vec<(u32, u32)>,
}

fn float_chan_sig(ch: &FloatChannel) -> FloatChanSig {
    let mut keys = Vec::with_capacity(ch.track.keys.len());
    for k in &ch.track.keys {
        if let TontrollerKey::Float { time, val, .. } | TontrollerKey::FloatTcb { time, val, .. } = *k {
            keys.push((time.to_bits(), val.to_bits()));
        }
    }
    FloatChanSig {
        header: ch.header,
        start_bits: ch.start_ms.to_bits(),
        end_bits: ch.end_ms.to_bits(),
        interp: ch.track.interp,
        keys,
    }
}

fn color_chan_sig(ch: &ColorChannel) -> ColorChanSig {
    let mut keys = Vec::with_capacity(ch.track.keys.len());
    for k in &ch.track.keys {
        if let TontrollerKey::Color { time, rgba, .. } = *k {
            keys.push((time.to_bits(), rgba));
        }
    }
    ColorChanSig {
        header: ch.header,
        start_bits: ch.start_ms.to_bits(),
        end_bits: ch.end_ms.to_bits(),
        interp: ch.track.interp,
        keys,
    }
}

fn mat_anim_sig(am: &InheritedAnimMat) -> Option<MatAnimSig> {
    if !am.has_dynamic() {
        return None;
    }
    Some(MatAnimSig {
        uv: am.uv_anim.as_ref().map(|u| {
            [
                float_chan_sig(&u.u_off),
                float_chan_sig(&u.v_off),
                float_chan_sig(&u.u_scale),
                float_chan_sig(&u.v_scale),
                float_chan_sig(&u.angle),
            ]
        }),
        alpha: am.alpha_anim.as_ref().map(float_chan_sig),
        color: am.color_anim.as_ref().map(color_chan_sig),
    })
}

struct AnimatedSceneCompiler {
    static_builder: SceneBuilder,
    nodes: Vec<TrackAnimNode>,
    dynamic_builders: Vec<SceneBuilder>,
    groups: Vec<TrackAnimGroup>,
    group_lookup: HashMap<GroupKey, usize>,
}

struct WalkFrame<'a> {
    obj: &'a ReObject,
    local_xf: Mat4,
    world_rest_xf: Mat4,
    active_node: Option<usize>,
    inherited: Rc<MaterialState>,
    inherited_anim: Rc<InheritedAnimMat>,
    billboard: bool,
}

impl AnimatedSceneCompiler {
    /// Iterative depth-first traversal using an explicit heap stack so deeply nested `.1s`
    /// hierarchies (across all 425 tracks) never overflow debug or 1 MB WASM call stacks.
    fn walk_obj(
        &mut self,
        root: &ReObject,
        local_xf: Mat4,
        world_rest_xf: Mat4,
        active_node: Option<usize>,
        inherited: &Rc<MaterialState>,
        inherited_anim: &Rc<InheritedAnimMat>,
    ) {
        let mut stack: Vec<WalkFrame<'_>> = Vec::with_capacity(64);
        stack.push(WalkFrame {
            obj: root,
            local_xf,
            world_rest_xf,
            active_node,
            inherited: Rc::clone(inherited),
            inherited_anim: Rc::clone(inherited_anim),
            billboard: false,
        });

        while let Some(frame) = stack.pop() {
            let WalkFrame {
                obj,
                local_xf,
                world_rest_xf,
                active_node,
                inherited,
                inherited_anim,
                billboard,
            } = frame;

            match &obj.kind {
                ReObjectKind::TrackContainer {
                    name,
                    scene,
                    objects,
                } => {
                    if self.static_builder.name.is_empty() {
                        self.static_builder.name = name.clone();
                    }
                    for o in objects.iter().rev() {
                        stack.push(WalkFrame {
                            obj: o,
                            local_xf,
                            world_rest_xf,
                            active_node,
                            inherited: Rc::clone(&inherited),
                            inherited_anim: Rc::clone(&inherited_anim),
                            billboard: false,
                        });
                    }
                    stack.push(WalkFrame {
                        obj: scene,
                        local_xf,
                        world_rest_xf,
                        active_node,
                        inherited,
                        inherited_anim,
                        billboard: false,
                    });
                }
                ReObjectKind::ToDummy {
                    name,
                    rot_3x3,
                    trans,
                    scale,
                    ..
                } => {
                    let xf = world_rest_xf * local_matrix(*rot_3x3, *trans, *scale);
                    let (_, _, p) = xf.to_scale_rotation_translation();
                    self.static_builder.dummies.push(DummyMarker {
                        name: name.clone(),
                        pos: p.to_array(),
                        rot_3x3: *rot_3x3,
                        scale: *scale,
                    });
                }
                ReObjectKind::ToMovableObject {
                    rot_3x3,
                    trans,
                    scale,
                    node,
                    ..
                } => {
                    let child_already_world = movable_root_trans(node).is_some_and(|nt| {
                        (Vec3::from_array(nt) - Vec3::from_array(*trans)).length_squared() < 1e-2
                    });
                    let step = if child_already_world {
                        Mat4::IDENTITY
                    } else {
                        local_matrix(*rot_3x3, *trans, *scale)
                    };
                    stack.push(WalkFrame {
                        obj: node,
                        local_xf: local_xf * step,
                        world_rest_xf: world_rest_xf * step,
                        active_node,
                        inherited,
                        inherited_anim,
                        billboard: false,
                    });
                }
                ReObjectKind::Relement(node)
                | ReObjectKind::ReBillboard(node)
                | ReObjectKind::ReCharacter(node)
                | ReObjectKind::RePet2(node) => {
                    let is_billboard = matches!(&obj.kind, ReObjectKind::ReBillboard(_));
                    let Some((next_local, next_world, next_node, mat, anim_mat)) = self.enter_node(
                        node,
                        local_xf,
                        world_rest_xf,
                        active_node,
                        &inherited,
                        &inherited_anim,
                        is_billboard,
                    ) else {
                        continue;
                    };
                    if is_billboard && node.children.is_empty() {
                        continue;
                    }
                    for c in node.children.iter().rev() {
                        stack.push(WalkFrame {
                            obj: c,
                            local_xf: next_local,
                            world_rest_xf: next_world,
                            active_node: next_node,
                            inherited: Rc::clone(&mat),
                            inherited_anim: Rc::clone(&anim_mat),
                            billboard: is_billboard,
                        });
                    }
                }
                ReObjectKind::ReKart { node, .. } => {
                    let Some((next_local, next_world, next_node, mat, anim_mat)) = self.enter_node(
                        node,
                        local_xf,
                        world_rest_xf,
                        active_node,
                        &inherited,
                        &inherited_anim,
                        false,
                    ) else {
                        continue;
                    };
                    for c in node.children.iter().rev() {
                        stack.push(WalkFrame {
                            obj: c,
                            local_xf: next_local,
                            world_rest_xf: next_world,
                            active_node: next_node,
                            inherited: Rc::clone(&mat),
                            inherited_anim: Rc::clone(&anim_mat),
                            billboard: false,
                        });
                    }
                }
                ReObjectKind::ReTriList { node, mesh } | ReObjectKind::ReTriStrip { node, mesh } => {
                    let Some((next_local, next_world, next_node, mat, anim_mat)) = self.enter_node(
                        node,
                        local_xf,
                        world_rest_xf,
                        active_node,
                        &inherited,
                        &inherited_anim,
                        false,
                    ) else {
                        continue;
                    };
                    if should_render_visual(node) {
                        self.emit_mesh(
                            node,
                            mesh,
                            next_local,
                            next_world,
                            next_node,
                            (*mat).clone(),
                            &anim_mat,
                            billboard,
                        );
                    }
                    for c in node.children.iter().rev() {
                        stack.push(WalkFrame {
                            obj: c,
                            local_xf: next_local,
                            world_rest_xf: next_world,
                            active_node: next_node,
                            inherited: Rc::clone(&mat),
                            inherited_anim: Rc::clone(&anim_mat),
                            billboard,
                        });
                    }
                }
                ReObjectKind::ReToonRigid { node, data } => {
                    let Some((next_local, next_world, next_node, mat, anim_mat)) = self.enter_node(
                        node,
                        local_xf,
                        world_rest_xf,
                        active_node,
                        &inherited,
                        &inherited_anim,
                        false,
                    ) else {
                        continue;
                    };
                    if should_render_visual(node) {
                        self.emit_toon_rigid(
                            node,
                            data,
                            next_local,
                            next_world,
                            next_node,
                            (*mat).clone(),
                            &anim_mat,
                        );
                    }
                    for c in node.children.iter().rev() {
                        stack.push(WalkFrame {
                            obj: c,
                            local_xf: next_local,
                            world_rest_xf: next_world,
                            active_node: next_node,
                            inherited: Rc::clone(&mat),
                            inherited_anim: Rc::clone(&anim_mat),
                            billboard: false,
                        });
                    }
                }
                ReObjectKind::ReToonSkinned { node, data, .. } => {
                    let Some((next_local, next_world, next_node, mat, anim_mat)) = self.enter_node(
                        node,
                        local_xf,
                        world_rest_xf,
                        active_node,
                        &inherited,
                        &inherited_anim,
                        false,
                    ) else {
                        continue;
                    };
                    if should_render_visual(node) {
                        self.emit_toon_skinned(
                            node,
                            data,
                            next_local,
                            next_world,
                            next_node,
                            (*mat).clone(),
                            &anim_mat,
                        );
                    }
                    for c in node.children.iter().rev() {
                        stack.push(WalkFrame {
                            obj: c,
                            local_xf: next_local,
                            world_rest_xf: next_world,
                            active_node: next_node,
                            inherited: Rc::clone(&mat),
                            inherited_anim: Rc::clone(&anim_mat),
                            billboard: false,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    /// Returns `None` if this node is permanently hidden by a constant-false `VisTontroller`.
    #[allow(clippy::too_many_arguments)]
    fn enter_node(
        &mut self,
        node: &ReNode,
        local_xf: Mat4,
        world_rest_xf: Mat4,
        active_node: Option<usize>,
        inherited: &Rc<MaterialState>,
        inherited_anim: &Rc<InheritedAnimMat>,
        is_billboard: bool,
    ) -> Option<(Mat4, Mat4, Option<usize>, Rc<MaterialState>, Rc<InheritedAnimMat>)> {
        let is_attach_bone = node.name.eq_ignore_ascii_case("firedkart");
        let has_any_prop = node.properties.iter().any(Option::is_some);
        if !has_any_prop && !is_billboard && !is_attach_bone {
            let rest_local = local_matrix(node.rot_3x3, node.trans, node.scale);
            return Some((
                local_xf * rest_local,
                world_rest_xf * rest_local,
                active_node,
                Rc::clone(inherited),
                Rc::clone(inherited_anim),
            ));
        }

        let mut mat = (**inherited).clone();
        let mut anim_mat = (**inherited_anim).clone();
        let mut prs_anim: Option<TrackPrsAnim> = None;
        let mut vis_anim: Option<TrackVisAnim> = None;
        let mut rest_rot = node.rot_3x3;
        let mut rest_trans = node.trans;
        let mut rest_scale = node.scale;

        for prop in node.properties.iter().flatten() {
            apply_property(&mut mat, prop);
            match &prop.kind {
                ReObjectKind::VisTontroller {
                    base,
                    keys: Some(track),
                } => {
                    if vis_track_varies(track) {
                        let (start_ms, end_ms) = key_track_time_range(track).unwrap_or((0.0, 0.0));
                        vis_anim = Some(TrackVisAnim {
                            header: base.header,
                            start_ms,
                            end_ms,
                            track: track.clone(),
                        });
                    } else if eval_vis_track(track, 0.0) == Some(false) {
                        // Permanently hidden by `VisTontroller` (`0x88ad6b`).
                        return None;
                    }
                }
                ReObjectKind::PRSTontroller {
                    base,
                    pos,
                    rot,
                    scale,
                    params,
                } => {
                    let mut p_dyn = None;
                    let mut r_dyn = None;
                    let mut s_dyn = None;

                    if let Some(tr) = pos {
                        if vec3_track_varies(tr) {
                            let (s0, e0) = prs_subtrack_range(tr, params[0], params[1]);
                            p_dyn = Some(SubTrackAnim {
                                start_ms: s0,
                                end_ms: e0,
                                track: tr.clone(),
                            });
                        } else if let Some(v) = eval_vec3_track(tr, 0.0) {
                            rest_trans = v.to_array();
                        }
                    }
                    if let Some(tr) = rot {
                        if quat_track_varies(tr) {
                            let (s0, e0) = prs_subtrack_range(tr, params[2], params[3]);
                            r_dyn = Some(SubTrackAnim {
                                start_ms: s0,
                                end_ms: e0,
                                track: tr.clone(),
                            });
                        } else if let Some(q) = eval_quat_track(tr, 0.0) {
                            rest_rot = mat3_to_row_major(Mat3::from_quat(q));
                        }
                    }
                    if let Some(tr) = scale {
                        if vec3_track_varies(tr) {
                            let (s0, e0) = prs_subtrack_range(tr, params[4], params[5]);
                            s_dyn = Some(SubTrackAnim {
                                start_ms: s0,
                                end_ms: e0,
                                track: tr.clone(),
                            });
                        } else if let Some(v) = eval_vec3_track(tr, 0.0) {
                            rest_scale = v.to_array();
                        }
                    }
                    if p_dyn.is_some() || r_dyn.is_some() || s_dyn.is_some() {
                        prs_anim = Some(TrackPrsAnim {
                            header: base.header,
                            pos: p_dyn,
                            rot: r_dyn,
                            scale: s_dyn,
                        });
                    }
                }
                ReObjectKind::TexProperty(tp) => {
                    // Own `TexProperty` overrides inherited texture animations (`0x887830`, `0x886990`).
                    anim_mat.uv_anim = None;
                    anim_mat.static_uv_mat = None;
                    anim_mat.alpha_anim = None;
                    anim_mat.static_alpha = None;

                    if tp.tontrollers.len() >= 5 {
                        let c0 = tp.tontrollers[0].as_ref().and_then(|o| FloatChannel::from_reobject(o, 0.0));
                        let c1 = tp.tontrollers[1].as_ref().and_then(|o| FloatChannel::from_reobject(o, 0.0));
                        let c2 = tp.tontrollers[2].as_ref().and_then(|o| FloatChannel::from_reobject(o, 1.0));
                        let c3 = tp.tontrollers[3].as_ref().and_then(|o| FloatChannel::from_reobject(o, 1.0));
                        let c4 = tp.tontrollers[4].as_ref().and_then(|o| FloatChannel::from_reobject(o, 0.0));
                        if let (Some(u_off), Some(v_off), Some(u_scale), Some(v_scale), Some(angle)) =
                            (c0, c1, c2, c3, c4)
                        {
                            let uv = TrackUvAnim {
                                u_off,
                                v_off,
                                u_scale,
                                v_scale,
                                angle,
                            };
                            if uv.any_varies() {
                                anim_mat.uv_anim = Some(uv);
                            } else {
                                anim_mat.static_uv_mat = Some(uv.eval_matrix(0.0));
                            }
                        }
                    }
                    if let Some(ref lc) = tp.last_controller {
                        if let Some(ch) = FloatChannel::from_reobject(lc, 1.0) {
                            if ch.varies {
                                anim_mat.alpha_anim = Some(ch);
                            } else {
                                let a = ch.eval(0.0).clamp(0.0, 1.0);
                                if a < 0.999 {
                                    anim_mat.static_alpha = Some(a);
                                }
                            }
                        }
                    }
                }
                ReObjectKind::MtlProperty(mp) => {
                    anim_mat.color_anim = None;
                    // Check diffuse (1), emissive (3), then ambient (0) `ColorTontroller`s.
                    for &slot in &[1usize, 3, 0] {
                        if let Some(Some(obj)) = mp.controllers.get(slot) {
                            if let Some(ch) = ColorChannel::from_reobject(obj) {
                                if ch.varies {
                                    anim_mat.color_anim = Some(ch);
                                    break;
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if mat.fog.is_some() && self.static_builder.fog.is_none() {
            self.static_builder.fog = mat.fog.clone();
        }

        let rest_local = local_matrix(rest_rot, rest_trans, rest_scale);
        let next_world = world_rest_xf * rest_local;
        let mat_rc = Rc::new(mat);
        let anim_rc = Rc::new(anim_mat);

        if prs_anim.is_some() || vis_anim.is_some() || is_billboard || is_attach_bone {
            let new_idx = self.nodes.len();
            self.nodes.push(TrackAnimNode {
                name: node.name.clone(),
                parent: active_node,
                pre_xf: local_xf,
                rest_rot_3x3: rest_rot,
                rest_trans,
                rest_scale,
                prs: prs_anim,
                vis: vis_anim,
                is_billboard,
            });
            Some((Mat4::IDENTITY, next_world, Some(new_idx), mat_rc, anim_rc))
        } else {
            Some((local_xf * rest_local, next_world, active_node, mat_rc, anim_rc))
        }
    }

    fn get_or_create_dynamic_builder(
        &mut self,
        node_idx: Option<usize>,
        anim_mat: &InheritedAnimMat,
        hint_name: &str,
    ) -> usize {
        let key = GroupKey {
            node_idx,
            mat_sig: mat_anim_sig(anim_mat),
        };
        if let Some(&idx) = self.group_lookup.get(&key) {
            return idx;
        }
        let idx = self.dynamic_builders.len();
        self.group_lookup.insert(key, idx);
        let name = if let Some(ni) = node_idx {
            format!("anim_{}_{}", self.nodes[ni].name, hint_name)
        } else {
            format!("anim_uv_{hint_name}")
        };
        self.dynamic_builders.push(SceneBuilder {
            name: name.clone(),
            batches: Vec::new(),
            toon_outlines: Vec::new(),
            dummies: Vec::new(),
            bounds_min: Vec3::splat(f32::INFINITY),
            bounds_max: Vec3::splat(f32::NEG_INFINITY),
            fog: None,
        });
        self.groups.push(TrackAnimGroup {
            name,
            local_idx: idx,
            node_idx,
            uv_anim: anim_mat.uv_anim.clone(),
            alpha_anim: anim_mat.alpha_anim.clone(),
            color_anim: anim_mat.color_anim.clone(),
        });
        idx
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_mesh(
        &mut self,
        node: &ReNode,
        mesh: &kr_rho::MeshData,
        local_xf: Mat4,
        world_rest_xf: Mat4,
        active_node: Option<usize>,
        mut mat: MaterialState,
        anim_mat: &InheritedAnimMat,
        billboard_mode: bool,
    ) {
        if let Some(ref alpha) = anim_mat.alpha_anim {
            if !mat.alpha_blend && !mat.alpha_test && alpha.min_value() < 0.99 {
                mat.alpha_blend = true;
                mat.src_blend = 5;
                mat.dst_blend = 6;
                mat.z_write = false;
            }
        }
        let is_dynamic = active_node.is_some() || anim_mat.has_dynamic();
        if !is_dynamic {
            let before = self.static_builder.batches.len();
            self.static_builder
                .push_mesh(node, mesh, world_rest_xf, mat, billboard_mode);
            if self.static_builder.batches.len() > before {
                apply_static_uv_and_alpha(
                    &mut self.static_builder.batches[before],
                    anim_mat.static_uv_mat,
                    anim_mat.static_alpha,
                );
            }
            return;
        }
        let hint = mat.texture_name.as_deref().unwrap_or(&node.name);
        let grp_i = self.get_or_create_dynamic_builder(active_node, anim_mat, hint);
        let emit_xf = if active_node.is_some() {
            local_xf
        } else {
            world_rest_xf
        };
        let before = self.dynamic_builders[grp_i].batches.len();
        self.dynamic_builders[grp_i].push_mesh(node, mesh, emit_xf, mat, billboard_mode);
        if self.dynamic_builders[grp_i].batches.len() > before {
            let batch = &mut self.dynamic_builders[grp_i].batches[before];
            apply_static_uv_and_alpha(
                batch,
                if anim_mat.uv_anim.is_none() {
                    anim_mat.static_uv_mat
                } else {
                    None
                },
                if anim_mat.alpha_anim.is_none() {
                    anim_mat.static_alpha
                } else {
                    None
                },
            );
            // Expand overall world scene bounds using rest-pose transform.
            let to_world = if active_node.is_some() {
                world_rest_xf * emit_xf.inverse()
            } else {
                Mat4::IDENTITY
            };
            for v in &batch.vertices {
                let wp = to_world.transform_point3(Vec3::from_array(v.pos));
                if wp.is_finite() {
                    self.static_builder.bounds_min = self.static_builder.bounds_min.min(wp);
                    self.static_builder.bounds_max = self.static_builder.bounds_max.max(wp);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_toon_rigid(
        &mut self,
        node: &ReNode,
        data: &kr_rho::ToonRigidData,
        local_xf: Mat4,
        world_rest_xf: Mat4,
        active_node: Option<usize>,
        mat: MaterialState,
        anim_mat: &InheritedAnimMat,
    ) {
        let is_dynamic = active_node.is_some() || anim_mat.has_dynamic();
        if !is_dynamic {
            let before = self.static_builder.batches.len();
            self.static_builder
                .push_toon_rigid(node, data, world_rest_xf, mat);
            if self.static_builder.batches.len() > before {
                apply_static_uv_and_alpha(
                    &mut self.static_builder.batches[before],
                    anim_mat.static_uv_mat,
                    anim_mat.static_alpha,
                );
            }
            return;
        }
        let hint = mat.texture_name.as_deref().unwrap_or(&node.name);
        let grp_i = self.get_or_create_dynamic_builder(active_node, anim_mat, hint);
        let emit_xf = if active_node.is_some() {
            local_xf
        } else {
            world_rest_xf
        };
        let before = self.dynamic_builders[grp_i].batches.len();
        self.dynamic_builders[grp_i].push_toon_rigid(node, data, emit_xf, mat);
        if self.dynamic_builders[grp_i].batches.len() > before {
            apply_static_uv_and_alpha(
                &mut self.dynamic_builders[grp_i].batches[before],
                if anim_mat.uv_anim.is_none() {
                    anim_mat.static_uv_mat
                } else {
                    None
                },
                if anim_mat.alpha_anim.is_none() {
                    anim_mat.static_alpha
                } else {
                    None
                },
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_toon_skinned(
        &mut self,
        node: &ReNode,
        data: &kr_rho::ToonSkinnedData,
        local_xf: Mat4,
        world_rest_xf: Mat4,
        active_node: Option<usize>,
        mat: MaterialState,
        anim_mat: &InheritedAnimMat,
    ) {
        let is_dynamic = active_node.is_some() || anim_mat.has_dynamic();
        if !is_dynamic {
            self.static_builder
                .push_toon_skinned(node, data, world_rest_xf, mat, None);
            return;
        }
        let hint = mat.texture_name.as_deref().unwrap_or(&node.name);
        let grp_i = self.get_or_create_dynamic_builder(active_node, anim_mat, hint);
        let emit_xf = if active_node.is_some() {
            local_xf
        } else {
            world_rest_xf
        };
        self.dynamic_builders[grp_i].push_toon_skinned(node, data, emit_xf, mat, None);
    }
}

fn apply_static_uv_and_alpha(
    batch: &mut crate::scene::DrawBatch,
    static_uv_mat: Option<([f32; 4], [f32; 4])>,
    static_alpha: Option<f32>,
) {
    if let Some((uv_u, uv_v)) = static_uv_mat {
        for v in &mut batch.vertices {
            let u = v.uv[0];
            let vv = v.uv[1];
            v.uv[0] = u * uv_u[0] + vv * uv_u[1] + uv_u[2];
            v.uv[1] = u * uv_v[0] + vv * uv_v[1] + uv_v[2];
        }
    }
    if let Some(a) = static_alpha {
        for v in &mut batch.vertices {
            v.color[3] *= a;
        }
    }
}

fn mat3_to_row_major(m: Mat3) -> [f32; 9] {
    [
        m.x_axis.x, m.y_axis.x, m.z_axis.x,
        m.x_axis.y, m.y_axis.y, m.z_axis.y,
        m.x_axis.z, m.y_axis.z, m.z_axis.z,
    ]
}

fn key_time(k: &TontrollerKey) -> Option<f32> {
    match *k {
        TontrollerKey::Float { time, .. }
        | TontrollerKey::FloatTcb { time, .. }
        | TontrollerKey::Vec3 { time, .. }
        | TontrollerKey::Vec3Tcb { time, .. }
        | TontrollerKey::Quat { time, .. }
        | TontrollerKey::QuatTcb { time, .. }
        | TontrollerKey::Color { time, .. }
        | TontrollerKey::Vis { time, .. } => Some(time),
        _ => None,
    }
}

/// Computes `[start_ms, end_ms]` matching `FloatTontroller::setTrack` (`0x5715a0`) & `PRSTontroller::setPos` (`0x70c580`).
fn key_track_time_range(track: &KeyTrack) -> Option<(f32, f32)> {
    if track.keys.is_empty() {
        return None;
    }
    match &track.keys[0] {
        TontrollerKey::Vec3Track { x, y, z } | TontrollerKey::EulerTrack { x, y, z } => {
            let mut tmin = f32::INFINITY;
            let mut tmax = f32::NEG_INFINITY;
            for sub in [x.as_ref(), y.as_ref(), z.as_ref()] {
                if let Some((a, b)) = key_track_time_range(sub) {
                    if b > a {
                        tmin = tmin.min(a);
                        tmax = tmax.max(b);
                    }
                }
            }
            if tmin.is_finite() && tmax > tmin {
                Some((tmin, tmax))
            } else {
                None
            }
        }
        _ => {
            if track.keys.len() <= 1 {
                return None;
            }
            let first = key_time(track.keys.first()?)?;
            let last = key_time(track.keys.last()?)?;
            if last > first {
                Some((first, last))
            } else {
                None
            }
        }
    }
}

/// Resolves per-subtrack `[start_ms, end_ms]` for `PRSTontroller` (`params` holds u32 bit-patterns).
fn prs_subtrack_range(track: &KeyTrack, param_start: f32, param_end: f32) -> (f32, f32) {
    let ps = param_start.to_bits();
    let pe = param_end.to_bits();
    let key_span = key_track_time_range(track);
    let is_compound = matches!(
        track.keys.first(),
        Some(TontrollerKey::Vec3Track { .. } | TontrollerKey::EulerTrack { .. })
    );
    if is_compound && pe > ps && pe < 10_000_000 {
        // For EulerTrack / Vec3Track, `0x876ca0` preserves serialized `params` `[start, end]`.
        let (ks, ke) = key_span.unwrap_or((ps as f32, pe as f32));
        return ((ps as f32).min(ks), (pe as f32).max(ke));
    }
    if let Some((ks, ke)) = key_span {
        return (ks, ke);
    }
    if pe > ps && pe < 10_000_000 {
        (ps as f32, pe as f32)
    } else {
        (0.0, 0.0)
    }
}

fn float_track_varies(track: &KeyTrack) -> bool {
    if track.keys.len() <= 1 {
        return false;
    }
    let mut first: Option<f32> = None;
    for k in &track.keys {
        if let TontrollerKey::Float { val, .. } | TontrollerKey::FloatTcb { val, .. } = *k {
            if !val.is_finite() {
                continue;
            }
            match first {
                None => first = Some(val),
                Some(v0) if (val - v0).abs() > 1e-5 => return true,
                _ => {}
            }
        }
    }
    false
}

fn vec3_track_varies(track: &KeyTrack) -> bool {
    if track.keys.is_empty() {
        return false;
    }
    if let TontrollerKey::Vec3Track { x, y, z } = &track.keys[0] {
        return float_track_varies(x) || float_track_varies(y) || float_track_varies(z);
    }
    if track.keys.len() <= 1 {
        return false;
    }
    let mut first: Option<Vec3> = None;
    for k in &track.keys {
        if let TontrollerKey::Vec3 { val, .. } | TontrollerKey::Vec3Tcb { val, .. } = *k {
            let v = Vec3::from_array(val);
            if !v.is_finite() {
                continue;
            }
            match first {
                None => first = Some(v),
                Some(v0) if (v - v0).length_squared() > 1e-8 => return true,
                _ => {}
            }
        }
    }
    false
}

fn quat_track_varies(track: &KeyTrack) -> bool {
    if track.keys.is_empty() {
        return false;
    }
    if let TontrollerKey::EulerTrack { x, y, z } = &track.keys[0] {
        return float_track_varies(x) || float_track_varies(y) || float_track_varies(z);
    }
    if track.keys.len() <= 1 {
        return false;
    }
    let mut first: Option<Quat> = None;
    for k in &track.keys {
        if let TontrollerKey::Quat { val, .. } | TontrollerKey::QuatTcb { val, .. } = *k {
            let q = Quat::from_xyzw(val[1], val[2], val[3], val[0]);
            if !q.is_finite() || q.length_squared() <= 1e-6 {
                continue;
            }
            let q = q.normalize();
            match first {
                None => first = Some(q),
                Some(q0) if q0.dot(q).abs() < 0.999_999 => return true,
                _ => {}
            }
        }
    }
    false
}

fn vis_track_varies(track: &KeyTrack) -> bool {
    if track.keys.len() <= 1 {
        return false;
    }
    let mut first: Option<bool> = None;
    for k in &track.keys {
        if let TontrollerKey::Vis { visible, .. } = *k {
            let b = visible != 0;
            match first {
                None => first = Some(b),
                Some(b0) if b != b0 => return true,
                _ => {}
            }
        }
    }
    false
}

fn color_track_varies(track: &KeyTrack) -> bool {
    if track.keys.len() <= 1 {
        return false;
    }
    let mut first: Option<u32> = None;
    for k in &track.keys {
        if let TontrollerKey::Color { rgba, .. } = *k {
            match first {
                None => first = Some(rgba),
                Some(c0) if rgba != c0 => return true,
                _ => {}
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use kr_rho::{Vfs, parse_reobject};

    #[test]
    fn uv_matrix_matches_native_d3d9_0x887051() {
        // Identity (0,0,1,1,0) flips V: u' = u, v' = 1 - v (Max bottom-up -> D3D9 top-down).
        let (uu, uv) = compute_tex_uv_matrix(0.0, 0.0, 1.0, 1.0, 0.0);
        assert!((uu[0] - 1.0).abs() < 1e-6 && uu[1].abs() < 1e-6 && uu[2].abs() < 1e-6);
        assert!(uv[0].abs() < 1e-6 && (uv[1] + 1.0).abs() < 1e-6 && (uv[2] - 1.0).abs() < 1e-6);

        // China_R05 waterfall (`v_off: 0 -> -1`): at t=0.25 (`v_off = -0.25`), v' = (1 - v) - 0.25.
        // Top vertex (v=0.25) -> v'=0.50; bottom vertex (v=0.0) -> v'=0.75 (features move downward!).
        let (_, uv2) = compute_tex_uv_matrix(0.0, -0.25, 1.0, 1.0, 0.0);
        let top_v0 = 0.25 * uv[1] + uv[2]; // 0.75
        let bot_v1 = 0.0 * uv2[1] + uv2[2]; // 0.75 (the feature at top at t=0 arrives at bottom!)
        assert!((top_v0 - 0.75).abs() < 1e-6);
        assert!((bot_v1 - 0.75).abs() < 1e-6);
    }

    #[test]
    fn audits_china_r05_northeu_r01_and_village_r01_animations() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.is_dir() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");

        // 1) 黄山赛道 (`china_R05`): waterfalls, splash drops, drifting mountain fog, flying birds!
        let china = parse_reobject(&vfs.read("KartRider/track/china_R05/track.1s").unwrap()).unwrap();
        let compiled_cn = compile_animated_scene(&china, Mat4::IDENTITY);
        eprintln!(
            "china_R05: static_batches={} dynamic_groups={} anim_nodes={}",
            compiled_cn.static_scene.batches.len(),
            compiled_cn.dynamic_scenes.len(),
            compiled_cn.animator.nodes.len(),
        );
        for g in &compiled_cn.animator.groups {
            if g.name.contains("water") || g.name.contains("fog") || g.name.contains("새") {
                eprintln!(
                    "  cn group '{}' node={:?} uv={} alpha={} color={}",
                    g.name,
                    g.node_idx.map(|i| &compiled_cn.animator.nodes[i].name),
                    g.uv_anim.is_some(),
                    g.alpha_anim.is_some(),
                    g.color_anim.is_some()
                );
            }
        }
        let waterfall_grp = compiled_cn
            .animator
            .groups
            .iter()
            .find(|g| g.name.to_ascii_lowercase().contains("fountionwater"))
            .expect("china_R05 must animate fountionwater_128 waterfalls");
        let uv_wf = waterfall_grp.uv_anim.as_ref().unwrap();
        let (_, wf_v0) = uv_wf.eval_matrix(0.0);
        let (_, wf_v1) = uv_wf.eval_matrix(500.0);
        assert!(
            (wf_v1[2] - wf_v0[2]).abs() > 0.25,
            "waterfall v_off must scroll over time: t0={wf_v0:?} t500={wf_v1:?}"
        );
        assert!(
            compiled_cn
                .animator
                .groups
                .iter()
                .any(|g| g.name.to_ascii_lowercase().contains("wp_water")),
            "china_R05 must animate wp_water_ river/waterfall"
        );
        assert!(
            compiled_cn
                .animator
                .groups
                .iter()
                .any(|g| g.name.to_ascii_lowercase().contains("hs_tdropwater") && g.alpha_anim.is_some()),
            "china_R05 must animate hs_tdropwater splash alpha"
        );
        assert!(
            compiled_cn
                .animator
                .groups
                .iter()
                .any(|g| g.name.to_ascii_lowercase().contains("f_precipice_fog")),
            "china_R05 must animate f_precipice_fog drifting mountain mist"
        );
        assert!(
            compiled_cn.animator.nodes.len() >= 10,
            "china_R05 must preserve PRS-animated birds/splashes/lanterns"
        );

        // 2) 太空蜿蜒跑道 (`northeu_R01`): jump pad escalator + booster pad + rotating green B!
        let northeu = parse_reobject(&vfs.read("KartRider/track/northeu_R01/track.1s").unwrap()).unwrap();
        let compiled_nr = compile_animated_scene(&northeu, Mat4::IDENTITY);
        eprintln!(
            "northeu_R01: static_batches={} dynamic_groups={} anim_nodes={}",
            compiled_nr.static_scene.batches.len(),
            compiled_nr.dynamic_scenes.len(),
            compiled_nr.animator.nodes.len(),
        );
        assert!(
            compiled_nr
                .animator
                .groups
                .iter()
                .any(|g| g.name.contains("점프존발판") && g.uv_anim.is_some()),
            "northeu_R01 must animate jump pad escalator (점프존발판)"
        );
        assert!(
            compiled_nr
                .animator
                .groups
                .iter()
                .any(|g| g.name.contains("부스터존발판") && g.uv_anim.is_some()),
            "northeu_R01 must animate booster pad belt (부스터존발판)"
        );
        let green_b_idx = compiled_nr
            .animator
            .nodes
            .iter()
            .position(|n| n.name == "Object252")
            .expect("northeu_R01 must have rotating green B node Object252");
        let w0 = compiled_nr.animator.eval_node_worlds(0.0)[green_b_idx].0;
        let w1 = compiled_nr.animator.eval_node_worlds(333.0)[green_b_idx].0;
        let x0 = w0.x_axis.truncate().normalize();
        let x1 = w1.x_axis.truncate().normalize();
        let cos_angle = x0.dot(x1).clamp(-1.0, 1.0);
        eprintln!("northeu_R01 Object252 (green B) rot over 333ms: {:.1} deg", cos_angle.acos().to_degrees());
        assert!(
            cos_angle.acos().to_degrees() > 70.0,
            "green B sign Object252 must rotate ~90 deg in 333ms (full 360 deg in 1333ms), got {:.1} deg",
            cos_angle.acos().to_degrees()
        );

        // 3) 城镇高速公路 (`village_R01`): sign_ani + fountain water!
        let village = parse_reobject(&vfs.read("KartRider/track/village_R01/track.1s").unwrap()).unwrap();
        let compiled_vl = compile_animated_scene(&village, Mat4::IDENTITY);
        eprintln!(
            "village_R01: static_batches={} dynamic_groups={} anim_nodes={}",
            compiled_vl.static_scene.batches.len(),
            compiled_vl.dynamic_scenes.len(),
            compiled_vl.animator.nodes.len(),
        );
        assert!(!compiled_vl.animator.is_empty(), "village_R01 must have animated groups");

        // 4) Audit a broad cross-theme suite of 15 iconic tracks + skydomes: zero NaNs/Infs & fast O(1) stack!
        let sample_tracks = [
            "china_R05",
            "china_R01",
            "china_R02",
            "northeu_R01",
            "village_R01",
            "desert_R01",
            "forest_R01",
            "ice_R01",
            "mine_R01",
            "castle_S01",
            "factory_R01",
            "pirate_R01",
            "fairy_R01",
            "beach_R01",
            "moonhill_R01",
        ];
        let mut animated_tracks = 0usize;
        for f in sample_tracks {
            let Ok(bytes) = vfs
                .read(&format!("KartRider/track/{f}/track.1s"))
                .or_else(|_| vfs.read(&format!("KartRider/track/{f}/track_cn.1s")))
            else {
                continue;
            };
            let root = parse_reobject(&bytes).expect("parse track");
            let compiled = compile_animated_scene(&root, Mat4::IDENTITY);
            if !compiled.animator.is_empty() {
                animated_tracks += 1;
                for &t in &[0.0f32, 500.0, 3333.0] {
                    for (m, _) in compiled.animator.eval_node_worlds(t) {
                        assert!(m.is_finite(), "non-finite node matrix on {f} at {t}ms");
                    }
                    for g in &compiled.animator.groups {
                        if let Some(ref uv) = g.uv_anim {
                            let (u, v) = uv.eval_matrix(t);
                            assert!(
                                u.iter().all(|x| x.is_finite()) && v.iter().all(|x| x.is_finite()),
                                "non-finite UV matrix on {f} group '{}' at {t}ms",
                                g.name
                            );
                        }
                    }
                }
            }
            if let Ok(sb) = vfs
                .read(&format!("KartRider/track/{f}/skydome.1s"))
                .or_else(|_| vfs.read(&format!("KartRider/track/{f}/skydome_cn.1s")))
            {
                if let Ok(sobj) = parse_reobject(&sb) {
                    let _ = compile_animated_scene(&sobj, Mat4::IDENTITY);
                }
            }
        }
        assert!(animated_tracks >= 12, "expected >=12 animated sample tracks, got {animated_tracks}");
    }

    #[test]
    fn renders_animated_waterfall_jump_pad_and_rotating_green_b_frames() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.is_dir() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        let gpu = crate::renderer::KrGpu::new_headless();
        let out_dir = kr_rho::default_test_output_dir();
        let _ = std::fs::create_dir_all(&out_dir);

        let render_pair = |track_id: &str,
                           theme: &str,
                           extra: &[&str],
                           find_focus: &dyn Fn(&CompiledAnimatedScene) -> (Vec3, Vec3),
                           tag: &str| {
            let bytes = vfs.read(&format!("KartRider/track/{track_id}/track.1s")).unwrap();
            let root = parse_reobject(&bytes).unwrap();
            let mut compiled = compile_animated_scene(&root, Mat4::IDENTITY);
            compiled.static_scene.merge_static_batches();
            let (eye, target) = find_focus(&compiled);

            let mut list: Vec<(&CompiledScene, Option<&str>, Option<&str>, Vec<&str>)> = Vec::new();
            let mut sky_opt = vfs
                .read(&format!("KartRider/track/{track_id}/skydome.1s"))
                .ok()
                .and_then(|b| parse_reobject(&b).ok())
                .map(|o| {
                    let mut s = compile_animated_scene(&o, Mat4::IDENTITY);
                    s.static_scene.merge_static_batches();
                    s.static_scene
                });
            if let Some(ref mut sky) = sky_opt {
                list.push((sky, Some(track_id), Some(theme), extra.to_vec()));
            }
            list.push((&compiled.static_scene, Some(track_id), Some(theme), extra.to_vec()));
            let static_world = list.len();
            let anim_base = list.len();
            for sc in &compiled.dynamic_scenes {
                list.push((sc, Some(track_id), Some(theme), extra.to_vec()));
            }
            compiled.animator.bind_base_group(anim_base);
            let mut gpu_scene = gpu.upload_scenes_with_static_world(&vfs, &list, static_world);

            let (w, h) = (1280u32, 720u32);
            let cam = crate::camera::Camera {
                eye,
                target,
                aspect: w as f32 / h as f32,
                ..Default::default()
            };
            let opts = crate::renderer::RenderOptions::default();

            compiled.animator.apply(&gpu.queue, &mut gpu_scene, 0.0);
            let rgba0 = gpu.capture_rgba(&gpu_scene, &cam, &opts, w, h);
            let p0 = out_dir.join(format!("anim_{tag}_t0.png"));
            image::save_buffer(&p0, &rgba0, w, h, image::ColorType::Rgba8).expect("save t0");

            compiled.animator.apply(&gpu.queue, &mut gpu_scene, 166.0);
            let rgba1 = gpu.capture_rgba(&gpu_scene, &cam, &opts, w, h);
            let p1 = out_dir.join(format!("anim_{tag}_t166.png"));
            image::save_buffer(&p1, &rgba1, w, h, image::ColorType::Rgba8).expect("save t166");

            let diff_px = rgba0
                .chunks_exact(4)
                .zip(rgba1.chunks_exact(4))
                .filter(|(a, b)| {
                    (a[0] as i32 - b[0] as i32).abs()
                        + (a[1] as i32 - b[1] as i32).abs()
                        + (a[2] as i32 - b[2] as i32).abs()
                        > 12
                })
                .count();
            eprintln!("visual anim '{tag}': eye={eye:?} target={target:?} changed_pixels={diff_px}");
            assert!(
                diff_px > 400,
                "expected visible motion on '{tag}' between t=0ms and t=350ms, got only {diff_px} changed pixels"
            );
        };

        // A) 黄山赛道 (`china_R05`) waterfall (`fountionwater_128`)
        render_pair(
            "china_R05",
            "china",
            &["KartRider/theme/china/texture"],
            &|c| {
                let gi = c
                    .animator
                    .groups
                    .iter()
                    .find(|g| g.name.to_ascii_lowercase().contains("fountionwater"))
                    .unwrap()
                    .local_idx;
                let b = &c.dynamic_scenes[gi].batches[0];
                // Pick the first triangle's center + normal so we face the waterfall straight on!
                let p0 = Vec3::from_array(b.vertices[b.indices[0] as usize].pos);
                let p1 = Vec3::from_array(b.vertices[b.indices[1] as usize].pos);
                let p2 = Vec3::from_array(b.vertices[b.indices[2] as usize].pos);
                let n = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Y);
                let center = (p0 + p1 + p2) / 3.0;
                (center + n * 24.0 + Vec3::new(0.0, 0.0, 4.0), center)
            },
            "china_waterfall",
        );

        // B) 太空蜿蜒跑道 (`northeu_R01`) rotating green `B` (`Object252`) + booster pad (`부스터존발판`)
        render_pair(
            "northeu_R01",
            "northeu",
            &["KartRider/theme/northeu/texture"],
            &|c| {
                let ni = c
                    .animator
                    .nodes
                    .iter()
                    .position(|n| n.name == "Object252")
                    .unwrap();
                let w = c.animator.eval_node_worlds(0.0)[ni].0;
                let center = w.transform_point3(Vec3::ZERO);
                (center + Vec3::new(14.0, -14.0, 6.0), center + Vec3::new(0.0, 0.0, -1.0))
            },
            "northeu_booster_green_b",
        );

        // C) 太空蜿蜒跑道 (`northeu_R01`) jump pad escalator (`점프존발판`)
        render_pair(
            "northeu_R01",
            "northeu",
            &["KartRider/theme/northeu/texture"],
            &|c| {
                let gi = c
                    .animator
                    .groups
                    .iter()
                    .find(|g| g.name.contains("점프존발판"))
                    .unwrap()
                    .local_idx;
                let b = &c.dynamic_scenes[gi].batches[0];
                let p0 = Vec3::from_array(b.vertices[b.indices[0] as usize].pos);
                let p1 = Vec3::from_array(b.vertices[b.indices[1] as usize].pos);
                let p2 = Vec3::from_array(b.vertices[b.indices[2] as usize].pos);
                let center = (p0 + p1 + p2) / 3.0;
                (center + Vec3::new(10.0, -10.0, 10.0), center)
            },
            "northeu_jump_pad",
        );
    }
}
