// Fullscreen bridge from the depth route's encoded `Rgba8Unorm` resolve to a
// swapchain texture.
//
// The resolve stores sRGB-encoded **straight** RGBA: the fragment stages write
// the encoded colour, the pass blends it with straight Source-over, and the
// MSAA resolve divides the averaged samples by the averaged alpha. Alpha is a
// coverage value, never an sRGB channel, so it passes through unchanged.
//
// Two families of entry point exist:
//
// | surface format | alpha | entry point |
// |---|---|---|
// | sRGB | forced opaque | `fs_srgb` |
// | sRGB | carried | `fs_srgb_alpha` |
// | non-sRGB | forced opaque | `fs_linear` |
// | non-sRGB | carried | `fs_linear_alpha` |
//
// `fs_srgb*` converts the stored encoded byte back to linear so the sRGB
// target's hardware encode reproduces that same byte. Writing the encoded byte
// straight into an sRGB target would encode it twice. `fs_linear*` writes the
// encoded byte directly, because a non-sRGB target applies no encode.
//
// The opaque variants force alpha to 1.0, which is what a window whose
// `CompositeAlphaMode` is `Opaque` requires. The alpha variants forward the
// stored alpha so a `PreMultiplied` window composites the frame itself.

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
fn fs_srgb_alpha(in: VsOut) -> @location(0) vec4<f32> {
    let coord = vec2<i32>(i32(in.position.x), i32(in.position.y));
    let encoded = textureLoad(source, coord, 0);
    return vec4<f32>(
        srgb_to_linear(encoded.r),
        srgb_to_linear(encoded.g),
        srgb_to_linear(encoded.b),
        encoded.a,
    );
}

@fragment
fn fs_linear(in: VsOut) -> @location(0) vec4<f32> {
    let coord = vec2<i32>(i32(in.position.x), i32(in.position.y));
    return vec4<f32>(textureLoad(source, coord, 0).rgb, 1.0);
}

@fragment
fn fs_linear_alpha(in: VsOut) -> @location(0) vec4<f32> {
    let coord = vec2<i32>(i32(in.position.x), i32(in.position.y));
    return textureLoad(source, coord, 0);
}
