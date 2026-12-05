// 2D 1080p UI / HUD overlay shader for KartRider (.bml widgets, aw_01/aw_02 sprites, minimap, menu cards).

struct UiVsIn {
    @location(0) pos_ndc: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>, // sRGB tint + linear alpha
};

struct UiVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@group(0) @binding(0)
var tex_ui: texture_2d<f32>;

@group(0) @binding(1)
var samp_ui: sampler;

@vertex
fn vs_ui(v: UiVsIn) -> UiVsOut {
    var out: UiVsOut;
    out.clip_pos = vec4<f32>(v.pos_ndc, 0.0, 1.0);
    out.uv = v.uv;
    out.color = v.color;
    return out;
}

@fragment
fn fs_ui(in: UiVsOut) -> @location(0) vec4<f32> {
    let texel = textureSample(tex_ui, samp_ui, in.uv);
    // Vertex color is pre-converted from sRGB to linear on CPU once per quad (zero per-pixel pow!).
    let out_col = texel * in.color;
    if out_col.a < 0.004 {
        discard;
    }
    return out_col;
}
