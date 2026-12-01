// GX shared fill ABI: 16B vertex, 48B artist descriptor, 16B viewport.
struct Artist {
    anchor_px: vec2<f32>,
    scale: vec2<f32>,
    color: vec4<f32>,
    depth: f32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
};
struct View { size: vec2<f32>, pad: vec2<f32> };
@group(0) @binding(0) var<storage,read> artists: array<Artist>;
@group(0) @binding(1) var<uniform> view: View;
struct Output {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
};
@vertex fn vs_main(@location(0) local: vec2<f32>, @location(1) slot: u32) -> Output {
    let artist = artists[slot];
    let pixel = artist.anchor_px + local * artist.scale;
    var out: Output;
    out.position = vec4<f32>(pixel * 2.0 / view.size - vec2<f32>(1.0), artist.depth, 1.0);
    out.color = artist.color;
    return out;
}
// Legacy encoded target retains authored sRGB premultiplication.
@fragment fn fs_main(in: Output) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color.rgb * in.color.a, in.color.a);
}

fn srgb_to_linear(value: vec3<f32>) -> vec3<f32> {
    let low = value / vec3<f32>(12.92);
    let high = pow((value + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4));
    return select(high, low, value <= vec3<f32>(0.04045));
}

// Figure sRGB attachment performs transfer on store; blend linear light.
@fragment fn fs_linear(in: Output) -> @location(0) vec4<f32> {
    return vec4<f32>(srgb_to_linear(in.color.rgb) * in.color.a, in.color.a);
}
