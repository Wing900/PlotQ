// Instanced short-line shader for the single-owner instancing experiment.
//
// Geometry source: `src-core/plotq-core/src/render/line/line.wgsl::vs_segment`
// (12 vertices per 2-point line, one triangle strip). Direction is derived in
// screen space, exactly like the product, so a non-uniform `scale` produces the
// same cross-sections.
//
// Fragment source: `src-core/plotq-core/src/render/line/depth_fs.wgsl`. The
// target stores sRGB-encoded premultiplied bytes and the fixed premultiplied
// Source-over blend reproduces the encoded-byte arithmetic.
//
// Differences from the product shader, and only these:
//   1. per-artist state lives in a storage instance descriptor instead of a
//      dynamic-offset uniform;
//   2. depth comes from `painter_rank` in the vertex output instead of the
//      per-slot viewport depth range;
//   3. the join strip is never emitted, so a 2-point Butt solid line costs one
//      strip of 12 vertices and one draw.

struct Instance {
    anchor_offset: vec2<f32>,
    scale: vec2<f32>,
    viewport: vec2<f32>,
    half_width: f32,
    point_base: u32,
    color: vec4<f32>,
    painter_rank: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
};

@group(0) @binding(0) var<storage, read> instances: array<Instance>;
@group(0) @binding(1) var<storage, read> points: array<vec2<f32>>;

const RANK_CAP: f32 = 65536.0;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
};

fn screen_point(local: vec2<f32>, anchor_offset: vec2<f32>, scale: vec2<f32>) -> vec2<f32> {
    return (local + anchor_offset) * scale;
}

fn to_ndc(screen: vec2<f32>, viewport: vec2<f32>, depth: f32) -> vec4<f32> {
    return vec4<f32>(
        2.0 * screen.x / viewport.x - 1.0,
        2.0 * screen.y / viewport.y - 1.0,
        depth,
        1.0,
    );
}

fn perp(v: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(-v.y, v.x);
}

fn safe_normalize(v: vec2<f32>) -> vec2<f32> {
    let len = length(v);
    if (len <= 1e-6) {
        return vec2<f32>(0.0, 0.0);
    }
    return v / len;
}

// Segment pass: V0=end_left, V1=end_right, V2=end_right,
// V3=start_left, V4=start_left, V5=start_right, then the same six corners for
// the second node. Only the cross-node quad between node 0's start section and
// node 1's end section is live; the rest are degenerate, matching the product
// strip layout.
@vertex
fn vs_segment(
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
) -> VsOut {
    let inst = instances[instance_index];
    let node = vertex_index / 6u;
    let corner = vertex_index % 6u;

    let p0 = points[inst.point_base];
    let p1 = points[inst.point_base + 1u];
    let s0 = screen_point(p0, inst.anchor_offset, inst.scale);
    let s1 = screen_point(p1, inst.anchor_offset, inst.scale);

    // Butt cap only: a 2-point run has no interior join and no cap extension.
    let has_prev = node == 1u;
    let has_next = node == 0u;

    let p = select(s0, s1, has_prev);

    var end_left = p;
    var end_right = p;
    var start_left = p;
    var start_right = p;

    if (has_prev) {
        let dir = safe_normalize(p - s0);
        let n = perp(dir);
        end_left = p + n * inst.half_width;
        end_right = p - n * inst.half_width;
    }
    if (has_next) {
        let dir = safe_normalize(s1 - p);
        let n = perp(dir);
        start_left = p + n * inst.half_width;
        start_right = p - n * inst.half_width;
    }

    var corners = array<vec2<f32>, 6>(
        end_left,
        end_right,
        end_right,
        start_left,
        start_left,
        start_right,
    );
    let depth = 1.0 - (f32(inst.painter_rank) + 1.0) / RANK_CAP;
    var out: VsOut;
    out.position = to_ndc(corners[corner], inst.viewport, depth);
    out.color = inst.color;
    return out;
}

fn linear_to_srgb(value: f32) -> f32 {
    if (value <= 0.0031308) {
        return 12.92 * value;
    }
    return 1.055 * pow(value, 1.0 / 2.4) - 0.055;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let encoded = vec3<f32>(
        linear_to_srgb(in.color.r),
        linear_to_srgb(in.color.g),
        linear_to_srgb(in.color.b),
    );
    let alpha = in.color.a;
    return vec4<f32>(encoded * alpha, alpha);
}
