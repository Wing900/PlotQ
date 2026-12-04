// Image draw shader: one quad covering the extent, sampling the resident
// data texture through the frozen semantic modes.
//
// Legacy target stores encoded-premultiplied values. The additive sRGB target
// entry unpremultiplies/decode/re-premultiplies that same resident payload.
// Nearest selection and scalar normalize/LUT semantics remain shared.
//
// Uniform params layout (80 bytes, depth in its own 16-byte slot):
//    0: vec4<f32> screen_quad  (x0, y0, x1, y1 NDC rect of the quad)
//   16: vec4<f32> data_scale   (sx, sy, tx, ty: NDC -> texel space)
//   32: vec4<f32> norm         (vmin f32, inv_range f32, clip f32, alpha f32)
//   48: vec4<u32> bins_mode    (bins, texel_mode, cols, rows)
//   64: vec4<f32> depth        (painter depth, from depth_for(rank); rest pad)
//
// Coordinate chain: vs_main emits the NDC quad and passes NDC through a
// varying; fs_main maps NDC -> the texel-CENTRE coordinate
// v = (px + 0.5) * W_in / W_out - 0.5 via data_scale.
//
// Nearest rounds the centre UP and decrements, so an exact texel boundary
// resolves to the left texel as Agg does after its documented flip in
// `image.py::_resample` for `interpolation='nearest'`. Sampling at corners
// instead of centres is invisible at integer magnifications, which is why a
// corner rule can pass a 4x2 frame and fail every non-integer ratio.

struct Params {
    screen_quad: vec4<f32>,
    data_scale: vec4<f32>,
    norm: vec4<f32>,
    bins_mode: vec4<u32>,
    // x is the painter depth; the route computes it with depth_for(rank), so
    // the value the shader writes is exactly the value the frame reports.
    depth: vec4<f32>,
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
// RGBA arm: resident texels are already-encoded premultiplied RGBA8; nearest
// pick, no normalize, no LUT, alpha applied once here.
const TEXEL_MODE_DIRECT: u32 = 1u;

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
        // NaN propagates to the bad sentinel the same way the CPU does; it
        // must reach the bad bin even when clip is on.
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
    // matplotlib quantization (3.11.2, Colormap.__call__): multiply by N, pull
    // xa == N back to N - 1, decide under/over/bad on the PRE-truncation
    // value, then truncate. Deciding under after truncation loses small
    // negatives: t = -0.01 with bins = 8 gives xa = -0.08, which truncates to
    // 0 and would wrongly take bin 0.
    if (is_nan_bits(t)) {
        return bins + 2u;
    }
    var xa = t * f32(bins);
    if (xa == f32(bins)) {
        xa = f32(bins) - 1.0;
    }
    // +Inf/-Inf cannot reach here when clip is on (normalize_scalar folds them
    // onto the bounds); with clip off they are out of range, which the
    // comparisons below already classify without an i32 cast.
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
// `int()`, and `image.py::_resample` documents that truncation picks the right
// pixel on an edge, then flips data and transform so the left pixel wins.
fn nearest_texel_of_centre(uv: vec2<f32>) -> vec2<i32> {
    return vec2<i32>(ceil(uv + vec2<f32>(0.5, 0.5)) - vec2<f32>(1.0, 1.0));
}

fn clamp_texel(p: vec2<i32>) -> vec2<i32> {
    let cols = i32(params.bins_mode.z);
    let rows = i32(params.bins_mode.w);
    return vec2<i32>(clamp(p.x, 0, cols - 1), clamp(p.y, 0, rows - 1));
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VertexOut {
    // The host passes an NDC-ready quad; the fragment stage receives the same
    // NDC through interpolation and maps it via data_scale.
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
    // Painter depth straight from the params: images interleave with fills and
    // strokes through one depth rule, so the shader must not invent z = 0.
    out.pos = vec4<f32>(p, params.depth.x, 1.0);
    out.ndc = p;
    return out;
}

fn texel_of_ndc(ndc: vec2<f32>) -> vec2<f32> {
    // data_scale maps the NDC quad onto [0..cols] x [0..rows] with origin and
    // reversal flips already folded in by the host.
    let u = params.data_scale.x * ndc.x + params.data_scale.z;
    let v = params.data_scale.y * ndc.y + params.data_scale.w;
    return vec2<f32>(u, v);
}

fn shade_encoded(in: VertexOut) -> vec4<f32> {
    let bins = params.bins_mode.x;
    let mode = params.bins_mode.y;
    let alpha = params.norm.w;
    let uv = texel_of_ndc(in.ndc);
    let t = nearest_texel_of_centre(uv);
    let texel = textureLoad(tex, clamp_texel(t), 0);
    if (mode == TEXEL_MODE_DIRECT) {
        // Resident texels are final premultiplied colours; alpha applies once.
        return texel * alpha;
    }
    let index = lut_index(normalize_scalar(texel.r), bins);
    // Scalar alpha multiplies the pre-existing premultiplied channels exactly
    // once, here and nowhere else.
    return lut_color(index) * alpha;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return shade_encoded(in);
}

fn srgb_to_linear(value: vec3<f32>) -> vec3<f32> {
    let low = value / vec3<f32>(12.92);
    let high = pow((value + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4));
    return select(high, low, value <= vec3<f32>(0.04045));
}

@fragment
fn fs_linear(in: VertexOut) -> @location(0) vec4<f32> {
    let encoded = shade_encoded(in);
    if (encoded.a <= 0.0) {
        return vec4<f32>(0.0);
    }
    // Resident bytes already contain encoded RGB * texel alpha; shade_encoded
    // adds collection alpha once. Decode straight RGB, then restore the exact
    // combined alpha. Decoding premultiplied RGB would darken translucent data.
    let straight = clamp(encoded.rgb / encoded.a, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(srgb_to_linear(straight) * encoded.a, encoded.a);
}
