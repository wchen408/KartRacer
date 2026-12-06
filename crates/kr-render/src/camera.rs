//! 3D camera math (Z-up world coordinates -> WGPU clip space) for classic 4:3 rendering.
//!
//! KartRider tracks and karts use a Z-up coordinate system (`+X/+Y` track plane, `+Z` up).
//! Classic `4:3` (`1440x1080` render target, `1.8x` original `800x600`) preserves the exact
//! framing, proportions, and HUD geometry of the original KartRider client at any window scale.

use glam::{Mat3, Mat4, Vec3, Vec4};

pub const CLASSIC_ASPECT_W: u32 = 4;
pub const CLASSIC_ASPECT_H: u32 = 3;
pub const CLASSIC_ASPECT: f32 = CLASSIC_ASPECT_W as f32 / CLASSIC_ASPECT_H as f32;

pub const RENDER_WIDTH: u32 = 1440;
pub const RENDER_HEIGHT: u32 = 1080;

/// Computes the largest centered `4:3` sub-viewport `(x, y, w, h)` inside a surface of size
/// `(surface_w, surface_h)`. Returns `(0, 0, surface_w, surface_h)` when already `4:3`, and adds
/// pure-black pillarboxes or letterboxes whenever an OS forces a non-4:3 surface (e.g. fullscreen).
pub fn fit_classic_4_3_viewport(surface_w: u32, surface_h: u32) -> (u32, u32, u32, u32) {
    let sw = surface_w.max(1);
    let sh = surface_h.max(1);
    let lhs = sw as u64 * CLASSIC_ASPECT_H as u64;
    let rhs = sh as u64 * CLASSIC_ASPECT_W as u64;
    // Allow 1-pixel integer rounding tolerance so normal 4:3 windows stay edge-to-edge.
    if lhs.abs_diff(rhs) <= (CLASSIC_ASPECT_W.max(CLASSIC_ASPECT_H) as u64) {
        return (0, 0, sw, sh);
    }
    if lhs > rhs {
        // Surface is wider than 4:3 -> pillarbox left/right
        let vw = (((sh as u64 * CLASSIC_ASPECT_W as u64) + 1) / CLASSIC_ASPECT_H as u64)
            .clamp(1, sw as u64) as u32;
        let vx = (sw - vw) / 2;
        (vx, 0, vw, sh)
    } else {
        // Surface is taller than 4:3 -> letterbox top/bottom
        let vh = (((sw as u64 * CLASSIC_ASPECT_H as u64) + 2) / CLASSIC_ASPECT_W as u64)
            .clamp(1, sh as u64) as u32;
        let vy = (sh - vh) / 2;
        (0, vy, sw, vh)
    }
}

/// Snaps a dragged window size `(w, h)` to the nearest exact `4:3` integer pixel size
/// following whichever axis changed most since `(prev_w, prev_h)`.
pub fn snap_to_classic_4_3(w: u32, h: u32, prev_w: u32, prev_h: u32) -> (u32, u32) {
    let dw = w.abs_diff(prev_w);
    let dh = h.abs_diff(prev_h);
    if dw >= dh {
        let unit = ((w.max(320) as f32) / 4.0).round().max(80.0) as u32;
        (unit * 4, unit * 3)
    } else {
        let unit = ((h.max(240) as f32) / 3.0).round().max(80.0) as u32;
        (unit * 4, unit * 3)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    /// Vertical FOV in radians (default ~48 deg preserving original vertical span on 16:9).
    pub fovy_rad: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            eye: Vec3::new(0.0, -10.0, 4.0),
            target: Vec3::ZERO,
            up: Vec3::Z,
            fovy_rad: 45.0_f32.to_radians(),
            aspect: RENDER_WIDTH as f32 / RENDER_HEIGHT as f32,
            near: 0.5,
            far: 6500.0,
        }
    }
}

impl Camera {
    /// Place a KartRider chase camera behind a kart (`+Y` nose aligned with `rot_3x3 * Vec3::Y`).
    pub fn behind_kart(pos: [f32; 3], rot_3x3: [f32; 9], aspect: f32) -> Self {
        let p = Vec3::from_array(pos);
        // Row-major M*v basis (`3d_mat_vec3_0x415e70.json`): columns of M are rotated X, Y, Z axes.
        let r = Mat3::from_cols_array(&[
            rot_3x3[0], rot_3x3[3], rot_3x3[6],
            rot_3x3[1], rot_3x3[4], rot_3x3[7],
            rot_3x3[2], rot_3x3[5], rot_3x3[8],
        ]);
        let forward = (r * Vec3::Y).normalize_or(Vec3::Y);
        let up = (r * Vec3::Z).normalize_or(Vec3::Z);
        let eye = p - forward * 5.2 + up * 2.15;
        let target = p + forward * 12.0 + up * 0.9;
        Self {
            eye,
            target,
            up: Vec3::Z,
            fovy_rad: 48.0_f32.to_radians(),
            aspect,
            near: 0.35,
            far: 6500.0,
        }
    }

    pub fn forward(&self) -> Vec3 {
        (self.target - self.eye).normalize_or(Vec3::Y)
    }

    pub fn right_rh(&self) -> Vec3 {
        self.forward().cross(self.up).normalize_or(Vec3::X)
    }

    /// View matrix (`Mat4`) matching D3D LH (`left_handed_world = true`) or standard RH camera space.
    pub fn view_matrix(&self, left_handed_world: bool) -> Mat4 {
        let f = self.forward();
        if left_handed_world {
            // D3D LH view space: +Z forward, +X right, +Y up (`up x forward = right`).
            let r = self.up.cross(f).normalize_or(Vec3::X);
            let u = f.cross(r);
            Mat4::from_cols(
                Vec4::new(r.x, u.x, f.x, 0.0),
                Vec4::new(r.y, u.y, f.y, 0.0),
                Vec4::new(r.z, u.z, f.z, 0.0),
                Vec4::new(-r.dot(self.eye), -u.dot(self.eye), -f.dot(self.eye), 1.0),
            )
        } else {
            // Standard RH view space: -Z forward, +X right, +Y up (`forward x up = right`).
            let r = f.cross(self.up).normalize_or(Vec3::X);
            let u = r.cross(f);
            Mat4::from_cols(
                Vec4::new(r.x, u.x, -f.x, 0.0),
                Vec4::new(r.y, u.y, -f.y, 0.0),
                Vec4::new(r.z, u.z, -f.z, 0.0),
                Vec4::new(-r.dot(self.eye), -u.dot(self.eye), f.dot(self.eye), 1.0),
            )
        }
    }

    /// WGPU `[0, 1]` Reverse-Z perspective projection matrix (`near -> 1.0`, `far -> 0.0`)
    /// matching D3D LH or RH view space. Reverse-Z utilizes the full IEEE-754 float32 exponent
    /// range of `Depth32Float` at mid/far distances (250x–1000x better precision at 100–600m),
    /// eliminating rock/cliff shadow Z-fighting on panoramic tracks such as `china_R05` (黄山赛道).
    pub fn proj_matrix(&self, left_handed_world: bool) -> Mat4 {
        let h = 1.0 / (0.5 * self.fovy_rad).tan();
        let w = h / self.aspect;
        let k = self.near / (self.far - self.near);
        if left_handed_world {
            Mat4::from_cols(
                Vec4::new(w, 0.0, 0.0, 0.0),
                Vec4::new(0.0, h, 0.0, 0.0),
                Vec4::new(0.0, 0.0, -k, 1.0),
                Vec4::new(0.0, 0.0, k * self.far, 0.0),
            )
        } else {
            Mat4::from_cols(
                Vec4::new(w, 0.0, 0.0, 0.0),
                Vec4::new(0.0, h, 0.0, 0.0),
                Vec4::new(0.0, 0.0, k, -1.0),
                Vec4::new(0.0, 0.0, k * self.far, 0.0),
            )
        }
    }

    pub fn view_proj(&self, left_handed_world: bool) -> Mat4 {
        self.proj_matrix(left_handed_world) * self.view_matrix(left_handed_world)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_4_3_viewport_and_snap_preserve_exact_ratio() {
        assert_eq!(RENDER_WIDTH * 3, RENDER_HEIGHT * 4);
        assert_eq!(fit_classic_4_3_viewport(1440, 1080), (0, 0, 1440, 1080));
        assert_eq!(fit_classic_4_3_viewport(1600, 1200), (0, 0, 1600, 1200));
        // 16:9 widescreen surface -> centered 1440x1080 with 240px black pillarboxes left/right
        assert_eq!(fit_classic_4_3_viewport(1920, 1080), (240, 0, 1440, 1080));
        // Tall portrait surface -> centered letterbox top/bottom
        assert_eq!(fit_classic_4_3_viewport(800, 1000), (0, 200, 800, 600));
        // Horizontal drag snaps height to exact 4:3
        let (sw, sh) = snap_to_classic_4_3(1200, 720, 960, 720);
        assert_eq!((sw, sh), (1200, 900));
        assert_eq!(sw * 3, sh * 4);
        // Vertical drag snaps width to exact 4:3
        let (sw2, sh2) = snap_to_classic_4_3(960, 900, 960, 720);
        assert_eq!((sw2, sh2), (1200, 900));
    }

    #[test]
    fn reverse_z_projection_preserves_subcentimeter_depth_at_far_cliffs() {
        let cam = Camera {
            eye: Vec3::ZERO,
            target: Vec3::Y,
            up: Vec3::Z,
            fovy_rad: 55.0_f32.to_radians(),
            aspect: 4.0 / 3.0,
            near: 0.35,
            far: 6500.0,
        };
        for lh in [false, true] {
            let vp = cam.view_proj(lh);
            let ndc_z = |d: f32| {
                let c = vp * Vec4::new(0.0, d, 0.0, 1.0);
                c.z / c.w
            };
            assert!((ndc_z(cam.near) - 1.0).abs() < 1e-5);
            assert!(ndc_z(cam.far).abs() < 1e-5);
            // `china_R05` ShadowCollection@s32 vs Object63@s0: 4mm gap at 172m distance must
            // remain >100 f32 ULPs apart (under Forward-Z it collapsed to <1 ULP and Z-fought!).
            let z_shadow = ndc_z(172.043);
            let z_cliff = ndc_z(172.047);
            assert!(z_shadow > z_cliff, "closer surface must have larger Reverse-Z");
            let ulps = z_shadow.to_bits() - z_cliff.to_bits();
            assert!(ulps >= 150, "expected >=150 f32 ULPs at 172m for 4mm gap, got {ulps}");
        }
    }
}
