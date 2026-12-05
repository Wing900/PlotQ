// Depth-deduplicated transparent fragment stage.
//
// The vertex stages reuse the product `line.wgsl` expansion: the pass sets the
// per-artist depth through the viewport depth range, so vertices keep `z = 0`
// and `w = 1`. This module only replaces the fragment output so the color
// target can store sRGB-encoded premultiplied bytes and the fixed premultiplied
// Source-over blend state reproduces the encoded-byte arithmetic. The MSAA
// resolve averages each channel of the four samples with no alpha division, so
// the stored value stays premultiplied.
//
// The uniform block must match `Uniforms` in `line.wgsl` exactly.

struct Uniforms {
    anchor_offset: vec2<f32>,
    scale: vec2<f32>,
    viewport: vec2<f32>,
    half_width: f32,
    miter_limit: f32,
    color: vec4<f32>,
    point_count: u32,
    join_mode: u32,
    cap_mode: u32,
    arc_segments: u32,
    point_base: u32,
    padding0: u32,
    padding1: u32,
    padding2: u32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

fn linear_to_srgb(value: f32) -> f32 {
    if value >= 1.0 { return 1.0; }
    if (value <= 0.0031308) {
        return 12.92 * value;
    }
    return 1.055 * pow(value, 1.0 / 2.4) - 0.055;
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    let encoded = vec3<f32>(
        linear_to_srgb(u.color.r),
        linear_to_srgb(u.color.g),
        linear_to_srgb(u.color.b),
    );
    let alpha = u.color.a;
    return vec4<f32>(encoded * alpha, alpha);
}

// sRGB Figure attachments blend in linear light and encode on store.
@fragment
fn fs_linear() -> @location(0) vec4<f32> {
    return vec4<f32>(u.color.rgb * u.color.a, u.color.a);
}
