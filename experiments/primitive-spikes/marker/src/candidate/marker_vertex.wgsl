//! Marker SDF fragment stage, instance attributes read from a vertex buffer.
//!
//! This is the M2 baseline. The shader maths, the coordinates, the instance
//! count and the output are identical to `marker.wgsl`; the only difference is
//! where the instance record comes from. Here the record arrives as three
//! per-instance vertex attributes:
//!
//! | location | format | bytes |
//! |---|---|---|
//! | 0 | `Float32x2` | position |
//! | 1 | `Float32x2` | size, edge |
//! | 2 | `Uint32x2` | shape, flags |
//!
//! The colour and rank fields stay in storage, because a vertex buffer can
//! carry at most 16 attributes and the comparison is about the geometry record
//! read path. Both arms bind the same storage buffer, so the colour bytes are
//! byte-identical.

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

const RANK_CAP: f32 = 65536.0;
// One plane per Collection. Every marker of the Collection shares it, and the
// pass compares `LessEqual`, so the later markers composite over the earlier
// ones in draw order while a marker's own quad still passes only once.
fn collection_depth(rank: u32) -> f32 {
    return 1.0 - (f32(rank) + 0.5) / RANK_CAP;
}
const SHAPE_CIRCLE: u32 = 0u;
const SHAPE_SQUARE: u32 = 1u;
const SHAPE_TRIANGLE: u32 = 2u;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) size_px: f32,
    @location(2) @interpolate(flat) edge_px: f32,
    @location(3) @interpolate(flat) shape: u32,
    @location(4) @interpolate(flat) flags: u32,
    @location(5) @interpolate(flat) fill: vec4<f32>,
    @location(6) @interpolate(flat) stroke: vec4<f32>,
};

fn corner(vertex_index: u32) -> vec2<f32> {
    switch vertex_index {
        case 0u: { return vec2<f32>(-1.0, -1.0); }
        case 1u: { return vec2<f32>(1.0, -1.0); }
        case 2u: { return vec2<f32>(-1.0, 1.0); }
        default: { return vec2<f32>(1.0, 1.0); }
    }
}

fn to_ndc(screen: vec2<f32>, viewport: vec2<f32>, depth: f32) -> vec4<f32> {
    return vec4<f32>(
        2.0 * screen.x / viewport.x - 1.0,
        2.0 * screen.y / viewport.y - 1.0,
        depth,
        1.0,
    );
}

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec2<f32>,
    @location(1) size_edge: vec2<f32>,
    @location(2) shape_flags: vec2<u32>,
) -> VsOut {
    // The colour and rank fields come from the same storage buffer the storage
    // arm reads, so both arms composite identical colours.
    let record = instances[u.instance_base + instance_index];
    let extent = u.half_extent_px;
    let local = corner(vertex_index) * extent;
    let screen = position + u.anchor + local;
    let depth = collection_depth(record.rank);
    var out: VsOut;
    out.position = to_ndc(screen, u.viewport, depth);
    out.local = local;
    out.size_px = size_edge.x;
    out.edge_px = size_edge.y;
    out.shape = shape_flags.x;
    out.flags = shape_flags.y;
    out.fill = instance_fill(record);
    out.stroke = instance_stroke(record);
    return out;
}

fn circle_distance(p: vec2<f32>, size_px: f32) -> f32 {
    return length(p) - size_px * 0.5;
}

fn square_distance(p: vec2<f32>, size_px: f32) -> f32 {
    return max(abs(p.x), abs(p.y)) - size_px * 0.5;
}

fn triangle_distance(p: vec2<f32>, size_px: f32) -> f32 {
    // Matplotlib `^`: apex at y = +size/2, base at y = -size/2, half-width
    // size/2. Two half-planes bound it, each positive outside: the base
    // `y = -size/2` and the pair of slanted edges `2*|x| + y = size/2`.
    let half = size_px * 0.5;
    let normal = sqrt(5.0);
    let base = -half - p.y;
    let slant = (2.0 * abs(p.x) + p.y - half) / normal;
    return max(base, slant);
}

fn shape_distance(shape: u32, p: vec2<f32>, size_px: f32) -> f32 {
    switch shape {
        case SHAPE_CIRCLE: { return circle_distance(p, size_px); }
        case SHAPE_SQUARE: { return square_distance(p, size_px); }
        case SHAPE_TRIANGLE: { return triangle_distance(p, size_px); }
        default: { return 1.0e9; }
    }
}

// Rougier's `filled` profile (Listing 2): full coverage everywhere inside the
// shape, and a falloff outside it. The outside ramp is linear over one pixel,
// which matches Agg's area coverage more closely than the paper's Gaussian
// tail, whose long shoulder adds a ring of half-covered pixels at oblique
// edges.
// Agg antialiases the circle and the triangle's slanted edges, but the
// axis-aligned square comes out of its cached marker bitmap with hard edges: a
// pixel centre inside the square is fully covered and one outside is empty.
// `coverage` therefore takes the shape so the square can snap and the curved
// shapes can feather over one pixel.
fn coverage(distance: f32, aa_px: f32, shape: u32) -> f32 {
    if (shape == SHAPE_SQUARE) {
        if (distance <= 0.0) {
            return 1.0;
        }
        return 0.0;
    }
    if (aa_px <= 0.0) {
        if (distance <= 0.0) {
            return 1.0;
        }
        return 0.0;
    }
    return clamp(0.5 - distance / aa_px, 0.0, 1.0);
}

fn linear_to_srgb(value: f32) -> f32 {
    if (value <= 0.0031308) {
        return 12.92 * value;
    }
    return 1.055 * pow(value, 1.0 / 2.4) - 0.055;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let aa = u.aa_px;
    let distance = shape_distance(in.shape, in.local, in.size_px);

    var fill_alpha = 0.0;
    if ((in.flags & 1u) != 0u) {
        fill_alpha = coverage(distance, aa, in.shape) * in.fill.a;
    }

    var stroke_alpha = 0.0;
    if ((in.flags & 2u) != 0u && in.edge_px > 0.0) {
        let band = abs(distance) - in.edge_px * 0.5;
        stroke_alpha = coverage(band, aa, in.shape) * in.stroke.a;
    }

    let out_alpha = stroke_alpha + fill_alpha * (1.0 - stroke_alpha);
    if (out_alpha <= 0.0) {
        discard;
    }
    let stroke_weight = stroke_alpha / out_alpha;
    let fill_weight = fill_alpha * (1.0 - stroke_alpha) / out_alpha;
    let linear = in.stroke.rgb * stroke_weight + in.fill.rgb * fill_weight;

    let encoded = vec3<f32>(
        linear_to_srgb(linear.r),
        linear_to_srgb(linear.g),
        linear_to_srgb(linear.b),
    );
    return vec4<f32>(encoded * out_alpha, out_alpha);
}
