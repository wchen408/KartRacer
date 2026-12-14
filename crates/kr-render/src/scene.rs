//! Scene graph compiler: `ReObject` (`TrackContainer`, `ReNode`, `ReTriList`, `ReTriStrip`,
//! `ReBillboard`, `ReToonRigid`, `ToDummy`, `ToBlackPlane`) -> flat render batches.

use std::collections::{HashMap, HashSet};

use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use kr_rho::{
    AlphaPropData, FogPropData, KeyTrack, MeshData, MtlPropData, ReNode, ReObject, TontrollerKey,
    ToonPropData, ToonRigidData, ToonSkinnedData, reobject::ReObjectKind,
};

#[derive(Debug, Clone)]
pub struct MaterialState {
    pub texture_name: Option<String>,
    pub wrap_u: u32,
    pub wrap_v: u32,
    pub alpha_blend: bool,
    pub src_blend: u32,
    pub dst_blend: u32,
    pub alpha_test: bool,
    pub alpha_ref: u8,
    pub cull_mode: u32,
    pub z_func: u32,
    pub z_write: bool,
    pub ambient_color: [f32; 4],
    pub diffuse_color: [f32; 4],
    pub fog: Option<FogPropData>,
    pub toon: Option<ToonPropData>,
    pub wire: bool,
    /// KartRider `D3DTOP_BLENDTEXTUREALPHA` paint mask mode (`mix(diffuse_color, tex.rgb, tex.a)`).
    pub paint_blend: bool,
    /// Treat texture alpha as `1.0` when alpha-blending originally-opaque meshes (e.g. holographic
    /// ghost karts whose `0.png` paint/gloss mask stores `alpha = 0`).
    pub ignore_tex_alpha: bool,
    /// Two-pass depth prepass before alpha-blending so translucent ghost karts & riders only blend
    /// their nearest outer shell once without interior geometry or front faces bleeding through.
    pub depth_prepass: bool,
    /// Native `ReVisual +0x180` transparent render-queue sort priority (`4000` shadows, `9000`
    /// waterfalls, `9500` splashes, `10000` water pools per `0x8915b5`).
    pub sort_bias: f32,
    /// Projected surface overlay / shadow decal (`ShadowCollection`, skid marks, ground shadows)
    /// that drapes millimetres above opaque rock/road geometry and requires hardware depth bias
    /// plus deterministic pre-water draw ordering so it never Z-fights or flips draw order.
    pub is_decal: bool,
    /// `<property><road .../></property>` on the `TexProperty`. Translucent, horizontal pieces with this
    /// tag are drawn before other translucent meshes, so pads, decals and shadows on them stay visible.
    pub road_surface: bool,
}

impl Default for MaterialState {
    fn default() -> Self {
        Self {
            texture_name: None,
            wrap_u: 1, // D3DTADDRESS_WRAP
            wrap_v: 1,
            alpha_blend: false,
            src_blend: 5, // D3DBLEND_SRCALPHA
            dst_blend: 6, // D3DBLEND_INVSRCALPHA
            alpha_test: false,
            alpha_ref: 0,
            cull_mode: 2, // BackFaceProperty default = 2 per 3d_bf_init_0x885070.json
            z_func: 4,    // D3DCMP_LESSEQUAL
            z_write: true,
            ambient_color: [1.0, 1.0, 1.0, 1.0],
            diffuse_color: [1.0, 1.0, 1.0, 1.0],
            fog: None,
            toon: None,
            wire: false,
            paint_blend: false,
            ignore_tex_alpha: false,
            depth_prepass: false,
            sort_bias: 0.0,
            is_decal: false,
            road_surface: false,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MeshVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct DrawBatch {
    pub name: String,
    pub vertices: Vec<MeshVertex>,
    pub indices: Vec<u32>,
    /// Single-sided original-winding triangle indices for inverted-hull toon silhouette extrusion.
    /// Excludes `two_sided` duplicated faces so front-facing thin/two-sided parts (such as Cotton
    /// SR-X9's yellow+green `mod6` pods) are never painted over by backface hull extrusion!
    pub hull_indices: Vec<u32>,
    pub material: MaterialState,
    pub billboard_mode: bool,
    pub is_toon: bool,
    pub center: Vec3,
}

#[derive(Debug, Clone)]
pub struct ToonOutlineBatch {
    pub name: String,
    pub vertices: Vec<MeshVertex>,
    pub indices: Vec<u32>,
    pub color: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct DummyMarker {
    pub name: String,
    pub pos: [f32; 3],
    pub rot_3x3: [f32; 9],
    pub scale: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct CompiledScene {
    pub name: String,
    pub batches: Vec<DrawBatch>,
    pub toon_outlines: Vec<ToonOutlineBatch>,
    pub dummies: Vec<DummyMarker>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub fog: Option<FogPropData>,
}

impl CompiledScene {
    /// Merges static batches that share an identical material/texture/blend/cull state into
    /// combined GPU vertex/index buffers, slashing WebGPU/Metal draw calls by ~8x–12x on full
    /// tracks & karts:
    /// - Opaque batches merge globally per material key.
    /// - Static non-billboard transparent batches merge within 64m spatial cells per material key
    ///   (preserving accurate back-to-front sorting & frustum culling while collapsing 100+ road
    ///   shadow decals / light cones into a handful of draws!).
    /// - All `toon_outlines` within a rigid scene merge into a single draw batch.
    pub fn merge_static_batches(&mut self) {
        // 1) Merge all toon crease/boundary outline batches in this rigid scene into 1 draw call.
        if self.toon_outlines.len() > 1 {
            let old_ol = std::mem::take(&mut self.toon_outlines);
            let total_v: usize = old_ol.iter().map(|o| o.vertices.len()).sum();
            let total_i: usize = old_ol.iter().map(|o| o.indices.len()).sum();
            let mut verts = Vec::with_capacity(total_v);
            let mut indices = Vec::with_capacity(total_i);
            let first_color = old_ol[0].color;
            let first_name = old_ol[0].name.clone();
            for ol in old_ol {
                if ol.vertices.is_empty() || ol.indices.is_empty() {
                    continue;
                }
                let base_v = verts.len() as u32;
                verts.extend_from_slice(&ol.vertices);
                for idx in ol.indices {
                    indices.push(base_v + idx);
                }
            }
            if !indices.is_empty() {
                self.toon_outlines.push(ToonOutlineBatch {
                    name: first_name,
                    vertices: verts,
                    indices,
                    color: first_color,
                });
            }
        }

        if self.batches.len() <= 1 {
            return;
        }
        #[derive(Hash, PartialEq, Eq)]
        struct MatKey {
            tex: Option<String>,
            wrap_u: u32,
            wrap_v: u32,
            alpha_blend: bool,
            src_blend: u32,
            dst_blend: u32,
            alpha_test: bool,
            alpha_ref: u8,
            cull_mode: u32,
            z_write: bool,
            is_toon: bool,
            paint_blend: bool,
            ignore_tex_alpha: bool,
            depth_prepass: bool,
            is_decal: bool,
            road_surface: bool,
            sort_bias_bits: u32,
            is_sky: bool,
            diffuse_rgba: [u8; 4],
            spatial_cell: Option<(i32, i32)>,
        }

        let old = std::mem::take(&mut self.batches);
        let mut merged: Vec<DrawBatch> = Vec::with_capacity(old.len());
        let mut buckets: HashMap<MatKey, usize> = HashMap::new();

        for b in old {
            if b.vertices.is_empty() || b.indices.is_empty() {
                continue;
            }
            // Keep camera-facing billboards and dynamic `fx_` pools untouched.
            if b.billboard_mode || b.name.starts_with("fx_") {
                merged.push(b);
                continue;
            }
            let spatial_cell = if b.material.alpha_blend {
                // Cluster static transparent batches by 64m XY grid cells so distant chunks remain
                // frustum-cullable and preserve accurate back-to-front sorting across track sections.
                let cx = (b.center.x / 64.0).floor() as i32;
                let cy = (b.center.y / 64.0).floor() as i32;
                Some((cx, cy))
            } else {
                None
            };
            let key = MatKey {
                tex: b.material.texture_name.as_ref().map(|s| s.to_ascii_lowercase()),
                wrap_u: b.material.wrap_u,
                wrap_v: b.material.wrap_v,
                alpha_blend: b.material.alpha_blend,
                src_blend: b.material.src_blend,
                dst_blend: b.material.dst_blend,
                alpha_test: b.material.alpha_test,
                alpha_ref: b.material.alpha_ref,
                cull_mode: b.material.cull_mode,
                z_write: b.material.z_write,
                is_toon: b.is_toon,
                paint_blend: b.material.paint_blend,
                ignore_tex_alpha: b.material.ignore_tex_alpha,
                depth_prepass: b.material.depth_prepass,
                is_decal: b.material.is_decal,
                road_surface: b.material.road_surface,
                sort_bias_bits: if b.material.sort_bias == 0.0 {
                    0
                } else {
                    b.material.sort_bias.to_bits()
                },
                is_sky: b.name.contains("sky"),
                diffuse_rgba: [
                    (b.material.diffuse_color[0].clamp(0.0, 1.0) * 255.0) as u8,
                    (b.material.diffuse_color[1].clamp(0.0, 1.0) * 255.0) as u8,
                    (b.material.diffuse_color[2].clamp(0.0, 1.0) * 255.0) as u8,
                    (b.material.diffuse_color[3].clamp(0.0, 1.0) * 255.0) as u8,
                ],
                spatial_cell,
            };
            if let Some(&dst_idx) = buckets.get(&key) {
                let dst = &mut merged[dst_idx];
                let base_v = dst.vertices.len() as u32;
                dst.vertices.extend_from_slice(&b.vertices);
                dst.indices.reserve(b.indices.len());
                for idx in b.indices {
                    dst.indices.push(base_v + idx);
                }
                dst.hull_indices.reserve(b.hull_indices.len());
                for idx in b.hull_indices {
                    dst.hull_indices.push(base_v + idx);
                }
            } else {
                let idx = merged.len();
                buckets.insert(key, idx);
                merged.push(b);
            }
        }

        // Recompute tight bounding center for every merged batch.
        for b in &mut merged {
            if !b.vertices.is_empty() {
                let mut bmin = Vec3::splat(f32::INFINITY);
                let mut bmax = Vec3::splat(f32::NEG_INFINITY);
                for v in &b.vertices {
                    let p = Vec3::from_array(v.pos);
                    bmin = bmin.min(p);
                    bmax = bmax.max(p);
                }
                if bmin.x.is_finite() {
                    b.center = 0.5 * (bmin + bmax);
                }
            }
        }
        self.batches = merged;
    }
}

/// Compose local transform matrix from `rot_3x3` (row-major M*v per `0x415e70`), `trans`, and `scale`.
pub fn local_matrix(rot_3x3: [f32; 9], trans: [f32; 3], scale: [f32; 3]) -> Mat4 {
    let [sx, sy, sz] = scale;
    Mat4::from_cols(
        Vec4::new(rot_3x3[0] * sx, rot_3x3[3] * sx, rot_3x3[6] * sx, 0.0),
        Vec4::new(rot_3x3[1] * sy, rot_3x3[4] * sy, rot_3x3[7] * sy, 0.0),
        Vec4::new(rot_3x3[2] * sz, rot_3x3[5] * sz, rot_3x3[8] * sz, 0.0),
        Vec4::new(trans[0], trans[1], trans[2], 1.0),
    )
}

/// Flatten a KartRider `ReObject` tree into transformed render batches, outlines, and dummies.
pub fn compile_scene(root: &ReObject, base_transform: Mat4) -> CompiledScene {
    let mut builder = SceneBuilder {
        name: String::new(),
        batches: Vec::new(),
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: Vec3::splat(f32::INFINITY),
        bounds_max: Vec3::splat(f32::NEG_INFINITY),
        fog: None,
    };
    let inherited = MaterialState::default();
    builder.walk_obj(root, base_transform, &inherited);
    if builder.bounds_min.x.is_infinite() {
        builder.bounds_min = Vec3::ZERO;
        builder.bounds_max = Vec3::ZERO;
    }
    CompiledScene {
        name: builder.name,
        batches: builder.batches,
        toon_outlines: builder.toon_outlines,
        dummies: builder.dummies,
        bounds_min: builder.bounds_min,
        bounds_max: builder.bounds_max,
        fog: builder.fog,
    }
}

pub(crate) struct SceneBuilder {
    pub(crate) name: String,
    pub(crate) batches: Vec<DrawBatch>,
    pub(crate) toon_outlines: Vec<ToonOutlineBatch>,
    pub(crate) dummies: Vec<DummyMarker>,
    pub(crate) bounds_min: Vec3,
    pub(crate) bounds_max: Vec3,
    pub(crate) fog: Option<FogPropData>,
}

impl SceneBuilder {
    /// Iterative depth-first traversal using an explicit heap stack so deeply nested `.1s`
    /// hierarchies across all 425 tracks never overflow debug or 1 MB WASM call stacks.
    fn walk_obj(&mut self, root: &ReObject, base_xf: Mat4, base_inherited: &MaterialState) {
        use std::rc::Rc;
        struct Frame<'a> {
            obj: &'a ReObject,
            parent_xf: Mat4,
            inherited: Rc<MaterialState>,
            billboard: bool,
        }
        let mut stack: Vec<Frame<'_>> = Vec::with_capacity(64);
        stack.push(Frame {
            obj: root,
            parent_xf: base_xf,
            inherited: Rc::new(base_inherited.clone()),
            billboard: false,
        });
        while let Some(Frame {
            obj,
            parent_xf,
            inherited,
            billboard,
        }) = stack.pop()
        {
            match &obj.kind {
                ReObjectKind::TrackContainer {
                    name,
                    scene,
                    objects,
                } => {
                    if self.name.is_empty() {
                        self.name = name.clone();
                    }
                    for o in objects.iter().rev() {
                        stack.push(Frame {
                            obj: o,
                            parent_xf,
                            inherited: Rc::clone(&inherited),
                            billboard: false,
                        });
                    }
                    stack.push(Frame {
                        obj: scene,
                        parent_xf,
                        inherited,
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
                    let xf = parent_xf * local_matrix(*rot_3x3, *trans, *scale);
                    let (_, _, p) = xf.to_scale_rotation_translation();
                    self.dummies.push(DummyMarker {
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
                    // Most `factory_*`/`castle_*` movable objects bake their initial world placement into
                    // both `ToMovableObject` and its child root `ReNode` (`node.trans == mo.trans`), while
                    // some animated props (`pirate_*`, `castle_I02` trains) keep local coordinates around 0.
                    let child_already_world = movable_root_trans(node).is_some_and(|nt| {
                        (Vec3::from_array(nt) - Vec3::from_array(*trans)).length_squared() < 1e-2
                    });
                    let xf = if child_already_world {
                        parent_xf
                    } else {
                        parent_xf * local_matrix(*rot_3x3, *trans, *scale)
                    };
                    stack.push(Frame {
                        obj: node,
                        parent_xf: xf,
                        inherited,
                        billboard: false,
                    });
                }
                ReObjectKind::Relement(node)
                | ReObjectKind::ReBillboard(node)
                | ReObjectKind::ReCharacter(node)
                | ReObjectKind::RePet2(node) => {
                    let is_billboard = matches!(&obj.kind, ReObjectKind::ReBillboard(_));
                    let (xf, mat) = self.enter_node(node, parent_xf, &inherited);
                    if is_billboard && node.children.is_empty() {
                        // Pure billboard placeholder node (no child geometry) is ignored.
                    } else {
                        let mat_rc = Rc::new(mat);
                        for c in node.children.iter().rev() {
                            stack.push(Frame {
                                obj: c,
                                parent_xf: xf,
                                inherited: Rc::clone(&mat_rc),
                                billboard: is_billboard,
                            });
                        }
                    }
                }
                ReObjectKind::ReKart { node, .. } => {
                    let (xf, mat) = self.enter_node(node, parent_xf, &inherited);
                    let mat_rc = Rc::new(mat);
                    for c in node.children.iter().rev() {
                        stack.push(Frame {
                            obj: c,
                            parent_xf: xf,
                            inherited: Rc::clone(&mat_rc),
                            billboard: false,
                        });
                    }
                }
                ReObjectKind::ReTriList { node, mesh } | ReObjectKind::ReTriStrip { node, mesh } => {
                    let (xf, mat) = self.enter_node(node, parent_xf, &inherited);
                    if should_render_visual(node) {
                        self.push_mesh(node, mesh, xf, mat.clone(), billboard);
                    }
                    let mat_rc = Rc::new(mat);
                    for c in node.children.iter().rev() {
                        stack.push(Frame {
                            obj: c,
                            parent_xf: xf,
                            inherited: Rc::clone(&mat_rc),
                            billboard,
                        });
                    }
                }
                ReObjectKind::ReToonRigid { node, data } => {
                    let (xf, mat) = self.enter_node(node, parent_xf, &inherited);
                    if should_render_visual(node) {
                        self.push_toon_rigid(node, data, xf, mat.clone());
                    }
                    let mat_rc = Rc::new(mat);
                    for c in node.children.iter().rev() {
                        stack.push(Frame {
                            obj: c,
                            parent_xf: xf,
                            inherited: Rc::clone(&mat_rc),
                            billboard: false,
                        });
                    }
                }
                ReObjectKind::ReToonSkinned { node, data, .. } => {
                    let (xf, mat) = self.enter_node(node, parent_xf, &inherited);
                    if should_render_visual(node) {
                        self.push_toon_skinned(node, data, xf, mat.clone(), None);
                    }
                    let mat_rc = Rc::new(mat);
                    for c in node.children.iter().rev() {
                        stack.push(Frame {
                            obj: c,
                            parent_xf: xf,
                            inherited: Rc::clone(&mat_rc),
                            billboard: false,
                        });
                    }
                }
                ReObjectKind::ToBlackPlane { .. }
                | ReObjectKind::TrackObject { .. }
                | ReObjectKind::ToMesh { .. }
                | ReObjectKind::ToEventMesh { .. }
                | ReObjectKind::ToRoad { .. }
                | ReObjectKind::ToMinimap { .. }
                | ReObjectKind::ToItemCube { .. }
                | ReObjectKind::ToLucci { .. } => {}
                _ => {}
            }
        }
    }

    fn enter_node(
        &mut self,
        node: &ReNode,
        parent_xf: Mat4,
        inherited: &MaterialState,
    ) -> (Mat4, MaterialState) {
        let xf = parent_xf * local_matrix(node.rot_3x3, node.trans, node.scale);
        let mut mat = inherited.clone();
        for prop in node.properties.iter().flatten() {
            apply_property(&mut mat, prop);
        }
        if mat.fog.is_some() && self.fog.is_none() {
            self.fog = mat.fog.clone();
        }
        (xf, mat)
    }

    fn expand_bounds(&mut self, p: Vec3) {
        if p.is_finite() {
            self.bounds_min = self.bounds_min.min(p);
            self.bounds_max = self.bounds_max.max(p);
        }
    }

    pub(crate) fn push_mesh(
        &mut self,
        node: &ReNode,
        mesh: &MeshData,
        xf: Mat4,
        mut mat: MaterialState,
        billboard_mode: bool,
    ) {
        if mesh.positions.is_empty() || mesh.indices.is_empty() {
            return;
        }
        if let Some(vf) = node.visual_flags {
            let sb = f32::from_bits(vf);
            if sb.is_finite() && sb.abs() < 1e7 {
                mat.sort_bias = sb;
            }
        }
        if mat.alpha_blend && !billboard_mode {
            let additive = mat.dst_blend == 2;
            let multiply = mat.src_blend == 1 && mat.dst_blend == 3;
            let name_low = node.name.to_ascii_lowercase();
            let tex_low = mat
                .texture_name
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase();
            if multiply
                || name_low.contains("shadow")
                || (!mat.z_write
                    && !additive
                    && ((mat.sort_bias - 4000.0).abs() < 500.0
                        || tex_low.contains("shadow")
                        || tex_low.contains("그림자")))
            {
                mat.is_decal = true;
            }
        }
        let uv0 = mesh.uv_sets.first().map(Vec::as_slice).unwrap_or(&[]);
        let mut vertices = Vec::with_capacity(mesh.positions.len());
        let normal_xf = xf.inverse().transpose();
        let mut center = Vec3::ZERO;
        for (i, pos) in mesh.positions.iter().enumerate() {
            let p = xf.transform_point3(Vec3::from_array(*pos));
            self.expand_bounds(p);
            center += p;
            let raw_n = mesh.normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
            let n = normal_xf
                .transform_vector3(Vec3::from_array(raw_n))
                .normalize_or(Vec3::Z);
            let uv = uv0.get(i).copied().unwrap_or([0.0, 0.0]);
            let color = if let Some(&bgra) = mesh.colors.get(i) {
                unpack_d3d_color(bgra)
            } else {
                [1.0, 1.0, 1.0, 1.0]
            };
            vertices.push(MeshVertex {
                pos: p.to_array(),
                normal: n.to_array(),
                uv,
                color,
            });
        }
        center /= mesh.positions.len() as f32;

        let indices = if mesh.is_strip {
            unroll_tristrip(&mesh.indices, vertices.len())
        } else {
            mesh.indices
                .iter()
                .copied()
                .map(u32::from)
                .filter(|&idx| (idx as usize) < vertices.len())
                .collect()
        };
        if indices.len() < 3 {
            return;
        }

        self.batches.push(DrawBatch {
            name: node.name.clone(),
            vertices,
            indices,
            hull_indices: Vec::new(),
            material: mat,
            billboard_mode,
            is_toon: false,
            center,
        });
    }

    /// Compile `ReToonRigid` using verified layout from `3d_toon_h2_0x8a3e10.json` & `3d_toon_edge_0x8a5970.json`:
    /// - `data.vertices`: 3D positions
    /// - `data.aux_vecs2`: 3D normals
    /// - `data.normals`: 12B corners `[u16 unk, u16 normal_idx, f32 u, f32 v]`
    /// - `data.edges_or_faces`: 20B faces `[u16 corner0..2, u16 adj0..2, u16 pos0..2, u8 two_sided, u8 crease_flag]`
    pub(crate) fn push_toon_rigid(
        &mut self,
        node: &ReNode,
        data: &ToonRigidData,
        xf: Mat4,
        mat: MaterialState,
    ) {
        if data.vertices.is_empty() || data.edges_or_faces.is_empty() {
            return;
        }
        let normal_xf = xf.inverse().transpose();
        let corners: Vec<(u16, Vec2)> = data
            .normals
            .iter()
            .map(|chunk| {
                let b0 = chunk[0].to_le_bytes();
                let norm_idx = u16::from_le_bytes([b0[2], b0[3]]);
                let uv = Vec2::new(chunk[1], chunk[2]);
                (norm_idx, uv)
            })
            .collect();

        let base_color = mat
            .toon
            .as_ref()
            .filter(|t| t.base_color != 0)
            .map(|t| {
                let mut c = unpack_d3d_color(t.base_color);
                if c[3] == 0.0 {
                    c[3] = 1.0;
                }
                c
            })
            .unwrap_or(mat.diffuse_color);
        let outline_color = mat
            .toon
            .as_ref()
            .filter(|t| t.outline_color != 0)
            .map(|t| {
                let mut c = unpack_d3d_color(t.outline_color);
                if c[3] == 0.0 {
                    c[3] = 1.0;
                }
                c
            })
            .unwrap_or([0.08, 0.08, 0.1, 1.0]);

        let mut vertices = Vec::with_capacity(data.edges_or_faces.len() * 3);
        let mut indices = Vec::with_capacity(data.edges_or_faces.len() * 3);
        let mut hull_indices = Vec::with_capacity(data.edges_or_faces.len() * 3);
        let mut outline_verts = Vec::new();
        let mut outline_idx = Vec::new();
        let mut center = Vec3::ZERO;
        let mut v_sum = 0usize;

        // Precompute geometric face normals for sharp dihedral crease detection (`ReToon` `0x8a4340`).
        let mut face_geom_normals: Vec<Vec3> = Vec::with_capacity(data.edges_or_faces.len());
        let mut face_world_pos: Vec<[Vec3; 3]> = Vec::with_capacity(data.edges_or_faces.len());
        let mut face_valid: Vec<bool> = Vec::with_capacity(data.edges_or_faces.len());
        for face in &data.edges_or_faces {
            let u = |off: usize| u16::from_le_bytes([face[off], face[off + 1]]);
            let p_idx = [u(12), u(14), u(16)];
            if p_idx.iter().any(|&pi| (pi as usize) >= data.vertices.len()) {
                face_geom_normals.push(Vec3::Z);
                face_world_pos.push([Vec3::ZERO; 3]);
                face_valid.push(false);
                continue;
            }
            let p0 = xf.transform_point3(Vec3::from_array(data.vertices[p_idx[0] as usize]));
            let p1 = xf.transform_point3(Vec3::from_array(data.vertices[p_idx[1] as usize]));
            let p2 = xf.transform_point3(Vec3::from_array(data.vertices[p_idx[2] as usize]));
            let gn = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Z);
            face_geom_normals.push(gn);
            face_world_pos.push([p0, p1, p2]);
            face_valid.push(true);
        }

        let mut seen_crease_edges: HashSet<(u16, u16)> = HashSet::new();

        for (fi, face) in data.edges_or_faces.iter().enumerate() {
            if !face_valid[fi] {
                continue;
            }
            let u = |off: usize| u16::from_le_bytes([face[off], face[off + 1]]);
            let c_idx = [u(0), u(2), u(4)];
            let adj = [u(6), u(8), u(10)];
            let p_idx = [u(12), u(14), u(16)];
            let two_sided = face[18] != 0;
            let crease_flag = face[19] != 0;

            let base_v = vertices.len() as u32;
            let face_pos = face_world_pos[fi];
            for k in 0..3 {
                let p = face_pos[k];
                self.expand_bounds(p);
                center += p;
                v_sum += 1;

                let (nidx, uv) = corners
                    .get(c_idx[k] as usize)
                    .copied()
                    .unwrap_or((0, Vec2::ZERO));
                let raw_n = data
                    .aux_vecs2
                    .get(nidx as usize)
                    .copied()
                    .unwrap_or([0.0, 0.0, 1.0]);
                let n = normal_xf
                    .transform_vector3(Vec3::from_array(raw_n))
                    .normalize_or(Vec3::Z);
                vertices.push(MeshVertex {
                    pos: p.to_array(),
                    normal: n.to_array(),
                    uv: uv.to_array(),
                    color: base_color,
                });
            }
            indices.extend_from_slice(&[base_v, base_v + 1, base_v + 2]);
            if two_sided {
                indices.extend_from_slice(&[base_v, base_v + 2, base_v + 1]);
            } else if adj[0] != 0xffff || adj[1] != 0xffff || adj[2] != 0xffff || crease_flag {
                // Only single-sided connected shells (or explicitly boundary-outlined faces) get
                // backface inverted-hull extrusion — skip floating un-outlined open triangles
                // (`adj == [0xffff; 3]` with `face[19] == 0`), such as the `#FF00FF` colorkey
                // width-padding triangles on motorcycles/slim karts (`scooter`, `bike1..27`, `whiteAngel`).
                hull_indices.extend_from_slice(&[base_v, base_v + 1, base_v + 2]);
            }

            // Authentic KartRider `ReToon` crisp anime ink panel lines (`0x8a5970` + `0x8a4340`):
            // Verified against `kartrider_unpacked.exe` (`0x8a5a8a..0x8a5ab5` & `0x8a5da0..0x8a5dcb`):
            // open boundary edges (`adj == 0xffff`) ONLY emit ink outlines when `face[19] != 0`
            // (`crease_flag`), so invisible `#FF00FF` colorkey/cutout boundary triangles (`face[19] == 0`)
            // never draw floating black outlines on the track floor! Sharp interior dihedral seams
            // (`dot(gn0, gn1) < 0.62`, ~51°) continue to capture every pod, bumper, hatch, and wheel rim.
            let gn0 = face_geom_normals[fi];
            for e in 0..3 {
                let adj_f = adj[e];
                let is_boundary = adj_f == 0xffff;
                let is_sharp_crease = if !is_boundary && (adj_f as usize) < face_geom_normals.len() && face_valid[adj_f as usize] {
                    let gn1 = face_geom_normals[adj_f as usize];
                    gn0.dot(gn1) < 0.62
                } else {
                    false
                };
                if (is_boundary && crease_flag) || is_sharp_crease {
                    let i0 = p_idx[e];
                    let i1 = p_idx[(e + 1) % 3];
                    let key = if i0 < i1 { (i0, i1) } else { (i1, i0) };
                    if seen_crease_edges.insert(key) {
                        let a = face_pos[e];
                        let b = face_pos[(e + 1) % 3];
                        let diff = b - a;
                        if diff.length_squared() > 1e-6 {
                            let tang = diff.normalize().to_array();
                            let ob = outline_verts.len() as u32;
                            outline_verts.push(MeshVertex {
                                pos: a.to_array(),
                                normal: tang,
                                uv: [-1.0, 0.0],
                                color: outline_color,
                            });
                            outline_verts.push(MeshVertex {
                                pos: a.to_array(),
                                normal: tang,
                                uv: [1.0, 0.0],
                                color: outline_color,
                            });
                            outline_verts.push(MeshVertex {
                                pos: b.to_array(),
                                normal: tang,
                                uv: [1.0, 0.0],
                                color: outline_color,
                            });
                            outline_verts.push(MeshVertex {
                                pos: b.to_array(),
                                normal: tang,
                                uv: [-1.0, 0.0],
                                color: outline_color,
                            });
                            outline_idx.extend_from_slice(&[ob, ob + 1, ob + 2, ob, ob + 2, ob + 3]);
                        }
                    }
                }
            }
        }

        if v_sum > 0 {
            center /= v_sum as f32;
        }
        if !indices.is_empty() {
            let mut body_mat = mat;
            // Per-face `two_sided` already handles backface emission inside ToonRigidData,
            // while single-sided faces keep front winding (`dot(c, n) > 0`).
            body_mat.cull_mode = 1;
            self.batches.push(DrawBatch {
                name: node.name.clone(),
                vertices,
                indices,
                hull_indices,
                material: body_mat,
                billboard_mode: false,
                is_toon: true,
                center,
            });
        }
        if !outline_idx.is_empty() {
            self.toon_outlines.push(ToonOutlineBatch {
                name: node.name.clone(),
                vertices: outline_verts,
                indices: outline_idx,
                color: outline_color,
            });
        }
    }

    /// Compiles a `ReToonSkinned` character mesh (`36B` vertex = `pos3 + norm3 + b0:u16 + b1:u16 + w0:f32 + w1:f32`,
    /// `100B` bone = `inv_bind(3x4) + rest_local(3x4) + parent:i8`), optionally posed by `bone_world`.
    pub(crate) fn push_toon_skinned(
        &mut self,
        node: &ReNode,
        data: &ToonSkinnedData,
        xf: Mat4,
        mat: MaterialState,
        bone_world: Option<&[Mat4]>,
    ) {
        if data.vertices.is_empty() || data.edges_or_faces.is_empty() {
            return;
        }
        let inv_binds: Vec<Mat4> = data
            .bones
            .iter()
            .map(|b| mat4_from_row_major_3x4(&b[0..48]))
            .collect();
        let skin_mats: Option<Vec<Mat4>> = bone_world.map(|bw| {
            bw.iter()
                .enumerate()
                .map(|(i, &w)| {
                    if let Some(&ib) = inv_binds.get(i) {
                        w * ib
                    } else {
                        w
                    }
                })
                .collect()
        });

        let normal_xf = xf.inverse().transpose();
        let corners: Vec<Vec2> = data
            .aux_vecs
            .iter()
            .map(|c| Vec2::new(c[1], c[2]))
            .collect();

        // Pre-skin vertices once per mesh.
        let mut skinned_pos = Vec::with_capacity(data.vertices.len());
        let mut skinned_norm = Vec::with_capacity(data.vertices.len());
        for vb in &data.vertices {
            let p_raw = Vec3::new(
                f32::from_le_bytes(vb[0..4].try_into().unwrap()),
                f32::from_le_bytes(vb[4..8].try_into().unwrap()),
                f32::from_le_bytes(vb[8..12].try_into().unwrap()),
            );
            let n_raw = Vec3::new(
                f32::from_le_bytes(vb[12..16].try_into().unwrap()),
                f32::from_le_bytes(vb[16..20].try_into().unwrap()),
                f32::from_le_bytes(vb[20..24].try_into().unwrap()),
            );
            let b0 = u16::from_le_bytes([vb[24], vb[25]]) as usize;
            let b1 = u16::from_le_bytes([vb[26], vb[27]]) as usize;
            let w0 = f32::from_le_bytes(vb[28..32].try_into().unwrap());
            let w1 = f32::from_le_bytes(vb[32..36].try_into().unwrap());

            let (p_posed, n_posed) = if let Some(sm) = &skin_mats {
                let mut acc_p = Vec3::ZERO;
                let mut acc_n = Vec3::ZERO;
                let mut w_tot = 0.0f32;
                if b0 < sm.len() && w0 > 0.0 {
                    acc_p += sm[b0].transform_point3(p_raw) * w0;
                    acc_n += sm[b0].transform_vector3(n_raw) * w0;
                    w_tot += w0;
                }
                if b1 < sm.len() && w1 > 0.0 {
                    acc_p += sm[b1].transform_point3(p_raw) * w1;
                    acc_n += sm[b1].transform_vector3(n_raw) * w1;
                    w_tot += w1;
                }
                if w_tot > 1e-4 {
                    (acc_p / w_tot, acc_n.normalize_or(Vec3::Z))
                } else {
                    (p_raw, n_raw.normalize_or(Vec3::Z))
                }
            } else {
                (p_raw, n_raw.normalize_or(Vec3::Z))
            };
            let p_world = xf.transform_point3(p_posed);
            let n_world = normal_xf.transform_vector3(n_posed).normalize_or(Vec3::Z);
            self.expand_bounds(p_world);
            skinned_pos.push(p_world);
            skinned_norm.push(n_world);
        }

        let base_color = mat
            .toon
            .as_ref()
            .filter(|t| t.base_color != 0)
            .map(|t| {
                let mut c = unpack_d3d_color(t.base_color);
                if c[3] == 0.0 {
                    c[3] = 1.0;
                }
                c
            })
            .unwrap_or([1.0, 1.0, 1.0, 1.0]);
        let _outline_color = mat
            .toon
            .as_ref()
            .filter(|t| t.outline_color != 0)
            .map(|t| {
                let mut c = unpack_d3d_color(t.outline_color);
                if c[3] == 0.0 {
                    c[3] = 1.0;
                }
                c
            })
            .unwrap_or([0.08, 0.08, 0.1, 1.0]);

        let mut vertices = Vec::with_capacity(data.edges_or_faces.len() * 3);
        let mut indices = Vec::with_capacity(data.edges_or_faces.len() * 3);
        let mut hull_indices = Vec::with_capacity(data.edges_or_faces.len() * 3);
        let mut center = Vec3::ZERO;
        let mut v_sum = 0usize;

        for face in &data.edges_or_faces {
            let u = |off: usize| u16::from_le_bytes([face[off], face[off + 1]]);
            let c_idx = [u(0), u(2), u(4)];
            let p_idx = [u(12), u(14), u(16)];
            let two_sided = face[18] != 0;

            if p_idx.iter().any(|&pi| (pi as usize) >= skinned_pos.len()) {
                continue;
            }
            let base_v = vertices.len() as u32;
            for k in 0..3 {
                let p = skinned_pos[p_idx[k] as usize];
                let n = skinned_norm[p_idx[k] as usize];
                let uv = corners.get(c_idx[k] as usize).copied().unwrap_or(Vec2::ZERO);
                center += p;
                v_sum += 1;
                vertices.push(MeshVertex {
                    pos: p.to_array(),
                    normal: n.to_array(),
                    uv: uv.to_array(),
                    color: base_color,
                });
            }
            indices.extend_from_slice(&[base_v, base_v + 1, base_v + 2]);
            if two_sided {
                indices.extend_from_slice(&[base_v, base_v + 2, base_v + 1]);
            } else {
                hull_indices.extend_from_slice(&[base_v, base_v + 1, base_v + 2]);
            }
        }
        if v_sum > 0 {
            center /= v_sum as f32;
        }
        if !indices.is_empty() {
            let mut body_mat = mat;
            body_mat.cull_mode = 1;
            self.batches.push(DrawBatch {
                name: node.name.clone(),
                vertices,
                indices,
                hull_indices,
                material: body_mat,
                billboard_mode: false,
                is_toon: true,
                center,
            });
        }
    }
}

/// Decodes a row-major 3x4 affine matrix (48 bytes = 12 little-endian `f32`s) into column-major `Mat4`.
fn mat4_from_row_major_3x4(bytes: &[u8]) -> Mat4 {
    let f = |i: usize| f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
    Mat4::from_cols(
        Vec4::new(f(0), f(4), f(8), 0.0),
        Vec4::new(f(1), f(5), f(9), 0.0),
        Vec4::new(f(2), f(6), f(10), 0.0),
        Vec4::new(f(3), f(7), f(11), 1.0),
    )
}

pub fn eval_float_track(track: &KeyTrack, time_ms: f32) -> Option<f32> {
    kr_rho::anim::eval_float_track(track, time_ms)
}

pub fn eval_vec3_track(track: &KeyTrack, time_ms: f32) -> Option<Vec3> {
    kr_rho::anim::eval_vec3_track(track, time_ms).map(Vec3::from_array)
}

pub fn eval_quat_track(track: &KeyTrack, time_ms: f32) -> Option<Quat> {
    kr_rho::anim::eval_quat_xyzw_track(track, time_ms).map(Quat::from_array)
}

pub fn eval_color_track(track: &KeyTrack, time_ms: f32) -> Option<[f32; 4]> {
    if track.keys.is_empty() {
        return None;
    }
    let key_time = |k: &TontrollerKey| -> Option<f32> {
        match *k {
            TontrollerKey::Color { time, .. } => Some(time),
            _ => None,
        }
    };
    let extract = |k: &TontrollerKey| -> Option<(f32, [f32; 4])> {
        match *k {
            TontrollerKey::Color { time, rgba, .. } => Some((time, unpack_d3d_color(rgba))),
            _ => None,
        }
    };
    let first = extract(&track.keys[0])?;
    if time_ms <= first.0 || track.keys.len() == 1 {
        return Some(first.1);
    }
    let keys = &track.keys;
    if track.interp == 3 {
        let idx = keys.partition_point(|k| key_time(k).is_some_and(|t| t <= time_ms));
        if idx > 0 {
            if let Some((_, val)) = extract(&keys[idx - 1]) {
                return Some(val);
            }
        }
    } else {
        let idx = keys.partition_point(|k| key_time(k).is_some_and(|t| t < time_ms));
        if idx >= keys.len() {
            if let Some((_, val)) = extract(&keys[keys.len() - 1]) {
                return Some(val);
            }
        } else if idx > 0 {
            if let (Some(prev), Some(cur)) = (extract(&keys[idx - 1]), extract(&keys[idx])) {
                if prev.0 <= cur.0 {
                    let span = (cur.0 - prev.0).max(1e-4);
                    let t = ((time_ms - prev.0) / span).clamp(0.0, 1.0);
                    return Some([
                        prev.1[0] + (cur.1[0] - prev.1[0]) * t,
                        prev.1[1] + (cur.1[1] - prev.1[1]) * t,
                        prev.1[2] + (cur.1[2] - prev.1[2]) * t,
                        prev.1[3] + (cur.1[3] - prev.1[3]) * t,
                    ]);
                }
            }
        }
    }
    let mut prev = first;
    for k in track.keys.iter().skip(1) {
        if let Some(cur) = extract(k) {
            if track.interp == 3 {
                if time_ms < cur.0 {
                    return Some(prev.1);
                }
                prev = cur;
                continue;
            }
            if time_ms <= cur.0 {
                let span = (cur.0 - prev.0).max(1e-4);
                let t = ((time_ms - prev.0) / span).clamp(0.0, 1.0);
                return Some([
                    prev.1[0] + (cur.1[0] - prev.1[0]) * t,
                    prev.1[1] + (cur.1[1] - prev.1[1]) * t,
                    prev.1[2] + (cur.1[2] - prev.1[2]) * t,
                    prev.1[3] + (cur.1[3] - prev.1[3]) * t,
                ]);
            }
            prev = cur;
        }
    }
    Some(prev.1)
}

pub fn eval_vis_track(track: &KeyTrack, time_ms: f32) -> Option<bool> {
    kr_rho::anim::eval_vis_track(track, time_ms)
}

/// Evaluates a `CharSequence` (`character/common/fXX.1s`) onto a `ReToonSkinned`'s 24-bone hierarchy.
fn compute_char_bone_worlds(bones: &[[u8; 100]], seq: &ReObject, time_ms: f32) -> Option<Vec<Mat4>> {
    let ReObjectKind::CharSequence { slots, .. } = &seq.kind else {
        return None;
    };
    let n = bones.len();
    let mut world = vec![Mat4::IDENTITY; n];
    for b in 0..n {
        let rest_local = mat4_from_row_major_3x4(&bones[b][48..96]);
        let parent = bones[b][96] as i8;
        let local = if let Some(slot) = slots.get(b) {
            if let ReObjectKind::PRSTontroller { pos, rot, scale, .. } = &slot.kind {
                let (rest_s, rest_r, rest_t) = rest_local.to_scale_rotation_translation();
                let t = pos
                    .as_ref()
                    .and_then(|tr| eval_vec3_track(tr, time_ms))
                    .unwrap_or(rest_t);
                let r = rot
                    .as_ref()
                    .and_then(|tr| eval_quat_track(tr, time_ms))
                    .unwrap_or(rest_r);
                let s = scale
                    .as_ref()
                    .and_then(|tr| eval_vec3_track(tr, time_ms))
                    .unwrap_or(rest_s);
                Mat4::from_scale_rotation_translation(s, r, t)
            } else {
                rest_local
            }
        } else {
            rest_local
        };
        world[b] = if parent >= 0 && (parent as usize) < b {
            world[parent as usize] * local
        } else {
            local
        };
    }
    Some(world)
}

/// Compiles a KartRider `ReCharacter` (`character/<name>/model.1s`) posed by an optional
/// `CharSequence` (`character/common/f00.1s` seated driving pose) with body (`1.png` + paint mask)
/// and face (`f00.png` / `f00_1.png`) textures!
pub fn compile_character_scene(
    char_obj: &ReObject,
    seq_obj: Option<&ReObject>,
    anim_time_ms: f32,
    face_tex_name: Option<&str>,
    paint_color: [f32; 4],
    base_transform: Mat4,
) -> CompiledScene {
    let mut builder = SceneBuilder {
        name: "character".to_string(),
        batches: Vec::new(),
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: Vec3::splat(f32::INFINITY),
        bounds_max: Vec3::splat(f32::NEG_INFINITY),
        fog: None,
    };

    let ReObjectKind::ReCharacter(root_node) = &char_obj.kind else {
        return compile_scene(char_obj, base_transform);
    };

    // First find `ReToonSkinned` to compute the 24-bone world pose once.
    let mut bone_worlds: Option<Vec<Mat4>> = None;
    for child in &root_node.children {
        if let ReObjectKind::ReToonSkinned { data, .. } = &child.kind {
            if let Some(seq) = seq_obj {
                bone_worlds = compute_char_bone_worlds(&data.bones, seq, anim_time_ms);
            }
            break;
        }
    }

    let inherited = MaterialState::default();
    let (root_xf, root_mat) = builder.enter_node(root_node, base_transform, &inherited);
    for child in &root_node.children {
        match &child.kind {
            ReObjectKind::ReToonSkinned { node, data, .. } => {
                let (xf, mut mat) = builder.enter_node(node, root_xf, &root_mat);
                if mat.texture_name.is_none() {
                    mat.texture_name = Some("1.png".to_string());
                }
                // `character/<name>/1.png` uses alpha as a `D3DTOP_BLENDTEXTUREALPHA` paint mask
                // (alpha=0 => signature helmet/suit color, alpha=255 => fixed trim/skin/details).
                mat.paint_blend = true;
                mat.diffuse_color = paint_color;
                mat.alpha_blend = false;
                mat.alpha_test = false;
                builder.push_toon_skinned(node, data, xf, mat, bone_worlds.as_deref());
            }
            ReObjectKind::Relement(n) if n.name.eq_ignore_ascii_case("face") => {
                // Attach facial expression decal onto head bone (bone 5) when posed!
                let head_xf = bone_worlds
                    .as_ref()
                    .and_then(|bw| bw.get(5).copied())
                    .map(|h| root_xf * h)
                    .unwrap_or(root_xf);
                let (f_xf, mut f_mat) = builder.enter_node(n, head_xf, &root_mat);
                if let Some(ft) = face_tex_name {
                    f_mat.texture_name = Some(ft.to_string());
                    f_mat.paint_blend = false;
                    f_mat.diffuse_color = [1.0, 1.0, 1.0, 1.0];
                    f_mat.alpha_blend = false;
                    f_mat.alpha_test = false;
                }
                for fc in &n.children {
                    builder.walk_obj(fc, f_xf, &f_mat);
                }
            }
            _ => {}
        }
    }

    if builder.bounds_min.x.is_infinite() {
        builder.bounds_min = Vec3::ZERO;
        builder.bounds_max = Vec3::ZERO;
    }
    CompiledScene {
        name: builder.name,
        batches: builder.batches,
        toon_outlines: builder.toon_outlines,
        dummies: builder.dummies,
        bounds_min: builder.bounds_min,
        bounds_max: builder.bounds_max,
        fog: builder.fog,
    }
}

/// Reusable scratch buffers for zero-allocation per-frame [`LiveCharacterRig::evaluate_with_scratch`].
#[derive(Debug, Clone, Default)]
pub struct CharEvalScratch {
    world: Vec<Mat4>,
    skin: Vec<Mat4>,
    posed_p: Vec<Vec3>,
    posed_n: Vec<Vec3>,
}

/// Parsed skeletal animation clip (`CharSequence` such as `f49.1s` WIN celebration or `f50.1s`
/// LOSE disappointment) together with its duration and authored facial expression index (`tail[0]`).
#[derive(Debug, Clone)]
pub struct CharacterClip {
    pub slots: Vec<ReObject>,
    pub duration_ms: f32,
    pub face_idx: u32,
}

impl CharacterClip {
    pub fn from_reobject(seq: &ReObject) -> Option<Self> {
        let ReObjectKind::CharSequence {
            params,
            slots,
            tail,
            ..
        } = &seq.kind
        else {
            return None;
        };
        let duration_ms = params[1].max(params[2]).max(100) as f32;
        let face_idx = tail.first().copied().unwrap_or(0);
        Some(Self {
            slots: slots.clone(),
            duration_ms,
            face_idx,
        })
    }
}

/// Clones a compiled `"face"` decal scene with a different facial expression texture
/// (e.g. `f01.png` smiling WIN or `f03.png` disappointed LOSE).
pub fn clone_face_scene_with_texture(face_scene: &CompiledScene, tex_name: &str) -> CompiledScene {
    let mut cloned = face_scene.clone();
    for b in &mut cloned.batches {
        b.material.texture_name = Some(tex_name.to_string());
        b.material.paint_blend = false;
        b.material.diffuse_color = [1.0, 1.0, 1.0, 1.0];
    }
    cloned
}

/// Live CPU-skinned 24-bone character rig (`ReToonSkinned` + `character/common/f00.1s`) enabling
/// per-frame head yaw/tilt, arm/hand steering tracking, torso drift lean, boost duck, reverse
/// look-back, and authentic finish-line WIN (`f49.1s`) / LOSE (`f50.1s`) skeletal animations.
#[derive(Debug, Clone)]
pub struct LiveCharacterRig {
    inv_binds: Vec<Mat4>,
    base_trs: Vec<(Vec3, Quat, Vec3)>,
    parents: Vec<i8>,
    bind_verts: Vec<(Vec3, Vec3, u16, u16, f32, f32)>,
    /// Emitted triangle corner order `(bind_vert_idx, uv)` matching `body` `DrawBatch` 1-to-1.
    tri_corners: Vec<(u16, Vec2)>,
    base_color: [f32; 4],
    root_xf: Mat4,
    normal_xf: Mat4,
    mesh_xf: Mat4,
    face_local_xf: Mat4,
    win_clip: Option<CharacterClip>,
    lose_clip: Option<CharacterClip>,
}

impl LiveCharacterRig {
    /// Attaches authored WIN (`f49.1s`, motion `0x0c`) and LOSE (`f50.1s`, motion `0x0d`) clips.
    pub fn set_finish_clips(&mut self, win: Option<CharacterClip>, lose: Option<CharacterClip>) {
        self.win_clip = win;
        self.lose_clip = lose;
    }

    /// Evaluates the authored finish-line celebration (`f49.1s`) or defeat (`f50.1s`) animation
    /// with the exact 250 ms (`0xfa`) crossfade from the seated driving pose (`0x9c00d0` table).
    pub fn evaluate_finish_with_scratch(
        &self,
        is_winner: bool,
        elapsed_ms: f32,
        scratch: &mut CharEvalScratch,
        out_verts: &mut Vec<MeshVertex>,
    ) -> Mat4 {
        let clip_opt = if is_winner {
            self.win_clip.as_ref()
        } else {
            self.lose_clip.as_ref()
        };
        let blend = (elapsed_ms / 250.0).clamp(0.0, 1.0);
        let blend_s = blend * blend * (3.0 - 2.0 * blend);
        self.evaluate_clip_with_scratch(clip_opt, elapsed_ms, blend_s, scratch, out_verts)
    }

    /// Evaluates any authored `character/common/fXX.1s` `CharacterClip` (e.g. `f10.1s` room chat
    /// hand-wave/talking animation, `f01..f06.1s` chat emotions, or `f49`/`f50` finish animations)
    /// blended against the base seated pose (`f00.1s`) by `blend_weight` in `[0.0, 1.0]`.
    pub fn evaluate_clip_with_scratch(
        &self,
        clip_opt: Option<&CharacterClip>,
        elapsed_ms: f32,
        blend_weight: f32,
        scratch: &mut CharEvalScratch,
        out_verts: &mut Vec<MeshVertex>,
    ) -> Mat4 {
        let n = self.base_trs.len();
        scratch.world.resize(n, Mat4::IDENTITY);
        let world = &mut scratch.world;
        let blend_s = blend_weight.clamp(0.0, 1.0);

        if let Some(clip) = clip_opt.filter(|_| blend_s > 1e-4) {
            let dur = clip.duration_ms.max(100.0);
            let t_clip = elapsed_ms.max(0.0) % dur;

            for b in 0..n {
                let (base_s, base_r, base_t) = self.base_trs[b];
                let (clip_s, clip_r, clip_t) = if let Some(slot) = clip.slots.get(b) {
                    if let ReObjectKind::PRSTontroller {
                        pos, rot, scale, ..
                    } = &slot.kind
                    {
                        let t = pos
                            .as_ref()
                            .and_then(|tr| eval_vec3_track(tr, t_clip))
                            .unwrap_or(base_t);
                        let r = rot
                            .as_ref()
                            .and_then(|tr| eval_quat_track(tr, t_clip))
                            .unwrap_or(base_r);
                        let s = scale
                            .as_ref()
                            .and_then(|tr| eval_vec3_track(tr, t_clip))
                            .unwrap_or(base_s);
                        (s, r, t)
                    } else {
                        (base_s, base_r, base_t)
                    }
                } else {
                    (base_s, base_r, base_t)
                };

                let s = base_s.lerp(clip_s, blend_s);
                let t = base_t.lerp(clip_t, blend_s);
                let q_dst = if base_r.dot(clip_r) < 0.0 {
                    -clip_r
                } else {
                    clip_r
                };
                let r = base_r.slerp(q_dst, blend_s).normalize();
                let local = Mat4::from_scale_rotation_translation(s, r, t);
                let p = self.parents[b];
                world[b] = if p >= 0 && (p as usize) < b {
                    world[p as usize] * local
                } else {
                    local
                };
            }
        } else {
            for b in 0..n {
                let (s, r, t) = self.base_trs[b];
                let local = Mat4::from_scale_rotation_translation(s, r, t);
                let p = self.parents[b];
                world[b] = if p >= 0 && (p as usize) < b {
                    world[p as usize] * local
                } else {
                    local
                };
            }
        }

        scratch.skin.clear();
        scratch.skin.reserve(n);
        for i in 0..n {
            scratch.skin.push(world[i] * self.inv_binds[i]);
        }

        let normal_xf = self.normal_xf;
        scratch.posed_p.clear();
        scratch.posed_n.clear();
        scratch.posed_p.reserve(self.bind_verts.len());
        scratch.posed_n.reserve(self.bind_verts.len());
        for &(p_raw, n_raw, b0, b1, w0, w1) in &self.bind_verts {
            let mut acc_p = Vec3::ZERO;
            let mut acc_n = Vec3::ZERO;
            let mut w_tot = 0.0f32;
            let b0u = b0 as usize;
            let b1u = b1 as usize;
            if b0u < scratch.skin.len() && w0 > 0.0 {
                acc_p += scratch.skin[b0u].transform_point3(p_raw) * w0;
                acc_n += scratch.skin[b0u].transform_vector3(n_raw) * w0;
                w_tot += w0;
            }
            if b1u < scratch.skin.len() && w1 > 0.0 {
                acc_p += scratch.skin[b1u].transform_point3(p_raw) * w1;
                acc_n += scratch.skin[b1u].transform_vector3(n_raw) * w1;
                w_tot += w1;
            }
            let (pp, nn) = if w_tot > 1e-4 {
                (acc_p / w_tot, acc_n.normalize_or(Vec3::Z))
            } else {
                (p_raw, n_raw.normalize_or(Vec3::Z))
            };
            scratch.posed_p.push(self.mesh_xf.transform_point3(pp));
            scratch
                .posed_n
                .push(normal_xf.transform_vector3(nn).normalize_or(Vec3::Z));
        }

        out_verts.clear();
        out_verts.reserve(self.tri_corners.len());
        for &(vi, uv) in &self.tri_corners {
            let p = scratch.posed_p[vi as usize];
            let nrm = scratch.posed_n[vi as usize];
            out_verts.push(MeshVertex {
                pos: p.to_array(),
                normal: nrm.to_array(),
                uv: uv.to_array(),
                color: self.base_color,
            });
        }

        let head_mat = world.get(5).copied().unwrap_or(Mat4::IDENTITY);
        self.root_xf * head_mat * self.face_local_xf
    }
    /// Evaluates posed body vertices into `out_verts` and returns the character-local transform
    /// for the separate `"face"` decal mesh locked onto head bone 5.
    pub fn evaluate(
        &self,
        t_sec: f32,
        steer_rad: f32,
        drift_slip: f32,
        boost_t: f32,
        reverse_t: f32,
        out_verts: &mut Vec<MeshVertex>,
    ) -> Mat4 {
        let mut scratch = CharEvalScratch::default();
        self.evaluate_with_scratch(
            t_sec,
            steer_rad,
            drift_slip,
            boost_t,
            reverse_t,
            &mut scratch,
            out_verts,
        )
    }

    /// Zero-allocation variant of [`Self::evaluate`] reusing `scratch`.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_with_scratch(
        &self,
        t_sec: f32,
        steer_rad: f32,
        drift_slip: f32,
        boost_t: f32,
        reverse_t: f32,
        scratch: &mut CharEvalScratch,
        out_verts: &mut Vec<MeshVertex>,
    ) -> Mat4 {
        let n = self.base_trs.len();
        scratch.world.resize(n, Mat4::IDENTITY);
        let world = &mut scratch.world;
        let breath_z = (t_sec * 6.5).sin() * 0.008;
        let steer_clamped = steer_rad.clamp(-0.65, 0.65);
        let slip_clamped = drift_slip.clamp(-1.0, 1.0);
        let boost = boost_t.clamp(0.0, 1.0);
        let rev = reverse_t.clamp(0.0, 1.0);

        for b in 0..n {
            let (s, r, mut t) = self.base_trs[b];
            if b == 2 {
                t.z += breath_z;
            }
            let local = Mat4::from_scale_rotation_translation(s, r, t);
            let p = self.parents[b];
            let mut w_mat = if p >= 0 && (p as usize) < b {
                world[p as usize] * local
            } else {
                local
            };

            // Apply procedural steering, drift lean, boost duck, and reverse look-back cleanly in
            // CHARACTER-SPACE around each joint's world pivot so neck/spine yaw is strictly vertical
            // (`+Z` up) regardless of the underlying bone's local axis twist!
            let extra_rot: Option<Quat> = match b {
                // Lower spine: torso turn lean + reverse hip twist
                2 => Some(
                    Quat::from_rotation_z(rev * 0.48 + steer_clamped * 0.14)
                        * Quat::from_rotation_y(-steer_clamped * 0.16 + slip_clamped * 0.12)
                        * Quat::from_rotation_x(-boost * 0.10),
                ),
                // Upper spine / chest: steering lean, boost forward duck, reverse shoulder turn
                3 => Some(
                    Quat::from_rotation_z(rev * 0.42 + steer_clamped * 0.16)
                        * Quat::from_rotation_y(-steer_clamped * 0.14)
                        * Quat::from_rotation_x(-boost * 0.14),
                ),
                // Head bone (bone 5): crisp vertical neck yaw into corners/drifts, and clear
                // over-the-shoulder look-back toward the rear camera when reversing!
                5 => {
                    let head_yaw =
                        (steer_clamped * 0.58 - slip_clamped * 0.30) * (1.0 - rev) + rev * 1.38;
                    let head_roll = -steer_clamped * 0.16 * (1.0 - rev);
                    let head_pitch = -boost * 0.14 + rev * 0.06;
                    Some(
                        Quat::from_rotation_z(head_yaw)
                            * Quat::from_rotation_y(head_roll)
                            * Quat::from_rotation_x(head_pitch),
                    )
                }
                // Left shoulder & upper arm (bone 7): push/pull with steering wheel rotation
                7 => Some(
                    Quat::from_rotation_x(-steer_clamped * 0.36 - boost * 0.08)
                        * Quat::from_rotation_z(steer_clamped * 0.22),
                ),
                // Right shoulder & upper arm (bone 12): opposite push/pull on steering wheel
                12 => Some(
                    Quat::from_rotation_x(steer_clamped * 0.36 - boost * 0.08)
                        * Quat::from_rotation_z(steer_clamped * 0.22),
                ),
                _ => None,
            };
            if let Some(q_char) = extra_rot {
                let pivot = w_mat.transform_point3(Vec3::ZERO);
                w_mat = Mat4::from_translation(pivot)
                    * Mat4::from_quat(q_char)
                    * Mat4::from_translation(-pivot)
                    * w_mat;
            }
            world[b] = w_mat;
        }

        scratch.skin.clear();
        scratch.skin.reserve(n);
        for i in 0..n {
            scratch.skin.push(world[i] * self.inv_binds[i]);
        }

        let normal_xf = self.normal_xf;
        scratch.posed_p.clear();
        scratch.posed_n.clear();
        scratch.posed_p.reserve(self.bind_verts.len());
        scratch.posed_n.reserve(self.bind_verts.len());
        for &(p_raw, n_raw, b0, b1, w0, w1) in &self.bind_verts {
            let mut acc_p = Vec3::ZERO;
            let mut acc_n = Vec3::ZERO;
            let mut w_tot = 0.0f32;
            let b0u = b0 as usize;
            let b1u = b1 as usize;
            if b0u < scratch.skin.len() && w0 > 0.0 {
                acc_p += scratch.skin[b0u].transform_point3(p_raw) * w0;
                acc_n += scratch.skin[b0u].transform_vector3(n_raw) * w0;
                w_tot += w0;
            }
            if b1u < scratch.skin.len() && w1 > 0.0 {
                acc_p += scratch.skin[b1u].transform_point3(p_raw) * w1;
                acc_n += scratch.skin[b1u].transform_vector3(n_raw) * w1;
                w_tot += w1;
            }
            let (pp, nn) = if w_tot > 1e-4 {
                (acc_p / w_tot, acc_n.normalize_or(Vec3::Z))
            } else {
                (p_raw, n_raw.normalize_or(Vec3::Z))
            };
            scratch.posed_p.push(self.mesh_xf.transform_point3(pp));
            scratch
                .posed_n
                .push(normal_xf.transform_vector3(nn).normalize_or(Vec3::Z));
        }

        out_verts.clear();
        out_verts.reserve(self.tri_corners.len());
        for &(vi, uv) in &self.tri_corners {
            let p = scratch.posed_p[vi as usize];
            let nrm = scratch.posed_n[vi as usize];
            out_verts.push(MeshVertex {
                pos: p.to_array(),
                normal: nrm.to_array(),
                uv: uv.to_array(),
                color: self.base_color,
            });
        }

        let head_mat = world.get(5).copied().unwrap_or(Mat4::IDENTITY);
        self.root_xf * head_mat * self.face_local_xf
    }
}

/// Compiles a character into separate `body` (live-skinnable), `face` (head-bone locked), and
/// `LiveCharacterRig` so steering, drifting, boost ducking, and reverse look-back animate live!
pub fn compile_character_parts(
    char_obj: &ReObject,
    seq_obj: Option<&ReObject>,
    face_tex_name: Option<&str>,
    paint_color: [f32; 4],
) -> Option<(CompiledScene, Option<CompiledScene>, LiveCharacterRig)> {
    let ReObjectKind::ReCharacter(root_node) = &char_obj.kind else {
        return None;
    };
    let inherited = MaterialState::default();
    let mut body_builder = SceneBuilder {
        name: "character_body".to_string(),
        batches: Vec::new(),
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: Vec3::splat(f32::INFINITY),
        bounds_max: Vec3::splat(f32::NEG_INFINITY),
        fog: None,
    };
    let (root_xf, root_mat) = body_builder.enter_node(root_node, Mat4::IDENTITY, &inherited);

    let mut rig_out: Option<LiveCharacterRig> = None;
    let mut face_scene: Option<CompiledScene> = None;
    let mut face_local_xf = Mat4::IDENTITY;

    // Extract bone rest/sequence TRS and build `body` batch
    let mut bone_worlds: Option<Vec<Mat4>> = None;
    for child in &root_node.children {
        if let ReObjectKind::ReToonSkinned { node, data, .. } = &child.kind {
            let (xf, mut mat) = body_builder.enter_node(node, root_xf, &root_mat);
            if mat.texture_name.is_none() {
                mat.texture_name = Some("1.png".to_string());
            }
            mat.paint_blend = true;
            mat.diffuse_color = paint_color;
            mat.alpha_blend = false;
            mat.alpha_test = false;

            let mut inv_binds = Vec::with_capacity(data.bones.len());
            let mut base_trs = Vec::with_capacity(data.bones.len());
            let mut parents = Vec::with_capacity(data.bones.len());
            let seq_slots = seq_obj.and_then(|s| match &s.kind {
                ReObjectKind::CharSequence { slots, .. } => Some(slots.as_slice()),
                _ => None,
            });
            for (b, raw_bone) in data.bones.iter().enumerate() {
                inv_binds.push(mat4_from_row_major_3x4(&raw_bone[0..48]));
                let rest_local = mat4_from_row_major_3x4(&raw_bone[48..96]);
                let parent = raw_bone[96] as i8;
                parents.push(parent);
                let (rest_s, rest_r, rest_t) = rest_local.to_scale_rotation_translation();
                let trs = if let Some(slot) = seq_slots.and_then(|sl| sl.get(b)) {
                    if let ReObjectKind::PRSTontroller { pos, rot, scale, .. } = &slot.kind {
                        let t = pos
                            .as_ref()
                            .and_then(|tr| eval_vec3_track(tr, 0.0))
                            .unwrap_or(rest_t);
                        let r = rot
                            .as_ref()
                            .and_then(|tr| eval_quat_track(tr, 0.0))
                            .unwrap_or(rest_r);
                        let s = scale
                            .as_ref()
                            .and_then(|tr| eval_vec3_track(tr, 0.0))
                            .unwrap_or(rest_s);
                        (s, r, t)
                    } else {
                        (rest_s, rest_r, rest_t)
                    }
                } else {
                    (rest_s, rest_r, rest_t)
                };
                base_trs.push(trs);
            }

            let bw = seq_obj
                .and_then(|s| compute_char_bone_worlds(&data.bones, s, 0.0));
            body_builder.push_toon_skinned(node, data, xf, mat.clone(), bw.as_deref());
            bone_worlds = bw;

            let corners: Vec<Vec2> = data
                .aux_vecs
                .iter()
                .map(|c| Vec2::new(c[1], c[2]))
                .collect();
            let mut bind_verts = Vec::with_capacity(data.vertices.len());
            for vb in &data.vertices {
                let p_raw = Vec3::new(
                    f32::from_le_bytes(vb[0..4].try_into().unwrap()),
                    f32::from_le_bytes(vb[4..8].try_into().unwrap()),
                    f32::from_le_bytes(vb[8..12].try_into().unwrap()),
                );
                let n_raw = Vec3::new(
                    f32::from_le_bytes(vb[12..16].try_into().unwrap()),
                    f32::from_le_bytes(vb[16..20].try_into().unwrap()),
                    f32::from_le_bytes(vb[20..24].try_into().unwrap()),
                );
                let b0 = u16::from_le_bytes([vb[24], vb[25]]);
                let b1 = u16::from_le_bytes([vb[26], vb[27]]);
                let w0 = f32::from_le_bytes(vb[28..32].try_into().unwrap());
                let w1 = f32::from_le_bytes(vb[32..36].try_into().unwrap());
                bind_verts.push((p_raw, n_raw, b0, b1, w0, w1));
            }
            let mut tri_corners = Vec::with_capacity(data.edges_or_faces.len() * 3);
            for face in &data.edges_or_faces {
                let u = |off: usize| u16::from_le_bytes([face[off], face[off + 1]]);
                let c_idx = [u(0), u(2), u(4)];
                let p_idx = [u(12), u(14), u(16)];
                if p_idx.iter().any(|&pi| (pi as usize) >= bind_verts.len()) {
                    continue;
                }
                for k in 0..3 {
                    let uv = corners.get(c_idx[k] as usize).copied().unwrap_or(Vec2::ZERO);
                    tri_corners.push((p_idx[k], uv));
                }
            }
            let base_color = mat
                .toon
                .as_ref()
                .filter(|t| t.base_color != 0)
                .map(|t| {
                    let mut c = unpack_d3d_color(t.base_color);
                    if c[3] == 0.0 {
                        c[3] = 1.0;
                    }
                    c
                })
                .unwrap_or([1.0, 1.0, 1.0, 1.0]);

            rig_out = Some(LiveCharacterRig {
                inv_binds,
                base_trs,
                parents,
                bind_verts,
                tri_corners,
                base_color,
                root_xf,
                normal_xf: xf.inverse().transpose(),
                mesh_xf: xf,
                face_local_xf: Mat4::IDENTITY,
                win_clip: None,
                lose_clip: None,
            });
            break;
        }
    }

    // Compile the `"face"` decal in head-bone-local space so it rides rigidly on bone 5!
    for child in &root_node.children {
        if let ReObjectKind::Relement(n) = &child.kind {
            if n.name.eq_ignore_ascii_case("face") {
                face_local_xf = local_matrix(n.rot_3x3, n.trans, n.scale);
                let mut fb = SceneBuilder {
                    name: "character_face".to_string(),
                    batches: Vec::new(),
                    toon_outlines: Vec::new(),
                    dummies: Vec::new(),
                    bounds_min: Vec3::splat(f32::INFINITY),
                    bounds_max: Vec3::splat(f32::NEG_INFINITY),
                    fog: None,
                };
                let mut f_mat = root_mat.clone();
                for prop in n.properties.iter().flatten() {
                    apply_property(&mut f_mat, prop);
                }
                if let Some(ft) = face_tex_name {
                    f_mat.texture_name = Some(ft.to_string());
                    f_mat.paint_blend = false;
                    f_mat.diffuse_color = [1.0, 1.0, 1.0, 1.0];
                    f_mat.alpha_blend = false;
                    f_mat.alpha_test = false;
                }
                for fc in &n.children {
                    fb.walk_obj(fc, Mat4::IDENTITY, &f_mat);
                }
                if !fb.batches.is_empty() {
                    face_scene = Some(CompiledScene {
                        name: fb.name,
                        batches: fb.batches,
                        toon_outlines: fb.toon_outlines,
                        dummies: fb.dummies,
                        bounds_min: if fb.bounds_min.x.is_finite() { fb.bounds_min } else { Vec3::ZERO },
                        bounds_max: if fb.bounds_max.x.is_finite() { fb.bounds_max } else { Vec3::ZERO },
                        fog: None,
                    });
                }
            }
        }
    }

    let _ = bone_worlds;
    let mut rig = rig_out?;
    rig.face_local_xf = face_local_xf;

    let body_scene = CompiledScene {
        name: body_builder.name,
        batches: body_builder.batches,
        toon_outlines: body_builder.toon_outlines,
        dummies: body_builder.dummies,
        bounds_min: if body_builder.bounds_min.x.is_finite() { body_builder.bounds_min } else { Vec3::ZERO },
        bounds_max: if body_builder.bounds_max.x.is_finite() { body_builder.bounds_max } else { Vec3::ZERO },
        fog: body_builder.fog,
    };
    Some((body_scene, face_scene, rig))
}

/// Exact 55-slot `KartSequence` node name table from `kartrider_unpacked.exe` (`0x5ac65c`).
/// Every transforming kart (`cotton7`, `saber6`, `Brutus_Z7`, etc.) binds `f00.1s`..`f03.1s`
/// slot `i` directly to the `Relement` named `KART_SEQ_SLOT_NAMES[i]`.
pub const KART_SEQ_SLOT_NAMES: [&str; 55] = [
    "mod0",
    "mod1", "mod1a", "mod1a1", "mod1a2", "mod1a3", "mod1a4",
    "mod1b", "mod1b1", "mod1b2", "mod1b3", "mod1b4",
    "mod1c", "mod1c1", "mod1c2",
    "mod1d", "mod1d1", "mod1d2",
    "mod2", "mod2a", "mod2a1", "mod2a2", "mod2a3", "mod2a4",
    "mod2b", "mod2b1", "mod2b2", "mod2b3", "mod2b4",
    "mod2c", "mod2c1", "mod2c2",
    "mod2d", "mod2d1", "mod2d2",
    "mod3", "mod3a", "mod3a1", "mod3b", "mod3b1",
    "mod4", "mod4a", "mod4a1", "mod4b", "mod4b1",
    "mod5", "mod5a", "mod5a1", "mod5b", "mod5b1",
    "mod6", "mod6a", "mod6a1", "mod6b", "mod6b1",
];

pub fn kart_seq_slot_index(name: &str) -> Option<usize> {
    KART_SEQ_SLOT_NAMES
        .iter()
        .position(|&s| s.eq_ignore_ascii_case(name))
}

/// One animated transformation module inside `kart/<name>/model.1s` (e.g. `cotton7` `mod1`, `mod1a`,
/// `mod1b`, `mod2`, `mod3`, `mod3a`, `mod3a1`, `mod3b`, `mod3b1`, `mod4`, `mod5`, `mod6`) driven
/// verbatim by `f00.1s` (idle visibility) and `f01.1s` (`KartSequence` pos/rot/scale/vis curves)!
#[derive(Debug, Clone)]
pub struct AnimatedKartModule {
    pub name: String,
    pub parent_mod: Option<usize>,
    /// Static transform between parent module (or kart root) and this module's animated TRS.
    pub pre_xf: Mat4,
    pub rest_trs: (Vec3, Quat, Vec3),
    pub pos_track: Option<KeyTrack>,
    pub rot_track: Option<KeyTrack>,
    pub scale_track: Option<KeyTrack>,
    pub vis_track: Option<KeyTrack>,
    pub idle_visible: bool,
    pub duration_ms: f32,
    pub scene: CompiledScene,
}

impl AnimatedKartModule {
    /// Evaluates this module's exact local transform and visibility at `time_ms` (`0..duration_ms`).
    pub fn eval_at(&self, time_ms: f32) -> (Mat4, bool) {
        let (rs, rr, rt) = self.rest_trs;
        let t = self
            .pos_track
            .as_ref()
            .and_then(|tr| eval_vec3_track(tr, time_ms))
            .unwrap_or(rt);
        let r = self
            .rot_track
            .as_ref()
            .and_then(|tr| eval_quat_track(tr, time_ms))
            .unwrap_or(rr);
        let s = self
            .scale_track
            .as_ref()
            .and_then(|tr| eval_vec3_track(tr, time_ms))
            .unwrap_or(rs);
        let vis = if time_ms <= 0.5 {
            self.idle_visible
        } else {
            self.vis_track
                .as_ref()
                .and_then(|tr| eval_vis_track(tr, time_ms))
                .unwrap_or(self.idle_visible)
        };
        let local = self.pre_xf * Mat4::from_scale_rotation_translation(s, r, t);
        (local, vis)
    }
}

/// Exhaust or booster nozzle anchor (`Port0..1`, `FirePort0..4`) preserving full orientation so
/// KartRider's native 3D `-Y` `booster.1s` meshes shoot straight out each opening nozzle.
#[derive(Debug, Clone)]
pub struct KartPortAnchor {
    pub name: String,
    pub parent_mod: Option<usize>,
    pub local_xf: Mat4,
    pub vis_track: Option<KeyTrack>,
    pub idle_visible: bool,
}

impl KartPortAnchor {
    pub fn is_visible_at(&self, time_ms: f32) -> bool {
        if time_ms <= 0.5 {
            self.idle_visible
        } else {
            self.vis_track
                .as_ref()
                .and_then(|tr| eval_vis_track(tr, time_ms))
                .unwrap_or(self.idle_visible)
        }
    }
}

/// Decomposed animated parts of a KartRider `ReKart` (`kart/<name>/model.1s`).
#[derive(Debug, Clone)]
pub struct CompiledKartParts {
    pub body: CompiledScene,
    /// Up to 4 spinning/steering wheels (`wheel0..3`: `(local_pivot, local_centered_scene)`).
    pub wheels: [Option<(Vec3, CompiledScene)>; 4],
    /// Steering wheel (`handle`: `(local_pivot, local_centered_scene)`).
    pub handle: Option<(Vec3, CompiledScene)>,
    /// Transforming booster modules (e.g. `cotton7` rear deck/hatch/booster pods/spoiler driven by `f00.1s`+`f01.1s`).
    pub transform_modules: Vec<AnimatedKartModule>,
    /// Duration of the `f01.1s` transformation animation in milliseconds (e.g. `666.0` for Cotton SR-X9).
    pub transform_duration_ms: f32,
    /// Character seat anchor in kart local space.
    pub seat_pos: Vec3,
    /// Closed / idle / mini-boost exhaust ports (`Port0..1`, e.g. `mod1c`, `mod1d`).
    pub exhaust_ports: Vec<KartPortAnchor>,
    /// Open / transformed N2O booster fire ports (`FirePort0..4`, e.g. `mod1a1..3`, `mod2a..b`).
    pub fire_ports: Vec<KartPortAnchor>,
    /// Rear left & rear right wheel ground contact points in kart local space for skid marks & sparks.
    pub rear_wheel_ground: [Vec3; 2],
    /// Vertical lift so lowest tire sits flush at `z = 0`.
    pub z_lift: f32,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    /// Static `ReKart.bbox` chassis bounds (`0x674d30`) before folding visual transform modules.
    pub phys_bounds_min: Vec3,
    pub phys_bounds_max: Vec3,
}

/// Splits a `ReKart` tree into static chassis + animated wheels/handle + optional transforming
/// booster modules (`f00.1s` + `f01.1s` `KartSequence`) + exact oriented exhaust/fire anchors.
pub fn compile_kart_parts(kart_obj: &ReObject, port_names: &[String]) -> CompiledKartParts {
    compile_kart_parts_with_transform(kart_obj, port_names, &[], None, None)
}

pub fn compile_kart_parts_with_transform(
    kart_obj: &ReObject,
    port_names: &[String],
    fire_port_names: &[String],
    idle_seq: Option<&ReObject>,
    open_seq: Option<&ReObject>,
) -> CompiledKartParts {
    let mut body_builder = SceneBuilder {
        name: "kart_body".to_string(),
        batches: Vec::new(),
        toon_outlines: Vec::new(),
        dummies: Vec::new(),
        bounds_min: Vec3::splat(f32::INFINITY),
        bounds_max: Vec3::splat(f32::NEG_INFINITY),
        fog: None,
    };

    let mut wheels: [Option<(Vec3, CompiledScene)>; 4] = [None, None, None, None];
    let mut wheel_pivots: [Option<Vec3>; 4] = [None; 4];
    let mut handle: Option<(Vec3, CompiledScene)> = None;
    let mut handle_pos: Option<Vec3> = None;
    let mut exhaust_ports: Vec<KartPortAnchor> = Vec::new();
    let mut fire_ports: Vec<KartPortAnchor> = Vec::new();
    let mut transform_modules: Vec<AnimatedKartModule> = Vec::new();
    let mut all_min = Vec3::splat(f32::INFINITY);
    let mut all_max = Vec3::splat(f32::NEG_INFINITY);

    struct SlotTrackData {
        pos: Option<KeyTrack>,
        rot: Option<KeyTrack>,
        scale: Option<KeyTrack>,
        vis: Option<KeyTrack>,
        idle_vis: bool,
        has_anim: bool,
    }

    let idle_slots = idle_seq.and_then(|s| match &s.kind {
        ReObjectKind::KartSequence { slots, .. } => Some(slots.as_slice()),
        _ => None,
    });
    let open_slots = open_seq.and_then(|s| match &s.kind {
        ReObjectKind::KartSequence { slots, .. } => Some(slots.as_slice()),
        _ => None,
    });

    let mut transform_duration_ms = 666.0f32;
    let slot_table: Vec<SlotTrackData> = if let Some(slots) = open_slots {
        let mut max_dur = 0.0f32;
        let mut out = Vec::with_capacity(slots.len());
        for (idx, (prs, vis_obj)) in slots.iter().enumerate() {
            let (pos, rot, scale) = match &prs.kind {
                ReObjectKind::PRSTontroller {
                    base,
                    pos,
                    rot,
                    scale,
                    ..
                } => {
                    if base.header[7] > 0 && base.header[7] < 60_000 {
                        max_dur = max_dur.max(base.header[7] as f32);
                    }
                    (pos.clone(), rot.clone(), scale.clone())
                }
                _ => (None, None, None),
            };
            let vis = match &vis_obj.kind {
                ReObjectKind::VisTontroller { base, keys } => {
                    if base.header[7] > 0 && base.header[7] < 60_000 {
                        max_dur = max_dur.max(base.header[7] as f32);
                    }
                    keys.clone()
                }
                _ => None,
            };
            let idle_vis = idle_slots
                .and_then(|is| is.get(idx))
                .and_then(|(_, iv)| match &iv.kind {
                    ReObjectKind::VisTontroller { keys: Some(k), .. } => eval_vis_track(k, 0.0),
                    _ => None,
                })
                .or_else(|| vis.as_ref().and_then(|k| eval_vis_track(k, 0.0)))
                .unwrap_or(true);
            let vis_changes = vis.as_ref().is_some_and(|tr| {
                tr.keys.iter().any(|k| matches!(k, TontrollerKey::Vis { visible: 0, .. }))
            });
            let has_anim = pos.is_some()
                || rot.is_some()
                || scale.is_some()
                || !idle_vis
                || vis_changes;
            out.push(SlotTrackData {
                pos,
                rot,
                scale,
                vis,
                idle_vis,
                has_anim,
            });
        }
        if max_dur >= 33.0 {
            transform_duration_ms = max_dur;
        }
        out
    } else {
        Vec::new()
    };

    fn node_has_mesh_descendant(obj: &ReObject) -> bool {
        match &obj.kind {
            ReObjectKind::ReToonRigid { .. }
            | ReObjectKind::ReTriList { .. }
            | ReObjectKind::ReTriStrip { .. }
            | ReObjectKind::ReBillboard(_) => true,
            ReObjectKind::Relement(n) | ReObjectKind::ReKart { node: n, .. } => {
                n.children.iter().any(node_has_mesh_descendant)
            }
            _ => false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_kart_node(
        obj: &ReObject,
        parent_xf: Mat4,
        parent_mod: Option<usize>,
        inherited: &MaterialState,
        body_builder: &mut SceneBuilder,
        transform_modules: &mut Vec<AnimatedKartModule>,
        exhaust_ports: &mut Vec<KartPortAnchor>,
        fire_ports: &mut Vec<KartPortAnchor>,
        port_names: &[String],
        fire_port_names: &[String],
        slot_table: &[SlotTrackData],
        duration_ms: f32,
    ) {
        let ReObjectKind::Relement(n) = &obj.kind else {
            // Direct mesh child inside a module or static chassis body
            if let Some(pm) = parent_mod {
                let mut mb = SceneBuilder {
                    name: transform_modules[pm].name.clone(),
                    batches: Vec::new(),
                    toon_outlines: Vec::new(),
                    dummies: Vec::new(),
                    bounds_min: Vec3::splat(f32::INFINITY),
                    bounds_max: Vec3::splat(f32::NEG_INFINITY),
                    fog: None,
                };
                mb.walk_obj(obj, parent_xf, inherited);
                if mb.bounds_min.x.is_finite() {
                    if !transform_modules[pm].scene.bounds_min.x.is_finite()
                        || transform_modules[pm].scene.batches.is_empty()
                    {
                        transform_modules[pm].scene.bounds_min = mb.bounds_min;
                        transform_modules[pm].scene.bounds_max = mb.bounds_max;
                    } else {
                        transform_modules[pm].scene.bounds_min =
                            transform_modules[pm].scene.bounds_min.min(mb.bounds_min);
                        transform_modules[pm].scene.bounds_max =
                            transform_modules[pm].scene.bounds_max.max(mb.bounds_max);
                    }
                }
                transform_modules[pm].scene.batches.extend(mb.batches);
                transform_modules[pm].scene.toon_outlines.extend(mb.toon_outlines);
            } else {
                body_builder.walk_obj(obj, parent_xf, inherited);
            }
            return;
        };

        let local_m = local_matrix(n.rot_3x3, n.trans, n.scale);
        let mut mat = inherited.clone();
        for prop in n.properties.iter().flatten() {
            apply_property(&mut mat, prop);
        }

        let slot_idx = kart_seq_slot_index(&n.name).filter(|&i| i > 0);
        let slot_data = slot_idx.and_then(|i| slot_table.get(i));

        // Record FirePort0..4 anchors relative to their owning animated module with full orientation!
        if fire_port_names
            .iter()
            .any(|fp| !fp.is_empty() && n.name.eq_ignore_ascii_case(fp))
        {
            fire_ports.push(KartPortAnchor {
                name: n.name.clone(),
                parent_mod,
                local_xf: parent_xf * local_m,
                vis_track: slot_data.and_then(|sd| sd.vis.clone()),
                idle_visible: slot_data.map(|sd| sd.idle_vis).unwrap_or(false),
            });
        }

        // Record closed/idle exhaust ports (`Port0..1`, e.g. `mod1c`, `mod1d`) with full orientation!
        if port_names
            .iter()
            .any(|pn| !pn.is_empty() && n.name.eq_ignore_ascii_case(pn))
            || n.name.eq_ignore_ascii_case("port0")
            || n.name.eq_ignore_ascii_case("port1")
            || n.name.eq_ignore_ascii_case("booster0")
            || n.name.eq_ignore_ascii_case("booster1")
        {
            exhaust_ports.push(KartPortAnchor {
                name: n.name.clone(),
                parent_mod,
                local_xf: parent_xf * local_m,
                vis_track: slot_data.and_then(|sd| sd.vis.clone()),
                idle_visible: slot_data.map(|sd| sd.idle_vis).unwrap_or(true),
            });
        }

        // Any named `mod*` node (`slot 1..54`) with mesh geometry and animation/visibility tracks
        // becomes an independent `AnimatedKartModule` inheriting its exact `f00.1s`+`f01.1s` curves!
        if let Some(sd) = slot_data {
            if sd.has_anim && node_has_mesh_descendant(obj) {
                let my_idx = transform_modules.len();
                let rest_trs = local_m.to_scale_rotation_translation();
                transform_modules.push(AnimatedKartModule {
                    name: n.name.clone(),
                    parent_mod,
                    pre_xf: parent_xf,
                    rest_trs,
                    pos_track: sd.pos.clone(),
                    rot_track: sd.rot.clone(),
                    scale_track: sd.scale.clone(),
                    vis_track: sd.vis.clone(),
                    idle_visible: sd.idle_vis,
                    duration_ms,
                    scene: CompiledScene {
                        name: n.name.clone(),
                        batches: Vec::new(),
                        toon_outlines: Vec::new(),
                        dummies: Vec::new(),
                        bounds_min: Vec3::ZERO,
                        bounds_max: Vec3::ZERO,
                        fog: None,
                    },
                });
                for c in &n.children {
                    walk_kart_node(
                        c,
                        Mat4::IDENTITY,
                        Some(my_idx),
                        &mat,
                        body_builder,
                        transform_modules,
                        exhaust_ports,
                        fire_ports,
                        port_names,
                        fire_port_names,
                        slot_table,
                        duration_ms,
                    );
                }
                return;
            }
        }

        let xf = parent_xf * local_m;
        for c in &n.children {
            walk_kart_node(
                c,
                xf,
                parent_mod,
                &mat,
                body_builder,
                transform_modules,
                exhaust_ports,
                fire_ports,
                port_names,
                fire_port_names,
                slot_table,
                duration_ms,
            );
        }
    }

    let inherited = MaterialState::default();
    if let ReObjectKind::ReKart { node, .. } = &kart_obj.kind {
        let (root_xf, root_mat) = body_builder.enter_node(node, Mat4::IDENTITY, &inherited);
        for child in &node.children {
            let child_name = match &child.kind {
                ReObjectKind::Relement(n) | ReObjectKind::ReToonRigid { node: n, .. } => {
                    Some(n.name.as_str())
                }
                _ => None,
            };
            let wheel_idx = match child_name.map(|s| s.to_ascii_lowercase()).as_deref() {
                Some("wheel0") => Some(0usize),
                Some("wheel1") => Some(1),
                Some("wheel2") => Some(2),
                Some("wheel3") => Some(3),
                _ => None,
            };
            if let Some(wi) = wheel_idx {
                if let ReObjectKind::Relement(wn) = &child.kind {
                    let w_xf = root_xf * local_matrix(wn.rot_3x3, wn.trans, wn.scale);
                    let pivot = w_xf.transform_point3(Vec3::ZERO);
                    wheel_pivots[wi] = Some(pivot);
                    let mut wb = SceneBuilder {
                        name: wn.name.clone(),
                        batches: Vec::new(),
                        toon_outlines: Vec::new(),
                        dummies: Vec::new(),
                        bounds_min: Vec3::splat(f32::INFINITY),
                        bounds_max: Vec3::splat(f32::NEG_INFINITY),
                        fog: None,
                    };
                    let mut w_mat = root_mat.clone();
                    for prop in wn.properties.iter().flatten() {
                        apply_property(&mut w_mat, prop);
                    }
                    let rot_only = Mat4::from_mat3(Mat3::from_mat4(w_xf));
                    for wc in &wn.children {
                        wb.walk_obj(wc, rot_only, &w_mat);
                    }
                    if !wb.batches.is_empty() {
                        if wb.bounds_min.x.is_finite() {
                            all_min = all_min.min(pivot + wb.bounds_min);
                            all_max = all_max.max(pivot + wb.bounds_max);
                        }
                        let wscene = CompiledScene {
                            name: wb.name,
                            batches: wb.batches,
                            toon_outlines: wb.toon_outlines,
                            dummies: wb.dummies,
                            bounds_min: if wb.bounds_min.x.is_finite() { wb.bounds_min } else { Vec3::ZERO },
                            bounds_max: if wb.bounds_max.x.is_finite() { wb.bounds_max } else { Vec3::ZERO },
                            fog: None,
                        };
                        wheels[wi] = Some((pivot, wscene));
                    }
                }
            } else if child_name.is_some_and(|s| s.eq_ignore_ascii_case("handle")) {
                if let ReObjectKind::Relement(hn) = &child.kind {
                    let h_xf = root_xf * local_matrix(hn.rot_3x3, hn.trans, hn.scale);
                    let pivot = h_xf.transform_point3(Vec3::ZERO);
                    handle_pos = Some(pivot);
                    let mut hb = SceneBuilder {
                        name: hn.name.clone(),
                        batches: Vec::new(),
                        toon_outlines: Vec::new(),
                        dummies: Vec::new(),
                        bounds_min: Vec3::splat(f32::INFINITY),
                        bounds_max: Vec3::splat(f32::NEG_INFINITY),
                        fog: None,
                    };
                    let mut h_mat = root_mat.clone();
                    for prop in hn.properties.iter().flatten() {
                        apply_property(&mut h_mat, prop);
                    }
                    let rot_only = Mat4::from_mat3(Mat3::from_mat4(h_xf));
                    for hc in &hn.children {
                        hb.walk_obj(hc, rot_only, &h_mat);
                    }
                    if !hb.batches.is_empty() {
                        let hscene = CompiledScene {
                            name: hb.name,
                            batches: hb.batches,
                            toon_outlines: hb.toon_outlines,
                            dummies: hb.dummies,
                            bounds_min: if hb.bounds_min.x.is_finite() { hb.bounds_min } else { Vec3::ZERO },
                            bounds_max: if hb.bounds_max.x.is_finite() { hb.bounds_max } else { Vec3::ZERO },
                            fog: None,
                        };
                        handle = Some((pivot, hscene));
                    }
                }
            } else {
                walk_kart_node(
                    child,
                    root_xf,
                    None,
                    &root_mat,
                    &mut body_builder,
                    &mut transform_modules,
                    &mut exhaust_ports,
                    &mut fire_ports,
                    port_names,
                    fire_port_names,
                    &slot_table,
                    transform_duration_ms,
                );
            }
        }
    } else {
        body_builder.walk_obj(kart_obj, Mat4::IDENTITY, &inherited);
    }

    if body_builder.bounds_min.x.is_finite() {
        all_min = all_min.min(body_builder.bounds_min);
        all_max = all_max.max(body_builder.bounds_max);
    }
    // Fold idle-visible `transform_modules` bounds into `all_min`/`all_max` so `z_lift` &
    // `GoPlayKart::set_chassis_extents` reflect the complete closed kart envelope!
    {
        let mut idle_xfs: Vec<(Mat4, bool)> = Vec::with_capacity(transform_modules.len());
        for m in &transform_modules {
            let (loc, vis) = m.eval_at(0.0);
            let (world, world_vis) = match m.parent_mod {
                Some(pi) if pi < idle_xfs.len() => (idle_xfs[pi].0 * loc, idle_xfs[pi].1 && vis),
                _ => (loc, vis),
            };
            idle_xfs.push((world, world_vis));
            if world_vis && !m.scene.batches.is_empty() {
                for b in &m.scene.batches {
                    for v in &b.vertices {
                        let wp = world.transform_point3(Vec3::from_array(v.pos));
                        all_min = all_min.min(wp);
                        all_max = all_max.max(wp);
                    }
                }
            }
        }
    }
    if !all_min.x.is_finite() {
        all_min = Vec3::new(-0.9, -1.0, 0.0);
        all_max = Vec3::new(0.9, 1.1, 1.0);
    }

    // `0x674d30` derives wheel/chassis collision half-extents directly from the static
    // `ReKart` node bounding box, excluding animated booster transform modules (`f00`/`f01`).
    let (phys_bounds_min, phys_bounds_max) = match &kart_obj.kind {
        ReObjectKind::ReKart {
            bbox_min, bbox_max, ..
        } => {
            let bmin = Vec3::from_array(*bbox_min);
            let bmax = Vec3::from_array(*bbox_max);
            if bmin.is_finite() && bmax.is_finite() && bmax.x > bmin.x && bmax.y > bmin.y {
                (bmin, bmax)
            } else {
                (all_min, all_max)
            }
        }
        _ => (all_min, all_max),
    };

    let z_lift = (-all_min.z).clamp(0.0, 0.75);

    if exhaust_ports.is_empty() {
        let rear_y = all_max.y.clamp(0.85, 1.40);
        let port_z = (all_min.z + (all_max.z - all_min.z) * 0.45).clamp(0.32, 0.65);
        // 180° around Z orients native `-Y` booster mesh rearward (`+Y`).
        let rear_rot = Mat4::from_rotation_z(std::f32::consts::PI);
        exhaust_ports.push(KartPortAnchor {
            name: "port0_fallback".to_string(),
            parent_mod: None,
            local_xf: Mat4::from_translation(Vec3::new(0.36, rear_y, port_z)) * rear_rot,
            vis_track: None,
            idle_visible: true,
        });
        exhaust_ports.push(KartPortAnchor {
            name: "port1_fallback".to_string(),
            parent_mod: None,
            local_xf: Mat4::from_translation(Vec3::new(-0.36, rear_y, port_z)) * rear_rot,
            vis_track: None,
            idle_visible: true,
        });
    }

    // Authentic KartRider cockpit seating (`ReKart` child[6] `"seat"` dummy, e.g. `(0, -0.136, +0.349)`
    // on Cotton SR-X9): positions the driver snug inside the cockpit directly behind the steering
    // wheel with the curved black seat backrest visible under the helmet and yellow `mod6` side pods
    // flanking the lower helmet edges, matching `verify_town_drive.png` & `verify_town_start.png`!
    let mut seat_dummy_pos: Option<Vec3> = None;
    if let ReObjectKind::ReKart { node, .. } = &kart_obj.kind {
        for child in &node.children {
            if let ReObjectKind::Relement(n) = &child.kind {
                if n.children.is_empty()
                    && (n.name.is_empty() || n.name.eq_ignore_ascii_case("seat"))
                    && n.trans[2] > 0.10
                    && n.trans[2] < 0.70
                {
                    seat_dummy_pos = Some(Vec3::from_array(n.trans));
                    break;
                }
            }
        }
    }
    // Original client (`0x008b38c0` `ReKart`) mounts `ReCharacter` directly onto `"seat"` (`sp`)
    // without lowering or shrinking (`cotton7` seat z = 0.34905 m, putting Dao's head/shoulders cleanly
    // above the `mod6` rear shoulder pods and aligning hands with `handle` at z = 0.566 m).
    let seat_pos = if let Some(sp) = seat_dummy_pos {
        sp
    } else if let Some(hp) = handle_pos {
        Vec3::new(0.0, hp.y + 0.31, (hp.z - 0.22).max(0.28))
    } else {
        Vec3::new(0.0, -0.13, 0.34)
    };

    let rear_l = wheel_pivots[3]
        .map(|p| Vec3::new(p.x, p.y + 0.22, all_min.z + 0.08))
        .unwrap_or_else(|| Vec3::new(0.62, all_max.y * 0.55, all_min.z + 0.08));
    let rear_r = wheel_pivots[2]
        .map(|p| Vec3::new(p.x, p.y + 0.22, all_min.z + 0.08))
        .unwrap_or_else(|| Vec3::new(-0.62, all_max.y * 0.55, all_min.z + 0.08));

    let body = CompiledScene {
        name: body_builder.name,
        batches: body_builder.batches,
        toon_outlines: body_builder.toon_outlines,
        dummies: body_builder.dummies,
        bounds_min: if body_builder.bounds_min.x.is_finite() { body_builder.bounds_min } else { all_min },
        bounds_max: if body_builder.bounds_max.x.is_finite() { body_builder.bounds_max } else { all_max },
        fog: body_builder.fog,
    };

    CompiledKartParts {
        body,
        wheels,
        handle,
        transform_modules,
        transform_duration_ms,
        seat_pos,
        exhaust_ports,
        fire_ports,
        rear_wheel_ground: [rear_l, rear_r],
        z_lift,
        bounds_min: all_min,
        bounds_max: all_max,
        phys_bounds_min,
        phys_bounds_max,
    }
}

pub(crate) fn should_render_visual(node: &ReNode) -> bool {
    // `visual_flags`: bit 0 or 0x1 can mark hidden/helper visuals in some assets; inspect empirically.
    let _ = node.visual_flags;
    true
}

fn unroll_tristrip(raw: &[u16], vert_len: usize) -> Vec<u32> {
    let mut out = Vec::new();
    for i in 0..raw.len().saturating_sub(2) {
        let (a, b, c) = if i % 2 == 0 {
            (raw[i], raw[i + 1], raw[i + 2])
        } else {
            (raw[i + 1], raw[i], raw[i + 2])
        };
        if a == b || b == c || a == c {
            continue;
        }
        if (a as usize) < vert_len && (b as usize) < vert_len && (c as usize) < vert_len {
            out.push(a as u32);
            out.push(b as u32);
            out.push(c as u32);
        }
    }
    out
}

fn unpack_d3d_color(bgra: u32) -> [f32; 4] {
    let a = ((bgra >> 24) & 0xff) as f32 / 255.0;
    let r = ((bgra >> 16) & 0xff) as f32 / 255.0;
    let g = ((bgra >> 8) & 0xff) as f32 / 255.0;
    let b = (bgra & 0xff) as f32 / 255.0;
    [r, g, b, a]
}

pub(crate) fn apply_property(mat: &mut MaterialState, prop: &ReObject) {
    match &prop.kind {
        ReObjectKind::TexProperty(tp) => {
            if tp.texture_name.is_some() {
                mat.texture_name = tp.texture_name.clone();
            }
            mat.wrap_u = tp.wrap_u;
            mat.wrap_v = tp.wrap_v;
            if tp
                .extra_xml
                .as_ref()
                .is_some_and(|x| x.children.iter().any(|c| c.name.eq_ignore_ascii_case("road")))
            {
                mat.road_surface = true;
            }
        }
        ReObjectKind::AlphaProperty(AlphaPropData {
            blend_enable,
            src_blend,
            dst_blend,
            test_enable,
            test_ref,
            test_func_or_flag,
        }) => {
            mat.alpha_blend = *blend_enable != 0;
            mat.src_blend = *src_blend;
            mat.dst_blend = *dst_blend;
            mat.alpha_test = *test_enable != 0;
            // Per `1s_AlphaProperty_0x884db0.json`: +0x18 (u32) is D3DRS_ALPHAFUNC, +0x1c (u8) is D3DRS_ALPHAREF.
            let _test_func = *test_ref;
            mat.alpha_ref = *test_func_or_flag;
        }
        ReObjectKind::BackFaceProperty(mode) => {
            mat.cull_mode = *mode;
        }
        ReObjectKind::ZBufProperty { func, write_enable } => {
            mat.z_func = *func;
            mat.z_write = *write_enable != 0;
        }
        ReObjectKind::MtlProperty(MtlPropData { f1, f2, f3, f4, .. }) => {
            // Check ambient/diffuse usage after verifying MtlProperty field order.
            let _ = (f1, f2, f3, f4);
        }
        ReObjectKind::FogProperty(fg) => {
            mat.fog = Some(fg.clone());
        }
        ReObjectKind::ToonProperty(tn) => {
            mat.toon = Some(tn.clone());
        }
        ReObjectKind::WireProperty(w) => {
            mat.wire = *w != 0;
        }
        _ => {}
    }
}

/// Extract the local translation of a `ToMovableObject` root visual node, if present.
pub(crate) fn movable_root_trans(obj: &ReObject) -> Option<[f32; 3]> {
    match &obj.kind {
        ReObjectKind::Relement(n)
        | ReObjectKind::ReBillboard(n)
        | ReObjectKind::ReCharacter(n)
        | ReObjectKind::RePet2(n)
        | ReObjectKind::ReTriList { node: n, .. }
        | ReObjectKind::ReTriStrip { node: n, .. }
        | ReObjectKind::ReToonRigid { node: n, .. }
        | ReObjectKind::ReToonSkinned { node: n, .. } => Some(n.trans),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kr_rho::{Vfs, parse_reobject};

    #[test]
    fn compiles_seated_character_and_brutus_z7_animated_parts() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.is_dir() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("open data dir");
        let seq = parse_reobject(&vfs.read("KartRider/character/common/f00.1s").unwrap()).unwrap();
        for (ch, paint) in [
            ("dao", [0.14, 0.42, 0.94, 1.0]),
            ("bazzi", [0.92, 0.18, 0.22, 1.0]),
            ("dizni", [0.95, 0.36, 0.66, 1.0]),
            ("marid", [0.90, 0.22, 0.48, 1.0]),
        ] {
            let obj = parse_reobject(&vfs.read(&format!("KartRider/character/{ch}/model.1s")).unwrap()).unwrap();
            let bind_sc = compile_character_scene(&obj, None, 0.0, Some("f00.png"), paint, Mat4::IDENTITY);
            let posed_sc = compile_character_scene(&obj, Some(&seq), 0.0, Some("f00.png"), paint, Mat4::IDENTITY);
            println!(
                "{ch}: bind_bb={:?}..{:?} posed_bb={:?}..{:?} batches={}",
                bind_sc.bounds_min, bind_sc.bounds_max, posed_sc.bounds_min, posed_sc.bounds_max, posed_sc.batches.len()
            );
            assert!(!posed_sc.batches.is_empty());
            assert!(posed_sc.batches[0].material.paint_blend);
            assert!(posed_sc.bounds_max.z > 0.4 && posed_sc.bounds_max.z < 2.2);
        }

        let kart_obj = parse_reobject(&vfs.read("KartRider/kart/Brutus_Z7/model.1s").unwrap()).unwrap();
        let parts = compile_kart_parts(
            &kart_obj,
            &["mod1a1".into(), "mod1a2".into(), "mod1a3".into()],
        );
        println!(
            "Brutus_Z7: seat={:?} ports={:?} rear_ground={:?} z_lift={:.3} wheels={:?} handle={:?}",
            parts.seat_pos,
            parts.exhaust_ports,
            parts.rear_wheel_ground,
            parts.z_lift,
            parts.wheels.iter().map(|w| w.as_ref().map(|(p, s)| (*p, s.batches.len()))).collect::<Vec<_>>(),
            parts.handle.as_ref().map(|(p, _)| *p)
        );
        assert!(!parts.body.batches.is_empty());
        assert!(!parts.exhaust_ports.is_empty());
    }

    #[test]
    fn cotton7_transform_modules_and_dao_bone_hierarchy() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.is_dir() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        let dao = parse_reobject(&vfs.read("KartRider/character/dao/model.1s").unwrap()).unwrap();
        let seq = parse_reobject(&vfs.read("KartRider/character/common/f00.1s").unwrap()).unwrap();
        if let ReObjectKind::ReCharacter(root) = &dao.kind {
            for ch in &root.children {
                if let ReObjectKind::ReToonSkinned { data, .. } = &ch.kind {
                    let bw = compute_char_bone_worlds(&data.bones, &seq, 0.0).unwrap();
                    for (i, b) in data.bones.iter().enumerate() {
                        let parent = b[96] as i8;
                        let p = bw[i].transform_point3(Vec3::ZERO);
                        println!("dao bone[{i:02}] parent={parent:3} world_pos=({:.3}, {:.3}, {:.3})", p.x, p.y, p.z);
                    }
                }
            }
        }
        let c7 = parse_reobject(&vfs.read("KartRider/kart/cotton7/model.1s").unwrap()).unwrap();
        fn dump_nodes(obj: &ReObject, depth: usize) {
            let (kind_tag, node) = match &obj.kind {
                ReObjectKind::ReKart { node, .. } => ("ReKart", node),
                ReObjectKind::Relement(node) => ("Relement", node),
                ReObjectKind::ReToonRigid { node, .. } => ("ReToonRigid", node),
                ReObjectKind::ReTriList { node, .. } => ("ReTriList", node),
                ReObjectKind::ReTriStrip { node, .. } => ("ReTriStrip", node),
                _ => return,
            };
            if depth <= 3 {
                println!(
                    "{:indent$}{kind_tag} '{}' t=({:.3},{:.3},{:.3}) ch={}",
                    "",
                    node.name,
                    node.trans[0],
                    node.trans[1],
                    node.trans[2],
                    node.children.len(),
                    indent = depth * 2
                );
            }
            for c in &node.children {
                dump_nodes(c, depth + 1);
            }
        }
        dump_nodes(&c7, 0);

        let c7_f00 = parse_reobject(&vfs.read("KartRider/kart/cotton7/f00.1s").unwrap()).unwrap();
        let c7_f01 = parse_reobject(&vfs.read("KartRider/kart/cotton7/f01.1s").unwrap()).unwrap();
        let parts = compile_kart_parts_with_transform(
            &c7,
            &["mod1c".into(), "mod1d".into()],
            &[
                "mod1a1".into(),
                "mod1a2".into(),
                "mod1a3".into(),
                "mod2a".into(),
                "mod2b".into(),
            ],
            Some(&c7_f00),
            Some(&c7_f01),
        );
        assert!(
            parts.transform_modules.len() >= 12,
            "expected all 12 Cotton SR-X9 modules, got {}",
            parts.transform_modules.len()
        );
        assert_eq!(parts.exhaust_ports.len(), 2, "expected Port0..1 (mod1c/mod1d)");
        assert_eq!(parts.fire_ports.len(), 5, "expected FirePort0..4 (mod1a1..3, mod2a..b)");

        let find_mod = |name: &str| {
            parts
                .transform_modules
                .iter()
                .position(|m| m.name.eq_ignore_ascii_case(name))
                .unwrap_or_else(|| panic!("missing module {name}"))
        };
        let eval_world = |time_ms: f32| -> Vec<(Mat4, bool)> {
            let mut out: Vec<(Mat4, bool)> = Vec::with_capacity(parts.transform_modules.len());
            for m in &parts.transform_modules {
                let (loc, vis) = m.eval_at(time_ms);
                assert!(loc.is_finite(), "NaN/Inf transform on {} at {time_ms}ms", m.name);
                let (w, wv) = match m.parent_mod {
                    Some(pi) => (out[pi].0 * loc, out[pi].1 && vis),
                    None => (loc, vis),
                };
                out.push((w, wv));
            }
            out
        };
        let idle = eval_world(0.0);
        let open = eval_world(parts.transform_duration_ms);
        // Idle visibility: rear deck (`mod1`, `mod1a`, `mod1b`), front (`mod3`), spoiler (`mod6`) MUST be visible;
        // upper booster pod (`mod2`), side pods (`mod4`, `mod5`) MUST be hidden at idle!
        for vis_idle in ["mod1", "mod1a", "mod1b", "mod3", "mod6"] {
            assert!(idle[find_mod(vis_idle)].1, "{vis_idle} must be visible at idle!");
        }
        for hid_idle in ["mod2", "mod3a", "mod3b", "mod4", "mod5"] {
            assert!(!idle[find_mod(hid_idle)].1, "{hid_idle} must be hidden at idle!");
            assert!(open[find_mod(hid_idle)].1, "{hid_idle} must be visible when open!");
        }
        // Verify FirePort0 (`mod1a1`) rotated by `mod1`'s +90° X flip points its local `-Y` axis
        // straight rearward (`+Y` in kart local coordinates)!
        let fp0 = &parts.fire_ports[0];
        let fp0_world = open[fp0.parent_mod.unwrap()].0 * fp0.local_xf;
        let jet_dir = fp0_world.transform_vector3(Vec3::NEG_Y).normalize();
        assert!(
            jet_dir.y > 0.95,
            "expected open FirePort0 jet direction along +Y rearward, got {jet_dir:?}"
        );
        assert!(!fp0.is_visible_at(0.0), "FirePort0 must be off at idle");
        assert!(fp0.is_visible_at(parts.transform_duration_ms), "FirePort0 must be on when open");
        let phys_hw = (parts.phys_bounds_max.x - parts.phys_bounds_min.x) * 0.5;
        let phys_hl = (parts.phys_bounds_max.y - parts.phys_bounds_min.y) * 0.5;
        assert!(
            (phys_hw - 0.839).abs() < 0.01 && (phys_hl - 1.167).abs() < 0.01,
            "expected Cotton7 static ReKart.bbox extents ~ (0.839, 1.167), got ({phys_hw:.4}, {phys_hl:.4})"
        );
    }

    #[test]
    fn all_installed_track_scenes_compile_and_have_preview_assets() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.is_dir() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        let mut folders: Vec<String> = Vec::new();
        for p in vfs.packs() {
            let pref = p.meta.vfs_prefix.trim_end_matches('/');
            if let Some(rest) = pref.strip_prefix("KartRider/track/") {
                if !rest.eq_ignore_ascii_case("common") && !rest.is_empty() {
                    folders.push(rest.to_string());
                }
            }
        }
        folders.sort();
        folders.dedup();
        let mut compiled = 0usize;
        let mut with_card = 0usize;
        let mut with_thumb = 0usize;
        let mut with_minimap = 0usize;
        let mut parse_errs = Vec::new();
        for f in &folders {
            let bytes = match vfs
                .read(&format!("KartRider/track/{f}/track.1s"))
                .or_else(|_| vfs.read(&format!("KartRider/track/{f}/track_cn.1s")))
            {
                Ok(b) => b,
                Err(_) => continue,
            };
            let root = match parse_reobject(&bytes) {
                Ok(r) => r,
                Err(e) => {
                    parse_errs.push(format!("{f}: parse_reobject: {e}"));
                    continue;
                }
            };
            let mut sc = compile_scene(&root, Mat4::IDENTITY);
            sc.merge_static_batches();
            assert!(
                !sc.batches.is_empty(),
                "track {f} produced zero render batches"
            );
            compiled += 1;
            if vfs.read(&format!("KartRider/track/{f}/xt_trackCard.png")).is_ok() {
                with_card += 1;
            }
            if vfs.read(&format!("KartRider/track/{f}/xt_trackThumb.png")).is_ok() {
                with_thumb += 1;
            }
            if vfs.read(&format!("KartRider/track/{f}/xt_minimap.png")).is_ok() {
                with_minimap += 1;
            }
        }
        eprintln!(
            "render track audit: compiled={compiled} with_card={with_card} with_thumb={with_thumb} with_minimap={with_minimap} parse_errs={}",
            parse_errs.len()
        );
        assert!(parse_errs.is_empty(), "track parse errors: {parse_errs:?}");
        assert!(compiled >= 140, "expected >=140 compiled tracks, got {compiled}");
    }

    #[test]
    fn audits_finish_clips_f49_and_f50() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.is_dir() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        let dao = parse_reobject(&vfs.read("KartRider/character/dao/model.1s").unwrap()).unwrap();
        let bones = if let ReObjectKind::ReCharacter(root) = &dao.kind {
            root.children
                .iter()
                .find_map(|ch| match &ch.kind {
                    ReObjectKind::ReToonSkinned { data, .. } => Some(data.bones.clone()),
                    _ => None,
                })
                .unwrap()
        } else {
            panic!("no ReCharacter");
        };
        let f49 = parse_reobject(&vfs.read("KartRider/character/common/f49.1s").unwrap()).unwrap();
        let clip49 = CharacterClip::from_reobject(&f49).expect("f49 clip");
        assert_eq!(clip49.face_idx, 1, "f49 WIN clip must select face f01");
        let bw_r = compute_char_bone_worlds(&bones, &f49, 500.0).unwrap();
        let bw_l = compute_char_bone_worlds(&bones, &f49, 2000.0).unwrap();
        assert!(bw_r[14].transform_point3(Vec3::ZERO).z > 0.70, "f49 must raise right arm cheering");
        assert!(bw_l[9].transform_point3(Vec3::ZERO).z > 0.70, "f49 must raise left arm cheering");

        let f50 = parse_reobject(&vfs.read("KartRider/character/common/f50.1s").unwrap()).unwrap();
        let clip50 = CharacterClip::from_reobject(&f50).expect("f50 clip");
        assert_eq!(clip50.face_idx, 3, "f50 LOSE clip must select face f03");
        let bw_sad = compute_char_bone_worlds(&bones, &f50, 750.0).unwrap();
        assert!(bw_sad[5].transform_vector3(Vec3::NEG_Y).z > 0.55, "f50 must tilt head down in defeat");
    }

    #[test]
    fn toon_rigid_skips_unflagged_open_boundary_floor_triangles_on_bikes() {
        let data_dir = kr_rho::default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("vfs");
        for folder in ["scooter", "bike1", "bike3", "bike10", "bike20", "bike25", "whiteAngel"] {
            let bytes = vfs
                .read(&format!("KartRider/kart/{folder}/model.1s"))
                .expect("read bike model.1s");
            let obj = parse_reobject(&bytes).expect("parse bike model.1s");
            let parts = compile_kart_parts(&obj, &[]);
            // Real body outlines must still be rich and crisp...
            let total_ol: usize = parts.body.toon_outlines.iter().map(|o| o.vertices.len()).sum();
            assert!(total_ol > 500, "{folder}: expected rich body toon outlines, got {total_ol}");
            // ...but the isolated #FF00FF width-padding floor triangles (`adj == [0xffff; 3]`,
            // `face[19] == 0`) sitting at `|x| > 0.60, z < 0.24` must emit ZERO outline vertices!
            if matches!(folder, "scooter" | "bike10" | "bike20" | "bike25" | "whiteAngel") {
                for ol in &parts.body.toon_outlines {
                    for v in &ol.vertices {
                        assert!(
                            !(v.pos[0].abs() > 0.60 && v.pos[2] < 0.24),
                            "{folder} emitted phantom floor outline at {:?}",
                            v.pos
                        );
                    }
                }
            }
        }
    }
}

/// True when a batch is a floor: at least `FLOOR_MIN_UP_FRACTION` of its triangle area faces straight
/// up or down (`|n.z| >= 0.8`). Only such `<road>`-tagged translucent pieces are drawn first as floors;
/// the same tag also sits on fences, glass, waterfalls and rails, which keep the distance sort.
pub fn is_floor_batch(vertices: &[MeshVertex], indices: &[u32]) -> bool {
    const FLOOR_MIN_UP_FRACTION: f32 = 0.9;
    let (mut up, mut total) = (0.0f32, 0.0f32);
    for t in indices.chunks_exact(3) {
        let (Some(a), Some(b), Some(c)) = (
            vertices.get(t[0] as usize),
            vertices.get(t[1] as usize),
            vertices.get(t[2] as usize),
        ) else {
            continue;
        };
        let (a, b, c) = (
            Vec3::from_array(a.pos),
            Vec3::from_array(b.pos),
            Vec3::from_array(c.pos),
        );
        let n = (b - a).cross(c - a);
        let area2 = n.length();
        if area2 <= 1e-8 {
            continue;
        }
        total += area2;
        if (n.z / area2).abs() >= 0.8 {
            up += area2;
        }
    }
    total > 0.0 && up / total >= FLOOR_MIN_UP_FRACTION
}

/// Textures that carry the `<road>` tag but are not a drivable road surface (water, fog, smoke, glows,
/// shadows, invisible trigger plates), which must keep the normal translucent sort.
pub fn is_non_road_surface_texture(tex: &str) -> bool {
    const NOT_ROAD: [&str; 25] = [
        // effects and environment
        "transparency", "water", "sea", "fog", "smoke", "cloud", "fire", "light", "glow", "shadow",
        "그림자", "사라져버려", "빛", "icicle", "gost",
        // props
        "rail", "fence", "glas",
        // pads and painted markings that lie ON the road and must draw after it
        "booster", "부스터", "jump", "점프", "arrow", "화살", "방향표시",
    ];
    let t = tex.to_ascii_lowercase();
    NOT_ROAD.iter().any(|w| t.contains(w))
}

/// Translucent `<road>` floors with an authored sort bias above this (rails, glows, water effects at
/// 9000+) keep their authored order instead of being drawn first.
pub const ALPHA_ROAD_MAX_SORT_BIAS: f32 = 6000.0;

/// A translucent, drivable road piece: alpha-blended, `<road>`-tagged, flat, not an effect/pad/marking.
/// These are drawn before every other translucent mesh (see [`translucent_draw_rank`]), because they
/// are the floor that boost/jump pads, chevrons, decals and shadows lie on.
pub fn is_translucent_road_floor(batch: &DrawBatch) -> bool {
    let m = &batch.material;
    let additive = m.dst_blend == 2;
    let multiply = m.src_blend == 1 && m.dst_blend == 3;
    m.alpha_blend
        && m.road_surface
        && m.sort_bias <= ALPHA_ROAD_MAX_SORT_BIAS
        && !m.depth_prepass
        && !m.is_decal
        && !additive
        && !multiply
        && !batch.billboard_mode
        && !batch.name.starts_with("fx_")
        && !m.texture_name.as_deref().is_some_and(is_non_road_surface_texture)
        && is_floor_batch(&batch.vertices, &batch.indices)
}

/// Substrings of textures that are road-surface decorations — boost / jump pad assemblies
/// (`부스터존발판` footplate, `부스터존` zone frame + rotating `B` cube, `점프존발판`, `점프존1`,
/// chevrons / direction stencils) — rather than a drivable road surface.
pub const SURFACE_OVERLAY_KEYWORDS: [&str; 7] =
    ["booster", "부스터", "jump", "점프", "arrow", "화살", "방향표시"];

/// A translucent road-surface overlay: a boost / jump pad assembly (footplate, zone frame, `B` cube,
/// chevron / direction stencil) whose texture marks it as a decoration on the road.
///
/// These must draw AFTER every other translucent layer. Translucent meshes do not write depth, so
/// their order is the `-dist + alphaBias` painter sort; a translucent background mesh can sort after
/// a pad even though it is far behind it — on `northeu_R01` the `터널` tunnel tube
/// (`Object16@s0`, alphaBias 6000) and `no_r01_f-1` (`Object163353@s0`, alphaBias 6000) are drawn
/// after boost `21` / `31` and blend over the belt (the "colour stripe covers the pad").
/// Giving the overlays the last rank keeps the pad painted on top of the road regardless.
pub fn is_translucent_surface_overlay(batch: &DrawBatch) -> bool {
    let m = &batch.material;
    if !m.alpha_blend || m.is_decal || m.depth_prepass || batch.billboard_mode {
        return false;
    }
    if m.dst_blend == 2 || (m.src_blend == 1 && m.dst_blend == 3) {
        return false;
    }
    if is_translucent_road_floor(batch) {
        return false;
    }
    let t = m.texture_name.as_deref().unwrap_or("").to_ascii_lowercase();
    SURFACE_OVERLAY_KEYWORDS.iter().any(|k| t.contains(k))
}

/// Draw group of a translucent mesh: translucent road floors first (0), projected decals (1), then
/// every other translucent mesh back to front (2), and finally road-surface pad/marking overlays (3)
/// so boost / jump pads always paint on top of whatever translucent geometry lies behind them.
pub fn translucent_draw_rank(alpha_road: bool, is_decal: bool, surface_overlay: bool) -> u8 {
    if alpha_road {
        0
    } else if is_decal {
        1
    } else if surface_overlay {
        3
    } else {
        2
    }
}

#[cfg(test)]
mod translucent_floor_tests {
    use super::*;

    /// northeu_R01 (太空蜿蜒跑道): every boost pad footplate (`부스터존발판`), boost zone (`부스터존`) and
    /// chevron sits on a translucent road piece with `alphaBias` 6000. The road pieces must be drawn
    /// before the pads, or the road paints over them (the "disappearing bottom piece").
    #[test]
    fn northeu_boost_pads_draw_after_the_translucent_road_under_them() {
        let dir = kr_rho::default_data_dir();
        if !dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = kr_rho::vfs::Vfs::open_data_dir(dir).expect("mount data");
        let bytes = vfs.read("track/northeu_R01/track.1s").expect("northeu_R01 track");
        let root = kr_rho::parse_reobject(&bytes).expect("parse track");
        let scene = compile_scene(&root, Mat4::IDENTITY);

        let tex = |b: &DrawBatch| b.material.texture_name.clone().unwrap_or_default();
        let roads: Vec<&DrawBatch> = scene
            .batches
            .iter()
            .filter(|b| is_translucent_road_floor(b))
            .collect();
        for t in ["noi04_road_d", "no_r01_road_k-3"] {
            assert!(roads.iter().any(|b| tex(b) == t), "{t} must be a translucent road floor");
        }

        let pads: Vec<&DrawBatch> = scene
            .batches
            .iter()
            .filter(|b| matches!(tex(b).as_str(), "부스터존발판" | "부스터존" | "점프존발판"))
            .collect();
        assert!(pads.len() >= 16, "boost/jump pad batches: {}", pads.len());
        let mut on_translucent_road = 0;
        for pad in &pads {
            assert!(
                !is_translucent_road_floor(pad),
                "{} ({}) must not be treated as road",
                pad.name,
                tex(pad)
            );
            let pad_rank = translucent_draw_rank(false, pad.material.is_decal, is_translucent_surface_overlay(pad));
            // Any translucent road piece directly under this pad draws first.
            let under = roads.iter().any(|r| {
                let (lo, hi) = r.vertices.iter().fold(
                    (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
                    |(lo, hi), v| {
                        let p = Vec3::from_array(v.pos);
                        (lo.min(p), hi.max(p))
                    },
                );
                let c = pad.center;
                c.x >= lo.x && c.x <= hi.x && c.y >= lo.y && c.y <= hi.y && c.z >= lo.z - 1.0
            });
            if under {
                on_translucent_road += 1;
                assert!(translucent_draw_rank(true, false, false) < pad_rank);
            }
        }
        assert!(on_translucent_road >= 6, "pads on translucent road: {on_translucent_road}");

        // Every pad assembly piece is a top-layer surface overlay, so a translucent background
        // mesh that sorts AFTER the pad in the -dist+bias order (northeu_R01's `터널` tunnel tube
        // and `no_r01_f-1`, both alphaBias 6000) still draws BEFORE the pad and cannot cover it.
        for pad in &pads {
            assert!(
                is_translucent_surface_overlay(pad),
                "{} ({}) must be a surface overlay",
                pad.name,
                tex(pad)
            );
            let pad_rank =
                translucent_draw_rank(false, pad.material.is_decal, is_translucent_surface_overlay(pad));
            assert_eq!(pad_rank, 3);
        }
        for t in ["터널", "no_r01_f-1"] {
            let blockers: Vec<&DrawBatch> =
                scene.batches.iter().filter(|b| tex(b) == t && b.material.alpha_blend).collect();
            assert!(!blockers.is_empty(), "expected translucent {t} background blocker");
            for b in blockers {
                assert!(
                    !is_translucent_surface_overlay(b),
                    "{} ({t}) is background geometry, not a surface overlay",
                    b.name
                );
                assert!(
                    translucent_draw_rank(
                        is_translucent_road_floor(b),
                        b.material.is_decal,
                        is_translucent_surface_overlay(b)
                    ) < 3,
                    "{} ({t}) must draw before the pad overlay",
                    b.name
                );
            }
        }
    }
}
