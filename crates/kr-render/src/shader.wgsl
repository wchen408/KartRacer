// WGSL shaders for KartRider 1080p native renderer (opaque/alpha/additive meshes,
// ReToon cel + specular/rim highlights, crease outlines, and inverted-hull toon outlines).

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,      // normalized world direction toward sun, w = ambient
    fog_color: vec4<f32>,    // rgb + fog_enable (w > 0.5)
    fog_params: vec4<f32>,   // x = fog_start, y = fog_end, z = gamma/exposure, w = viewport_aspect
};

struct DrawUniforms {
    model: mat4x4<f32>,      // world transform (identity for track geometry, rigid pose for karts/items)
    tint: vec4<f32>,         // rgba multiplier (also drives TexProperty.last_controller alpha & MtlProperty color anim)
    flags: vec4<f32>,        // x = alpha_ref (0..1), y = is_toon (0/1), z = unlit_sky (0/1), w = alpha_test (0/1)
    uv_u: vec4<f32>,         // 2x3 affine UV row 0: u' = v.uv.x * uv_u.x + v.uv.y * uv_u.y + uv_u.z
    uv_v: vec4<f32>,         // 2x3 affine UV row 1: v' = v.uv.x * uv_v.x + v.uv.y * uv_v.y + uv_v.z
};

@group(0) @binding(0)
var<uniform> frame: FrameUniforms;

@group(1) @binding(0)
var<uniform> draw_u: DrawUniforms;

@group(1) @binding(1)
var tex_diffuse: texture_2d<f32>;

@group(1) @binding(2)
var tex_sampler: sampler;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

@vertex
fn vs_main(v: VsIn) -> VsOut {
    var out: VsOut;
    let world = (draw_u.model * vec4<f32>(v.pos, 1.0)).xyz;
    out.clip_pos = frame.view_proj * vec4<f32>(world, 1.0);
    out.world_pos = world;
    out.normal = normalize((draw_u.model * vec4<f32>(v.normal, 0.0)).xyz);
    out.uv = vec2<f32>(
        v.uv.x * draw_u.uv_u.x + v.uv.y * draw_u.uv_u.y + draw_u.uv_u.z,
        v.uv.x * draw_u.uv_v.x + v.uv.y * draw_u.uv_v.y + draw_u.uv_v.z,
    );
    out.color = v.color;
    return out;
}

fn shade_surface(in: VsOut, base_rgb: vec3<f32>, is_sky: bool) -> vec3<f32> {
    var rgb = base_rgb;
    if draw_u.flags.y > 0.5 {
        // Authentic KartRider ReToon cel shading (`0x8a3e10` + `0x8a4579`, matched to `verify_town_drive.png`):
        // - Crisp 2-tone anime cel shading with rich saturated hues (vivid azure helmet + crisp
        //   deeper cobalt lower band; vibrant yellow/green/navy/white contrast on Cotton SR-X9)
        // - Subtle anime top-light sheen without plastic white washout
        let n = normalize(in.normal);
        let l = normalize(frame.sun_dir.xyz);
        let v = normalize(frame.camera_pos.xyz - in.world_pos);
        let top_bias = n.z * 0.48 + dot(n, v) * 0.24 + dot(n, l) * 0.42;

        // Crisp 2-step anime cel band matching original KartRider's 1D toon ramp
        let cel_band = smoothstep(-0.02, 0.12, top_bias);
        let shadow_col = vec3<f32>(0.54, 0.60, 0.72);
        let lit_col = vec3<f32>(1.03, 1.03, 1.02) * (0.94 + 0.08 * clamp(n.z * 0.5 + 0.5, 0.0, 1.0));
        let diffuse_shade = mix(shadow_col, lit_col, cel_band);

        // Clean, subtle anime highlight (no big blurry gray-white plastic hotspot!)
        let h_sun = normalize(l + v);
        let ndoth = max(dot(n, h_sun), 0.0);
        let spec_crisp = smoothstep(0.935, 0.975, ndoth) * 0.12 * cel_band;
        let fresnel = pow(1.0 - max(dot(n, v), 0.0), 3.4);
        let rim = fresnel * 0.06 * smoothstep(0.1, 0.75, n.z);

        rgb = rgb * diffuse_shade + vec3<f32>(1.0, 0.99, 0.96) * spec_crisp + vec3<f32>(0.85, 0.92, 1.0) * rim;
    } else if !is_sky {
        // Track meshes already carry baked vertex lighting in `in.color`; apply gentle directional lift.
        let n = normalize(in.normal);
        let l = normalize(frame.sun_dir.xyz);
        let ndotl = max(dot(n, l), 0.0);
        let light = frame.sun_dir.w + (1.0 - frame.sun_dir.w) * (0.65 + 0.35 * ndotl);
        rgb = rgb * light;
    }

    if frame.fog_color.w > 0.5 && !is_sky {
        let dist = length(in.world_pos - frame.camera_pos.xyz);
        let denom = max(frame.fog_params.y - frame.fog_params.x, 1.0);
        let fog_f = clamp((dist - frame.fog_params.x) / denom, 0.0, 1.0);
        rgb = mix(rgb, frame.fog_color.rgb, fog_f);
    }

    return rgb;
}

// Pure opaque fragment shader with NO `discard` statement so Metal / Dawn / D3D12 / Vulkan
// enable hardware Early-Z / Hi-Z depth rejection across the entire track, buildings, and karts.
@fragment
fn fs_opaque(in: VsOut) -> @location(0) vec4<f32> {
    let sampled = textureSample(tex_diffuse, tex_sampler, in.uv);
    let ignore_tex_a = draw_u.flags.z >= 3.5;
    let z_rem = draw_u.flags.z - select(0.0, 4.0, ignore_tex_a);
    let is_sky = z_rem > 0.5;
    let base_rgb = sampled.rgb * in.color.rgb * draw_u.tint.rgb;
    let rgb = shade_surface(in, base_rgb, is_sky);
    return vec4<f32>(rgb, 1.0);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let sampled = textureSample(tex_diffuse, tex_sampler, in.uv);
    let ignore_tex_a = draw_u.flags.z >= 3.5;
    let z_rem = draw_u.flags.z - select(0.0, 4.0, ignore_tex_a);
    let is_transparent = z_rem >= 1.5;
    let is_sky = (z_rem - select(0.0, 2.0, is_transparent)) > 0.5;

    // Alpha-test cutouts (e.g. `#FF00FF` floor padding / wheel spokes on karts & bikes with
    // `alpha_ref = 127/255 = 0.498`) MUST test pre-tint source alpha — NEVER post-`draw_u.tint.a`,
    // otherwise translucent ghosts (`tint.a = 0.48` PB or `0.50` WR with gloss alpha < 254)
    // discard the entire kart/motorcycle body while leaving only the character & exhaust flames!
    if draw_u.flags.w > 0.5 && (sampled.a * in.color.a) < draw_u.flags.x {
        discard;
    }

    let eff_a = select(sampled.a, 1.0, ignore_tex_a);
    let base = vec4<f32>(sampled.rgb, eff_a) * in.color * draw_u.tint;

    let rgb = shade_surface(in, base.rgb, is_sky);
    return vec4<f32>(rgb, select(1.0, base.a, is_transparent));
}

// Anti-aliased alpha-to-coverage cutout fragment shader for foliage, fences & pennant flags
// under 4x MSAA: resharpens texel alpha using screen-space `fwidth` so edges smoothly engage
// hardware MSAA subsamples without mipmap thinning or binary stair-stepping.
@fragment
fn fs_cutout(in: VsOut) -> @location(0) vec4<f32> {
    let sampled = textureSample(tex_diffuse, tex_sampler, in.uv);
    let base = sampled * in.color * draw_u.tint;
    let fw = max(fwidth(base.a), 0.0001);
    let cov = clamp((base.a - draw_u.flags.x) / fw + 0.5, 0.0, 1.0);
    if cov <= 0.01 {
        discard;
    }
    let is_sky = draw_u.flags.z > 0.5;
    let rgb = shade_surface(in, base.rgb, is_sky);
    return vec4<f32>(rgb, cov);
}

// Screen-space 2px pure-black anime ink crease & boundary ribbons for ReToonRigid karts (`0x8a5970`).
@vertex
fn vs_outline(v: VsIn) -> @builtin(position) vec4<f32> {
    let world_p = (draw_u.model * vec4<f32>(v.pos, 1.0)).xyz;
    let world_t = normalize((draw_u.model * vec4<f32>(v.normal, 0.0)).xyz);
    var clip_p = frame.view_proj * vec4<f32>(world_p, 1.0);
    let clip_q = frame.view_proj * vec4<f32>(world_p + world_t * 0.05, 1.0);
    let aspect = max(frame.fog_params.w, 0.25);
    let p_ndc = clip_p.xy / max(abs(clip_p.w), 0.001);
    let q_ndc = clip_q.xy / max(abs(clip_q.w), 0.001);
    let d_px = vec2<f32>((q_ndc.x - p_ndc.x) * aspect, q_ndc.y - p_ndc.y);
    let d_len = length(d_px);
    var perp_ndc = vec2<f32>(0.0, 1.0);
    if d_len > 1e-5 {
        let p_px = vec2<f32>(-d_px.y, d_px.x) / d_len;
        perp_ndc = vec2<f32>(p_px.x / aspect, p_px.y);
    }
    let dist = length(world_p - frame.camera_pos.xyz);
    // ~2.1px crisp ink line near player kart, gently tapering to ~1.2px and fading smoothly to 0
    // across 48..75 m so CPU outline culling beyond 75 m never snaps or pops on distant rivals.
    let dist_fade = 1.0 - smoothstep(48.0, 75.0, dist);
    let half_w = mix(0.0019, 0.0011, clamp((dist - 4.5) / 26.0, 0.0, 1.0)) * dist_fade;
    clip_p.x = clip_p.x + perp_ndc.x * v.uv.x * half_w * clip_p.w;
    clip_p.y = clip_p.y + perp_ndc.y * v.uv.x * half_w * clip_p.w;
    // Slight Reverse-Z clip-space bias toward camera (`+` toward `1.0`) per `0x8a5970` so panel lines stay razor-sharp.
    clip_p.z = min(clip_p.w, clip_p.z + 0.00048 * clip_p.w);
    return clip_p;
}

@fragment
fn fs_outline() -> @location(0) vec4<f32> {
    // Pure black anime ink in linear space (`#050509` sRGB, matching `verify_town_drive.png`!)
    return vec4<f32>(0.002, 0.002, 0.004, 1.0);
}

// Inverted-hull silhouette ink outline for single-sided ReToonSkinned characters & ReToonRigid karts (`0x8a4340`).
@vertex
fn vs_toon_hull(v: VsIn) -> @builtin(position) vec4<f32> {
    let world_n = normalize((draw_u.model * vec4<f32>(v.normal, 0.0)).xyz);
    let base_world = (draw_u.model * vec4<f32>(v.pos, 1.0)).xyz;
    let dist = length(base_world - frame.camera_pos.xyz);
    // Scale extrusion with camera distance for consistent ~2px bold anime silhouette near & far.
    let thickness = clamp(0.011 + dist * 0.0019, 0.011, 0.032);
    let extruded = base_world + world_n * thickness;
    return frame.view_proj * vec4<f32>(extruded, 1.0);
}

@fragment
fn fs_toon_hull() -> @location(0) vec4<f32> {
    // Pure black anime ink in linear space (`#050509` sRGB) — fixes washed-out charcoal gray!
    return vec4<f32>(0.002, 0.002, 0.004, 1.0);
}
