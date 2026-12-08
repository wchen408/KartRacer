// 2D 1080p UI / HUD overlay shader for KartRider (.bml widgets, aw_01/aw_02 sprites, minimap, menu cards).

struct UiVsIn {
    @location(0) pos_clip: vec3<f32>, // (ndc_x * w, ndc_y * w, w); w = 1.0 for flat 2D quads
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
    out.clip_pos = vec4<f32>(v.pos_clip.xy, 0.0, v.pos_clip.z);
    out.uv = v.uv;
    out.color = v.color;
    return out;
}

@fragment
fn fs_ui(in: UiVsOut) -> @location(0) vec4<f32> {
    var texel = textureSample(tex_ui, samp_ui, in.uv);
    var tint = in.color;
    // Negative vertex alpha requests true Rec.709 monochrome grayscale (used for unowned garage items).
    if tint.a < 0.0 {
        let luma = dot(texel.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        texel = vec4<f32>(luma, luma, luma, texel.a);
        tint.a = -tint.a;
    }
    // Vertex color is pre-converted from sRGB to linear on CPU once per quad (zero per-pixel pow!).
    let out_col = texel * tint;
    if out_col.a < 0.004 {
        discard;
    }
    return out_col;
}
