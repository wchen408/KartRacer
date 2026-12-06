//! Binary `.1s` (`ReObject` / `TrackContainer`) scene, mesh, material, and road parser.
//!
//! Format reverse-engineered from `kartrider_unpacked.exe` (Ghidra/REA evidence in `re_evidence/1s_*.json`
//! and `re_evidence/1s_class_registry.json`):
//! - Polymorphic objects (`0x416e90`): `0x47aa` (`u32 class_hash` = `adler32_raw(0, class_name)`, `u16 ref_id`, body)
//!   or `0x47bb` (`u16 ref_id` backreference).
//! - Auxiliary shared buffers (`0x416fe0`): `0x27aa` (`u16 ref_id`, body) or `0x27bb` (`u16 ref_id` backreference).
//! - Strings (`0x406c10`): `u32 char_len` followed by UTF-16LE code units (no NUL terminator).

use std::collections::HashMap;
use std::fmt;

use crate::crypto::adler32_raw;

// Known `ReObject` class hashes (`adler32_raw(0, ascii_class_name)`):
pub const HASH_TRACK_CONTAINER: u32 = 0x28f9_0598; // TrackContainer
pub const HASH_TRACK_OBJECT: u32 = 0x1953_044c; // TrackObject
pub const HASH_TO_DUMMY: u32 = 0x0aa8_02cf; // ToDummy
pub const HASH_TO_BLACK_PLANE: u32 = 0x1cf8_0490; // ToBlackPlane
pub const HASH_TO_MESH: u32 = 0x07d4_0250; // ToMesh
pub const HASH_TO_EVENT_MESH: u32 = 0x195b_0452; // ToEventMesh
pub const HASH_TO_ROAD: u32 = 0x07de_0249; // ToRoad
pub const HASH_TO_MINIMAP: u32 = 0x1140_038e; // ToMinimap
pub const HASH_TO_ITEM_CUBE: u32 = 0x14b6_03d1; // ToItemCube
pub const HASH_TO_LUCCI: u32 = 0x0a8e_02b3; // ToLucci
pub const HASH_TO_MOVABLE_OBJECT: u32 = 0x2e61_05e0; // ToMovableObject

pub const HASH_RELEMENT: u32 = 0x0e07_033c; // Relement
pub const HASH_RE_TRILIST: u32 = 0x10d4_0382; // ReTriList
pub const HASH_RE_TRISTRIP: u32 = 0x14fc_03f8; // ReTriStrip
pub const HASH_RE_TOON_RIGID: u32 = 0x192a_0446; // ReToonRigid
pub const HASH_RE_TOON_SKINNED: u32 = 0x2333_0523; // ReToonSkinned
pub const HASH_RE_BILLBOARD: u32 = 0x189f_0442; // ReBillboard
pub const HASH_RE_CAMERA: u32 = 0x0cf2_0300; // ReCamera
pub const HASH_RE_LAMP_FLARE: u32 = 0x1841_042b; // ReLampFlare
pub const HASH_RE_PARTICLE_EMITTER: u32 = 0x3b35_06c5; // ReParticleEmitter
pub const HASH_RE_KART: u32 = 0x078c_0249; // ReKart
pub const HASH_KART_SEQUENCE: u32 = 0x1e8a_04cb; // KartSequence
pub const HASH_RE_CHARACTER: u32 = 0x186f_0444; // ReCharacter
pub const HASH_CHAR_SEQUENCE: u32 = 0x1dbb_04b7; // CharSequence
pub const HASH_RE_PET2: u32 = 0x076e_0212; // RePet2
pub const HASH_PET_SEQUENCE: u32 = 0x19c9_0462; // PetSequence

pub const HASH_ALPHA_PROPERTY: u32 = 0x2359_054b; // AlphaProperty
pub const HASH_BACKFACE_PROPERTY: u32 = 0x3239_0645; // BackFaceProperty
pub const HASH_FOG_PROPERTY: u32 = 0x19aa_0481; // FogProperty
pub const HASH_MTL_PROPERTY: u32 = 0x1a56_0492; // MtlProperty
pub const HASH_TEX_PROPERTY: u32 = 0x1a79_0496; // TexProperty
pub const HASH_TOON_PROPERTY: u32 = 0x1f9c_0505; // ToonProperty
pub const HASH_WIRE_PROPERTY: u32 = 0x1f4b_04fc; // WireProperty
pub const HASH_ZBUF_PROPERTY: u32 = 0x1de9_04dc; // ZBufProperty
pub const HASH_TEXTURE_FACTOR: u32 = 0x24e1_0550; // TextureFactor

pub const HASH_FLOAT_TONTROLLER: u32 = 0x2fff_062b; // FloatTontroller
pub const HASH_PRS_TONTROLLER: u32 = 0x224b_052a; // PRSTontroller
pub const HASH_COLOR_TONTROLLER: u32 = 0x3067_0634; // ColorTontroller
pub const HASH_INT_TONTROLLER: u32 = 0x24ab_0560; // IntTontroller
pub const HASH_MORPH_TONTROLLER: u32 = 0x30e9_063b; // MorphTontroller
pub const HASH_PATH_TONTROLLER: u32 = 0x2a07_05c2; // PathTontroller
pub const HASH_VIS_TONTROLLER: u32 = 0x250d_0567; // VisTontroller
pub const HASH_TONTROLLER_GROUP: u32 = 0x31ad_0642; // TontrollerGroup

pub fn class_hash(name: &str) -> u32 {
    adler32_raw(0, name.as_bytes())
}

#[derive(Debug, Clone)]
pub enum ReObjectError {
    UnexpectedEof { offset: usize, needed: usize },
    InvalidTag { offset: usize, tag: u16, expected: &'static str },
    MissingObjectRef { offset: usize, ref_id: u16 },
    MissingAuxRef { offset: usize, ref_id: u16 },
    UnsupportedClass { offset: usize, hash: u32 },
    UnsupportedAux { offset: usize, detail: String },
    InvalidUtf16 { offset: usize },
    TrailingBytes { consumed: usize, total: usize },
}

impl fmt::Display for ReObjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof { offset, needed } => {
                write!(f, "unexpected EOF at 0x{offset:x} (needed {needed} bytes)")
            }
            Self::InvalidTag {
                offset,
                tag,
                expected,
            } => write!(f, "invalid tag 0x{tag:04x} at 0x{offset:x} (expected {expected})"),
            Self::MissingObjectRef { offset, ref_id } => {
                write!(f, "missing object ref {ref_id} at 0x{offset:x}")
            }
            Self::MissingAuxRef { offset, ref_id } => {
                write!(f, "missing aux ref {ref_id} at 0x{offset:x}")
            }
            Self::UnsupportedClass { offset, hash } => {
                write!(f, "unsupported ReObject class 0x{hash:08x} at 0x{offset:x}")
            }
            Self::UnsupportedAux { offset, detail } => {
                write!(f, "unsupported aux data at 0x{offset:x}: {detail}")
            }
            Self::InvalidUtf16 { offset } => write!(f, "invalid UTF-16 string at 0x{offset:x}"),
            Self::TrailingBytes { consumed, total } => {
                write!(f, "trailing bytes: consumed 0x{consumed:x} of 0x{total:x}")
            }
        }
    }
}

impl std::error::Error for ReObjectError {}

#[derive(Debug, Clone)]
pub struct ReXmlNode {
    pub name: String,
    pub text: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<ReXmlNode>,
}

#[derive(Debug, Clone)]
pub enum TontrollerKey {
    Float { time: f32, val: f32, in_t: f32, out_t: f32 },
    FloatTcb { time: f32, val: f32, t: f32, c: f32, b: f32 },
    Vec3 { time: f32, val: [f32; 3], in_t: [f32; 3], out_t: [f32; 3] },
    Vec3Tcb { time: f32, val: [f32; 3], t: f32, c: f32, b: f32 },
    /// Separate per-axis XYZ float position sub-tracks (`row=1, interp=5`).
    Vec3Track { x: Box<KeyTrack>, y: Box<KeyTrack>, z: Box<KeyTrack> },
    Quat { time: f32, val: [f32; 4] },
    QuatTcb { time: f32, val: [f32; 4], t: f32, c: f32, b: f32 },
    /// Separate per-axis Euler XYZ float rotation sub-tracks in radians (`row=2, interp=4`).
    EulerTrack { x: Box<KeyTrack>, y: Box<KeyTrack>, z: Box<KeyTrack> },
    Color { time: f32, rgba: u32, in_t: [f32; 2], out_t: [f32; 2] },
    Vis { time: f32, visible: u8, t: f32, c: f32, b: f32 },
}

#[derive(Debug, Clone)]
pub struct KeyTrack {
    pub interp: u32,
    pub keys: Vec<TontrollerKey>,
}

#[derive(Debug, Clone)]
pub struct TontrollerBase {
    pub header: [u32; 8],
}

#[derive(Debug, Clone)]
pub struct MorphTargetData {
    pub vcount: u16,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colors: Vec<u32>,
    pub uvs: Vec<[f32; 2]>,
    pub weights: KeyTrack,
}

#[derive(Debug, Clone)]
pub struct MeshData {
    pub vcount: u16,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colors: Vec<u32>,
    pub uv_sets: Vec<Vec<[f32; 2]>>,
    pub morph: Option<Box<ReObject>>,
    pub indices: Vec<u16>,
    pub is_strip: bool,
}

#[derive(Debug, Clone)]
pub struct ToonRigidData {
    pub vertices: Vec<[f32; 3]>,
    pub aux_vecs2: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub edges_or_faces: Vec<[u8; 20]>,
}

#[derive(Debug, Clone)]
pub struct AlphaPropData {
    pub blend_enable: u8,
    pub src_blend: u32,
    pub dst_blend: u32,
    pub test_enable: u8,
    pub test_ref: u32,
    pub test_func_or_flag: u8,
}

#[derive(Debug, Clone)]
pub struct FogPropData {
    pub mode_or_enable: u32,
    pub f2: u32,
    pub params: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct MtlPropData {
    pub flags: u32,
    pub f1: f32,
    pub f2: f32,
    pub f3: f32,
    pub f4: f32,
    pub b1: u8,
    pub f5: f32,
    pub controllers: Vec<Option<ReObject>>,
}

#[derive(Debug, Clone)]
pub struct TexPropData {
    pub stage_or_flags: u32,
    pub texture_name: Option<String>,
    pub wrap_u: u32,
    pub wrap_v: u32,
    pub filter_mag: u32,
    pub filter_min: u32,
    pub filter_mip: u32,
    pub f1: f32,
    pub tontrollers: Vec<Option<ReObject>>,
    pub f2: f32,
    pub last_controller: Option<Box<ReObject>>,
    pub extra_xml: Option<ReXmlNode>,
}

#[derive(Debug, Clone)]
pub struct ToonPropData {
    pub b0: u8,
    pub b1: u8,
    pub u0: u32,
    pub u1: u32,
    /// `D3DCOLOR` (ARGB/BGRA u32 at `+0x14` per `1s_ToonProperty_0x888cf0.json`).
    pub base_color: u32,
    pub params: [f32; 2],
    pub u2: u32,
    pub param2: f32,
    /// `D3DCOLOR` (ARGB/BGRA u32 at `+0x28` per `3d_toon_apply_0x888a80.json`).
    pub outline_color: u32,
    pub aux_color: u32,
}

#[derive(Debug, Clone)]
pub struct ReNode {
    pub name: String,
    pub children: Vec<ReObject>,
    pub rot_3x3: [f32; 9],
    pub trans: [f32; 3],
    pub scale: [f32; 3],
    pub bbox1_min: [f32; 3],
    pub bbox1_max: [f32; 3],
    pub b1: u8,
    pub s1: f32,
    pub bbox2_min: [f32; 3],
    pub bbox2_max: [f32; 3],
    pub s2: f32,
    pub b2: u8,
    pub properties: Vec<Option<ReObject>>,
    pub extra_xml: Option<ReXmlNode>,
    pub visual_flags: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct ToRoadSection {
    pub name: String,
    pub vertices: Vec<[f32; 3]>,
    pub tris1: Vec<[u16; 3]>,
    pub name2: String,
    pub tris2: Vec<[u16; 3]>,
    pub vecs2: Vec<[f32; 3]>,
    pub vecs2_dirs: Vec<[f32; 3]>,
    pub vecs2_ups: Vec<[f32; 3]>,
}

#[derive(Debug, Clone)]
pub enum ReObjectKind {
    TrackContainer {
        name: String,
        scene: Box<ReObject>,
        objects: Vec<ReObject>,
    },
    TrackObject {
        name: String,
        extra_xml: Option<ReXmlNode>,
    },
    ToDummy {
        name: String,
        extra_xml: Option<ReXmlNode>,
        rot_3x3: [f32; 9],
        trans: [f32; 3],
        scale: [f32; 3],
    },
    ToBlackPlane {
        name: String,
        extra_xml: Option<ReXmlNode>,
        verts: [[f32; 3]; 5],
        flags: [u8; 4],
    },
    ToMesh {
        name: String,
        extra_xml: Option<ReXmlNode>,
        indices: Vec<u16>,
        vertices: Vec<[f32; 3]>,
    },
    ToEventMesh {
        name: String,
        extra_xml: Option<ReXmlNode>,
        indices: Vec<u16>,
        vertices: Vec<[f32; 3]>,
        event_name: String,
    },
    ToRoad {
        name: String,
        extra_xml: Option<ReXmlNode>,
        flag: u8,
        sections: Vec<ToRoadSection>,
    },
    ToMinimap {
        name: String,
        extra_xml: Option<ReXmlNode>,
        params: [f32; 6],
    },
    ToItemCube {
        name: String,
        extra_xml: Option<ReXmlNode>,
        rot_3x3: [f32; 9],
        trans: [f32; 3],
        scale: [f32; 3],
        item_type: u32,
    },
    ToLucci {
        name: String,
        extra_xml: Option<ReXmlNode>,
        rot_3x3: [f32; 9],
        trans: [f32; 3],
        scale: [f32; 3],
        coin_id: u32,
    },
    ToMovableObject {
        name: String,
        extra_xml: Option<ReXmlNode>,
        rot_3x3: [f32; 9],
        trans: [f32; 3],
        scale: [f32; 3],
        node: Box<ReObject>,
        u: u32,
    },
    Relement(ReNode),
    ReTriList {
        node: ReNode,
        mesh: MeshData,
    },
    ReTriStrip {
        node: ReNode,
        mesh: MeshData,
    },
    ReToonRigid {
        node: ReNode,
        data: ToonRigidData,
    },
    AlphaProperty(AlphaPropData),
    BackFaceProperty(u32),
    FogProperty(FogPropData),
    MtlProperty(MtlPropData),
    TexProperty(TexPropData),
    ToonProperty(ToonPropData),
    WireProperty(u8),
    ZBufProperty {
        func: u32,
        write_enable: u8,
    },
    FloatTontroller {
        base: TontrollerBase,
        keys: KeyTrack,
    },
    PRSTontroller {
        base: TontrollerBase,
        pos: Option<KeyTrack>,
        rot: Option<KeyTrack>,
        scale: Option<KeyTrack>,
        params: [f32; 6],
    },
    ColorTontroller {
        base: TontrollerBase,
        keys: Option<KeyTrack>,
    },
    IntTontroller {
        base: TontrollerBase,
        keys: KeyTrack,
    },
    VisTontroller {
        base: TontrollerBase,
        keys: Option<KeyTrack>,
    },
    MorphTontroller {
        base: TontrollerBase,
        targets: Vec<MorphTargetData>,
    },
    ReBillboard(ReNode),
    ReCamera {
        node: ReNode,
        flag: u8,
        f0: f32,
        ctrl0: Option<Box<ReObject>>,
        f1: f32,
        ctrl1: Option<Box<ReObject>>,
        f2: f32,
        ctrl2: Option<Box<ReObject>>,
    },
    ReKart {
        node: ReNode,
        bbox_min: [f32; 3],
        bbox_max: [f32; 3],
        extra: [f32; 4],
    },
    KartSequence {
        params: [u32; 3],
        slots: Vec<(Box<ReObject>, Box<ReObject>)>,
    },
    ReToonSkinned {
        node: ReNode,
        data: ToonSkinnedData,
        extra: Option<Box<ReObject>>,
    },
    ReCharacter(ReNode),
    RePet2(ReNode),
    CharSequence {
        params: [u32; 3],
        slots: Vec<ReObject>,
        root: Box<ReObject>,
        tail: Vec<u32>,
    },
    PetSequence {
        params: [u32; 4],
        slots: Vec<ReObject>,
        root: Box<ReObject>,
        tail: Vec<u32>,
    },
}

#[derive(Debug, Clone)]
pub struct ToonSkinnedData {
    pub vertices: Vec<[u8; 36]>,
    pub aux_vecs: Vec<[f32; 3]>,
    pub edges_or_faces: Vec<[u8; 20]>,
    pub bones: Vec<[u8; 100]>,
}

#[derive(Debug, Clone)]
pub struct ReObject {
    pub class_hash: u32,
    pub ref_id: u16,
    pub kind: ReObjectKind,
}

#[derive(Debug, Clone)]
enum AuxEntry {
    Mesh(MeshData),
    ToonRigid(ToonRigidData),
    ToonSkinned(ToonSkinnedData),
    Text(String),
    Xml(ReXmlNode),
    KeyTrack(KeyTrack),
    MorphTargets(Vec<MorphTargetData>),
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    obj_refs: HashMap<u16, ReObject>,
    aux_refs: HashMap<u16, AuxEntry>,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            obj_refs: HashMap::new(),
            aux_refs: HashMap::new(),
        }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], ReObjectError> {
        let end = self.pos.saturating_add(n);
        if end > self.data.len() {
            return Err(ReObjectError::UnexpectedEof {
                offset: self.pos,
                needed: n,
            });
        }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, ReObjectError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, ReObjectError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, ReObjectError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f32(&mut self) -> Result<f32, ReObjectError> {
        Ok(f32::from_bits(self.u32()?))
    }

    fn vec2(&mut self) -> Result<[f32; 2], ReObjectError> {
        Ok([self.f32()?, self.f32()?])
    }

    fn vec3(&mut self) -> Result<[f32; 3], ReObjectError> {
        Ok([self.f32()?, self.f32()?, self.f32()?])
    }

    fn wstr(&mut self) -> Result<String, ReObjectError> {
        let off = self.pos;
        let char_len = self.u32()? as usize;
        let bytes = self.take(char_len.saturating_mul(2))?;
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16(&units).map_err(|_| ReObjectError::InvalidUtf16 { offset: off })
    }

    fn read_trs(&mut self) -> Result<([f32; 9], [f32; 3], [f32; 3]), ReObjectError> {
        let mut rot = [0.0f32; 9];
        for r in &mut rot {
            *r = self.f32()?;
        }
        let trans = self.vec3()?;
        let scale = self.vec3()?;
        Ok((rot, trans, scale))
    }

    fn read_xml_node_body(&mut self) -> Result<ReXmlNode, ReObjectError> {
        let name = self.wstr()?;
        let text = self.wstr()?;
        let attr_count = self.u32()? as usize;
        let mut attrs = Vec::with_capacity(attr_count.min(4096));
        for _ in 0..attr_count {
            let k = self.wstr()?;
            let v = self.wstr()?;
            attrs.push((k, v));
        }
        let child_count = self.u32()? as usize;
        let mut children = Vec::with_capacity(child_count.min(4096));
        for _ in 0..child_count {
            children.push(self.read_xml_node_body()?);
        }
        Ok(ReXmlNode {
            name,
            text,
            attrs,
            children,
        })
    }

    fn read_aux_xml(&mut self) -> Result<ReXmlNode, ReObjectError> {
        let off = self.pos;
        let tag = self.u16()?;
        match tag {
            0x27aa => {
                let ref_id = self.u16()?;
                let node = self.read_xml_node_body()?;
                self.aux_refs.insert(ref_id, AuxEntry::Xml(node.clone()));
                Ok(node)
            }
            0x27bb => {
                let ref_id = self.u16()?;
                match self.aux_refs.get(&ref_id) {
                    Some(AuxEntry::Xml(n)) => Ok(n.clone()),
                    Some(_) => Err(ReObjectError::UnsupportedAux {
                        offset: off,
                        detail: format!("aux ref {ref_id} is not XmlNode"),
                    }),
                    None => Err(ReObjectError::MissingAuxRef {
                        offset: off,
                        ref_id,
                    }),
                }
            }
            _ => Err(ReObjectError::InvalidTag {
                offset: off,
                tag,
                expected: "0x27aa/0x27bb (XmlNode)",
            }),
        }
    }

    fn read_aux_wstr(&mut self) -> Result<String, ReObjectError> {
        let off = self.pos;
        let tag = self.u16()?;
        match tag {
            0x27aa => {
                let ref_id = self.u16()?;
                let s = self.wstr()?;
                self.aux_refs.insert(ref_id, AuxEntry::Text(s.clone()));
                Ok(s)
            }
            0x27bb => {
                let ref_id = self.u16()?;
                match self.aux_refs.get(&ref_id) {
                    Some(AuxEntry::Text(s)) => Ok(s.clone()),
                    Some(_) => Err(ReObjectError::UnsupportedAux {
                        offset: off,
                        detail: format!("aux ref {ref_id} is not String"),
                    }),
                    None => Err(ReObjectError::MissingAuxRef {
                        offset: off,
                        ref_id,
                    }),
                }
            }
            _ => Err(ReObjectError::InvalidTag {
                offset: off,
                tag,
                expected: "0x27aa/0x27bb (wstr)",
            }),
        }
    }

    fn read_aux_mesh(&mut self, is_strip: bool) -> Result<MeshData, ReObjectError> {
        let off = self.pos;
        let tag = self.u16()?;
        match tag {
            0x27aa => {
                let ref_id = self.u16()?;
                let vcount = self.u16()?;
                let n = vcount as usize;
                let mut positions = Vec::new();
                if self.u8()? != 0 {
                    positions.reserve(n);
                    for _ in 0..n {
                        positions.push(self.vec3()?);
                    }
                }
                let mut normals = Vec::new();
                if self.u8()? != 0 {
                    normals.reserve(n);
                    for _ in 0..n {
                        normals.push(self.vec3()?);
                    }
                }
                let mut colors = Vec::new();
                if self.u8()? != 0 {
                    colors.reserve(n);
                    for _ in 0..n {
                        colors.push(self.u32()?);
                    }
                }
                let uv_count = self.u16()? as usize;
                let mut uv_sets = Vec::with_capacity(uv_count);
                for _ in 0..uv_count {
                    let mut set = Vec::with_capacity(n);
                    for _ in 0..n {
                        set.push(self.vec2()?);
                    }
                    uv_sets.push(set);
                }
                let extra_flag = self.u8()?;
                let morph = if extra_flag != 0 {
                    Some(Box::new(self.read_obj()?))
                } else {
                    None
                };
                let icount = self.u16()? as usize;
                let mut indices = Vec::with_capacity(icount);
                for _ in 0..icount {
                    indices.push(self.u16()?);
                }
                let mesh = MeshData {
                    vcount,
                    positions,
                    normals,
                    colors,
                    uv_sets,
                    morph,
                    indices,
                    is_strip,
                };
                self.aux_refs.insert(ref_id, AuxEntry::Mesh(mesh.clone()));
                Ok(mesh)
            }
            0x27bb => {
                let ref_id = self.u16()?;
                match self.aux_refs.get(&ref_id) {
                    Some(AuxEntry::Mesh(m)) => Ok(m.clone()),
                    Some(_) => Err(ReObjectError::UnsupportedAux {
                        offset: off,
                        detail: format!("aux ref {ref_id} is not MeshData"),
                    }),
                    None => Err(ReObjectError::MissingAuxRef {
                        offset: off,
                        ref_id,
                    }),
                }
            }
            _ => Err(ReObjectError::InvalidTag {
                offset: off,
                tag,
                expected: "0x27aa/0x27bb (MeshData)",
            }),
        }
    }

    fn read_tontroller_base(&mut self) -> Result<TontrollerBase, ReObjectError> {
        let mut header = [0u32; 8];
        for h in &mut header {
            *h = self.u32()?;
        }
        Ok(TontrollerBase { header })
    }

    fn read_key_track_inline(&mut self, row: u8) -> Result<KeyTrack, ReObjectError> {
        let off = self.pos;
        let interp = self.u32()?;
        let count = self.u32()? as usize;
        let mut keys = Vec::with_capacity(count.min(65536));
        for _ in 0..count {
            // Every `.1s` keyframe timestamp is a little-endian `u32` integer in milliseconds
            // (matching `TontrollerBase::header[7]` duration, e.g. `0, 33, 66, ..., 666 ms`).
            let key = match (row, interp) {
                (0, 1) | (0, 3) => TontrollerKey::Float {
                    time: self.u32()? as f32,
                    val: self.f32()?,
                    in_t: 0.0,
                    out_t: 0.0,
                },
                (0, 0) => TontrollerKey::Float {
                    time: self.u32()? as f32,
                    val: self.f32()?,
                    in_t: self.f32()?,
                    out_t: self.f32()?,
                },
                (0, 2) => TontrollerKey::FloatTcb {
                    time: self.u32()? as f32,
                    val: self.f32()?,
                    t: self.f32()?,
                    c: self.f32()?,
                    b: self.f32()?,
                },
                (1, 1) | (1, 3) => TontrollerKey::Vec3 {
                    time: self.u32()? as f32,
                    val: self.vec3()?,
                    in_t: [0.0; 3],
                    out_t: [0.0; 3],
                },
                (1, 0) => TontrollerKey::Vec3 {
                    time: self.u32()? as f32,
                    val: self.vec3()?,
                    in_t: self.vec3()?,
                    out_t: self.vec3()?,
                },
                (1, 2) => TontrollerKey::Vec3Tcb {
                    time: self.u32()? as f32,
                    val: self.vec3()?,
                    t: self.f32()?,
                    c: self.f32()?,
                    b: self.f32()?,
                },
                (1, 5) => {
                    // 16-byte XYZ container header followed by 3 inline float sub-tracks.
                    let _hdr = self.take(16)?;
                    let x = self.read_key_track_inline(0)?;
                    let y = self.read_key_track_inline(0)?;
                    let z = self.read_key_track_inline(0)?;
                    return Ok(KeyTrack {
                        interp,
                        keys: vec![TontrollerKey::Vec3Track {
                            x: Box::new(x),
                            y: Box::new(y),
                            z: Box::new(z),
                        }],
                    });
                }
                (2, 0) | (2, 1) | (2, 3) => TontrollerKey::Quat {
                    time: self.u32()? as f32,
                    val: [self.f32()?, self.f32()?, self.f32()?, self.f32()?],
                },
                (2, 2) => TontrollerKey::QuatTcb {
                    time: self.u32()? as f32,
                    val: [self.f32()?, self.f32()?, self.f32()?, self.f32()?],
                    t: self.f32()?,
                    c: self.f32()?,
                    b: self.f32()?,
                },
                (2, 4) => {
                    // 20-byte Euler XYZ container header (NOT a quaternion!) followed by 3 inline
                    // `row=0` radian float sub-tracks `(rx, ry, rz)`.
                    let _hdr = self.take(20)?;
                    let x = self.read_key_track_inline(0)?;
                    let y = self.read_key_track_inline(0)?;
                    let z = self.read_key_track_inline(0)?;
                    return Ok(KeyTrack {
                        interp,
                        keys: vec![TontrollerKey::EulerTrack {
                            x: Box::new(x),
                            y: Box::new(y),
                            z: Box::new(z),
                        }],
                    });
                }
                (3, 1) | (3, 3) => TontrollerKey::Color {
                    time: self.u32()? as f32,
                    rgba: self.u32()?,
                    in_t: [0.0; 2],
                    out_t: [0.0; 2],
                },
                (3, 0) => TontrollerKey::Color {
                    time: self.u32()? as f32,
                    rgba: self.u32()?,
                    in_t: [self.f32()?, 0.0],
                    out_t: [self.f32()?, 0.0],
                },
                (3, 2) => {
                    let time = self.u32()? as f32;
                    let rgba = self.u32()?;
                    let t = self.f32()?;
                    let c = self.f32()?;
                    let b = self.f32()?;
                    TontrollerKey::Color {
                        time,
                        rgba,
                        in_t: [t, c],
                        out_t: [b, 0.0],
                    }
                }
                (4, 3) => TontrollerKey::Vis {
                    time: self.u32()? as f32,
                    visible: self.u8()?,
                    t: 0.0,
                    c: 0.0,
                    b: 0.0,
                },
                (5, 1) | (5, 3) => TontrollerKey::Float {
                    time: self.u32()? as f32,
                    val: f32::from_bits(self.u32()?),
                    in_t: 0.0,
                    out_t: 0.0,
                },
                _ => {
                    return Err(ReObjectError::UnsupportedAux {
                        offset: off,
                        detail: format!("keyframe row={row} interp={interp} not yet mapped"),
                    });
                }
            };
            keys.push(key);
        }
        Ok(KeyTrack { interp, keys })
    }

    fn read_aux_keys(&mut self, row: u8) -> Result<KeyTrack, ReObjectError> {
        let off = self.pos;
        let tag = self.u16()?;
        match tag {
            0x27aa => {
                let ref_id = self.u16()?;
                let kt = self.read_key_track_inline(row)?;
                self.aux_refs.insert(ref_id, AuxEntry::KeyTrack(kt.clone()));
                Ok(kt)
            }
            0x27bb => {
                let ref_id = self.u16()?;
                match self.aux_refs.get(&ref_id) {
                    Some(AuxEntry::KeyTrack(kt)) => Ok(kt.clone()),
                    Some(_) => Err(ReObjectError::UnsupportedAux {
                        offset: off,
                        detail: format!("aux ref {ref_id} is not KeyTrack"),
                    }),
                    None => Err(ReObjectError::MissingAuxRef {
                        offset: off,
                        ref_id,
                    }),
                }
            }
            _ => Err(ReObjectError::InvalidTag {
                offset: off,
                tag,
                expected: "0x27aa/0x27bb (KeyTrack)",
            }),
        }
    }

    fn read_aux_morph(&mut self) -> Result<Vec<MorphTargetData>, ReObjectError> {
        let off = self.pos;
        let tag = self.u16()?;
        match tag {
            0x27aa => {
                let ref_id = self.u16()?;
                let count = self.u32()? as usize;
                let mut targets = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    let vcount = self.u16()?;
                    let n = vcount as usize;
                    let mut positions = Vec::new();
                    if self.u8()? != 0 {
                        positions.reserve(n);
                        for _ in 0..n {
                            positions.push(self.vec3()?);
                        }
                    }
                    let mut normals = Vec::new();
                    if self.u8()? != 0 {
                        normals.reserve(n);
                        for _ in 0..n {
                            normals.push(self.vec3()?);
                        }
                    }
                    let mut colors = Vec::new();
                    if self.u8()? != 0 {
                        colors.reserve(n);
                        for _ in 0..n {
                            colors.push(self.u32()?);
                        }
                    }
                    let mut uvs = Vec::new();
                    if self.u8()? != 0 {
                        uvs.reserve(n);
                        for _ in 0..n {
                            uvs.push(self.vec2()?);
                        }
                    }
                    let weights = self.read_aux_keys(0)?;
                    targets.push(MorphTargetData {
                        vcount,
                        positions,
                        normals,
                        colors,
                        uvs,
                        weights,
                    });
                }
                self.aux_refs
                    .insert(ref_id, AuxEntry::MorphTargets(targets.clone()));
                Ok(targets)
            }
            0x27bb => {
                let ref_id = self.u16()?;
                match self.aux_refs.get(&ref_id) {
                    Some(AuxEntry::MorphTargets(t)) => Ok(t.clone()),
                    Some(_) => Err(ReObjectError::UnsupportedAux {
                        offset: off,
                        detail: format!("aux ref {ref_id} is not MorphTargets"),
                    }),
                    None => Err(ReObjectError::MissingAuxRef {
                        offset: off,
                        ref_id,
                    }),
                }
            }
            _ => Err(ReObjectError::InvalidTag {
                offset: off,
                tag,
                expected: "0x27aa/0x27bb (MorphTargets)",
            }),
        }
    }

    fn read_aux_toon_skinned(&mut self) -> Result<ToonSkinnedData, ReObjectError> {
        let off = self.pos;
        let tag = self.u16()?;
        match tag {
            0x27aa => {
                let ref_id = self.u16()?;
                let n1 = self.u32()? as usize;
                let mut vertices = Vec::with_capacity(n1.min(65536));
                for _ in 0..n1 {
                    let b = self.take(36)?;
                    let mut arr = [0u8; 36];
                    arr.copy_from_slice(b);
                    vertices.push(arr);
                }
                let n2 = self.u32()? as usize;
                let mut aux_vecs = Vec::with_capacity(n2.min(65536));
                for _ in 0..n2 {
                    aux_vecs.push(self.vec3()?);
                }
                let n3 = self.u32()? as usize;
                let mut edges_or_faces = Vec::with_capacity(n3.min(65536));
                for _ in 0..n3 {
                    let b = self.take(20)?;
                    let mut arr = [0u8; 20];
                    arr.copy_from_slice(b);
                    edges_or_faces.push(arr);
                }
                let n4 = self.u32()? as usize;
                let mut bones = Vec::with_capacity(n4.min(4096));
                for _ in 0..n4 {
                    let b = self.take(100)?;
                    let mut arr = [0u8; 100];
                    arr.copy_from_slice(b);
                    bones.push(arr);
                }
                let data = ToonSkinnedData {
                    vertices,
                    aux_vecs,
                    edges_or_faces,
                    bones,
                };
                self.aux_refs
                    .insert(ref_id, AuxEntry::ToonSkinned(data.clone()));
                Ok(data)
            }
            0x27bb => {
                let ref_id = self.u16()?;
                match self.aux_refs.get(&ref_id) {
                    Some(AuxEntry::ToonSkinned(d)) => Ok(d.clone()),
                    Some(_) => Err(ReObjectError::UnsupportedAux {
                        offset: off,
                        detail: format!("aux ref {ref_id} is not ToonSkinnedData"),
                    }),
                    None => Err(ReObjectError::MissingAuxRef {
                        offset: off,
                        ref_id,
                    }),
                }
            }
            _ => Err(ReObjectError::InvalidTag {
                offset: off,
                tag,
                expected: "0x27aa/0x27bb (ToonSkinnedData)",
            }),
        }
    }

    fn read_aux_toon_rigid(&mut self) -> Result<ToonRigidData, ReObjectError> {
        let off = self.pos;
        let tag = self.u16()?;
        match tag {
            0x27aa => {
                let ref_id = self.u16()?;
                let n1 = self.u32()? as usize;
                let mut vertices = Vec::with_capacity(n1.min(65536));
                for _ in 0..n1 {
                    vertices.push(self.vec3()?);
                }
                let n2 = self.u32()? as usize;
                let mut aux_vecs2 = Vec::with_capacity(n2.min(65536));
                for _ in 0..n2 {
                    aux_vecs2.push(self.vec3()?);
                }
                let n3 = self.u32()? as usize;
                let mut normals = Vec::with_capacity(n3.min(65536));
                for _ in 0..n3 {
                    normals.push(self.vec3()?);
                }
                let n4 = self.u32()? as usize;
                let mut edges_or_faces = Vec::with_capacity(n4.min(65536));
                for _ in 0..n4 {
                    let b = self.take(20)?;
                    let mut arr = [0u8; 20];
                    arr.copy_from_slice(b);
                    edges_or_faces.push(arr);
                }
                let data = ToonRigidData {
                    vertices,
                    aux_vecs2,
                    normals,
                    edges_or_faces,
                };
                self.aux_refs
                    .insert(ref_id, AuxEntry::ToonRigid(data.clone()));
                Ok(data)
            }
            0x27bb => {
                let ref_id = self.u16()?;
                match self.aux_refs.get(&ref_id) {
                    Some(AuxEntry::ToonRigid(d)) => Ok(d.clone()),
                    Some(_) => Err(ReObjectError::UnsupportedAux {
                        offset: off,
                        detail: format!("aux ref {ref_id} is not ToonRigidData"),
                    }),
                    None => Err(ReObjectError::MissingAuxRef {
                        offset: off,
                        ref_id,
                    }),
                }
            }
            _ => Err(ReObjectError::InvalidTag {
                offset: off,
                tag,
                expected: "0x27aa/0x27bb (ToonRigidData)",
            }),
        }
    }

    fn read_track_object_head(&mut self) -> Result<(String, Option<ReXmlNode>), ReObjectError> {
        let name = self.wstr()?;
        let extra_xml = if self.u8()? != 0 {
            Some(self.read_aux_xml()?)
        } else {
            None
        };
        Ok((name, extra_xml))
    }

    fn read_renode(&mut self, is_visual: bool) -> Result<ReNode, ReObjectError> {
        let name = self.wstr()?;
        let child_count = self.u32()? as usize;
        let mut children = Vec::with_capacity(child_count.min(4096));
        for _ in 0..child_count {
            children.push(self.read_obj()?);
        }
        let (rot_3x3, trans, scale) = self.read_trs()?;
        let bbox1_min = self.vec3()?;
        let bbox1_max = self.vec3()?;
        let b1 = self.u8()?;
        let s1 = self.f32()?;
        let bbox2_min = self.vec3()?;
        let bbox2_max = self.vec3()?;
        let s2 = self.f32()?;
        let b2 = self.u8()?;
        let mut properties = Vec::with_capacity(11);
        for _ in 0..11 {
            if self.u8()? != 0 {
                properties.push(Some(self.read_obj()?));
            } else {
                properties.push(None);
            }
        }
        let extra_xml = if self.u8()? != 0 {
            Some(self.read_aux_xml()?)
        } else {
            None
        };
        let visual_flags = if is_visual { Some(self.u32()?) } else { None };
        Ok(ReNode {
            name,
            children,
            rot_3x3,
            trans,
            scale,
            bbox1_min,
            bbox1_max,
            b1,
            s1,
            bbox2_min,
            bbox2_max,
            s2,
            b2,
            properties,
            extra_xml,
            visual_flags,
        })
    }

    fn read_obj(&mut self) -> Result<ReObject, ReObjectError> {
        let off = self.pos;
        let tag = self.u16()?;
        match tag {
            0x47aa => {
                let hash = self.u32()?;
                let ref_id = self.u16()?;
                let kind = self.read_obj_body(off, hash)?;
                let obj = ReObject {
                    class_hash: hash,
                    ref_id,
                    kind,
                };
                self.obj_refs.insert(ref_id, obj.clone());
                Ok(obj)
            }
            0x47bb => {
                let ref_id = self.u16()?;
                self.obj_refs
                    .get(&ref_id)
                    .cloned()
                    .ok_or(ReObjectError::MissingObjectRef {
                        offset: off,
                        ref_id,
                    })
            }
            _ => Err(ReObjectError::InvalidTag {
                offset: off,
                tag,
                expected: "0x47aa/0x47bb (ReObject)",
            }),
        }
    }

    fn read_obj_body(&mut self, obj_off: usize, hash: u32) -> Result<ReObjectKind, ReObjectError> {
        match hash {
            HASH_TRACK_CONTAINER => {
                let name = self.wstr()?;
                let scene = Box::new(self.read_obj()?);
                let count = self.u32()? as usize;
                let mut objects = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    objects.push(self.read_obj()?);
                }
                Ok(ReObjectKind::TrackContainer {
                    name,
                    scene,
                    objects,
                })
            }
            HASH_TRACK_OBJECT => {
                let (name, extra_xml) = self.read_track_object_head()?;
                Ok(ReObjectKind::TrackObject { name, extra_xml })
            }
            HASH_TO_DUMMY => {
                let (name, extra_xml) = self.read_track_object_head()?;
                let (rot_3x3, trans, scale) = self.read_trs()?;
                Ok(ReObjectKind::ToDummy {
                    name,
                    extra_xml,
                    rot_3x3,
                    trans,
                    scale,
                })
            }
            HASH_TO_BLACK_PLANE => {
                let (name, extra_xml) = self.read_track_object_head()?;
                let verts = [
                    self.vec3()?,
                    self.vec3()?,
                    self.vec3()?,
                    self.vec3()?,
                    self.vec3()?,
                ];
                let flags = [self.u8()?, self.u8()?, self.u8()?, self.u8()?];
                Ok(ReObjectKind::ToBlackPlane {
                    name,
                    extra_xml,
                    verts,
                    flags,
                })
            }
            HASH_TO_MESH => {
                let (name, extra_xml) = self.read_track_object_head()?;
                let icount = self.u16()? as usize;
                let mut indices = Vec::with_capacity(icount);
                for _ in 0..icount {
                    indices.push(self.u16()?);
                }
                let vcount = self.u16()? as usize;
                let mut vertices = Vec::with_capacity(vcount);
                for _ in 0..vcount {
                    vertices.push(self.vec3()?);
                }
                Ok(ReObjectKind::ToMesh {
                    name,
                    extra_xml,
                    indices,
                    vertices,
                })
            }
            HASH_TO_EVENT_MESH => {
                let (name, extra_xml) = self.read_track_object_head()?;
                let icount = self.u16()? as usize;
                let mut indices = Vec::with_capacity(icount);
                for _ in 0..icount {
                    indices.push(self.u16()?);
                }
                let vcount = self.u16()? as usize;
                let mut vertices = Vec::with_capacity(vcount);
                for _ in 0..vcount {
                    vertices.push(self.vec3()?);
                }
                let event_name = self.wstr()?;
                Ok(ReObjectKind::ToEventMesh {
                    name,
                    extra_xml,
                    indices,
                    vertices,
                    event_name,
                })
            }
            HASH_TO_ROAD => {
                let (name, extra_xml) = self.read_track_object_head()?;
                let flag = self.u8()?;
                let count = self.u32()? as usize;
                let mut sections = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    let sname = self.wstr()?;
                    let vcount = self.u32()? as usize;
                    let mut vertices = Vec::with_capacity(vcount.min(65536));
                    for _ in 0..vcount {
                        vertices.push(self.vec3()?);
                    }
                    let t1 = self.u32()? as usize;
                    let mut tris1 = Vec::with_capacity(t1.min(65536));
                    for _ in 0..t1 {
                        tris1.push([self.u16()?, self.u16()?, self.u16()?]);
                    }
                    let name2 = self.wstr()?;
                    let t2 = self.u32()? as usize;
                    let mut tris2 = Vec::with_capacity(t2.min(65536));
                    for _ in 0..t2 {
                        tris2.push([self.u16()?, self.u16()?, self.u16()?]);
                    }
                    let v2c = self.u32()? as usize;
                    let mut vecs2 = Vec::with_capacity(v2c.min(65536));
                    let mut vecs2_dirs = Vec::with_capacity(v2c.min(65536));
                    let mut vecs2_ups = Vec::with_capacity(v2c.min(65536));
                    for _ in 0..v2c {
                        let pos = self.vec3()?;
                        let dir = self.vec3()?;
                        let up = self.vec3()?;
                        vecs2.push(pos);
                        vecs2_dirs.push(dir);
                        vecs2_ups.push(up);
                    }
                    sections.push(ToRoadSection {
                        name: sname,
                        vertices,
                        tris1,
                        name2,
                        tris2,
                        vecs2,
                        vecs2_dirs,
                        vecs2_ups,
                    });
                }
                Ok(ReObjectKind::ToRoad {
                    name,
                    extra_xml,
                    flag,
                    sections,
                })
            }
            HASH_TO_MINIMAP => {
                let (name, extra_xml) = self.read_track_object_head()?;
                let params = [
                    self.f32()?,
                    self.f32()?,
                    self.f32()?,
                    self.f32()?,
                    self.f32()?,
                    self.f32()?,
                ];
                Ok(ReObjectKind::ToMinimap {
                    name,
                    extra_xml,
                    params,
                })
            }
            HASH_TO_ITEM_CUBE => {
                let (name, extra_xml) = self.read_track_object_head()?;
                let (rot_3x3, trans, scale) = self.read_trs()?;
                let item_type = self.u32()?;
                Ok(ReObjectKind::ToItemCube {
                    name,
                    extra_xml,
                    rot_3x3,
                    trans,
                    scale,
                    item_type,
                })
            }
            HASH_TO_LUCCI => {
                let (name, extra_xml) = self.read_track_object_head()?;
                let (rot_3x3, trans, scale) = self.read_trs()?;
                let coin_id = self.u32()?;
                Ok(ReObjectKind::ToLucci {
                    name,
                    extra_xml,
                    rot_3x3,
                    trans,
                    scale,
                    coin_id,
                })
            }
            HASH_TO_MOVABLE_OBJECT => {
                let (name, extra_xml) = self.read_track_object_head()?;
                let (rot_3x3, trans, scale) = self.read_trs()?;
                let node = Box::new(self.read_obj()?);
                let u = self.u32()?;
                Ok(ReObjectKind::ToMovableObject {
                    name,
                    extra_xml,
                    rot_3x3,
                    trans,
                    scale,
                    node,
                    u,
                })
            }
            HASH_RELEMENT => Ok(ReObjectKind::Relement(self.read_renode(false)?)),
            HASH_RE_TRILIST => {
                let node = self.read_renode(true)?;
                let mesh = self.read_aux_mesh(false)?;
                Ok(ReObjectKind::ReTriList { node, mesh })
            }
            HASH_RE_TRISTRIP => {
                let node = self.read_renode(true)?;
                let mesh = self.read_aux_mesh(true)?;
                Ok(ReObjectKind::ReTriStrip { node, mesh })
            }
            HASH_RE_TOON_RIGID => {
                let node = self.read_renode(true)?;
                let data = self.read_aux_toon_rigid()?;
                Ok(ReObjectKind::ReToonRigid { node, data })
            }
            HASH_ALPHA_PROPERTY => Ok(ReObjectKind::AlphaProperty(AlphaPropData {
                blend_enable: self.u8()?,
                src_blend: self.u32()?,
                dst_blend: self.u32()?,
                test_enable: self.u8()?,
                test_ref: self.u32()?,
                test_func_or_flag: self.u8()?,
            })),
            HASH_BACKFACE_PROPERTY => Ok(ReObjectKind::BackFaceProperty(self.u32()?)),
            HASH_FOG_PROPERTY => Ok(ReObjectKind::FogProperty(FogPropData {
                mode_or_enable: self.u32()?,
                f2: self.u32()?,
                params: [self.f32()?, self.f32()?, self.f32()?, self.f32()?],
            })),
            HASH_MTL_PROPERTY => {
                let flags = self.u32()?;
                let f1 = self.f32()?;
                let f2 = self.f32()?;
                let f3 = self.f32()?;
                let f4 = self.f32()?;
                let b1 = self.u8()?;
                let f5 = self.f32()?;
                let mut controllers = Vec::with_capacity(4);
                for _ in 0..4 {
                    if self.u8()? != 0 {
                        controllers.push(Some(self.read_obj()?));
                    } else {
                        controllers.push(None);
                    }
                }
                Ok(ReObjectKind::MtlProperty(MtlPropData {
                    flags,
                    f1,
                    f2,
                    f3,
                    f4,
                    b1,
                    f5,
                    controllers,
                }))
            }
            HASH_TEX_PROPERTY => {
                let stage_or_flags = self.u32()?;
                let texture_name = if self.u8()? != 0 {
                    Some(self.read_aux_wstr()?)
                } else {
                    None
                };
                let wrap_u = self.u32()?;
                let wrap_v = self.u32()?;
                let filter_mag = self.u32()?;
                let filter_min = self.u32()?;
                let filter_mip = self.u32()?;
                let f1 = self.f32()?;
                let mut tontrollers = Vec::with_capacity(5);
                for _ in 0..5 {
                    if self.u8()? != 0 {
                        tontrollers.push(Some(self.read_obj()?));
                    } else {
                        tontrollers.push(None);
                    }
                }
                let f2 = self.f32()?;
                let last_controller = if self.u8()? != 0 {
                    Some(Box::new(self.read_obj()?))
                } else {
                    None
                };
                let extra_xml = if self.u8()? != 0 {
                    Some(self.read_aux_xml()?)
                } else {
                    None
                };
                Ok(ReObjectKind::TexProperty(TexPropData {
                    stage_or_flags,
                    texture_name,
                    wrap_u,
                    wrap_v,
                    filter_mag,
                    filter_min,
                    filter_mip,
                    f1,
                    tontrollers,
                    f2,
                    last_controller,
                    extra_xml,
                }))
            }
            HASH_TOON_PROPERTY => Ok(ReObjectKind::ToonProperty(ToonPropData {
                b0: self.u8()?,
                b1: self.u8()?,
                u0: self.u32()?,
                u1: self.u32()?,
                base_color: self.u32()?,
                params: [self.f32()?, self.f32()?],
                u2: self.u32()?,
                param2: self.f32()?,
                outline_color: self.u32()?,
                aux_color: self.u32()?,
            })),
            HASH_WIRE_PROPERTY => Ok(ReObjectKind::WireProperty(self.u8()?)),
            HASH_ZBUF_PROPERTY => Ok(ReObjectKind::ZBufProperty {
                func: self.u32()?,
                write_enable: self.u8()?,
            }),
            HASH_FLOAT_TONTROLLER => {
                let base = self.read_tontroller_base()?;
                let keys = self.read_aux_keys(0)?;
                Ok(ReObjectKind::FloatTontroller { base, keys })
            }
            HASH_INT_TONTROLLER => {
                let base = self.read_tontroller_base()?;
                let keys = self.read_aux_keys(5)?;
                Ok(ReObjectKind::IntTontroller { base, keys })
            }
            HASH_PRS_TONTROLLER => {
                let base = self.read_tontroller_base()?;
                let pos = if self.u8()? != 0 {
                    Some(self.read_aux_keys(1)?)
                } else {
                    None
                };
                let rot = if self.u8()? != 0 {
                    Some(self.read_aux_keys(2)?)
                } else {
                    None
                };
                let scale = if self.u8()? != 0 {
                    Some(self.read_aux_keys(1)?)
                } else {
                    None
                };
                let params = [
                    self.f32()?,
                    self.f32()?,
                    self.f32()?,
                    self.f32()?,
                    self.f32()?,
                    self.f32()?,
                ];
                Ok(ReObjectKind::PRSTontroller {
                    base,
                    pos,
                    rot,
                    scale,
                    params,
                })
            }
            HASH_COLOR_TONTROLLER => {
                let base = self.read_tontroller_base()?;
                let keys = Some(self.read_aux_keys(3)?);
                Ok(ReObjectKind::ColorTontroller { base, keys })
            }
            HASH_VIS_TONTROLLER => {
                let base = self.read_tontroller_base()?;
                let keys = Some(self.read_aux_keys(4)?);
                Ok(ReObjectKind::VisTontroller { base, keys })
            }
            HASH_MORPH_TONTROLLER => {
                let base = self.read_tontroller_base()?;
                let targets = self.read_aux_morph()?;
                Ok(ReObjectKind::MorphTontroller { base, targets })
            }
            HASH_RE_BILLBOARD => Ok(ReObjectKind::ReBillboard(self.read_renode(true)?)),
            HASH_RE_CAMERA => {
                let node = self.read_renode(false)?;
                let flag = self.u8()?;
                let f0 = self.f32()?;
                let ctrl0 = if self.u8()? != 0 {
                    Some(Box::new(self.read_obj()?))
                } else {
                    None
                };
                let f1 = self.f32()?;
                let ctrl1 = if self.u8()? != 0 {
                    Some(Box::new(self.read_obj()?))
                } else {
                    None
                };
                let f2 = self.f32()?;
                let ctrl2 = if self.u8()? != 0 {
                    Some(Box::new(self.read_obj()?))
                } else {
                    None
                };
                Ok(ReObjectKind::ReCamera {
                    node,
                    flag,
                    f0,
                    ctrl0,
                    f1,
                    ctrl1,
                    f2,
                    ctrl2,
                })
            }
            HASH_RE_KART => {
                let node = self.read_renode(true)?;
                let bbox_min = self.vec3()?;
                let bbox_max = self.vec3()?;
                let extra = [self.f32()?, self.f32()?, self.f32()?, self.f32()?];
                Ok(ReObjectKind::ReKart {
                    node,
                    bbox_min,
                    bbox_max,
                    extra,
                })
            }
            HASH_KART_SEQUENCE => {
                let params = [self.u32()?, self.u32()?, self.u32()?];
                let mut slots = Vec::with_capacity(55);
                for _ in 0..55 {
                    let a = Box::new(self.read_obj()?);
                    let b = Box::new(self.read_obj()?);
                    slots.push((a, b));
                }
                Ok(ReObjectKind::KartSequence { params, slots })
            }
            HASH_RE_TOON_SKINNED => {
                let node = self.read_renode(true)?;
                let data = self.read_aux_toon_skinned()?;
                let extra = if self.u8()? != 0 {
                    Some(Box::new(self.read_obj()?))
                } else {
                    None
                };
                Ok(ReObjectKind::ReToonSkinned { node, data, extra })
            }
            HASH_RE_CHARACTER => Ok(ReObjectKind::ReCharacter(self.read_renode(true)?)),
            HASH_RE_PET2 => Ok(ReObjectKind::RePet2(self.read_renode(true)?)),
            HASH_CHAR_SEQUENCE => {
                let params = [self.u32()?, self.u32()?, self.u32()?];
                let mut slots = Vec::with_capacity(24);
                for _ in 0..24 {
                    slots.push(self.read_obj()?);
                }
                let root = Box::new(self.read_obj()?);
                let tail_len = self.u32()? as usize;
                let mut tail = Vec::with_capacity(tail_len.min(4096));
                for _ in 0..tail_len {
                    tail.push(self.u32()?);
                }
                Ok(ReObjectKind::CharSequence {
                    params,
                    slots,
                    root,
                    tail,
                })
            }
            HASH_PET_SEQUENCE => {
                let params = [self.u32()?, self.u32()?, self.u32()?, self.u32()?];
                let count = params[3] as usize;
                let mut slots = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    slots.push(self.read_obj()?);
                }
                let root = Box::new(self.read_obj()?);
                let tail_len = self.u32()? as usize;
                let mut tail = Vec::with_capacity(tail_len.min(4096));
                for _ in 0..tail_len {
                    tail.push(self.u32()?);
                }
                Ok(ReObjectKind::PetSequence {
                    params,
                    slots,
                    root,
                    tail,
                })
            }
            _ => Err(ReObjectError::UnsupportedClass {
                offset: obj_off,
                hash,
            }),
        }
    }
}

/// Parses a complete `.1s` binary `ReObject` file and verifies zero trailing bytes.
pub fn parse_reobject(data: &[u8]) -> Result<ReObject, ReObjectError> {
    let mut r = Reader::new(data);
    let obj = r.read_obj()?;
    if r.pos != data.len() {
        return Err(ReObjectError::TrailingBytes {
            consumed: r.pos,
            total: data.len(),
        });
    }
    Ok(obj)
}

pub fn debug_trace_tags(data: &[u8], limit: usize) -> Vec<(usize, u16, u32, u16)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 8 <= data.len() && out.len() < limit {
        let tag = u16::from_le_bytes([data[i], data[i + 1]]);
        if tag == 0x47aa {
            let h = u32::from_le_bytes([data[i + 2], data[i + 3], data[i + 4], data[i + 5]]);
            let rid = u16::from_le_bytes([data[i + 6], data[i + 7]]);
            out.push((i, tag, h, rid));
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Vfs;

    #[test]
    fn class_hashes_match_adler32_raw() {
        assert_eq!(class_hash("TrackContainer"), HASH_TRACK_CONTAINER);
        assert_eq!(class_hash("Relement"), HASH_RELEMENT);
        assert_eq!(class_hash("ReTriList"), HASH_RE_TRILIST);
        assert_eq!(class_hash("ReTriStrip"), HASH_RE_TRISTRIP);
        assert_eq!(class_hash("ReToonRigid"), HASH_RE_TOON_RIGID);
        assert_eq!(class_hash("ReToonSkinned"), HASH_RE_TOON_SKINNED);
        assert_eq!(class_hash("ReKart"), HASH_RE_KART);
        assert_eq!(class_hash("KartSequence"), HASH_KART_SEQUENCE);
        assert_eq!(class_hash("ReCharacter"), HASH_RE_CHARACTER);
        assert_eq!(class_hash("CharSequence"), HASH_CHAR_SEQUENCE);
        assert_eq!(class_hash("RePet2"), HASH_RE_PET2);
        assert_eq!(class_hash("PetSequence"), HASH_PET_SEQUENCE);
        assert_eq!(class_hash("ToRoad"), HASH_TO_ROAD);
        assert_eq!(class_hash("ToMinimap"), HASH_TO_MINIMAP);
    }

    #[test]
    fn parse_shipped_tracks_karts_chars_and_pets() {
        let data_dir = crate::default_data_dir();
        if !data_dir.is_dir() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("open aaa.pk + .rho");
        for path in [
            "track/village_R01/track.1s",
            "track/village_R01/track_cn.1s",
            "track/village_R01/skydome.1s",
            "track/castle_S01/track.1s",
            "kart/rudolf2/model.1s",
            "kart/pccafe21/f00.1s",
            "kart/quantum2/f03.1s",
            "character/bazzi/costume/model/kungfu.1s",
            "character/bazzi/f07.1s",
            "pet/bear1/model.1s",
            "pet/bear1/unequipped/f13.1s",
        ] {
            let bytes = vfs.read(path).unwrap_or_else(|e| panic!("read {path}: {e}"));
            let root = parse_reobject(&bytes).unwrap_or_else(|e| panic!("parse {path}: {e}"));
            match path {
                p if p.ends_with("track.1s") || p.ends_with("track_cn.1s") => {
                    assert!(matches!(root.kind, ReObjectKind::TrackContainer { .. }), "{path}");
                }
                p if p.ends_with("skydome.1s") => {
                    assert!(matches!(root.kind, ReObjectKind::Relement(_)), "{path}");
                }
                p if p.contains("kart/rudolf2/model") => {
                    assert!(matches!(root.kind, ReObjectKind::ReKart { .. }), "{path}");
                }
                _ => {}
            }
        }
    }
}
