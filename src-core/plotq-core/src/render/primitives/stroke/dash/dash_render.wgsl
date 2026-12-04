// GX dash render pass: screen-space triangle vertices to NDC.
//
// Kept separate from the compute module so the vertex stage reads a read-only
// storage buffer; WebGPU requires the optional VERTEX_WRITABLE_STORAGE feature
// for read-write storage in vertex shaders.

struct DashUniforms {
    anchor_offset: vec2<f32>,
    scale: vec2<f32>,
    viewport: vec2<f32>,
    half_width: f32,
    miter_limit: f32,
    color: vec4<f32>,
    point_count: u32,
    run_count: u32,
    cap_mode: u32,
    join_mode: u32,
    interval_count: u32,
    arc_segments: u32,
    vertex_capacity: u32,
    _pad0: u32,
    period_px: f32,
    offset_phase_px: f32,
    _pad1: vec2<f32>,
};

@group(0) @binding(0) var<uniform> u: DashUniforms;
@group(0) @binding(1) var<storage, read> vertices: array<vec2<f32>>;

@vertex
fn vs_dash(@builtin(vertex_index) vertex_index: u32) -> @builtin(position) vec4<f32> {
    let screen = vertices[vertex_index] + u.anchor_offset * u.scale;
    return vec4<f32>(
        2.0 * screen.x / u.viewport.x - 1.0,
        2.0 * screen.y / u.viewport.y - 1.0,
        0.0,
        1.0,
    );
}

@fragment
fn fs_dash() -> @location(0) vec4<f32> {
    return u.color;
}

@fragment fn fs_dash_encoded() -> @location(0) vec4<f32> { return vec4<f32>(gx_encode_rgb(u.color.rgb), u.color.a); }
