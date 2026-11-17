//! Marker mesh stage (M0): real geometry per shape, no fragment distance.
//!
//! # Geometry
//!
//! Each instance draws a triangle list whose vertices are the shape's own
//! outline in units of `size_px`, read from a mesh storage buffer. The square
//! is two triangles, the triangle is one, and the circle is a fan over a frozen
//! segment count chosen by `shape::circle_segments_for` from the sagitta bound.
//!
//! `instance_index` selects the descriptor and `vertex_index` selects a mesh
//! vertex. The driver sorts instances by shape and encodes one indexed draw per
//! shape, so the vertex stage carries no shape switch.
//!
//! # Coverage
//!
//! Coverage comes from rasterisation only: MSAA4 gives four binary samples per
//! pixel, so an edge pixel resolves to 0, 1/4, 1/2, 3/4 or 1. There is no
//! fragment distance function, which is the point of the arm: it measures what
//! geometry costs against what the SDF arm spends in the fragment stage.
//!
//! # Stroke
//!
//! A mesh arm cannot centre a stroke without a second, offset outline, so the
//! M0 arm draws the fill only and reports the stroke as unsupported. The
//! comparison states that limitation instead of hiding it.

struct Uniforms {
    anchor: vec2<f32>,
    viewport: vec2<f32>,
    dpi_scale: f32,
    aa_px: f32,
    rank_base: u32,
    half_extent_px: f32,
    instance_base: u32,
    pad1: vec3<f32>,
    pad2: f32,
};

// The record is a 64-byte packed ABI (see `pipeline::InstanceDescriptor`).
// `vec4<f32>` carries 16-byte alignment, which would push `fill` from offset
// 24 to 32 and shift every field after it, so the two colours are spelled as
// four scalars each. WGSL has no way to lower a vector's alignment.
struct Instance {
    position: vec2<f32>,
    size_px: f32,
    edge_px: f32,
    shape: u32,
    flags: u32,
    fill_r: f32,
    fill_g: f32,
    fill_b: f32,
    fill_a: f32,
    stroke_r: f32,
    stroke_g: f32,
    stroke_b: f32,
    stroke_a: f32,
    rank: u32,
    pad: u32,
};

fn instance_fill(instance: Instance) -> vec4<f32> {
    return vec4<f32>(instance.fill_r, instance.fill_g, instance.fill_b, instance.fill_a);
}

fn instance_stroke(instance: Instance) -> vec4<f32> {
    return vec4<f32>(
        instance.stroke_r,
        instance.stroke_g,
        instance.stroke_b,
        instance.stroke_a,
    );
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<storage, read> instances: array<Instance>;
@group(0) @binding(2) var<storage, read> mesh: array<vec2<f32>>;

const RANK_CAP: f32 = 65536.0;
// One plane per Collection. Every marker of the Collection shares it, and the
// pass compares `LessEqual`, so the later markers composite over the earlier
// ones in draw order while a marker's own quad still passes only once.
fn collection_depth(rank: u32) -> f32 {
    return 1.0 - (f32(rank) + 0.5) / RANK_CAP;
}

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) fill: vec4<f32>,
};

fn to_ndc(screen: vec2<f32>, viewport: vec2<f32>, depth: f32) -> vec4<f32> {
    return vec4<f32>(
        2.0 * screen.x / viewport.x - 1.0,
        2.0 * screen.y / viewport.y - 1.0,
        depth,
        1.0,
    );
}

fn linear_to_srgb(value: f32) -> f32 {
    if (value <= 0.0031308) {
        return 12.92 * value;
    }
    return 1.055 * pow(value, 1.0 / 2.4) - 0.055;
}

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
) -> VsOut {
    let record = instances[u.instance_base + instance_index];
    // The mesh vertex is a unit-shape offset: the circle ring has radius 0.5,
    // the square has half-side 0.5, and the triangle spans [-0.5, 0.5] x
    // [-0.5, 1.0]. Multiplying by size_px gives display pixels.
    let local = mesh[vertex_index] * record.size_px;
    let screen = record.position + u.anchor + local;
    let depth = collection_depth(record.rank);
    var out: VsOut;
    out.position = to_ndc(screen, u.viewport, depth);
    out.fill = instance_fill(record);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let alpha = in.fill.a;
    if alpha <= 0.0 {
        discard;
    }
    let encoded = vec3<f32>(
        linear_to_srgb(in.fill.r),
        linear_to_srgb(in.fill.g),
        linear_to_srgb(in.fill.b),
    );
    return vec4<f32>(encoded * alpha, alpha);
}
