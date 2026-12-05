// Depth-route dash fragment stage.
//
// The vertex stage is `dash_render.wgsl::vs_dash` copied verbatim: the pass
// supplies the per-artist depth through the viewport depth range, so vertices
// keep `z = 0` and `w = 1` and the screen-space expansion is unchanged.
//
// Only the fragment output differs. The tinted target stores sRGB-encoded
// premultiplied bytes and the fixed premultiplied Source-over blend reproduces
// the encoded-byte arithmetic, matching `depth_fs.wgsl` for solid strokes.
//
// The uniform block must match `DashUniforms` in `dash_render.wgsl` and
// `dash.wgsl` exactly.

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

fn linear_to_srgb(value: f32) -> f32 {
    if value >= 1.0 { return 1.0; }
    if (value <= 0.0031308) {
        return 12.92 * value;
    }
    return 1.055 * pow(value, 1.0 / 2.4) - 0.055;
}

@fragment
fn fs_dash() -> @location(0) vec4<f32> {
    let encoded = vec3<f32>(
        linear_to_srgb(u.color.r),
        linear_to_srgb(u.color.g),
        linear_to_srgb(u.color.b),
    );
    let alpha = u.color.a;
    return vec4<f32>(encoded * alpha, alpha);
}

// Figure sRGB attachment: blend linear premultiplied values.
@fragment
fn fs_dash_linear() -> @location(0) vec4<f32> {
    return vec4<f32>(u.color.rgb * u.color.a, u.color.a);
}
