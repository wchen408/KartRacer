// 5-stage GPU super-resolution & linear-space mipmap pipeline for KartRider Village HD maps:
//   1) fs_deblock         : Edge-preserving DXT1/DXT5 4x4 block-artifact denoiser (1x)
//   2) fs_upscale_2x      : Structure-tensor edge-directed elliptical Lanczos-2 (EASU) + anti-ringing clamp (2x)
//   3) fs_refine_contour  : Anime4K gradient-directed contour restoration (palette-locked, zero sky banding)
//   4) fs_cas_finalize    : AMD FidelityFX CAS + zero-mean tileable road/stone micro-grain -> linear sRGB output
//   5) fs_mip_downsample  : True linear-light alpha-weighted 2x2 GPU mipmap generator

struct UpscaleUniforms {
    src_texel: vec2<f32>, // (1.0 / src_w, 1.0 / src_h)
    dst_texel: vec2<f32>, // (1.0 / dst_w, 1.0 / dst_h)
    // x = pass strength (deblock / contour / CAS sharpness)
    // y = is_sky (1.0 for skydome -> ultra-smooth sky gradients, no haloing)
    // z = tactile micro-grain strength (only > 0 on road/asphalt/stone surfaces)
    // w = has_alpha (1.0 if texture has cutouts/transparency)
    params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: UpscaleUniforms;

@group(0) @binding(1)
var src_tex: texture_2d<f32>;

@group(0) @binding(2)
var src_samp: sampler;

struct FsIn {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> FsIn {
    let x = f32((vid & 1u) << 2u) - 1.0;
    let y = f32((vid & 2u) << 1u) - 1.0;
    var out: FsIn;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

fn luma(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3<f32>(0.299, 0.587, 0.114));
}

fn srgb_to_linear_ch(c: f32) -> f32 {
    let x = clamp(c, 0.0, 1.0);
    if x <= 0.04045 {
        return x / 12.92;
    }
    return pow((x + 0.055) / 1.055, 2.4);
}

fn srgb_to_linear(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        srgb_to_linear_ch(rgb.r),
        srgb_to_linear_ch(rgb.g),
        srgb_to_linear_ch(rgb.b),
    );
}

fn sample_src(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(src_tex, src_samp, uv, 0.0);
}

fn sample_premul(uv: vec2<f32>) -> vec4<f32> {
    let c = textureSampleLevel(src_tex, src_samp, uv, 0.0);
    return vec4<f32>(c.rgb * c.a, c.a);
}

fn easu_weight(d2: f32, lob: f32) -> f32 {
    // Authentic AMD FSR EASU polynomial Lanczos-2 approximation:
    // (25/16 * (2/5 * d2 - 1)^2 - 9/16) * (lob * d2 - 1)^2
    let x = min(d2, 1.0 / max(lob, 0.25));
    let w1 = 0.4 * x - 1.0;
    let w2 = lob * x - 1.0;
    return (1.5625 * w1 * w1 - 0.5625) * (w2 * w2);
}

// Stage 1: Edge-preserving DXT1/DXT5 4x4 block denoiser (operates at 1x resolution in sRGB).
@fragment
fn fs_deblock(in: FsIn) -> @location(0) vec4<f32> {
    let t = u.src_texel;
    let c0 = sample_src(in.uv);
    let strength = u.params.x;
    if strength <= 0.001 {
        return c0;
    }

    let l0 = luma(c0.rgb);
    let sigma_l = mix(0.055, 0.095, u.params.y);
    let sigma_c = mix(0.070, 0.110, u.params.y);
    let inv_2sl2 = 0.5 / (sigma_l * sigma_l);
    let inv_2sc2 = 0.5 / (sigma_c * sigma_c);

    var acc_rgb = c0.rgb * max(c0.a, 0.001);
    var w_sum = max(c0.a, 0.001);

    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            if dx == 0 && dy == 0 {
                continue;
            }
            let s = sample_src(in.uv + vec2<f32>(f32(dx), f32(dy)) * t);
            let dl = luma(s.rgb) - l0;
            let dc = s.rgb - c0.rgb;
            let spatial = select(0.45, 0.78, (dx == 0 || dy == 0));
            let range_w = exp(-(dl * dl) * inv_2sl2 - dot(dc, dc) * inv_2sc2);
            let alpha_w = select(1.0, max(s.a, 0.0) * (1.0 - min(abs(s.a - c0.a) * 4.0, 1.0)), u.params.w > 0.5);
            let w = spatial * range_w * alpha_w * strength;
            acc_rgb = acc_rgb + s.rgb * w;
            w_sum = w_sum + w;
        }
    }

    let out_rgb = clamp(acc_rgb / max(w_sum, 1e-5), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(out_rgb, c0.a);
}

// Stage 2 & 4a: 2x Structure-Tensor Edge-Directed Super-Resolution (12-tap EASU + anti-ringing).
@fragment
fn fs_upscale_2x(in: FsIn) -> @location(0) vec4<f32> {
    let st = u.src_texel;
    let src_pos = in.uv / st - vec2<f32>(0.5, 0.5);
    let base_cell = floor(src_pos);
    let f = src_pos - base_cell;
    let p0 = (base_cell + vec2<f32>(0.5, 0.5)) * st;

    // 12-tap EASU footprint:
    //       b  c
    //    e  f  g  h
    //    i  j  k  l
    //       n  o
    let b = sample_premul(p0 + vec2<f32>( 0.0, -1.0) * st);
    let c = sample_premul(p0 + vec2<f32>( 1.0, -1.0) * st);
    let e = sample_premul(p0 + vec2<f32>(-1.0,  0.0) * st);
    let tf = sample_premul(p0 + vec2<f32>( 0.0,  0.0) * st);
    let g = sample_premul(p0 + vec2<f32>( 1.0,  0.0) * st);
    let h = sample_premul(p0 + vec2<f32>( 2.0,  0.0) * st);
    let i = sample_premul(p0 + vec2<f32>(-1.0,  1.0) * st);
    let j = sample_premul(p0 + vec2<f32>( 0.0,  1.0) * st);
    let k = sample_premul(p0 + vec2<f32>( 1.0,  1.0) * st);
    let l = sample_premul(p0 + vec2<f32>( 2.0,  1.0) * st);
    let n = sample_premul(p0 + vec2<f32>( 0.0,  2.0) * st);
    let o = sample_premul(p0 + vec2<f32>( 1.0,  2.0) * st);

    // Perceptual luminance for directional gradient analysis (falls back to alpha on cutouts).
    let lb = luma(b.rgb) + b.a * 0.25;
    let lc = luma(c.rgb) + c.a * 0.25;
    let le = luma(e.rgb) + e.a * 0.25;
    let lf = luma(tf.rgb) + tf.a * 0.25;
    let lg = luma(g.rgb) + g.a * 0.25;
    let lh = luma(h.rgb) + h.a * 0.25;
    let li = luma(i.rgb) + i.a * 0.25;
    let lj = luma(j.rgb) + j.a * 0.25;
    let lk = luma(k.rgb) + k.a * 0.25;
    let ll = luma(l.rgb) + l.a * 0.25;
    let ln = luma(n.rgb) + n.a * 0.25;
    let lo = luma(o.rgb) + o.a * 0.25;

    // Bilinearly accumulate edge gradient & feature strength across the 4 inner corners (f, g, j, k).
    let wf = (1.0 - f.x) * (1.0 - f.y);
    let wg = f.x * (1.0 - f.y);
    let wj = (1.0 - f.x) * f.y;
    let wk = f.x * f.y;

    var dir = vec2<f32>(0.0, 0.0);
    var len_acc = 0.0;

    // Corner f
    {
        let gx = lg - le;
        let gy = lj - lb;
        let dx_max = max(abs(lg - lf), abs(lf - le));
        let dy_max = max(abs(lj - lf), abs(lf - lb));
        let len_x = clamp(abs(gx) / max(dx_max, 1e-4), 0.0, 1.0);
        let len_y = clamp(abs(gy) / max(dy_max, 1e-4), 0.0, 1.0);
        dir = dir + vec2<f32>(gx, gy) * wf;
        len_acc = len_acc + (len_x * len_x + len_y * len_y) * 0.5 * wf;
    }
    // Corner g
    {
        let gx = lh - lf;
        let gy = lk - lc;
        let dx_max = max(abs(lh - lg), abs(lg - lf));
        let dy_max = max(abs(lk - lg), abs(lg - lc));
        let len_x = clamp(abs(gx) / max(dx_max, 1e-4), 0.0, 1.0);
        let len_y = clamp(abs(gy) / max(dy_max, 1e-4), 0.0, 1.0);
        dir = dir + vec2<f32>(gx, gy) * wg;
        len_acc = len_acc + (len_x * len_x + len_y * len_y) * 0.5 * wg;
    }
    // Corner j
    {
        let gx = lk - li;
        let gy = ln - lf;
        let dx_max = max(abs(lk - lj), abs(lj - li));
        let dy_max = max(abs(ln - lj), abs(lj - lf));
        let len_x = clamp(abs(gx) / max(dx_max, 1e-4), 0.0, 1.0);
        let len_y = clamp(abs(gy) / max(dy_max, 1e-4), 0.0, 1.0);
        dir = dir + vec2<f32>(gx, gy) * wj;
        len_acc = len_acc + (len_x * len_x + len_y * len_y) * 0.5 * wj;
    }
    // Corner k
    {
        let gx = ll - lj;
        let gy = lo - lg;
        let dx_max = max(abs(ll - lk), abs(lk - lj));
        let dy_max = max(abs(lo - lk), abs(lk - lg));
        let len_x = clamp(abs(gx) / max(dx_max, 1e-4), 0.0, 1.0);
        let len_y = clamp(abs(gy) / max(dy_max, 1e-4), 0.0, 1.0);
        dir = dir + vec2<f32>(gx, gy) * wk;
        len_acc = len_acc + (len_x * len_x + len_y * len_y) * 0.5 * wk;
    }

    let dir_sq = dot(dir, dir);
    var dir_n = vec2<f32>(1.0, 0.0);
    var edge_coh = 0.0;
    if dir_sq > 1e-6 {
        dir_n = dir * inverseSqrt(dir_sq);
        // Gate directional stretching by both gradient magnitude and coherence.
        let mag_gate = smoothstep(0.02, 0.12, sqrt(dir_sq));
        edge_coh = clamp(len_acc, 0.0, 1.0) * mag_gate;
    }

    // Stretch kernel smoothly along curved/diagonal edge tangent and tighten across edge normal!
    let stretch = 1.0 + edge_coh * 1.25;
    let inv_stretch = 1.0 / (1.0 + edge_coh * 0.85);
    // Negative lobe parameter: stronger crispness along edges, gentle in flat areas.
    let lob = mix(0.45, 0.28, edge_coh);

    var acc = vec4<f32>(0.0);
    var wsum = 0.0;

    // Evaluate all 12 taps in the rotated elliptical frame aligned with the local edge.
    let offs = array<vec2<f32>, 12>(
        vec2<f32>( 0.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>(-1.0,  0.0),
        vec2<f32>( 0.0,  0.0),
        vec2<f32>( 1.0,  0.0),
        vec2<f32>( 2.0,  0.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 0.0,  1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>( 2.0,  1.0),
        vec2<f32>( 0.0,  2.0),
        vec2<f32>( 1.0,  2.0),
    );
    let cols = array<vec4<f32>, 12>(b, c, e, tf, g, h, i, j, k, l, n, o);

    for (var idx: u32 = 0u; idx < 12u; idx = idx + 1u) {
        let d = offs[idx] - f;
        // Project offset onto edge normal (across edge) and edge tangent (along edge).
        let dn = dot(d, dir_n);
        let dt = d.x * (-dir_n.y) + d.y * dir_n.x;
        let scaled_n = dn * stretch;
        let scaled_t = dt * inv_stretch;
        let d2 = scaled_n * scaled_n + scaled_t * scaled_t;
        let w = easu_weight(d2, lob);
        acc = acc + cols[idx] * w;
        wsum = wsum + w;
    }

    var res = acc / max(wsum, 1e-5);
    // Strict 2x2 local anti-ringing clamp -> zero halos around painted outlines or alpha cutouts!
    let c_lo = min(min(tf, g), min(j, k));
    let c_hi = max(max(tf, g), max(j, k));
    res = clamp(res, c_lo, c_hi);

    let a = clamp(res.a, 0.0, 1.0);
    var rgb = vec3<f32>(0.0);
    if a > 1e-4 {
        rgb = clamp(res.rgb / a, vec3<f32>(0.0), vec3<f32>(1.0));
    } else {
        // Keep nearest neighbor RGB on fully transparent pixels to avoid black fringe during later taps.
        let fallback = sample_src(in.uv);
        rgb = fallback.rgb;
    }
    return vec4<f32>(rgb, a);
}

// Stage 3 & 4b: Anime4K Gradient-Directed Contour Restoration (palette-locked, zero banding).
@fragment
fn fs_refine_contour(in: FsIn) -> @location(0) vec4<f32> {
    let t = u.src_texel;
    let c = sample_src(in.uv);
    let strength = u.params.x;
    if strength <= 0.001 || u.params.y > 0.5 {
        return c;
    }

    let nw = sample_src(in.uv + vec2<f32>(-1.0, -1.0) * t);
    let nn = sample_src(in.uv + vec2<f32>( 0.0, -1.0) * t);
    let ne = sample_src(in.uv + vec2<f32>( 1.0, -1.0) * t);
    let ww = sample_src(in.uv + vec2<f32>(-1.0,  0.0) * t);
    let ee = sample_src(in.uv + vec2<f32>( 1.0,  0.0) * t);
    let sw = sample_src(in.uv + vec2<f32>(-1.0,  1.0) * t);
    let ss = sample_src(in.uv + vec2<f32>( 0.0,  1.0) * t);
    let se = sample_src(in.uv + vec2<f32>( 1.0,  1.0) * t);

    // 3x3 Sobel luminance gradient
    let lnw = luma(nw.rgb); let lnn = luma(nn.rgb); let lne = luma(ne.rgb);
    let lww = luma(ww.rgb); let lcc = luma(c.rgb);  let lee = luma(ee.rgb);
    let lsw = luma(sw.rgb); let lss = luma(ss.rgb); let lse = luma(se.rgb);

    let gx = (lne + 2.0 * lee + lse) - (lnw + 2.0 * lww + lsw);
    let gy = (lsw + 2.0 * lss + lse) - (lnw + 2.0 * lnn + lne);
    let gmag = sqrt(gx * gx + gy * gy);

    // Local 3x3 contrast gate: strictly 0 in smooth gradients & soft asphalt tire-wear streaks
    // so stucco, sky, and subtle road shading stay silky smooth while crisp ink/paint strokes sharpen!
    let l_min = min(min(min(lnw, lnn), min(lne, lww)), min(min(lee, lsw), min(lss, lse)));
    let l_max = max(max(max(lnw, lnn), max(lne, lww)), max(max(lee, lsw), max(lss, lse)));
    let local_contrast = l_max - l_min;
    let edge_gate = smoothstep(0.13, 0.35, local_contrast) * smoothstep(0.16, 0.50, gmag);

    var out_rgb = c.rgb;
    if edge_gate > 0.001 && gmag > 1e-4 {
        let dir = vec2<f32>(gx, gy) / gmag;
        // Sample directly across the contour normal at +/- 1 texel.
        let p_pos = sample_src(in.uv + dir * t);
        let p_neg = sample_src(in.uv - dir * t);
        let lp = luma(p_pos.rgb);
        let ln = luma(p_neg.rgb);
        let mid = 0.5 * (lp + ln);
        let tgt_rgb = select(p_neg.rgb, p_pos.rgb, lcc >= mid);
        let push_w = clamp(strength * edge_gate, 0.0, 0.34);
        out_rgb = mix(c.rgb, tgt_rgb, push_w);

        // Subtle Anime4K dark-ink contour crispness: when a dark painted outline sits between
        // two lighter neighbors, tighten the thin dark line cleanly without shifting fill colors.
        let dark_valley = min(lp, ln) - lcc;
        if dark_valley > 0.03 {
            let ink_k = clamp(dark_valley * 1.4, 0.0, 0.12) * strength;
            out_rgb = out_rgb * (1.0 - ink_k);
        }
    }

    // Crisp alpha-cutout edge tightening (trees, fences, pennants, flowers).
    var out_a = c.a;
    if u.params.w > 0.5 {
        let a_min = min(min(min(nw.a, nn.a), min(ne.a, ww.a)), min(min(ee.a, sw.a), min(ss.a, se.a)));
        let a_max = max(max(max(nw.a, nn.a), max(ne.a, ww.a)), max(max(ee.a, sw.a), max(ss.a, se.a)));
        let a_span = a_max - a_min;
        let a_gate = smoothstep(0.14, 0.45, a_span);
        let a_tgt = select(a_min, a_max, c.a >= 0.5 * (a_min + a_max));
        out_a = mix(c.a, a_tgt, clamp(0.32 * a_gate, 0.0, 0.35));
    }

    return vec4<f32>(clamp(out_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), clamp(out_a, 0.0, 1.0));
}

// Tileable integer-periodic hash in [-1, 1] for zero-mean subtle asphalt/stone micro-grain.
fn tileable_grain(cell: vec2<i32>, period: vec2<i32>) -> f32 {
    let p = vec2<i32>(
        ((cell.x % period.x) + period.x) % period.x,
        ((cell.y % period.y) + period.y) % period.y,
    );
    var h: u32 = u32(p.x) * 374761393u + u32(p.y) * 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    h = h ^ (h >> 16u);
    return (f32(h & 65535u) / 32767.5) - 1.0;
}

// Stage 4c: AMD FidelityFX CAS + optional zero-mean road/stone micro-grain -> linear-light write into Rgba8UnormSrgb.
@fragment
fn fs_cas_finalize(in: FsIn) -> @location(0) vec4<f32> {
    let t = u.src_texel;
    let e = sample_src(in.uv);
    let sharp = u.params.x;

    var rgb = e.rgb;
    if sharp > 0.001 && u.params.y < 0.5 {
        let b = sample_src(in.uv + vec2<f32>( 0.0, -1.0) * t).rgb;
        let d = sample_src(in.uv + vec2<f32>(-1.0,  0.0) * t).rgb;
        let f = sample_src(in.uv + vec2<f32>( 1.0,  0.0) * t).rgb;
        let h = sample_src(in.uv + vec2<f32>( 0.0,  1.0) * t).rgb;

        let a = sample_src(in.uv + vec2<f32>(-1.0, -1.0) * t).rgb;
        let c = sample_src(in.uv + vec2<f32>( 1.0, -1.0) * t).rgb;
        let g = sample_src(in.uv + vec2<f32>(-1.0,  1.0) * t).rgb;
        let i = sample_src(in.uv + vec2<f32>( 1.0,  1.0) * t).rgb;

        // Soft min/max envelope matching AMD FidelityFX CAS (prevents clipping & halos).
        var mn = min(min(d, e.rgb), min(f, min(b, h)));
        let mn2 = min(mn, min(min(a, c), min(g, i)));
        mn = mn + mn2;

        var mx = max(max(d, e.rgb), max(f, max(b, h)));
        let mx2 = max(mx, max(max(a, c), max(g, i)));
        mx = mx + mx2;

        let rcp_m = vec3<f32>(1.0) / max(mx, vec3<f32>(1e-4));
        let amp = sqrt(clamp(min(mn, vec3<f32>(2.0) - mx) * rcp_m, vec3<f32>(0.0), vec3<f32>(1.0)));

        // CAS negative-lobe peak in [-1/8 .. -1/5] scaled by `sharp`.
        let peak = -1.0 / mix(8.0, 5.0, clamp(sharp, 0.0, 1.0));
        let w = amp * peak;
        let rcp_w = vec3<f32>(1.0) / (vec3<f32>(1.0) + 4.0 * w);
        let sharpened = clamp(((b + d + f + h) * w + e.rgb) * rcp_w, vec3<f32>(0.0), vec3<f32>(1.0));
        // Protect alpha cutout borders from sharpening artifacts.
        let alpha_gate = select(1.0, smoothstep(0.35, 0.85, e.a), u.params.w > 0.5);
        rgb = mix(e.rgb, sharpened, alpha_gate);
    }

    // Ultra-subtle zero-mean tactile grain ONLY on mid-tone opaque asphalt/cement/stone surfaces
    // (automatically attenuated on painted yellow/white road stripes & bright/saturated areas).
    let grain_amp = u.params.z;
    if grain_amp > 0.0001 && e.a > 0.95 {
        let l = luma(rgb);
        let ch_max = max(rgb.r, max(rgb.g, rgb.b));
        let ch_min = min(rgb.r, min(rgb.g, rgb.b));
        let sat = (ch_max - ch_min) / max(ch_max, 0.05);
        // Only apply on natural low-saturation stone/asphalt midtones (keeps painted lines crisp & clean!).
        let surface_mask = smoothstep(0.10, 0.24, l) * (1.0 - smoothstep(0.62, 0.78, l)) * (1.0 - smoothstep(0.24, 0.42, sat));
        if surface_mask > 0.01 {
            let dst_size = max(vec2<i32>(round(vec2<f32>(1.0) / u.dst_texel)), vec2<i32>(4, 4));
            let px = vec2<i32>(floor(in.pos.xy));
            // 2-octave fine zero-mean periodic aggregate texture (1px + 2px grain).
            let g1 = tileable_grain(px, dst_size);
            let g2 = tileable_grain(px / vec2<i32>(2, 2), max(dst_size / vec2<i32>(2, 2), vec2<i32>(2, 2)));
            let g = (g1 * 0.62 + g2 * 0.38) * grain_amp * surface_mask;
            rgb = clamp(rgb + vec3<f32>(g), vec3<f32>(0.0), vec3<f32>(1.0));
        }
    }

    // Convert perceptual sRGB -> linear light so the Rgba8UnormSrgb render target stores bit-exact sRGB.
    return vec4<f32>(srgb_to_linear(rgb), e.a);
}

// Stage 5: True linear-light alpha-weighted 2x2 GPU mipmap downsample (reads/writes Rgba8UnormSrgb).
@fragment
fn fs_mip_downsample(in: FsIn) -> @location(0) vec4<f32> {
    let t = u.src_texel;
    let dst_px = floor(in.pos.xy);
    let base = (dst_px * 2.0 + vec2<f32>(0.5, 0.5)) * t;
    let c00 = sample_src(base);
    let c10 = sample_src(base + vec2<f32>(t.x, 0.0));
    let c01 = sample_src(base + vec2<f32>(0.0, t.y));
    let c11 = sample_src(base + vec2<f32>(t.x, t.y));

    let w_sum = c00.a + c10.a + c01.a + c11.a;
    let avg_a = w_sum * 0.25;
    var avg_rgb = (c00.rgb + c10.rgb + c01.rgb + c11.rgb) * 0.25;
    if w_sum > 1e-4 {
        avg_rgb = (c00.rgb * c00.a + c10.rgb * c10.a + c01.rgb * c01.a + c11.rgb * c11.a) / w_sum;
    }
    return vec4<f32>(avg_rgb, avg_a);
}
