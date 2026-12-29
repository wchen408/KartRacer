//! Track collision geometry, spatial acceleration, raycasting (`ToRoad::ray` / `0x5cc7b0`),
//! and 13-axis OBB-vs-triangle SAT intersection (`0x736980`) extracted from KartRider's `.1s`
//! `ToRoad`, `ToMesh`, `ToEventMesh`, `ToDummy`, and `ToItemCube` nodes.

use std::collections::HashSet;
use std::rc::Rc;

use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use kr_rho::{
    KeyTrack, ReObject,
    anim::{
        eval_quat_xyzw_track, eval_tontroller_time, eval_vec3_track, eval_vis_track,
        key_track_time_range, prs_subtrack_range, quat_track_varies, vec3_track_varies,
        vis_track_varies,
    },
    reobject::{MeshData, ReNode, ReObjectKind, ReXmlNode},
};

/// Steepness cutoff matching `ToRoad::ray` (`_DAT_009b1038 = 0.65f` at `0x5cc7b0`).
pub const DRIVABLE_NORMAL_Z_MIN: f32 = 0.65;

const GRID_CELL_SIZE: f32 = 8.0;

/// High bit tagging `tri_index` values belonging to [`DynamicObstacle`]s (32-bit WASM safe).
const DYN_TRI_TAG: usize = 1 << 30;
const DYN_OBS_SHIFT: u32 = 16;
const DYN_OBS_MASK: usize = 0x3FFF;
const DYN_LOCAL_MASK: usize = (1 << DYN_OBS_SHIFT) - 1;

#[inline]
fn encode_dyn_tri_index(obs_idx: usize, local_idx: usize) -> usize {
    DYN_TRI_TAG | ((obs_idx & DYN_OBS_MASK) << DYN_OBS_SHIFT) | (local_idx & DYN_LOCAL_MASK)
}

#[inline]
fn decode_dyn_tri_index(tri_index: usize) -> Option<(usize, usize)> {
    if (tri_index & DYN_TRI_TAG) != 0 {
        Some((
            (tri_index >> DYN_OBS_SHIFT) & DYN_OBS_MASK,
            tri_index & DYN_LOCAL_MASK,
        ))
    } else {
        None
    }
}

/// High-speed transport belt / rail parameters matching `RailSpec` (`0x52f0e0`, `track/common/rail.xml`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RailSpec {
    /// Minimum forced velocity along rail spline (`minVelocity / 3.6`, m/s; `kart+0x79c`).
    pub min_vel: f32,
    /// Maximum velocity along rail spline (`maxVelocity / 3.6`, m/s; `kart+0x7a0`).
    pub max_vel: f32,
    /// Throttle/brake acceleration multiplier on rail (`accelFactor`; `kart+0x7a4`).
    pub accel_factor: f32,
    /// Drag/resist multiplier (`resistFactor`; `kart+0x7a8`).
    pub resist_factor: f32,
    /// Gravity multiplier while riding rail (`gravityFactor`; `kart+0x7ac`).
    pub gravity_factor: f32,
}

impl Default for RailSpec {
    /// Default fallback rail spec matching `0x52f125` (`min=50 km/h`, `max=300 km/h`, `accel=1`, `resist=1`, `gravity=0.5`).
    fn default() -> Self {
        Self {
            min_vel: 50.0 / 3.6,
            max_vel: 300.0 / 3.6,
            accel_factor: 1.0,
            resist_factor: 1.0,
            gravity_factor: 0.5,
        }
    }
}

impl RailSpec {
    /// Exact rail profiles shipped in `KartRider/track/common/rail.xml` (plus P3587 `mine_I08`'s `donarispeed`).
    pub fn from_id(id: &str) -> Self {
        let lower = id.trim().to_ascii_lowercase();
        match lower.as_str() {
            "highspeed" => Self {
                min_vel: 300.0 / 3.6,
                max_vel: 350.0 / 3.6,
                accel_factor: 2.0,
                resist_factor: 1.0,
                gravity_factor: 0.5,
            },
            "kazamaspeed01" | "donarispeed" => Self {
                min_vel: 250.0 / 3.6,
                max_vel: 300.0 / 3.6,
                accel_factor: 1.0,
                resist_factor: 1.0,
                gravity_factor: 0.5,
            },
            _ => Self::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SurfaceKind {
    Road,
    Dirt,
    Slip,
    /// `<road rail="...">` (`0x67f5f0` / `0x679fb0`): high-speed transport belt / rail (`china_I02`, `castle_I03`, `mine_I05`, etc.).
    Rail(RailSpec),
    Reset,
    /// `DFx.y` (`0x678c80`): multiplies grounded quadratic drag (`drag_factor`) by `x + y * 0.1`.
    /// Values `< 1.0` (e.g. `DF0.7` in `china_I05`, `DF0.1` in `factory_R01`) create low-drag speed zones;
    /// values `> 1.0` (e.g. `DF2.0`..`DF9.9`) create heavy offroad/mud drag.
    Downforce(f32),
    /// `BSx.y` (`0x6791c0`): green boost pad & speed-boosting tunnel strip (`northeu_R01`, `china_I05`, etc.).
    /// Stores exact binary force magnitude `((x * 10000) + (y * 1000)) * 3.0` (e.g. `BS3.0` -> `90000.0`).
    BoostPad(f32),
    /// `JMx.y` or `JMx.y/z.w` (`0x679400`): jump coil / jump pad (`northeu_R01`, `china_I04`, `china_I05`, etc.).
    /// Each `a.b` decodes to `a * 20.0 + b * 2.0` m/s (`forward_vel == up_vel` for 5-char `JMx.y`).
    JumpPad {
        up_vel: f32,
        forward_vel: f32,
    },
    /// `DJx/y/z` (+ optional `/twist[/dur[/spin]]`) (`0x679400`): directional jump pad (`northeu_R02`, `china_I04`, etc.).
    /// Sets kart world velocity directly to `vel`.
    DirectionalJump {
        vel: Vec3,
        twist_dur_s: Option<f32>,
    },
    /// `MZ s x,y,z` (`0x678fd0`): moving/launch zone (`fairy_I04`, `castle_I03`).
    /// Sets XY velocity to `(target_xy - pos_xy) * speed` and triggers 3000ms boost.
    MovingZone {
        speed: f32,
        target_x: f32,
        target_y: f32,
    },
    /// `MR...` (`0x680d30`): magnetic road (`fairy_R01`) — aligns kart up-axis & `58.8 m/s²` normal gravity.
    MagneticRoad,
}

impl SurfaceKind {
    /// Returns true if this surface carries a non-default physics/zone tag (matching `*(in_ECX + 0x120) != 0` in `0x676480`).
    #[inline]
    pub fn is_special(self) -> bool {
        !matches!(self, Self::Road)
    }

    /// Returns true if this surface is a track boost/jump/tunnel/rail/magnetic trigger zone.
    #[inline]
    pub fn is_zone_effect(self) -> bool {
        matches!(
            self,
            Self::Rail(_)
                | Self::BoostPad(_)
                | Self::JumpPad { .. }
                | Self::DirectionalJump { .. }
                | Self::MovingZone { .. }
                | Self::MagneticRoad
        )
    }

    pub fn from_tag(tag: &str) -> Self {
        let trimmed = tag.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower == "리셋" || lower == "retire" || lower.contains("reset") {
            return Self::Reset;
        }
        if let Some(rest) = lower.strip_prefix("rail") {
            let id = rest.trim_start_matches(':').trim();
            return Self::Rail(RailSpec::from_id(id));
        }
        let chars: Vec<char> = trimmed.chars().collect();
        // `DFx.y` (`0x678c80` -> `0x9c3e90 = "DF"`): drag multiplier = d2 + d4 * 0.1
        if chars.len() == 5
            && chars[0] == 'D'
            && chars[1] == 'F'
            && chars[3] == '.'
            && chars[2].is_ascii_digit()
            && chars[4].is_ascii_digit()
        {
            let d2 = (chars[2] as u8 - b'0') as f32;
            let d4 = (chars[4] as u8 - b'0') as f32;
            return Self::Downforce(d2 + d4 * 0.1);
        }
        // `BSx.y` (`0x6791c0` -> `0x9b0fd4 = "BS"`): force_mag = ((d2 * 10000) + (d4 * 1000)) * 3.0
        if chars.len() == 5
            && chars[0] == 'B'
            && chars[1] == 'S'
            && chars[3] == '.'
            && chars[2].is_ascii_digit()
            && chars[4].is_ascii_digit()
        {
            let d2 = (chars[2] as u8 - b'0') as f32;
            let d4 = (chars[4] as u8 - b'0') as f32;
            let force_mag = (d2 * 10000.0 + d4 * 1000.0) * 3.0;
            return Self::BoostPad(force_mag);
        }
        // `JMx.y/z.w` (len 9) or `JMx.y` (len 5) (`0x679400` -> `0x9b0fdc = "JM"`)
        if chars.len() >= 5 && chars[0] == 'J' && chars[1] == 'M' && chars[3] == '.' {
            if chars[2].is_ascii_digit() && chars[4].is_ascii_digit() {
                let up_vel = (chars[2] as u8 - b'0') as f32 * 20.0
                    + (chars[4] as u8 - b'0') as f32 * 2.0;
                if chars.len() == 9
                    && chars[5] == '/'
                    && chars[7] == '.'
                    && chars[6].is_ascii_digit()
                    && chars[8].is_ascii_digit()
                {
                    let forward_vel = (chars[6] as u8 - b'0') as f32 * 20.0
                        + (chars[8] as u8 - b'0') as f32 * 2.0;
                    return Self::JumpPad {
                        up_vel,
                        forward_vel,
                    };
                }
                return Self::JumpPad {
                    up_vel,
                    forward_vel: up_vel,
                };
            }
        }
        // `DJx/y/z[/twist[/dur[/spin]]]` (`0x679400` -> `0x9b0fc8 = "DJ"`)
        if let Some(rest) = trimmed.strip_prefix("DJ") {
            let parts: Vec<&str> = rest.split('/').collect();
            if parts.len() >= 3 {
                let vx = parts[0].trim().parse::<f32>().unwrap_or(0.0);
                let vy = parts[1].trim().parse::<f32>().unwrap_or(0.0);
                let vz = parts[2].trim().parse::<f32>().unwrap_or(0.0);
                let twist_dur_s = if parts.get(3).is_some_and(|t| t.trim() == "twist") {
                    let dur = parts
                        .get(4)
                        .and_then(|s| s.trim().parse::<f32>().ok())
                        .unwrap_or(1.0);
                    Some(dur)
                } else {
                    None
                };
                return Self::DirectionalJump {
                    vel: Vec3::new(vx, vy, vz),
                    twist_dur_s,
                };
            }
        }
        // `MZ s x,y,z` (`0x678fd0` -> `0x9c3e98 = "MZ"`, char[4] == '.'):
        // substrings `(3,3)` -> speed, `(7,3)` -> target_x, `(11,3)` -> target_y
        if chars.len() >= 14 && chars[0] == 'M' && chars[1] == 'Z' && chars[4] == '.' {
            let s_speed: String = chars[3..6].iter().collect();
            let s_x: String = chars[7..10].iter().collect();
            let s_y: String = chars[11..14].iter().collect();
            if let (Ok(speed), Ok(target_x), Ok(target_y)) = (
                s_speed.trim().parse::<f32>(),
                s_x.trim().parse::<f32>(),
                s_y.trim().parse::<f32>(),
            ) {
                return Self::MovingZone {
                    speed,
                    target_x,
                    target_y,
                };
            }
        }
        // `MR...` (`0x680d30` -> `0x9c3f44 = "MR"`): magnetic road
        if chars.len() >= 2 && chars[0] == 'M' && chars[1] == 'R' {
            return Self::MagneticRoad;
        }
        if lower.contains("dirt") {
            return Self::Dirt;
        }
        if lower.contains("slip") {
            return Self::Slip;
        }
        Self::Road
    }
}

/// Computes the world-space pad forward direction (`tri + 0x44..0x4c`) for `BS` and `JM` triangles
/// directly from vertex positions & UVs, matching `FUN_005cc050` (`0x5cc541..0x5cc767`) verbatim.
fn compute_pad_dir(
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    uv0: Vec2,
    uv1: Vec2,
    uv2: Vec2,
) -> Vec3 {
    let duv01 = uv1 - uv0;
    let duv02 = uv2 - uv0;
    let duv12 = uv2 - uv1;
    let e01 = v1 - v0;
    let e02 = v2 - v0;
    let e12 = v2 - v1;
    let du = duv02.x - duv01.x;
    let dir = if du.abs() > 1e-5 {
        let t = duv02.x / du;
        let mut v = e01 * t + e02 * (1.0 - t);
        let dv = (duv01.y - duv02.y) * t + duv02.y;
        if dv < 0.0 {
            v = -v;
        }
        v
    } else {
        let mut v = e12;
        if duv12.y < 0.0 {
            v = -v;
        }
        v
    };
    -dir.normalize_or_zero()
}

#[derive(Debug, Clone)]
pub struct CollisionTri {
    pub v0: Vec3,
    pub v1: Vec3,
    pub v2: Vec3,
    pub normal: Vec3,
    /// UV-derived boost/jump pad world-space forward direction (`tri + 0x44` in `0x5cc050`).
    pub pad_dir: Vec3,
    pub centroid: Vec3,
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
    pub surface: SurfaceKind,
    pub tag: String,
    pub section_index: usize,
    pub is_wall_mesh: bool,
    /// `true` when extracted from a `<road>`-tagged scene mesh (`FUN_005cb770` -> `ToRoad`),
    /// where native `FUN_005cced0` + `FUN_0067aa40` collide single-sided against the authored
    /// front-face normal (after `BackFaceProperty == 3` winding flip) instead of flipping toward center.
    pub from_road_scene: bool,
}

impl CollisionTri {
    fn new(
        v0: Vec3,
        v1: Vec3,
        v2: Vec3,
        tag: String,
        section_index: usize,
        is_wall_mesh: bool,
    ) -> Option<Self> {
        Self::new_with_uvs(v0, v1, v2, None, tag, section_index, is_wall_mesh)
    }

    fn new_with_uvs(
        v0: Vec3,
        v1: Vec3,
        v2: Vec3,
        uvs: Option<[Vec2; 3]>,
        tag: String,
        section_index: usize,
        is_wall_mesh: bool,
    ) -> Option<Self> {
        let surface = SurfaceKind::from_tag(&tag);
        Self::new_with_surface(v0, v1, v2, uvs, surface, tag, section_index, is_wall_mesh)
    }

    #[allow(clippy::too_many_arguments)]
    fn new_with_surface(
        v0: Vec3,
        v1: Vec3,
        v2: Vec3,
        uvs: Option<[Vec2; 3]>,
        surface: SurfaceKind,
        tag: String,
        section_index: usize,
        is_wall_mesh: bool,
    ) -> Option<Self> {
        let e1 = v1 - v0;
        let e2 = v2 - v0;
        let raw_n = e1.cross(e2);
        let len_sq = raw_n.length_squared();
        if len_sq < 1e-10 {
            return None;
        }
        let normal = raw_n / len_sq.sqrt();
        let centroid = (v0 + v1 + v2) / 3.0;
        let aabb_min = v0.min(v1).min(v2);
        let aabb_max = v0.max(v1).max(v2);
        let pad_dir = match (surface, uvs) {
            (SurfaceKind::BoostPad(_) | SurfaceKind::JumpPad { .. }, Some([uv0, uv1, uv2])) => {
                compute_pad_dir(v0, v1, v2, uv0, uv1, uv2)
            }
            _ => Vec3::ZERO,
        };
        Some(Self {
            v0,
            v1,
            v2,
            normal,
            pad_dir,
            centroid,
            aabb_min,
            aabb_max,
            surface,
            tag,
            section_index,
            is_wall_mesh,
            from_road_scene: false,
        })
    }
}

#[derive(Debug, Clone)]
pub struct StartPose {
    pub name: String,
    pub pos: Vec3,
    /// Row-major `rot_3x3` stored in `.1s`, converted to column-major `Mat3` (`col0=right, col1=-forward, col2=up`).
    pub rot: Mat3,
    pub right: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
}

#[derive(Debug, Clone)]
pub struct EventZone {
    pub name: String,
    pub event_name: String,
    pub tris: Vec<[Vec3; 3]>,
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
    pub center: Vec3,
}

#[derive(Debug, Clone)]
pub struct ItemSpawn {
    pub name: String,
    pub pos: Vec3,
    pub rot: Mat3,
    pub item_type: u32,
}

#[derive(Debug, Clone)]
pub struct RayHit {
    pub point: Vec3,
    pub normal: Vec3,
    pub pad_dir: Vec3,
    pub t: f32,
    pub tri_index: usize,
    pub surface: SurfaceKind,
    pub tag: String,
    pub is_mesh_wall: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct RayHitCompact {
    pub point: Vec3,
    pub normal: Vec3,
    pub pad_dir: Vec3,
    pub t: f32,
    pub tri_index: usize,
    pub surface: SurfaceKind,
    pub is_mesh_wall: bool,
}

#[derive(Debug, Clone)]
pub struct ObbHit {
    pub center: Vec3,
    pub normal: Vec3,
    pub tri_index: usize,
    pub surface: SurfaceKind,
    pub tag: String,
    pub penetration: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct ObbContact {
    pub center: Vec3,
    pub normal: Vec3,
    pub tri_index: usize,
    pub surface: SurfaceKind,
    pub penetration: f32,
    pub single_sided: bool,
    pub tri_max_z: f32,
}

#[derive(Debug, Clone)]
struct SpatialGrid2D {
    origin_x: f32,
    origin_y: f32,
    cols: usize,
    rows: usize,
    inv_cell_size: f32,
    /// Flat Compressed Sparse Row (CSR) offsets (`len == cols * rows + 1`) into `cell_tris`.
    cell_offsets: Vec<u32>,
    /// Flat contiguous triangle indices packed cell-by-cell (`u32` = 2x L1/L2 cache density,
    /// zero per-cell Vec indirection, zero per-query sort/dedup copies!).
    cell_tris: Vec<u32>,
}

impl SpatialGrid2D {
    fn build(tris: &[CollisionTri], cell_size: f32) -> Self {
        let inv_cell_size = 1.0 / cell_size.max(1e-3);
        if tris.is_empty() {
            return Self {
                origin_x: 0.0,
                origin_y: 0.0,
                cols: 0,
                rows: 0,
                inv_cell_size,
                cell_offsets: vec![0],
                cell_tris: Vec::new(),
            };
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for tri in tris {
            min_x = min_x.min(tri.aabb_min.x);
            min_y = min_y.min(tri.aabb_min.y);
            max_x = max_x.max(tri.aabb_max.x);
            max_y = max_y.max(tri.aabb_max.y);
        }
        let margin = 1.0;
        let origin_x = min_x - margin;
        let origin_y = min_y - margin;
        let cols = (((max_x + margin - origin_x) * inv_cell_size).ceil() as usize).clamp(1, 512);
        let rows = (((max_y + margin - origin_y) * inv_cell_size).ceil() as usize).clamp(1, 512);
        let num_cells = cols * rows;
        let max_cx = cols as isize - 1;
        let max_cy = rows as isize - 1;

        // Pass 1: count triangle entries per cell.
        let mut counts = vec![0u32; num_cells];
        for tri in tris {
            let cx0 = (((tri.aabb_min.x - origin_x) * inv_cell_size).floor() as isize)
                .clamp(0, max_cx) as usize;
            let cy0 = (((tri.aabb_min.y - origin_y) * inv_cell_size).floor() as isize)
                .clamp(0, max_cy) as usize;
            let cx1 = (((tri.aabb_max.x - origin_x) * inv_cell_size).floor() as isize)
                .clamp(0, max_cx) as usize;
            let cy1 = (((tri.aabb_max.y - origin_y) * inv_cell_size).floor() as isize)
                .clamp(0, max_cy) as usize;
            for cy in cy0..=cy1 {
                let row_base = cy * cols;
                for cx in cx0..=cx1 {
                    counts[row_base + cx] += 1;
                }
            }
        }

        // Prefix sum -> CSR offsets.
        let mut cell_offsets = Vec::with_capacity(num_cells + 1);
        let mut total = 0u32;
        cell_offsets.push(0);
        for &c in &counts {
            total += c;
            cell_offsets.push(total);
        }

        // Pass 2: scatter triangle indices in ascending order (each cell is naturally sorted & unique).
        let mut cursors = cell_offsets[..num_cells].to_vec();
        let mut cell_tris = vec![0u32; total as usize];
        for (idx, tri) in tris.iter().enumerate() {
            let tri_u32 = idx as u32;
            let cx0 = (((tri.aabb_min.x - origin_x) * inv_cell_size).floor() as isize)
                .clamp(0, max_cx) as usize;
            let cy0 = (((tri.aabb_min.y - origin_y) * inv_cell_size).floor() as isize)
                .clamp(0, max_cy) as usize;
            let cx1 = (((tri.aabb_max.x - origin_x) * inv_cell_size).floor() as isize)
                .clamp(0, max_cx) as usize;
            let cy1 = (((tri.aabb_max.y - origin_y) * inv_cell_size).floor() as isize)
                .clamp(0, max_cy) as usize;
            for cy in cy0..=cy1 {
                let row_base = cy * cols;
                for cx in cx0..=cx1 {
                    let cell = row_base + cx;
                    let dst = cursors[cell] as usize;
                    cell_tris[dst] = tri_u32;
                    cursors[cell] = (dst + 1) as u32;
                }
            }
        }

        Self {
            origin_x,
            origin_y,
            cols,
            rows,
            inv_cell_size,
            cell_offsets,
            cell_tris,
        }
    }

    #[inline]
    fn cell_bounds_xy(
        &self,
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
    ) -> Option<(usize, usize, usize, usize)> {
        if self.cols == 0 || self.rows == 0 {
            return None;
        }
        let x0 = ((min_x - self.origin_x) * self.inv_cell_size).floor() as isize;
        let y0 = ((min_y - self.origin_y) * self.inv_cell_size).floor() as isize;
        let x1 = ((max_x - self.origin_x) * self.inv_cell_size).floor() as isize;
        let y1 = ((max_y - self.origin_y) * self.inv_cell_size).floor() as isize;
        if x1 < 0 || y1 < 0 || x0 >= self.cols as isize || y0 >= self.rows as isize {
            return None;
        }
        let cx0 = x0.max(0) as usize;
        let cy0 = y0.max(0) as usize;
        let cx1 = (x1.min(self.cols as isize - 1)) as usize;
        let cy1 = (y1.min(self.rows as isize - 1)) as usize;
        Some((cx0, cy0, cx1, cy1))
    }

    #[inline]
    fn cell_slice(&self, cx: usize, cy: usize) -> &[u32] {
        let cell = cy * self.cols + cx;
        let start = self.cell_offsets[cell] as usize;
        let end = self.cell_offsets[cell + 1] as usize;
        &self.cell_tris[start..end]
    }
}

#[derive(Debug, Clone)]
pub struct TrackSummary {
    pub name: String,
    pub road_section_count: usize,
    pub road_tris1_count: usize,
    pub road_tris2_count: usize,
    pub wall_mesh_count: usize,
    pub wall_tri_count: usize,
    pub start_dummies: usize,
    pub event_zones: usize,
    pub item_spawns: usize,
    pub surface_tags: Vec<String>,
}

#[derive(Debug, Clone)]
struct DynamicSubTrack {
    start_ms: f32,
    end_ms: f32,
    track: KeyTrack,
}

#[derive(Debug, Clone)]
struct DynamicPrsAnim {
    header: [u32; 8],
    pos: Option<DynamicSubTrack>,
    rot: Option<DynamicSubTrack>,
    scale: Option<DynamicSubTrack>,
}

#[derive(Debug, Clone)]
struct DynamicVisAnim {
    header: [u32; 8],
    start_ms: f32,
    end_ms: f32,
    track: KeyTrack,
}

#[derive(Debug, Clone)]
struct DynamicAnimNode {
    name: String,
    parent: Option<usize>,
    /// Accumulated static transform from nearest animated ancestor (or root) to this node's parent.
    pre_xf: Mat4,
    rest_rot_3x3: [f32; 9],
    rest_trans: [f32; 3],
    rest_scale: [f32; 3],
    prs: Option<DynamicPrsAnim>,
    vis: Option<DynamicVisAnim>,
}

impl DynamicAnimNode {
    fn eval_local(&self, elapsed_ms: f32) -> (Mat4, bool) {
        if let Some(ref v) = self.vis {
            let t = eval_tontroller_time(v.header, v.start_ms, v.end_ms, elapsed_ms);
            if !eval_vis_track(&v.track, t).unwrap_or(true) {
                return (Mat4::IDENTITY, false);
            }
        }
        let mut rot_3x3 = self.rest_rot_3x3;
        let mut trans = self.rest_trans;
        let mut scale = self.rest_scale;
        if let Some(ref prs) = self.prs {
            if let Some(ref pos) = prs.pos {
                let t = eval_tontroller_time(prs.header, pos.start_ms, pos.end_ms, elapsed_ms);
                if let Some(p) = eval_vec3_track(&pos.track, t) {
                    trans = p;
                }
            }
            if let Some(ref rot) = prs.rot {
                let t = eval_tontroller_time(prs.header, rot.start_ms, rot.end_ms, elapsed_ms);
                if let Some(q) = eval_quat_xyzw_track(&rot.track, t) {
                    rot_3x3 = mat3_to_row_major(Mat3::from_quat(Quat::from_array(q)));
                }
            }
            if let Some(ref scl) = prs.scale {
                let t = eval_tontroller_time(prs.header, scl.start_ms, scl.end_ms, elapsed_ms);
                if let Some(s) = eval_vec3_track(&scl.track, t) {
                    scale = s;
                }
            }
        }
        (self.pre_xf * local_matrix(rot_3x3, trans, scale), true)
    }
}

#[derive(Debug, Clone)]
struct DynamicLocalTri {
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    uvs: Option<[Vec2; 3]>,
    surface: SurfaceKind,
    tag_idx: u16,
}

/// Animated `<road>` collision obstacle (auto-closing doors, hydraulic presses, moving bridges)
/// whose triangles are transformed in lockstep with `TrackAnimator` every simulation tick.
#[derive(Debug, Clone)]
pub struct DynamicObstacle {
    pub name: String,
    node_idx: usize,
    tags: Vec<String>,
    local_tris: Vec<DynamicLocalTri>,
    road_tris: Vec<CollisionTri>,
    road_tag_idx: Vec<u16>,
    wall_tris: Vec<CollisionTri>,
    wall_tag_idx: Vec<u16>,
    visible: bool,
    aabb_min: Vec3,
    aabb_max: Vec3,
    last_eval_valid: bool,
    last_visible: bool,
    last_world_xf: Mat4,
}

impl DynamicObstacle {
    pub fn aabb(&self) -> (Vec3, Vec3) {
        (self.aabb_min, self.aabb_max)
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    fn new(name: String, node_idx: usize) -> Self {
        Self {
            name,
            node_idx,
            tags: Vec::new(),
            local_tris: Vec::new(),
            road_tris: Vec::new(),
            road_tag_idx: Vec::new(),
            wall_tris: Vec::new(),
            wall_tag_idx: Vec::new(),
            visible: false,
            aabb_min: Vec3::splat(f32::INFINITY),
            aabb_max: Vec3::splat(f32::NEG_INFINITY),
            last_eval_valid: false,
            last_visible: false,
            last_world_xf: Mat4::IDENTITY,
        }
    }

    fn intern_tag(&mut self, tag: &str) -> u16 {
        if let Some(pos) = self.tags.iter().position(|t| t == tag) {
            return pos as u16;
        }
        let idx = self.tags.len().min(u16::MAX as usize) as u16;
        if (idx as usize) == self.tags.len() {
            self.tags.push(tag.to_string());
        }
        idx
    }
}

/// Complete collision & spatial query representation for a parsed KartRider track `.1s`.
#[derive(Debug, Clone)]
pub struct TrackCollisionWorld {
    pub name: String,
    pub road_tris: Vec<CollisionTri>,
    pub wall_tris: Vec<CollisionTri>,
    pub starts: Vec<StartPose>,
    pub event_zones: Vec<EventZone>,
    pub item_spawns: Vec<ItemSpawn>,
    pub minimap_params: Option<[f32; 6]>,
    pub has_magnetic_road: bool,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    road_section_count: usize,
    road_tris1_count: usize,
    road_tris2_count: usize,
    wall_mesh_count: usize,
    road_grid: SpatialGrid2D,
    wall_grid: SpatialGrid2D,
    dyn_nodes: Vec<DynamicAnimNode>,
    dynamic_obstacles: Vec<DynamicObstacle>,
    dyn_node_worlds: Vec<(Mat4, bool)>,
    last_dyn_eval_ms: f32,
}

impl TrackCollisionWorld {
    /// Builds a collision world directly from a parsed `.1s` [`ReObject`] (`TrackContainer`).
    pub fn from_track(root: &ReObject) -> Self {
        let mut world = Self {
            name: String::new(),
            road_tris: Vec::new(),
            wall_tris: Vec::new(),
            starts: Vec::new(),
            event_zones: Vec::new(),
            item_spawns: Vec::new(),
            minimap_params: None,
            has_magnetic_road: false,
            bounds_min: Vec3::splat(f32::INFINITY),
            bounds_max: Vec3::splat(f32::NEG_INFINITY),
            road_section_count: 0,
            road_tris1_count: 0,
            road_tris2_count: 0,
            wall_mesh_count: 0,
            road_grid: SpatialGrid2D::build(&[], GRID_CELL_SIZE),
            wall_grid: SpatialGrid2D::build(&[], GRID_CELL_SIZE),
            dyn_nodes: Vec::new(),
            dynamic_obstacles: Vec::new(),
            dyn_node_worlds: Vec::new(),
            last_dyn_eval_ms: f32::NEG_INFINITY,
        };
        world.collect_obj(root);
        world.prune_dynamic_obstacles();
        world.update_dynamic_obstacles(0.0);
        for obs in &world.dynamic_obstacles {
            if obs.visible && obs.aabb_min.x.is_finite() {
                world.bounds_min = world.bounds_min.min(obs.aabb_min);
                world.bounds_max = world.bounds_max.max(obs.aabb_max);
            }
        }
        if world.bounds_min.x.is_infinite() {
            world.bounds_min = Vec3::ZERO;
            world.bounds_max = Vec3::ZERO;
        }
        world.has_magnetic_road = world
            .road_tris
            .iter()
            .any(|t| t.surface == SurfaceKind::MagneticRoad)
            || world.dynamic_obstacles.iter().any(|obs| {
                obs.local_tris
                    .iter()
                    .any(|lt| lt.surface == SurfaceKind::MagneticRoad)
            });
        world.road_grid = SpatialGrid2D::build(&world.road_tris, GRID_CELL_SIZE);
        world.wall_grid = SpatialGrid2D::build(&world.wall_tris, GRID_CELL_SIZE);
        world
    }

    /// Number of animated dynamic collision obstacles (doors, presses, moving bridges) on this track.
    pub fn dynamic_obstacle_count(&self) -> usize {
        self.dynamic_obstacles.len()
    }

    /// Read-only view of animated dynamic collision obstacles (for diagnostics and tests).
    pub fn dynamic_obstacles(&self) -> &[DynamicObstacle] {
        &self.dynamic_obstacles
    }

    /// Advances all animated moving-obstacle collision meshes to `elapsed_ms`, matching
    /// `kr_render::track_anim::TrackAnimator::apply` 1:1 with zero heap allocations.
    pub fn update_dynamic_obstacles(&mut self, elapsed_ms: f32) {
        if self.dynamic_obstacles.is_empty() {
            return;
        }
        if (elapsed_ms - self.last_dyn_eval_ms).abs() < 1e-4 {
            return;
        }
        self.last_dyn_eval_ms = elapsed_ms;

        self.dyn_node_worlds.clear();
        self.dyn_node_worlds.reserve(self.dyn_nodes.len());
        for node in &self.dyn_nodes {
            let (local_m, local_vis) = node.eval_local(elapsed_ms);
            let (world_m, world_vis) = match node.parent {
                Some(p) => {
                    let (pm, pv) = self.dyn_node_worlds[p];
                    (pm * local_m, pv && local_vis)
                }
                None => (local_m, local_vis),
            };
            self.dyn_node_worlds.push((world_m, world_vis));
        }

        for obs in &mut self.dynamic_obstacles {
            let (world_xf, vis) = self.dyn_node_worlds[obs.node_idx];
            if obs.last_eval_valid && obs.last_visible == vis && obs.last_world_xf == world_xf {
                continue;
            }
            obs.last_eval_valid = true;
            obs.last_visible = vis;
            obs.last_world_xf = world_xf;
            obs.road_tris.clear();
            obs.road_tag_idx.clear();
            obs.wall_tris.clear();
            obs.wall_tag_idx.clear();

            if !vis {
                obs.visible = false;
                obs.aabb_min = Vec3::splat(f32::INFINITY);
                obs.aabb_max = Vec3::splat(f32::NEG_INFINITY);
                continue;
            }

            let mut aabb_min = Vec3::splat(f32::INFINITY);
            let mut aabb_max = Vec3::splat(f32::NEG_INFINITY);
            for lt in &obs.local_tris {
                let v0 = world_xf.transform_point3(lt.v0);
                let v1 = world_xf.transform_point3(lt.v1);
                let v2 = world_xf.transform_point3(lt.v2);
                if let Some(mut tri) = CollisionTri::new_with_surface(
                    v0,
                    v1,
                    v2,
                    lt.uvs,
                    lt.surface,
                    String::new(),
                    0,
                    false,
                ) {
                    tri.from_road_scene = true;
                    aabb_min = aabb_min.min(tri.aabb_min);
                    aabb_max = aabb_max.max(tri.aabb_max);
                    if tri.surface == SurfaceKind::MagneticRoad
                        || tri.normal.z.abs() >= DRIVABLE_NORMAL_Z_MIN
                    {
                        obs.road_tris.push(tri);
                        obs.road_tag_idx.push(lt.tag_idx);
                    } else {
                        tri.is_wall_mesh = true;
                        obs.wall_tris.push(tri);
                        obs.wall_tag_idx.push(lt.tag_idx);
                    }
                }
            }
            obs.visible = !obs.road_tris.is_empty() || !obs.wall_tris.is_empty();
            obs.aabb_min = aabb_min;
            obs.aabb_max = aabb_max;
        }
    }

    fn prune_dynamic_obstacles(&mut self) {
        self.dynamic_obstacles
            .retain(|obs| !obs.local_tris.is_empty());
        if self.dynamic_obstacles.is_empty() {
            self.dyn_nodes.clear();
            return;
        }
        let mut node_used = vec![false; self.dyn_nodes.len()];
        for obs in &self.dynamic_obstacles {
            let mut cur = Some(obs.node_idx);
            while let Some(i) = cur {
                if node_used[i] {
                    break;
                }
                node_used[i] = true;
                cur = self.dyn_nodes[i].parent;
            }
        }
        let mut old_to_new = vec![None; self.dyn_nodes.len()];
        let mut live_nodes = Vec::with_capacity(self.dyn_nodes.len());
        for (old_i, mut node) in std::mem::take(&mut self.dyn_nodes).into_iter().enumerate() {
            if !node_used[old_i] {
                continue;
            }
            node.parent = node.parent.and_then(|p| old_to_new[p]);
            let new_i = live_nodes.len();
            old_to_new[old_i] = Some(new_i);
            live_nodes.push(node);
        }
        self.dyn_nodes = live_nodes;
        for obs in &mut self.dynamic_obstacles {
            obs.node_idx = old_to_new[obs.node_idx].expect("live obstacle node_idx");
        }
    }

    /// Builds a flat test track (`size x size` meters at `z = 0`) with an optional vertical wall
    /// at `x = wall_x` for deterministic vehicle dynamics & wall collision tests.
    pub fn flat_test_arena(half_size: f32, wall_x: Option<f32>) -> Self {
        Self::flat_test_arena_with_surface(half_size, wall_x, "road")
    }

    /// Variant of [`Self::flat_test_arena`] tagging road triangles with `road_tag` (`"road"`, `"dirt"`, `"slip"`).
    pub fn flat_test_arena_with_surface(
        half_size: f32,
        wall_x: Option<f32>,
        road_tag: &str,
    ) -> Self {
        let s = half_size;
        let mut road_tris = Vec::new();
        let a = Vec3::new(-s, -s, 0.0);
        let b = Vec3::new(s, -s, 0.0);
        let c = Vec3::new(s, s, 0.0);
        let d = Vec3::new(-s, s, 0.0);
        if let Some(t) = CollisionTri::new(a, b, c, road_tag.into(), 0, false) {
            road_tris.push(t);
        }
        if let Some(t) = CollisionTri::new(a, c, d, road_tag.into(), 0, false) {
            road_tris.push(t);
        }
        let mut wall_tris = Vec::new();
        if let Some(wx) = wall_x {
            let w0 = Vec3::new(wx, -s, -1.0);
            let w1 = Vec3::new(wx, s, -1.0);
            let w2 = Vec3::new(wx, s, 6.0);
            let w3 = Vec3::new(wx, -s, 6.0);
            if let Some(t) = CollisionTri::new(w0, w1, w2, "wall".into(), 0, true) {
                wall_tris.push(t);
            }
            if let Some(t) = CollisionTri::new(w0, w2, w3, "wall".into(), 0, true) {
                wall_tris.push(t);
            }
        }
        let road_grid = SpatialGrid2D::build(&road_tris, GRID_CELL_SIZE);
        let wall_grid = SpatialGrid2D::build(&wall_tris, GRID_CELL_SIZE);
        Self {
            name: "test_arena".into(),
            road_tris,
            wall_tris,
            starts: vec![StartPose {
                name: "start".into(),
                pos: Vec3::new(0.0, 0.0, 0.2),
                rot: Mat3::from_cols(Vec3::X, Vec3::Y, Vec3::Z),
                right: Vec3::X,
                forward: Vec3::Y,
                up: Vec3::Z,
            }],
            event_zones: Vec::new(),
            item_spawns: Vec::new(),
            minimap_params: None,
            has_magnetic_road: false,
            bounds_min: Vec3::new(-s, -s, -1.0),
            bounds_max: Vec3::new(s, s, 6.0),
            road_section_count: 1,
            road_tris1_count: 2,
            road_tris2_count: 0,
            wall_mesh_count: usize::from(wall_x.is_some()),
            road_grid,
            wall_grid,
            dyn_nodes: Vec::new(),
            dynamic_obstacles: Vec::new(),
            dyn_node_worlds: Vec::new(),
            last_dyn_eval_ms: 0.0,
        }
    }

    /// Builds a deterministic sloped crest + downhill landing test track along `+Y`:
    /// - Flat run-up (`y in [-20, 120]`, `z = 0`)
    /// - Gentle uphill launch ramp (`y in [120, 145]`, rising `0 -> +4.0 m`, ~9.1° pitch)
    /// - Steep downhill landing slope (`y in [145, 220]`, dropping `+4.0 -> -11.0 m`, ~11.3° downhill)
    /// - Wide flat runoff (`y in [220, 480]`, `z = -11.0 m`)
    /// Designed to audit airborne slope jumps while drifting and landing into dragging drift (`拖漂`).
    pub fn sloped_jump_arena(half_width: f32) -> Self {
        let w = half_width;
        let mut road_tris = Vec::new();
        let mut push_quad = |y0: f32, z0: f32, y1: f32, z1: f32| {
            let a = Vec3::new(-w, y0, z0);
            let b = Vec3::new(w, y0, z0);
            let c = Vec3::new(w, y1, z1);
            let d = Vec3::new(-w, y1, z1);
            if let Some(t) = CollisionTri::new(a, b, c, "road".into(), 0, false) {
                road_tris.push(t);
            }
            if let Some(t) = CollisionTri::new(a, c, d, "road".into(), 0, false) {
                road_tris.push(t);
            }
        };
        push_quad(-20.0, 0.0, 120.0, 0.0);
        push_quad(120.0, 0.0, 145.0, 4.0);
        push_quad(145.0, 4.0, 220.0, -11.0);
        push_quad(220.0, -11.0, 480.0, -11.0);

        let road_grid = SpatialGrid2D::build(&road_tris, GRID_CELL_SIZE);
        let wall_grid = SpatialGrid2D::build(&[], GRID_CELL_SIZE);
        Self {
            name: "sloped_jump_arena".into(),
            road_tris,
            wall_tris: Vec::new(),
            starts: vec![StartPose {
                name: "start".into(),
                pos: Vec3::new(0.0, 0.0, 0.2),
                rot: Mat3::from_cols(Vec3::X, Vec3::Y, Vec3::Z),
                right: Vec3::X,
                forward: Vec3::Y,
                up: Vec3::Z,
            }],
            event_zones: Vec::new(),
            item_spawns: Vec::new(),
            minimap_params: None,
            has_magnetic_road: false,
            bounds_min: Vec3::new(-w, -20.0, -12.0),
            bounds_max: Vec3::new(w, 480.0, 8.0),
            road_section_count: 4,
            road_tris1_count: 8,
            road_tris2_count: 0,
            wall_mesh_count: 0,
            road_grid,
            wall_grid,
            dyn_nodes: Vec::new(),
            dynamic_obstacles: Vec::new(),
            dyn_node_worlds: Vec::new(),
            last_dyn_eval_ms: 0.0,
        }
    }

    pub fn summary(&self) -> TrackSummary {
        let mut tags = HashSet::new();
        for t in &self.road_tris {
            if !t.tag.is_empty() {
                tags.insert(t.tag.clone());
            }
        }
        for t in &self.wall_tris {
            if !t.tag.is_empty() {
                tags.insert(t.tag.clone());
            }
        }
        for obs in &self.dynamic_obstacles {
            for tag in &obs.tags {
                if !tag.is_empty() {
                    tags.insert(tag.clone());
                }
            }
        }
        let mut surface_tags: Vec<String> = tags.into_iter().collect();
        surface_tags.sort();
        TrackSummary {
            name: self.name.clone(),
            road_section_count: self.road_section_count,
            road_tris1_count: self.road_tris1_count,
            road_tris2_count: self.road_tris2_count,
            wall_mesh_count: self.wall_mesh_count,
            wall_tri_count: self.wall_tris.len(),
            start_dummies: self.starts.len(),
            event_zones: self.event_zones.len(),
            item_spawns: self.item_spawns.len(),
            surface_tags,
        }
    }

    /// Returns the primary starting grid pose (`"start"` dummy, or first available dummy).
    pub fn primary_start(&self) -> Option<&StartPose> {
        self.starts
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case("start"))
            .or_else(|| self.starts.first())
    }

    /// Look up the original surface/mesh tag string for a hit triangle index.
    #[inline]
    pub fn tri_tag(&self, tri_index: usize, is_wall_mesh: bool) -> &str {
        if let Some((obs_idx, local_idx)) = decode_dyn_tri_index(tri_index) {
            return self
                .dynamic_obstacles
                .get(obs_idx)
                .and_then(|obs| {
                    let tag_i = if is_wall_mesh {
                        obs.wall_tag_idx.get(local_idx)
                    } else {
                        obs.road_tag_idx.get(local_idx)
                    }?;
                    obs.tags.get(*tag_i as usize)
                })
                .map(String::as_str)
                .unwrap_or("");
        }
        let slice = if is_wall_mesh {
            &self.wall_tris
        } else {
            &self.road_tris
        };
        slice.get(tri_index).map(|t| t.tag.as_str()).unwrap_or("")
    }

    /// Raycast matching `GoTrack::ray` (`0x5cd920`) + `ToRoad::ray` (`0x5cc7b0`).
    ///
    /// `ray_vec` is the non-normalized segment vector (`origin + ray_vec * t`, `t in (0, 1)`).
    pub fn raycast_track(&self, origin: Vec3, ray_vec: Vec3, include_steep: bool) -> Option<RayHit> {
        let mut scratch = Vec::new();
        self.raycast_track_fast(origin, ray_vec, include_steep, &mut scratch)
            .map(|h| RayHit {
                point: h.point,
                normal: h.normal,
                pad_dir: h.pad_dir,
                t: h.t,
                tri_index: h.tri_index,
                surface: h.surface,
                tag: self.tri_tag(h.tri_index, h.is_mesh_wall).to_string(),
                is_mesh_wall: h.is_mesh_wall,
            })
    }

    /// Zero-allocation raycast reusing `scratch` and omitting per-triangle `String` clones.
    pub fn raycast_track_fast(
        &self,
        origin: Vec3,
        ray_vec: Vec3,
        include_steep: bool,
        scratch: &mut Vec<usize>,
    ) -> Option<RayHitCompact> {
        let mut best =
            self.raycast_tris_compact(&self.road_tris, &self.road_grid, origin, ray_vec, include_steep, scratch);
        if let Some(wall_hit) =
            self.raycast_tris_compact(&self.wall_tris, &self.wall_grid, origin, ray_vec, true, scratch)
            && best.as_ref().is_none_or(|b| wall_hit.t <= b.t)
        {
            best = Some(wall_hit);
        }
        if !self.dynamic_obstacles.is_empty() {
            self.raycast_dynamic_obstacles(origin, ray_vec, include_steep, true, &mut best);
        }
        best
    }

    /// Zero-allocation downward/surface raycast restricted strictly to drivable `road_tris`
    /// (excluding wall/guardrail/building meshes so AI ground snapping never climbs onto walls).
    pub fn raycast_road_only_fast(
        &self,
        origin: Vec3,
        ray_vec: Vec3,
        include_steep: bool,
        scratch: &mut Vec<usize>,
    ) -> Option<RayHitCompact> {
        let mut best = self.raycast_tris_compact(
            &self.road_tris,
            &self.road_grid,
            origin,
            ray_vec,
            include_steep,
            scratch,
        );
        if !self.dynamic_obstacles.is_empty() {
            self.raycast_dynamic_obstacles(origin, ray_vec, include_steep, false, &mut best);
        }
        best
    }

    /// Zero-allocation horizontal lateral wall/guardrail clearance probe (`origin -> origin + dir * max_dist`).
    /// Tests all `wall_tris` AND steep (`|normal.z| < DRIVABLE_NORMAL_Z_MIN`) `road_tris` curbs/barriers
    /// and returns the exact distance in meters to the nearest obstruction.
    pub fn raycast_lateral_wall_dist(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        scratch: &mut Vec<usize>,
    ) -> Option<f32> {
        if max_dist <= 1e-3 || dir.length_squared() <= 1e-6 {
            return None;
        }
        let ray_vec = dir.normalize() * max_dist;
        let mut best_t: Option<f32> = None;

        if let Some(wh) =
            self.raycast_tris_compact(&self.wall_tris, &self.wall_grid, origin, ray_vec, true, scratch)
        {
            best_t = Some(wh.t);
        }

        // Also check steep road-mesh barriers/curbs (`|normal.z| < DRIVABLE_NORMAL_Z_MIN`)!
        let end = origin + ray_vec;
        let min_x = origin.x.min(end.x) - 0.1;
        let min_y = origin.y.min(end.y) - 0.1;
        let min_z = origin.z.min(end.z) - 0.1;
        let max_x = origin.x.max(end.x) + 0.1;
        let max_y = origin.y.max(end.y) + 0.1;
        let max_z = origin.z.max(end.z) + 0.1;
        if let Some((cx0, cy0, cx1, cy1)) =
            self.road_grid.cell_bounds_xy(min_x, min_y, max_x, max_y)
        {
            for cy in cy0..=cy1 {
                for cx in cx0..=cx1 {
                    for &raw_idx in self.road_grid.cell_slice(cx, cy) {
                        let tri = &self.road_tris[raw_idx as usize];
                        if tri.surface == SurfaceKind::MagneticRoad
                            || tri.normal.z.abs() >= DRIVABLE_NORMAL_Z_MIN
                        {
                            continue;
                        }
                        if tri.aabb_max.z < min_z
                            || tri.aabb_min.z > max_z
                            || tri.aabb_max.x < min_x
                            || tri.aabb_min.x > max_x
                            || tri.aabb_max.y < min_y
                            || tri.aabb_min.y > max_y
                        {
                            continue;
                        }
                        if let Some(t) =
                            intersect_segment_triangle(origin, ray_vec, tri.v0, tri.v1, tri.v2)
                        {
                            if t > 0.0 && t < 1.0 && best_t.is_none_or(|b| t < b) {
                                best_t = Some(t);
                            }
                        }
                    }
                }
            }
        }
        for obs in &self.dynamic_obstacles {
            if !obs.visible
                || obs.aabb_max.z < min_z
                || obs.aabb_min.z > max_z
                || obs.aabb_max.x < min_x
                || obs.aabb_min.x > max_x
                || obs.aabb_max.y < min_y
                || obs.aabb_min.y > max_y
            {
                continue;
            }
            for tri in &obs.wall_tris {
                if tri.aabb_max.z < min_z
                    || tri.aabb_min.z > max_z
                    || tri.aabb_max.x < min_x
                    || tri.aabb_min.x > max_x
                    || tri.aabb_max.y < min_y
                    || tri.aabb_min.y > max_y
                {
                    continue;
                }
                if let Some(t) =
                    intersect_segment_triangle(origin, ray_vec, tri.v0, tri.v1, tri.v2)
                {
                    if t > 0.0 && t < 1.0 && best_t.is_none_or(|b| t < b) {
                        best_t = Some(t);
                    }
                }
            }
            for tri in &obs.road_tris {
                if tri.surface == SurfaceKind::MagneticRoad
                    || tri.normal.z.abs() >= DRIVABLE_NORMAL_Z_MIN
                {
                    continue;
                }
                if tri.aabb_max.z < min_z
                    || tri.aabb_min.z > max_z
                    || tri.aabb_max.x < min_x
                    || tri.aabb_min.x > max_x
                    || tri.aabb_max.y < min_y
                    || tri.aabb_min.y > max_y
                {
                    continue;
                }
                if let Some(t) =
                    intersect_segment_triangle(origin, ray_vec, tri.v0, tri.v1, tri.v2)
                {
                    if t > 0.0 && t < 1.0 && best_t.is_none_or(|b| t < b) {
                        best_t = Some(t);
                    }
                }
            }
        }
        best_t.map(|t| t * max_dist)
    }

    /// Floor OBB sweep matching `ToRoad::down` (`0x5cced0` + `0x736980`).
    pub fn query_obb_road(
        &self,
        center: Vec3,
        rot: Mat3,
        half_extents: Vec3,
        scratch: &mut Vec<usize>,
    ) -> Vec<ObbHit> {
        let mut contacts = Vec::new();
        self.query_obb_road_into(center, rot, half_extents, scratch, &mut contacts);
        contacts
            .into_iter()
            .map(|c| ObbHit {
                center: c.center,
                normal: c.normal,
                tri_index: c.tri_index,
                surface: c.surface,
                tag: self.tri_tag(c.tri_index, false).to_string(),
                penetration: c.penetration,
            })
            .collect()
    }

    /// Zero-allocation floor OBB sweep appending into `out_hits`.
    pub fn query_obb_road_into(
        &self,
        center: Vec3,
        rot: Mat3,
        half_extents: Vec3,
        scratch: &mut Vec<usize>,
        out_hits: &mut Vec<ObbContact>,
    ) {
        query_obb_in_grid_into(
            &self.road_tris,
            &self.road_grid,
            center,
            rot,
            half_extents,
            scratch,
            out_hits,
        );
        if !self.dynamic_obstacles.is_empty() {
            append_dynamic_obb_contacts(
                &self.dynamic_obstacles,
                false,
                center,
                rot,
                half_extents,
                out_hits,
            );
        }
    }

    /// Wall OBB sweep matching `ToMesh::sweep` (`0x71e960` + `0x736980`).
    pub fn query_obb_walls(
        &self,
        center: Vec3,
        rot: Mat3,
        half_extents: Vec3,
        scratch: &mut Vec<usize>,
    ) -> Vec<ObbHit> {
        let mut contacts = Vec::new();
        self.query_obb_walls_into(center, rot, half_extents, scratch, &mut contacts);
        contacts
            .into_iter()
            .map(|c| ObbHit {
                center: c.center,
                normal: c.normal,
                tri_index: c.tri_index,
                surface: c.surface,
                tag: self.tri_tag(c.tri_index, true).to_string(),
                penetration: c.penetration,
            })
            .collect()
    }

    /// Zero-allocation wall OBB sweep appending into `out_hits`.
    pub fn query_obb_walls_into(
        &self,
        center: Vec3,
        rot: Mat3,
        half_extents: Vec3,
        scratch: &mut Vec<usize>,
        out_hits: &mut Vec<ObbContact>,
    ) {
        query_obb_in_grid_into(
            &self.wall_tris,
            &self.wall_grid,
            center,
            rot,
            half_extents,
            scratch,
            out_hits,
        );
        if !self.dynamic_obstacles.is_empty() {
            append_dynamic_obb_contacts(
                &self.dynamic_obstacles,
                true,
                center,
                rot,
                half_extents,
                out_hits,
            );
        }
    }

    fn raycast_dynamic_obstacles(
        &self,
        origin: Vec3,
        ray_vec: Vec3,
        include_steep_road: bool,
        include_walls: bool,
        best: &mut Option<RayHitCompact>,
    ) {
        let end = origin + ray_vec;
        let min_x = origin.x.min(end.x) - 0.1;
        let min_y = origin.y.min(end.y) - 0.1;
        let min_z = origin.z.min(end.z) - 0.1;
        let max_x = origin.x.max(end.x) + 0.1;
        let max_y = origin.y.max(end.y) + 0.1;
        let max_z = origin.z.max(end.z) + 0.1;

        for (obs_idx, obs) in self.dynamic_obstacles.iter().enumerate() {
            if !obs.visible
                || obs.aabb_max.z < min_z
                || obs.aabb_min.z > max_z
                || obs.aabb_max.x < min_x
                || obs.aabb_min.x > max_x
                || obs.aabb_max.y < min_y
                || obs.aabb_min.y > max_y
            {
                continue;
            }
            for (local_idx, tri) in obs.road_tris.iter().enumerate() {
                consider_ray_tri(
                    tri,
                    encode_dyn_tri_index(obs_idx, local_idx),
                    origin,
                    ray_vec,
                    min_x,
                    min_y,
                    min_z,
                    max_x,
                    max_y,
                    max_z,
                    include_steep_road,
                    best,
                );
            }
            if include_walls {
                for (local_idx, tri) in obs.wall_tris.iter().enumerate() {
                    consider_ray_tri(
                        tri,
                        encode_dyn_tri_index(obs_idx, local_idx),
                        origin,
                        ray_vec,
                        min_x,
                        min_y,
                        min_z,
                        max_x,
                        max_y,
                        max_z,
                        true,
                        best,
                    );
                }
            }
        }
    }

    fn raycast_tris_compact(
        &self,
        tris: &[CollisionTri],
        grid: &SpatialGrid2D,
        origin: Vec3,
        ray_vec: Vec3,
        include_steep: bool,
        _scratch: &mut Vec<usize>,
    ) -> Option<RayHitCompact> {
        let end = origin + ray_vec;
        let min_x = origin.x.min(end.x) - 0.1;
        let min_y = origin.y.min(end.y) - 0.1;
        let min_z = origin.z.min(end.z) - 0.1;
        let max_x = origin.x.max(end.x) + 0.1;
        let max_y = origin.y.max(end.y) + 0.1;
        let max_z = origin.z.max(end.z) + 0.1;

        let (cx0, cy0, cx1, cy1) = grid.cell_bounds_xy(min_x, min_y, max_x, max_y)?;

        let mut best: Option<RayHitCompact> = None;
        for cy in cy0..=cy1 {
            for cx in cx0..=cx1 {
                for &raw_idx in grid.cell_slice(cx, cy) {
                    let idx = raw_idx as usize;
                    consider_ray_tri(
                        &tris[idx],
                        idx,
                        origin,
                        ray_vec,
                        min_x,
                        min_y,
                        min_z,
                        max_x,
                        max_y,
                        max_z,
                        include_steep,
                        &mut best,
                    );
                }
            }
        }
        best
    }

    fn collect_obj(&mut self, obj: &ReObject) {
        match &obj.kind {
            ReObjectKind::TrackContainer { name, scene, objects } => {
                if self.name.is_empty() {
                    self.name = name.clone();
                }
                self.collect_scene(scene, Mat4::IDENTITY, None, None, 2);
                for child in objects {
                    self.collect_obj(child);
                }
            }
            ReObjectKind::ToRoad { sections, .. } => {
                for sec in sections {
                    self.road_section_count += 1;
                    self.road_tris1_count += sec.tris1.len();
                    self.road_tris2_count += sec.tris2.len();
                }
            }
            ReObjectKind::ToMesh {
                name,
                indices,
                vertices,
                ..
            } => {
                self.wall_mesh_count += 1;
                for chunk in indices.chunks_exact(3) {
                    if let (Some(&v0), Some(&v1), Some(&v2)) = (
                        vertices.get(chunk[0] as usize),
                        vertices.get(chunk[1] as usize),
                        vertices.get(chunk[2] as usize),
                    ) && let Some(tri) = CollisionTri::new(
                        Vec3::from_array(v0),
                        Vec3::from_array(v1),
                        Vec3::from_array(v2),
                        name.clone(),
                        0,
                        true,
                    ) {
                        self.expand_bounds(tri.aabb_min, tri.aabb_max);
                        self.wall_tris.push(tri);
                    }
                }
            }
            ReObjectKind::ToEventMesh {
                name,
                indices,
                vertices,
                event_name,
                ..
            } => {
                let mut tris = Vec::new();
                let mut aabb_min = Vec3::splat(f32::INFINITY);
                let mut aabb_max = Vec3::splat(f32::NEG_INFINITY);
                for chunk in indices.chunks_exact(3) {
                    if let (Some(&a), Some(&b), Some(&c)) = (
                        vertices.get(chunk[0] as usize),
                        vertices.get(chunk[1] as usize),
                        vertices.get(chunk[2] as usize),
                    ) {
                        let va = Vec3::from_array(a);
                        let vb = Vec3::from_array(b);
                        let vc = Vec3::from_array(c);
                        aabb_min = aabb_min.min(va).min(vb).min(vc);
                        aabb_max = aabb_max.max(va).max(vb).max(vc);
                        tris.push([va, vb, vc]);
                    }
                }
                if !tris.is_empty() {
                    let center = 0.5 * (aabb_min + aabb_max);
                    self.event_zones.push(EventZone {
                        name: name.clone(),
                        event_name: event_name.clone(),
                        tris,
                        aabb_min,
                        aabb_max,
                        center,
                    });
                }
            }
            ReObjectKind::ToDummy {
                name,
                rot_3x3,
                trans,
                ..
            } => {
                // `ToDummy` stores row-major D3D world axes (`row0=right, row1=forward, row2=up`).
                let right = Vec3::new(rot_3x3[0], rot_3x3[1], rot_3x3[2]).normalize_or_zero();
                let forward = Vec3::new(rot_3x3[3], rot_3x3[4], rot_3x3[5]).normalize_or_zero();
                let up = Vec3::new(rot_3x3[6], rot_3x3[7], rot_3x3[8]).normalize_or_zero();
                let rot = Mat3::from_cols(right, forward, up);
                let pos = Vec3::from_array(*trans);
                self.starts.push(StartPose {
                    name: name.clone(),
                    pos,
                    rot,
                    right,
                    forward,
                    up,
                });
            }
            ReObjectKind::ToItemCube {
                name,
                rot_3x3,
                trans,
                item_type,
                ..
            } => {
                self.item_spawns.push(ItemSpawn {
                    name: name.clone(),
                    pos: Vec3::from_array(*trans),
                    rot: mat3_from_row_major(rot_3x3),
                    item_type: *item_type,
                });
            }
            ReObjectKind::ToMinimap { params, .. } => {
                self.minimap_params = Some(*params);
            }
            ReObjectKind::ToMovableObject {
                rot_3x3,
                trans,
                scale,
                node,
                ..
            } => {
                // Match `kr_render::scene` placement: tracks like `factory_R01` bake world TRS into
                // both `ToMovableObject` and its child root `ReNode` (`node.trans == mo.trans`), while
                // some other tracks keep local offsets in `node`. Avoid double-applying the transform.
                let child_already_world = movable_node_root_trans(node)
                    .is_some_and(|nt| (Vec3::from_array(nt) - Vec3::from_array(*trans)).length_squared() < 1e-2);
                let parent_xf = if child_already_world {
                    Mat4::IDENTITY
                } else {
                    local_matrix(*rot_3x3, *trans, *scale)
                };
                // Many `ToMovableObject` obstacles (e.g. 18 of 41 blocks/presses/plants on `nemo_R01`)
                // declare `<object type="obstacle"/>` on the root node without tagging their child
                // geometry with `<road/>`. When no descendant supplies an explicit `<road/>` hull,
                // fall back to colliding with the obstacle's own meshes so players can't drive through.
                let fallback_road = if is_obstacle_movable_node(node) && !subtree_has_road_tag(node) {
                    Some(RoadTagInfo {
                        tag: "obstacle".to_string(),
                        movable: false,
                        is_obstacle_fallback: true,
                    })
                } else {
                    None
                };
                self.collect_scene(node, parent_xf, None, fallback_road.as_ref(), 2);
            }
            _ => {}
        }
    }

    fn get_or_create_dynamic_obstacle(&mut self, node_idx: usize) -> usize {
        if let Some(pos) = self
            .dynamic_obstacles
            .iter()
            .position(|o| o.node_idx == node_idx)
        {
            return pos;
        }
        let idx = self.dynamic_obstacles.len();
        let name = self.dyn_nodes[node_idx].name.clone();
        self.dynamic_obstacles
            .push(DynamicObstacle::new(name, node_idx));
        idx
    }

    /// Iteratively traverses `TrackContainer::scene` matching `FUN_005cb770` using an explicit
    /// heap stack so deeply nested `.1s` hierarchies never overflow debug or 1 MB WASM stacks:
    /// extracts meshes whose `TexProperty` (`properties[7]`) or node `extra_xml` carries `<road>`,
    /// honoring `BackFaceProperty(3)` (`D3DCULL_CW`) winding swap so front-face normals match native `ToRoad`.
    /// Nodes driven by a varying `PRSTontroller` or `VisTontroller` capture their `<road>` triangles in
    /// node-local space as [`DynamicObstacle`]s so moving doors, presses, and bridges collide dynamically.
    fn collect_scene(
        &mut self,
        root: &ReObject,
        root_xf: Mat4,
        root_dyn_node: Option<usize>,
        root_road: Option<&RoadTagInfo>,
        root_cull_mode: u32,
    ) {
        struct Frame<'a> {
            obj: &'a ReObject,
            parent_xf: Mat4,
            active_dyn_node: Option<usize>,
            inherited_road: Option<Rc<RoadTagInfo>>,
            inherited_cull_mode: u32,
        }

        let mut stack: Vec<Frame<'_>> = Vec::with_capacity(64);
        stack.push(Frame {
            obj: root,
            parent_xf: root_xf,
            active_dyn_node: root_dyn_node,
            inherited_road: root_road.cloned().map(Rc::new),
            inherited_cull_mode: root_cull_mode,
        });

        while let Some(Frame {
            obj,
            parent_xf,
            active_dyn_node,
            inherited_road,
            inherited_cull_mode,
        }) = stack.pop()
        {
            let (node, mesh): (&ReNode, Option<&MeshData>) = match &obj.kind {
                ReObjectKind::Relement(n) => (n, None),
                ReObjectKind::ReTriList { node, mesh } | ReObjectKind::ReTriStrip { node, mesh } => {
                    (node, Some(mesh))
                }
                _ => continue,
            };

            let mut rest_rot = node.rot_3x3;
            let mut rest_trans = node.trans;
            let mut rest_scale = node.scale;
            let mut prs_anim: Option<DynamicPrsAnim> = None;
            let mut vis_anim: Option<DynamicVisAnim> = None;

            for prop in node.properties.iter().flatten() {
                match &prop.kind {
                    ReObjectKind::VisTontroller {
                        base,
                        keys: Some(track),
                    } if vis_track_varies(track) => {
                        let (start_ms, end_ms) = key_track_time_range(track).unwrap_or((0.0, 0.0));
                        vis_anim = Some(DynamicVisAnim {
                            header: base.header,
                            start_ms,
                            end_ms,
                            track: track.clone(),
                        });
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
                                p_dyn = Some(DynamicSubTrack {
                                    start_ms: s0,
                                    end_ms: e0,
                                    track: tr.clone(),
                                });
                            } else if let Some(v) = eval_vec3_track(tr, 0.0) {
                                rest_trans = v;
                            }
                        }
                        if let Some(tr) = rot {
                            if quat_track_varies(tr) {
                                let (s0, e0) = prs_subtrack_range(tr, params[2], params[3]);
                                r_dyn = Some(DynamicSubTrack {
                                    start_ms: s0,
                                    end_ms: e0,
                                    track: tr.clone(),
                                });
                            } else if let Some(q) = eval_quat_xyzw_track(tr, 0.0) {
                                rest_rot = mat3_to_row_major(Mat3::from_quat(Quat::from_array(q)));
                            }
                        }
                        if let Some(tr) = scale {
                            if vec3_track_varies(tr) {
                                let (s0, e0) = prs_subtrack_range(tr, params[4], params[5]);
                                s_dyn = Some(DynamicSubTrack {
                                    start_ms: s0,
                                    end_ms: e0,
                                    track: tr.clone(),
                                });
                            } else if let Some(v) = eval_vec3_track(tr, 0.0) {
                                rest_scale = v;
                            }
                        }
                        if p_dyn.is_some() || r_dyn.is_some() || s_dyn.is_some() {
                            prs_anim = Some(DynamicPrsAnim {
                                header: base.header,
                                pos: p_dyn,
                                rot: r_dyn,
                                scale: s_dyn,
                            });
                        }
                    }
                    _ => {}
                }
            }

            let (next_xf, next_dyn_node) = if prs_anim.is_some() || vis_anim.is_some() {
                let new_idx = self.dyn_nodes.len();
                self.dyn_nodes.push(DynamicAnimNode {
                    name: node.name.clone(),
                    parent: active_dyn_node,
                    pre_xf: parent_xf,
                    rest_rot_3x3: rest_rot,
                    rest_trans,
                    rest_scale,
                    prs: prs_anim,
                    vis: vis_anim,
                });
                (Mat4::IDENTITY, Some(new_idx))
            } else {
                (
                    parent_xf * local_matrix(rest_rot, rest_trans, rest_scale),
                    active_dyn_node,
                )
            };

            // Per `FUN_005cb770` (`0x5cba7a`): read `BackFaceProperty` (`properties[4]` or scan).
            // Only `mode == 3` (`D3DCULL_CW`) swaps `(i1, i2)` so stored triangle normals face front.
            let local_cull = node
                .properties
                .get(4)
                .and_then(|p| p.as_ref())
                .and_then(|p| match p.kind {
                    ReObjectKind::BackFaceProperty(m) => Some(m),
                    _ => None,
                })
                .or_else(|| {
                    node.properties.iter().flatten().find_map(|p| match p.kind {
                        ReObjectKind::BackFaceProperty(m) => Some(m),
                        _ => None,
                    })
                });
            let active_cull = local_cull.unwrap_or(inherited_cull_mode);

            // Per `0x5cb78c..0x5cba6e`, inspect slot 7 (`TexProperty`) first; if absent, check any
            // `TexProperty` / `node.extra_xml`, and only inherit when no `TexProperty` overrides it.
            let slot7_tex = node
                .properties
                .get(7)
                .and_then(|p| p.as_ref())
                .and_then(|p| match &p.kind {
                    ReObjectKind::TexProperty(tp) => Some(tp),
                    _ => None,
                });
            let local_tag = slot7_tex
                .and_then(|tp| tp.extra_xml.as_ref())
                .and_then(parse_road_tag)
                .or_else(|| node.extra_xml.as_ref().and_then(parse_road_tag))
                .or_else(|| {
                    node.properties.iter().flatten().find_map(|p| {
                        if let ReObjectKind::TexProperty(tp) = &p.kind {
                            tp.extra_xml.as_ref().and_then(parse_road_tag)
                        } else {
                            None
                        }
                    })
                });

            let active_road = if let Some(tag) = local_tag {
                Some(Rc::new(tag))
            } else if slot7_tex.is_some()
                && !inherited_road
                    .as_deref()
                    .is_some_and(|r| r.is_obstacle_fallback)
            {
                None
            } else {
                inherited_road
            };

            if let (Some(mesh_data), Some(road_info)) = (mesh, active_road.as_deref())
                && (!road_info.movable || SurfaceKind::from_tag(&road_info.tag).is_zone_effect())
            {
                self.extract_scene_mesh(
                    mesh_data,
                    next_xf,
                    next_dyn_node,
                    &road_info.tag,
                    &node.name,
                    active_cull == 3,
                );
            }

            for child in node.children.iter().rev() {
                stack.push(Frame {
                    obj: child,
                    parent_xf: next_xf,
                    active_dyn_node: next_dyn_node,
                    inherited_road: active_road.clone(),
                    inherited_cull_mode: active_cull,
                });
            }
        }
    }

    fn extract_scene_mesh(
        &mut self,
        mesh: &MeshData,
        xf: Mat4,
        dyn_node: Option<usize>,
        tag: &str,
        node_name: &str,
        flip_winding: bool,
    ) {
        let effective_tag = if tag.is_empty() { node_name } else { tag };
        let uv0_set = mesh.uv_sets.first().map(|v| v.as_slice());
        let dyn_target = dyn_node.map(|node_idx| {
            let obs_idx = self.get_or_create_dynamic_obstacle(node_idx);
            let tag_idx = self.dynamic_obstacles[obs_idx].intern_tag(effective_tag);
            let surface = SurfaceKind::from_tag(effective_tag);
            (obs_idx, tag_idx, surface)
        });
        let emit = |this: &mut Self, i0: u16, i1: u16, i2: u16| {
            let (Some(&p0), Some(&p1), Some(&p2)) = (
                mesh.positions.get(i0 as usize),
                mesh.positions.get(i1 as usize),
                mesh.positions.get(i2 as usize),
            ) else {
                return;
            };
            let v0 = xf.transform_point3(Vec3::from_array(p0));
            let v1 = xf.transform_point3(Vec3::from_array(p1));
            let v2 = xf.transform_point3(Vec3::from_array(p2));
            let tri_uvs = uv0_set.and_then(|uvs| {
                let u0 = uvs.get(i0 as usize)?;
                let u1 = uvs.get(i1 as usize)?;
                let u2 = uvs.get(i2 as usize)?;
                Some([Vec2::from_array(*u0), Vec2::from_array(*u1), Vec2::from_array(*u2)])
            });
            if let Some((obs_idx, tag_idx, surface)) = dyn_target {
                this.dynamic_obstacles[obs_idx].local_tris.push(DynamicLocalTri {
                    v0,
                    v1,
                    v2,
                    uvs: tri_uvs,
                    surface,
                    tag_idx,
                });
                return;
            }
            if let Some(mut tri) = CollisionTri::new_with_uvs(
                v0,
                v1,
                v2,
                tri_uvs,
                effective_tag.to_string(),
                0,
                false,
            ) {
                tri.from_road_scene = true;
                this.expand_bounds(tri.aabb_min, tri.aabb_max);
                if tri.surface == SurfaceKind::MagneticRoad
                    || tri.normal.z.abs() >= DRIVABLE_NORMAL_Z_MIN
                {
                    this.road_tris.push(tri);
                } else {
                    let mut wall = tri;
                    wall.is_wall_mesh = true;
                    this.wall_tris.push(wall);
                }
            }
        };

        if mesh.is_strip {
            if mesh.indices.len() >= 3 {
                for k in 0..=(mesh.indices.len() - 3) {
                    let (i0, i1, i2) = if k % 2 == 0 {
                        (mesh.indices[k], mesh.indices[k + 1], mesh.indices[k + 2])
                    } else {
                        (mesh.indices[k + 1], mesh.indices[k], mesh.indices[k + 2])
                    };
                    let (i1, i2) = if flip_winding { (i2, i1) } else { (i1, i2) };
                    if i0 != i1 && i0 != i2 && i1 != i2 {
                        emit(self, i0, i1, i2);
                    }
                }
            }
        } else {
            for chunk in mesh.indices.chunks_exact(3) {
                let (i0, i1, i2) = if flip_winding {
                    (chunk[0], chunk[2], chunk[1])
                } else {
                    (chunk[0], chunk[1], chunk[2])
                };
                if i0 != i1 && i0 != i2 && i1 != i2 {
                    emit(self, i0, i1, i2);
                }
            }
        }
    }

    fn expand_bounds(&mut self, min: Vec3, max: Vec3) {
        self.bounds_min = self.bounds_min.min(min);
        self.bounds_max = self.bounds_max.max(max);
    }
}

#[derive(Debug, Clone)]
struct RoadTagInfo {
    tag: String,
    movable: bool,
    is_obstacle_fallback: bool,
}

fn find_xml_node<'a>(xml: &'a ReXmlNode, name: &str) -> Option<&'a ReXmlNode> {
    if xml.name.eq_ignore_ascii_case(name) {
        return Some(xml);
    }
    for c in &xml.children {
        if let Some(hit) = find_xml_node(c, name) {
            return Some(hit);
        }
    }
    None
}

fn xml_attr<'a>(node: &'a ReXmlNode, key: &str) -> Option<&'a str> {
    node.attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

fn is_obstacle_movable_node(obj: &ReObject) -> bool {
    let node = match &obj.kind {
        ReObjectKind::Relement(n)
        | ReObjectKind::ReTriList { node: n, .. }
        | ReObjectKind::ReTriStrip { node: n, .. } => n,
        _ => return false,
    };
    let Some(xml) = node.extra_xml.as_ref() else {
        return false;
    };
    find_xml_node(xml, "object")
        .and_then(|o| xml_attr(o, "type"))
        .is_some_and(|t| t.trim().eq_ignore_ascii_case("obstacle"))
}

fn subtree_has_road_tag(root: &ReObject) -> bool {
    let mut stack = vec![root];
    while let Some(obj) = stack.pop() {
        let node = match &obj.kind {
            ReObjectKind::Relement(n)
            | ReObjectKind::ReTriList { node: n, .. }
            | ReObjectKind::ReTriStrip { node: n, .. } => n,
            _ => continue,
        };
        if node.extra_xml.as_ref().and_then(parse_road_tag).is_some()
            || node.properties.iter().flatten().any(|p| {
                matches!(&p.kind, ReObjectKind::TexProperty(tp) if tp.extra_xml.as_ref().and_then(parse_road_tag).is_some())
            })
        {
            return true;
        }
        for c in &node.children {
            stack.push(c);
        }
    }
    false
}

fn parse_road_tag(xml: &ReXmlNode) -> Option<RoadTagInfo> {
    let road = find_xml_node(xml, "road")?;
    let rail = xml_attr(road, "rail").unwrap_or("").trim();
    let surface = xml_attr(road, "surface").unwrap_or("").trim();
    let dust = xml_attr(road, "dust").unwrap_or("").trim();
    let movable = xml_attr(road, "movable")
        .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
    let tag = if !rail.is_empty() {
        format!("rail:{rail}")
    } else if !surface.is_empty() {
        surface.to_string()
    } else if !dust.is_empty() {
        dust.to_string()
    } else {
        String::new()
    };
    Some(RoadTagInfo {
        tag,
        movable,
        is_obstacle_fallback: false,
    })
}

#[inline]
fn movable_node_root_trans(obj: &ReObject) -> Option<[f32; 3]> {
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

#[inline]
fn local_matrix(rot_3x3: [f32; 9], trans: [f32; 3], scale: [f32; 3]) -> Mat4 {
    let [sx, sy, sz] = scale;
    Mat4::from_cols(
        Vec4::new(rot_3x3[0] * sx, rot_3x3[3] * sx, rot_3x3[6] * sx, 0.0),
        Vec4::new(rot_3x3[1] * sy, rot_3x3[4] * sy, rot_3x3[7] * sy, 0.0),
        Vec4::new(rot_3x3[2] * sz, rot_3x3[5] * sz, rot_3x3[8] * sz, 0.0),
        Vec4::new(trans[0], trans[1], trans[2], 1.0),
    )
}

/// Converts row-major `[f32; 9]` (per `0x415e70`) into column-major `glam::Mat3`.
#[inline]
pub fn mat3_from_row_major(r: &[f32; 9]) -> Mat3 {
    Mat3::from_cols(
        Vec3::new(r[0], r[3], r[6]),
        Vec3::new(r[1], r[4], r[7]),
        Vec3::new(r[2], r[5], r[8]),
    )
}

#[inline]
fn mat3_to_row_major(m: Mat3) -> [f32; 9] {
    [
        m.x_axis.x, m.y_axis.x, m.z_axis.x,
        m.x_axis.y, m.y_axis.y, m.z_axis.y,
        m.x_axis.z, m.y_axis.z, m.z_axis.z,
    ]
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn consider_ray_tri(
    tri: &CollisionTri,
    tri_index: usize,
    origin: Vec3,
    ray_vec: Vec3,
    min_x: f32,
    min_y: f32,
    min_z: f32,
    max_x: f32,
    max_y: f32,
    max_z: f32,
    include_steep: bool,
    best: &mut Option<RayHitCompact>,
) {
    if !include_steep
        && tri.surface != SurfaceKind::MagneticRoad
        && tri.normal.z.abs() < DRIVABLE_NORMAL_Z_MIN
    {
        return;
    }
    if tri.aabb_max.z < min_z
        || tri.aabb_min.z > max_z
        || tri.aabb_max.x < min_x
        || tri.aabb_min.x > max_x
        || tri.aabb_max.y < min_y
        || tri.aabb_min.y > max_y
    {
        return;
    }
    if let Some(t) = intersect_segment_triangle(origin, ray_vec, tri.v0, tri.v1, tri.v2) {
        if t <= 0.0 || t >= 1.0 {
            return;
        }
        let better = match *best {
            None => true,
            Some(b) => {
                // Prefer special zone pads (`BS`/`JM`/`DJ`/`MZ`/`MR`/`DF`) over coplanar
                // road geometry within 1e-3 of ray fraction so trigger planes never lose ties.
                const TIE_EPS: f32 = 1e-3;
                if tri.surface.is_special() && !b.surface.is_special() {
                    t <= b.t + TIE_EPS
                } else if !tri.surface.is_special() && b.surface.is_special() {
                    t + TIE_EPS < b.t
                } else {
                    t <= b.t
                }
            }
        };
        if better {
            // Ensure road ray normal opposes the ray vector (`dot(n, ray_vec) <= 0`)
            // so downward rays always get an upward-facing surface normal.
            let n = if tri.normal.dot(ray_vec) > 0.0 {
                -tri.normal
            } else {
                tri.normal
            };
            *best = Some(RayHitCompact {
                point: origin + ray_vec * t,
                normal: n,
                pad_dir: tri.pad_dir,
                t,
                tri_index,
                surface: tri.surface,
                is_mesh_wall: tri.is_wall_mesh,
            });
        }
    }
}

#[inline]
fn test_obb_tri(
    tri: &CollisionTri,
    tri_index: usize,
    center: Vec3,
    rot: Mat3,
    inv_rot: Mat3,
    half_extents: Vec3,
) -> Option<ObbContact> {
    let a = inv_rot * (tri.v0 - center);
    let b = inv_rot * (tri.v1 - center);
    let c = inv_rot * (tri.v2 - center);
    if !obb_intersects_tri_local(half_extents, a, b, c) {
        return None;
    }
    let raw_local_n = (b - a).cross(c - a).normalize_or_zero();
    let p_on_tri = closest_point_on_triangle(Vec3::ZERO, a, b, c);
    let to_center = -p_on_tri;
    // For `<road>` scene meshes (`FUN_005cb770` + `FUN_005cced0`), preserve the
    // exact authored single-sided front-face normal (after `BackFace(3)` winding
    // swap) so buried back-facing ramp/seam lips (e.g. `village_I01` bell tower 1F
    // `발판@s0`) never turn into two-sided invisible blockades!
    // Explicit `ToMesh` walls keep two-sided orientation toward chassis center.
    let (local_n, world_n) = if tri.from_road_scene {
        let ln = if raw_local_n.length_squared() > 1e-6 {
            raw_local_n
        } else {
            to_center.normalize_or(Vec3::Z)
        };
        (ln, tri.normal)
    } else {
        let ln = if raw_local_n.length_squared() > 1e-6 {
            if to_center.dot(raw_local_n) < 0.0 {
                -raw_local_n
            } else {
                raw_local_n
            }
        } else {
            to_center.normalize_or(Vec3::Z)
        };
        (ln, (rot * ln).normalize_or(tri.normal))
    };
    let world_contact = center + rot * p_on_tri;
    // Exact OBB support extent along the oriented contact normal.
    let obb_extent = local_n.x.abs() * half_extents.x
        + local_n.y.abs() * half_extents.y
        + local_n.z.abs() * half_extents.z;
    let signed_dist = to_center.dot(local_n);
    let pen = (obb_extent - signed_dist).max(0.0);
    Some(ObbContact {
        center: world_contact,
        normal: world_n,
        tri_index,
        surface: tri.surface,
        penetration: pen,
        single_sided: tri.from_road_scene,
        tri_max_z: tri.aabb_max.z,
    })
}

fn append_dynamic_obb_contacts(
    obstacles: &[DynamicObstacle],
    walls: bool,
    center: Vec3,
    rot: Mat3,
    half_extents: Vec3,
    hits: &mut Vec<ObbContact>,
) {
    let abs_x = rot.x_axis.x.abs() * half_extents.x
        + rot.y_axis.x.abs() * half_extents.y
        + rot.z_axis.x.abs() * half_extents.z;
    let abs_y = rot.x_axis.y.abs() * half_extents.x
        + rot.y_axis.y.abs() * half_extents.y
        + rot.z_axis.y.abs() * half_extents.z;
    let abs_z = rot.x_axis.z.abs() * half_extents.x
        + rot.y_axis.z.abs() * half_extents.y
        + rot.z_axis.z.abs() * half_extents.z;

    let min_x = center.x - abs_x;
    let min_y = center.y - abs_y;
    let min_z = center.z - abs_z;
    let max_x = center.x + abs_x;
    let max_y = center.y + abs_y;
    let max_z = center.z + abs_z;

    let inv_rot = rot.transpose();
    for (obs_idx, obs) in obstacles.iter().enumerate() {
        if !obs.visible
            || obs.aabb_max.z < min_z
            || obs.aabb_min.z > max_z
            || obs.aabb_max.x < min_x
            || obs.aabb_min.x > max_x
            || obs.aabb_max.y < min_y
            || obs.aabb_min.y > max_y
        {
            continue;
        }
        let tris = if walls { &obs.wall_tris } else { &obs.road_tris };
        for (local_idx, tri) in tris.iter().enumerate() {
            if tri.aabb_max.z < min_z
                || tri.aabb_min.z > max_z
                || tri.aabb_max.x < min_x
                || tri.aabb_min.x > max_x
                || tri.aabb_max.y < min_y
                || tri.aabb_min.y > max_y
            {
                continue;
            }
            if let Some(contact) = test_obb_tri(
                tri,
                encode_dyn_tri_index(obs_idx, local_idx),
                center,
                rot,
                inv_rot,
                half_extents,
            ) {
                hits.push(contact);
            }
        }
    }
}

fn query_obb_in_grid_into(
    tris: &[CollisionTri],
    grid: &SpatialGrid2D,
    center: Vec3,
    rot: Mat3,
    half_extents: Vec3,
    scratch: &mut Vec<usize>,
    hits: &mut Vec<ObbContact>,
) {
    hits.clear();
    let abs_x = rot.x_axis.x.abs() * half_extents.x
        + rot.y_axis.x.abs() * half_extents.y
        + rot.z_axis.x.abs() * half_extents.z;
    let abs_y = rot.x_axis.y.abs() * half_extents.x
        + rot.y_axis.y.abs() * half_extents.y
        + rot.z_axis.y.abs() * half_extents.z;
    let abs_z = rot.x_axis.z.abs() * half_extents.x
        + rot.y_axis.z.abs() * half_extents.y
        + rot.z_axis.z.abs() * half_extents.z;

    let min_x = center.x - abs_x;
    let min_y = center.y - abs_y;
    let min_z = center.z - abs_z;
    let max_x = center.x + abs_x;
    let max_y = center.y + abs_y;
    let max_z = center.z + abs_z;

    let Some((cx0, cy0, cx1, cy1)) = grid.cell_bounds_xy(min_x, min_y, max_x, max_y) else {
        return;
    };
    let multi_cell = cx0 != cx1 || cy0 != cy1;
    let _ = scratch;

    let inv_rot = rot.transpose();
    for cy in cy0..=cy1 {
        for cx in cx0..=cx1 {
            for &raw_idx in grid.cell_slice(cx, cy) {
                let idx = raw_idx as usize;
                let tri = &tris[idx];
                if tri.aabb_max.z < min_z
                    || tri.aabb_min.z > max_z
                    || tri.aabb_max.x < min_x
                    || tri.aabb_min.x > max_x
                    || tri.aabb_max.y < min_y
                    || tri.aabb_min.y > max_y
                {
                    continue;
                }
                if multi_cell && hits.iter().any(|h| h.tri_index == idx) {
                    continue;
                }
                if let Some(contact) = test_obb_tri(tri, idx, center, rot, inv_rot, half_extents) {
                    hits.push(contact);
                }
            }
        }
    }
}

/// Exact Möller–Trumbore two-sided segment intersection matching `0x5cc7b0`.
fn intersect_segment_triangle(
    origin: Vec3,
    dir: Vec3,
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
) -> Option<f32> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let pvec = dir.cross(e2);
    let det = e1.dot(pvec);
    if det > -1e-4 && det < 1e-4 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - v0;
    let u = tvec.dot(pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(e1);
    let v = dir.dot(qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(qvec) * inv_det;
    if t > 0.0 && t < 1.0 { Some(t) } else { None }
}

/// Exact 13-axis AABB-vs-triangle SAT matching `FUN_00736980` (`phys_ObbTri_0x736980.json`).
/// Tests the 3 cheap OBB face axes + triangle plane normal first for ~95% early rejection before
/// evaluating the 9 edge-cross separating axes (mathematically identical, 3x–5x faster).
#[inline]
pub fn obb_intersects_tri_local(h: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> bool {
    // 1) 3 OBB face axes (cheapest — rejects ~90% of candidates immediately)
    let min_v = v0.min(v1).min(v2);
    let max_v = v0.max(v1).max(v2);
    if min_v.x > h.x || max_v.x < -h.x || min_v.y > h.y || max_v.y < -h.y || min_v.z > h.z || max_v.z < -h.z {
        return false;
    }

    let f0 = v1 - v0;
    let f1 = v2 - v1;

    // 2) Triangle plane normal (`FUN_00737750`)
    let normal = f0.cross(f1);
    let plane_r = h.x * normal.x.abs() + h.y * normal.y.abs() + h.z * normal.z.abs();
    if normal.dot(v0).abs() > plane_r {
        return false;
    }

    let f2 = v0 - v2;

    // Helper for the 9 edge-cross axes.
    #[inline]
    fn axis_test(p0: f32, p1: f32, r: f32) -> bool {
        let (min_p, max_p) = if p0 <= p1 { (p0, p1) } else { (p1, p0) };
        !(r < min_p || max_p < -r)
    }

    // 3) 9 edge-cross axes: f0/f1/f2 cross X/Y/Z
    let af0 = f0.abs();
    if !axis_test(
        f0.z * v0.y - f0.y * v0.z,
        f0.z * v2.y - f0.y * v2.z,
        af0.z * h.y + af0.y * h.z,
    ) {
        return false;
    }
    if !axis_test(
        f0.x * v0.z - f0.z * v0.x,
        f0.x * v2.z - f0.z * v2.x,
        af0.z * h.x + af0.x * h.z,
    ) {
        return false;
    }
    if !axis_test(
        f0.y * v1.x - f0.x * v1.y,
        f0.y * v2.x - f0.x * v2.y,
        af0.y * h.x + af0.x * h.y,
    ) {
        return false;
    }

    let af1 = f1.abs();
    if !axis_test(
        f1.z * v0.y - f1.y * v0.z,
        f1.z * v2.y - f1.y * v2.z,
        af1.z * h.y + af1.y * h.z,
    ) {
        return false;
    }
    if !axis_test(
        f1.x * v0.z - f1.z * v0.x,
        f1.x * v2.z - f1.z * v2.x,
        af1.z * h.x + af1.x * h.z,
    ) {
        return false;
    }
    if !axis_test(
        f1.y * v0.x - f1.x * v0.y,
        f1.y * v1.x - f1.x * v1.y,
        af1.y * h.x + af1.x * h.y,
    ) {
        return false;
    }

    let af2 = f2.abs();
    if !axis_test(
        f2.z * v0.y - f2.y * v0.z,
        f2.z * v1.y - f2.y * v1.z,
        af2.z * h.y + af2.y * h.z,
    ) {
        return false;
    }
    if !axis_test(
        f2.x * v0.z - f2.z * v0.x,
        f2.x * v1.z - f2.z * v1.x,
        af2.z * h.x + af2.x * h.z,
    ) {
        return false;
    }
    axis_test(
        f2.y * v1.x - f2.x * v1.y,
        f2.y * v2.x - f2.x * v2.y,
        af2.y * h.x + af2.x * h.y,
    )
}

fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + ab * v;
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + ac * w;
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}
