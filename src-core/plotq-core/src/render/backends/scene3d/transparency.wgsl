// Each sample stores sum(density * encoded RGB) and sum(density).
// Converting back per sample keeps partially covered silhouettes antialiased.
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return vec4(p[i], 0.0, 1.0);
}

fn resolve(a: vec4<f32>) -> vec4<f32> {
    if a.a <= 0.0 { return vec4(0.0); }
    return vec4(a.rgb / a.a, 1.0 - exp(-a.a));
}

@group(0) @binding(0) var single: texture_2d<f32>;
@group(0) @binding(1) var multi: texture_multisampled_2d<f32>;

@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return resolve(textureLoad(single, vec2<i32>(p.xy), 0));
}

@fragment fn fs_msaa(@builtin(position) p: vec4<f32>, @builtin(sample_index) s: u32)
    -> @location(0) vec4<f32> {
    return resolve(textureLoad(multi, vec2<i32>(p.xy), i32(s)));
}
