// Fullscreen bridge from the depth route's encoded `Rgba8Unorm` resolve to a
// swapchain texture. `fs_srgb` converts the stored encoded bytes back to linear
// so an sRGB target's hardware encode reproduces the same bytes. `fs_linear`
// writes the encoded bytes directly for a non-sRGB target.

@group(0) @binding(0) var source: texture_2d<f32>;

struct VsOut {
    @builtin(position) position: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VsOut {
    var corners = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: VsOut;
    out.position = vec4<f32>(corners[index], 0.0, 1.0);
    return out;
}

fn srgb_to_linear(value: f32) -> f32 {
    if (value <= 0.04045) {
        return value / 12.92;
    }
    return pow((value + 0.055) / 1.055, 2.4);
}

@fragment
fn fs_srgb(in: VsOut) -> @location(0) vec4<f32> {
    let coord = vec2<i32>(i32(in.position.x), i32(in.position.y));
    let encoded = textureLoad(source, coord, 0);
    return vec4<f32>(
        srgb_to_linear(encoded.r),
        srgb_to_linear(encoded.g),
        srgb_to_linear(encoded.b),
        1.0,
    );
}

@fragment
fn fs_linear(in: VsOut) -> @location(0) vec4<f32> {
    let coord = vec2<i32>(i32(in.position.x), i32(in.position.y));
    return vec4<f32>(textureLoad(source, coord, 0).rgb, 1.0);
}
