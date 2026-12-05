// Fullscreen radial boost motion blur post-process (`0x7e2080` + `effect/boosterBlur/blurMask.png`).

struct PostUniforms {
    params: vec4<f32>, // x = strength (0..1), y = center_x, z = center_y, w = unused
};

@group(0) @binding(0)
var<uniform> post_u: PostUniforms;

@group(0) @binding(1)
var scene_tex: texture_2d<f32>;

@group(0) @binding(2)
var blur_mask_tex: texture_2d<f32>;

@group(0) @binding(3)
var post_sampler: sampler;

struct PostVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_post(@builtin(vertex_index) vid: u32) -> PostVsOut {
    var out: PostVsOut;
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    out.uv = vec2<f32>(x, y);
    out.clip_pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    return out;
}

@fragment
fn fs_post(in: PostVsOut) -> @location(0) vec4<f32> {
    let strength = post_u.params.x;
    let base = textureSampleLevel(scene_tex, post_sampler, in.uv, 0.0);
    if strength <= 0.002 {
        return base;
    }

    let center = vec2<f32>(post_u.params.y, post_u.params.z);
    let delta = in.uv - center;
    let dist_sq = dot(delta, delta);
    // Fast early-out for center ~30% of viewport (keeps kart & Dao 100% sharp with 1 texture fetch!).
    if dist_sq <= 0.0196 {
        return base;
    }

    let radial = smoothstep(0.14, 0.62, sqrt(dist_sq));
    let mask_sample = textureSampleLevel(blur_mask_tex, post_sampler, in.uv, 0.0);
    let mask_luma = max(mask_sample.r, mask_sample.a);
    let blur_w = clamp(mix(radial, mask_luma * radial * 1.45, 0.65) * strength, 0.0, 1.0);
    if blur_w <= 0.002 {
        return base;
    }

    // Fast 6-tap inward-weighted bilinear radial zoom blur streaking track edges outward!
    let step_vec = delta * (0.044 * blur_w);
    let uv_min = vec2<f32>(0.001);
    let uv_max = vec2<f32>(0.999);
    var acc = base.rgb * 0.28;
    acc += textureSampleLevel(scene_tex, post_sampler, clamp(in.uv - step_vec * 0.28, uv_min, uv_max), 0.0).rgb * 0.22;
    acc += textureSampleLevel(scene_tex, post_sampler, clamp(in.uv - step_vec * 0.60, uv_min, uv_max), 0.0).rgb * 0.18;
    acc += textureSampleLevel(scene_tex, post_sampler, clamp(in.uv - step_vec * 0.96, uv_min, uv_max), 0.0).rgb * 0.14;
    acc += textureSampleLevel(scene_tex, post_sampler, clamp(in.uv - step_vec * 1.36, uv_min, uv_max), 0.0).rgb * 0.10;
    acc += textureSampleLevel(scene_tex, post_sampler, clamp(in.uv - step_vec * 1.82, uv_min, uv_max), 0.0).rgb * 0.08;

    let speed_tint = vec3<f32>(0.85, 0.96, 1.0) * (0.045 * blur_w * radial);
    return vec4<f32>(acc + speed_tint, base.a);
}
