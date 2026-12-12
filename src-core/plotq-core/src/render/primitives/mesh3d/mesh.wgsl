struct Frame { xyw: mat4x4<f32>, depth: vec4<f32>, density: f32 };
@group(0) @binding(0) var<uniform> frame: Frame;
struct Out { @builtin(position) position: vec4<f32>, @location(0) rgb: vec3<f32> };
@vertex fn vs(@location(0) xyz: vec3<f32>, @location(1) rgb: vec3<f32>) -> Out {
    let p = vec4<f32>(xyz, 1.0);
    let q = frame.xyw * p;
    return Out(vec4<f32>(8.0 * q.xy, dot(frame.depth, p), q.w), rgb);
}
@fragment fn fs(in: Out) -> @location(0) vec4<f32> { return vec4<f32>(in.rgb, 1.0); }

@fragment fn fs_encoded(in: Out) -> @location(0) vec4<f32> { return vec4<f32>(gx_encode_rgb(in.rgb), 1.0); }

// Accumulate optical depth in encoded sRGB, matching the Figure color target.
@fragment fn accumulate(in: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(gx_encode_rgb(in.rgb), 1.0) * frame.density;
}
