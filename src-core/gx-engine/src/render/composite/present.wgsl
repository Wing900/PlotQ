// GX C04 window presentation adapter (experimental).
//
// The scene texture is `Rgba8Unorm` and stores sRGB-encoded bytes. The window
// surface is an sRGB format, so the hardware encodes the fragment output on
// write. Sampling the encoded byte and writing it directly would encode it a
// second time. This shader performs the missing decode first:
//
//   scene byte E --textureLoad--> E --srgb_decode--> L --fragment output-->
//   hardware sRGB encode --> E
//
// Alpha is not sRGB encoded by the hardware, so it passes through unchanged.
// Opaque backgrounds are required by the executor's present contract; a
// transparent frame is exported instead of presented.

@group(0) @binding(0) var scene: texture_2d<f32>;

fn srgb_decode(value: f32) -> f32 {
    let c = clamp(value, 0.0, 1.0);
    if c <= 0.04045 {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

@vertex
fn vs_present(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_present(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(position.xy);
    let encoded = textureLoad(scene, pixel, 0);
    return vec4<f32>(
        srgb_decode(encoded.r),
        srgb_decode(encoded.g),
        srgb_decode(encoded.b),
        encoded.a,
    );
}
