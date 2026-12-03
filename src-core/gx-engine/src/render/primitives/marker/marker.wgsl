//! Marker SDF stage: one quad per marker, distance in the fragment stage.
//!
//! # Geometry
//!
//! One instanced draw per collection. The vertex index selects a corner of
//! `[-1,-1], [1,-1], [-1,1], [1,1]`; the instance index selects a point
//! *inside the current collection*; the collection slot is vertex_index / 4,
//! encoded in each draw's first_vertex argument. The two indices are independent:
//! a collection with 3 points reads descriptor `vertex_index / 4` and points
//! `point_base + 0..3`.
//!
//! # Coordinates
//!
//! The point buffer stores each point as `point - stable_data_anchor`, in data
//! units. The uniform carries the anchor's *display* position and the scale,
//! so the vertex stage computes `display = display_anchor + local * scale`.
//! The anchor lives in data space, so a pan, a zoom or a resize rewrites the
//! 64-byte uniform and nothing else: no point is re-mapped on the CPU and no
//! point buffer is re-uploaded.
//!
//! # Coverage
//!
//! The fragment stage computes a signed distance to the shape in display
//! pixels and turns it into coverage, then layers the stroke over the fill:
//!
//! 1. `fill_coverage` feathers across one pixel at the outline.
//! 2. `stroke_coverage` is the same profile evaluated on the distance to the
//!    stroke band, which is centred on the outline.
//! 3. The stroke is composited over the fill with straight alpha, then the
//!    result is multiplied by alpha exactly once and written as premultiplied
//!    encoded colour.
//!
//! The face-then-edge order and the centred stroke match Agg's
//! `draw_markers`, which blits the fill scanline buffer before the stroke
//! buffer. Agg antialiases the circle and the triangle's slanted edges, but the
//! axis-aligned square comes out of its cached marker bitmap with hard edges,
//! so `coverage` takes the shape and lets the square snap.
//!
//! # Colour
//!
//! Legacy depth targets store sRGB-encoded premultiplied bytes in `Rgba8Unorm`
//! (`render/core/target/contract.rs`); `fs_main` retains that transfer. The
//! target-compatible `fs_linear` entry instead emits linear premultiplied RGB
//! for an sRGB attachment, so its automatic transfer is applied exactly once.
//! Shape distance, coverage and face/edge composition are shared.

struct Uniform {
    display_anchor: vec2<f32>,
    scale: vec2<f32>,
    viewport: vec2<f32>,
    depth: f32,
    aa_px: f32,
    half_extent_px: f32,
    pad0: f32,
    pad1: vec4<f32>,
};

// A 64-byte packed ABI (see `descriptor::InstanceDescriptor`). `vec4<f32>`
// carries 16-byte alignment, which would push `fill` from offset 32 to 48 and
// shift the stroke colour, so the two colours are spelled as four scalars
// each. WGSL has no way to lower a vector's alignment.
struct Instance {
    point_base: u32,
    point_count: u32,
    uniform_index: u32,
    shape: u32,
    flags: u32,
    size_px: f32,
    edge_px: f32,
    pad0: u32,
    fill_r: f32,
    fill_g: f32,
    fill_b: f32,
    fill_a: f32,
    stroke_r: f32,
    stroke_g: f32,
    stroke_b: f32,
    stroke_a: f32,
};

@group(0) @binding(0) var<storage, read> instances: array<Instance>;
@group(0) @binding(1) var<storage, read> uniforms: array<Uniform>;
@group(0) @binding(2) var<storage, read> points: array<vec2<f32>>;

const SHAPE_CIRCLE: u32 = 0u;
const SHAPE_SQUARE: u32 = 1u;
const SHAPE_TRIANGLE: u32 = 2u;

const FLAG_FILL: u32 = 1u;
const FLAG_STROKE: u32 = 2u;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) size_px: f32,
    @location(2) @interpolate(flat) edge_px: f32,
    @location(3) @interpolate(flat) shape: u32,
    @location(4) @interpolate(flat) flags: u32,
    @location(5) @interpolate(flat) fill: vec4<f32>,
    @location(6) @interpolate(flat) stroke: vec4<f32>,
    @location(7) @interpolate(flat) aa_px: f32,
    @location(8) @interpolate(flat) edges:vec2<u32>,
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
) -> VsOut {
    let collection = instances[vertex_index / 4u];
    let u = uniforms[collection.uniform_index];
    var instance = collection;
    if (collection.flags & 4u) != 0u {
        instance = instances[collection.pad0 + instance_index];
    }

    // `instance_index` is the point index inside this collection; `vertex_index / 4`
    // selected the collection. The two never share a value.
    let local_data = points[collection.point_base + instance_index];
    let centre = u.display_anchor + local_data * u.scale;

    var half_extent = u.half_extent_px;
    if (collection.flags & 4u) != 0u {
        half_extent = instance.size_px * 0.7071067811865476 + instance.edge_px * 0.5 + u.aa_px;
    }
    if collection.shape == 5u {half_extent=u.pad1.z * instance.size_px + instance.edge_px*0.5+u.aa_px;}
    let local = corner(vertex_index % 4u) * half_extent;
    let screen = centre + local;

    var out: VsOut;
    out.position = to_ndc(screen, u.viewport, u.depth);
    // The shape distance is measured from the marker centre, so the fragment
    // receives the offset from the centre rather than from the quad corner.
    out.local = local;
    out.size_px = instance.size_px;
    out.edge_px = instance.edge_px;
    out.shape = collection.shape;
    out.edges=bitcast<vec2<u32>>(u.pad1.xy);
    if (collection.flags & 8u)!=0u {out.edges=vec2<u32>(out.edges.x+out.edges.y,bitcast<u32>(u.pad1.w));}
    out.flags = instance.flags;
    out.fill = vec4<f32>(
        instance.fill_r,
        instance.fill_g,
        instance.fill_b,
        instance.fill_a,
    );
    out.stroke = vec4<f32>(
        instance.stroke_r,
        instance.stroke_g,
        instance.stroke_b,
        instance.stroke_a,
    );
    out.aa_px = u.aa_px;
    return out;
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
    if value >= 1.0 { return 1.0; }
    if (value <= 0.0031308) {
        return 12.92 * value;
    }
    return 1.055 * pow(value, 1.0 / 2.4) - 0.055;
}

// Shared coverage/composition; target transfer is selected by the entry point.
fn shade(in: VsOut, encode_srgb: bool) -> vec4<f32> {
    let aa = in.aa_px;
    var distance = shape_distance(in.shape, in.local, in.size_px);
    var stroke_distance=abs(distance);
    if in.shape==5u {
        distance=1e30;stroke_distance=1e30;var winding=0i;
        for(var j=0u;j<in.edges.y;j++) {
            let e=instances[in.edges.x+j];let a=vec2<f32>(e.fill_r,e.fill_g)*in.size_px;
            let b=vec2<f32>(e.fill_b,e.fill_a)*in.size_px;let d=b-a;let q=in.local-a;let len2=dot(d,d);
            if len2==0. {continue;}
            let dist=length(q-d*clamp(dot(q,d)/len2,0.,1.));distance=min(distance,dist);
            if e.flags!=0u {stroke_distance=min(stroke_distance,dist);}
            let side=d.x*q.y-d.y*q.x;
            if a.y<=in.local.y && b.y>in.local.y && side>0. {winding++;}
            if b.y<=in.local.y && a.y>in.local.y && side<0. {winding--;}
        }
        if winding!=0i {distance=-distance;}
    }

    var fill_alpha = 0.0;
    if ((in.flags & FLAG_FILL) != 0u && (in.shape < 3u || in.shape==5u)) {
        fill_alpha = coverage(distance, aa, in.shape) * in.fill.a;
    }

    var stroke_alpha = 0.0;
    if ((in.flags & FLAG_STROKE) != 0u && in.edge_px > 0.0) {
        var band = stroke_distance - in.edge_px * 0.5;
        if (in.shape == 3u) {
            band = max(abs(in.local.y) - in.edge_px * 0.5, abs(in.local.x) - in.size_px * 0.5);
        } else if (in.shape == 4u) {
            band = max(abs(in.local.x) - in.edge_px * 0.5, abs(in.local.y) - in.size_px * 0.5);
        }
        stroke_alpha = coverage(band, aa, in.shape) * in.stroke.a;
    }

    // Straight-alpha "over": stroke on top of fill, matching Agg's face then
    // stroke blit order.
    let out_alpha = stroke_alpha + fill_alpha * (1.0 - stroke_alpha);
    if (out_alpha <= 0.0) {
        discard;
    }
    let stroke_weight = stroke_alpha / out_alpha;
    let fill_weight = fill_alpha * (1.0 - stroke_alpha) / out_alpha;
    let linear = in.stroke.rgb * stroke_weight + in.fill.rgb * fill_weight;

    if (!encode_srgb) {
        return vec4<f32>(linear * out_alpha, out_alpha);
    }
    let stroke_encoded = vec3<f32>(linear_to_srgb(in.stroke.r), linear_to_srgb(in.stroke.g), linear_to_srgb(in.stroke.b));
    let fill_encoded = vec3<f32>(linear_to_srgb(in.fill.r), linear_to_srgb(in.fill.g), linear_to_srgb(in.fill.b));
    let encoded = stroke_encoded * stroke_weight + fill_encoded * fill_weight;
    return vec4<f32>(encoded * out_alpha, out_alpha);
}

// Legacy UNORM depth target stores encoded sRGB premultiplied bytes.
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return shade(in, true);
}

// Figure sRGB attachments apply the transfer after linear-light blending.
@fragment
fn fs_linear(in: VsOut) -> @location(0) vec4<f32> {
    return shade(in, false);
}
