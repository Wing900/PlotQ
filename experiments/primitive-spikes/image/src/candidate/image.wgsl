// Image draw shader: one quad covering the extent, sampling the resident
// data texture through the frozen semantic modes.
//
// The output target contract is `Rgba8Unorm` storing sRGB-encoded
// PREMULTIPLIED values (encoded * alpha). The LUT stores encoded
// premultiplied bytes as well, so both paths write directly and no sRGB
// decode/encode or extra premultiply happens here.
//
// Uniform params layout (64 bytes):
//    0: vec4<f32> screen_quad  (x0, y0, x1, y1 NDC rect of the quad)
//   16: vec4<f32> data_scale   (sx, sy, tx, ty: NDC -> texel space)
//   32: vec4<f32> norm         (vmin f32, inv_range f32, clip f32, alpha f32)
//   48: vec4<u32> bins_mode    (bins, texel_mode, cols, rows)
//
// Coordinate chain: vs_main emits the NDC quad and passes NDC through a
// varying; fs_main maps NDC -> the texel-CENTRE coordinate
// v = (px + 0.5) * W_in / W_out - 0.5 via data_scale.
//
// The pick rules differ only in how they turn `v` into a texel:
//   * lerp modes interpolate the four taps around `v` (`floor(v)` + fract),
//   * nearest/direct round the centre UP and decrement, so an exact texel
//     boundary resolves to the left texel as Agg does after its documented
//     flip in `_resample` for `interpolation='nearest'`.
// Sampling at corners instead of centres is invisible at integer
// magnifications, which is why the old rule passed the 4x2 frames.

struct Params {
    screen_quad: vec4<f32>,
    data_scale: vec4<f32>,
    norm: vec4<f32>,
    bins_mode: vec4<u32>,
};

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var tex_sampler: sampler;
@group(0) @binding(2) var tex: texture_2d<f32>;
@group(0) @binding(3) var lut_sampler: sampler;
@group(0) @binding(4) var lut: texture_2d<f32>;

// Texel mode tags written into params.bins_mode.y by the host.
const TEXEL_MODE_NEAREST: u32 = 0u;
const TEXEL_MODE_SCALAR_LERP: u32 = 1u;
const TEXEL_MODE_RGBA_LERP: u32 = 2u;
// CPU arm: resident texels are already-encoded premultiplied RGBA8;
// nearest pick, no normalize, no LUT, alpha applied once here.
const TEXEL_MODE_DIRECT: u32 = 3u;

fn is_nan_bits(v: f32) -> bool {
    // Bit-pattern NaN check: DXC fast-math folds `v != v` to false.
    let bits = bitcast<u32>(v);
    return (bits & 0x7fffffffu) > 0x7f800000u;
}

fn normalize_scalar(v: f32) -> f32 {
    let vmin = params.norm.x;
    let inv = params.norm.y;
    let clip = params.norm.z;
    if (is_nan_bits(v)) {
        // NaN propagates to the bad sentinel the same way the CPU does;
        // it must reach the bad bin even when clip is on.
        return v;
    }
    if (inv == 0.0) {
        // Degenerate vmin == vmax contract: everything maps to bin 0.
        return 0.0;
    }
    var t = (v - vmin) * inv;
    if (clip > 0.5) {
        // matplotlib uses np.clip on the raw values, which also folds
        // +/-Inf onto the bounds; only NaN escapes (handled above).
        t = clamp(t, 0.0, 1.0);
    }
    return t;
}

fn lut_index(t: f32, bins: u32) -> u32 {
    // matplotlib quantization (colors.py 3.11.2, Colormap.__call__):
    // multiply by N, pull xa == N back to N - 1, decide under/over/bad on
    // the PRE-truncation value, then truncate. Deciding under after
    // truncation loses small negatives: t = -0.01 with bins = 8 gives
    // xa = -0.08, which truncates to 0 and would wrongly take bin 0.
    if (is_nan_bits(t)) {
        return bins + 2u;
    }
    var xa = t * f32(bins);
    if (xa == f32(bins)) {
        xa = f32(bins) - 1.0;
    }
    // +Inf/-Inf cannot reach here when clip is on (normalize_scalar folds
    // them onto the bounds); with clip off they are out of range, which the
    // comparisons below already classify as over/under without an i32 cast.
    if (xa < 0.0) {
        return bins;
    }
    if (xa >= f32(bins)) {
        return bins + 1u;
    }
    return u32(i32(trunc(xa)));
}

fn lut_color(index: u32) -> vec4<f32> {
    // LUT bytes are encoded * premultiplied; Unorm sampling scales 0..1 only.
    return textureLoad(lut, vec2<i32>(0, i32(index)), 0);
}

// Nearest pick from a texel-CENTRE coordinate.
//
// `ceil(v + 0.5) - 1` equals `floor(v)` except exactly on a texel boundary,
// where it takes the LEFT texel. That is Agg's choice, not a rounding
// accident: `agg_span_image_filter.h` starts every filter at a 0.5 pixel
// offset, `accurate_interpolator_affine_nn::coordinates()` truncates with
// `int()`, and `image.py::_resample` documents that truncation picks the
// right pixel on an edge, then flips data and transform so the left pixel
// wins for `interpolation='nearest'`.
fn nearest_texel_of_centre(uv: vec2<f32>) -> vec2<i32> {
    return vec2<i32>(ceil(uv + vec2<f32>(0.5, 0.5)) - vec2<f32>(1.0, 1.0));
}

fn clamp_texel(p: vec2<i32>) -> vec2<i32> {
    let cols = i32(params.bins_mode.z);
    let rows = i32(params.bins_mode.w);
    return vec2<i32>(clamp(p.x, 0, cols - 1), clamp(p.y, 0, rows - 1));
}

fn quantized_index_of_texel(p: vec2<i32>) -> u32 {
    let raw = textureLoad(tex, clamp_texel(p), 0).r;
    let t = normalize_scalar(raw);
    return lut_index(t, params.bins_mode.x);
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VertexOut {
    // The host passes an NDC-ready quad; the fragment stage receives the
    // same NDC through interpolation and maps it via data_scale.
    let x0 = params.screen_quad.x;
    let y0 = params.screen_quad.y;
    let x1 = params.screen_quad.z;
    let y1 = params.screen_quad.w;
    var pos = array<vec2<f32>, 6>(
        vec2<f32>(x0, y0), vec2<f32>(x1, y0), vec2<f32>(x0, y1),
        vec2<f32>(x0, y1), vec2<f32>(x1, y0), vec2<f32>(x1, y1),
    );
    var out: VertexOut;
    let p = pos[vi];
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.ndc = p;
    return out;
}

fn texel_of_ndc(ndc: vec2<f32>) -> vec2<f32> {
    // data_scale: sx * ndc.x + tx maps the NDC quad onto [0..cols] x [0..rows]
    // with origin/reversal flips already folded in by the host.
    return vec2<f32>(params.data_scale.x * ndc.x + params.data_scale.z,
                     params.data_scale.y * ndc.y + params.data_scale.w);
}

fn scalar_texel_lerp(uv: vec2<f32>) -> f32 {
    // Four-tap manual lerp when the sampler cannot filter R32Float.
    let p0 = floor(uv);
    let f = uv - p0;
    let base = vec2<i32>(p0);
    let v00 = textureLoad(tex, clamp_texel(base + vec2<i32>(0, 0)), 0).r;
    let v10 = textureLoad(tex, clamp_texel(base + vec2<i32>(1, 0)), 0).r;
    let v01 = textureLoad(tex, clamp_texel(base + vec2<i32>(0, 1)), 0).r;
    let v11 = textureLoad(tex, clamp_texel(base + vec2<i32>(1, 1)), 0).r;
    return mix(mix(v00, v10, f.x), mix(v01, v11, f.x), f.y);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let bins = params.bins_mode.x;
    let mode = params.bins_mode.y;
    let alpha = params.norm.w;
    let uv = texel_of_ndc(in.ndc);

    if (mode == TEXEL_MODE_DIRECT) {
        let t = nearest_texel_of_centre(uv);
        var out = textureLoad(tex, clamp_texel(t), 0);
        out = out * alpha;
        return out;
    }
    if (mode == TEXEL_MODE_NEAREST) {
        let t = nearest_texel_of_centre(uv);
        let index = quantized_index_of_texel(t);
        var out = lut_color(index);
        // Scalar alpha multiplies the pre-existing premultiplied channels
        // exactly once, here and nowhere else.
        out = out * alpha;
        return out;
    }
    if (mode == TEXEL_MODE_SCALAR_LERP) {
        // Interpolate normalized scalars first (stage 'data'), then LUT.
        // NaN contamination through mix stays NaN; normalize keeps it and
        // the bad sentinel takes over, mirroring the CPU.
        let raw = scalar_texel_lerp(uv);
        let t = normalize_scalar(raw);
        let index = lut_index(t, bins);
        var out = lut_color(index);
        out = out * alpha;
        return out;
    }
    if (mode == TEXEL_MODE_RGBA_LERP) {
        // Colormap first (stage 'rgba'), then premultiplied-space lerp.
        let p0 = floor(uv);
        let f = uv - p0;
        let base = vec2<i32>(p0);
        let i00 = quantized_index_of_texel(clamp_texel(base + vec2<i32>(0, 0)));
        let i10 = quantized_index_of_texel(clamp_texel(base + vec2<i32>(1, 0)));
        let i01 = quantized_index_of_texel(clamp_texel(base + vec2<i32>(0, 1)));
        let i11 = quantized_index_of_texel(clamp_texel(base + vec2<i32>(1, 1)));
        let c00 = lut_color(i00);
        let c10 = lut_color(i10);
        let c01 = lut_color(i01);
        let c11 = lut_color(i11);
        var out = mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
        out = out * alpha;
        return out;
    }
    // Unreachable when mode tags bind correctly; keep zero for robustness.
    return vec4<f32>(0.0, 0.0, 0.0, alpha);
}
