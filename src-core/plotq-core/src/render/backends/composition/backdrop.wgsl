@group(0) @binding(0) var background: texture_multisampled_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let corners = array(vec2(-1., -1.), vec2(3., -1.), vec2(-1., 3.));
    return vec4(corners[i], 0., 1.);
}

@fragment
fn fs(@builtin(position) position: vec4<f32>, @builtin(sample_index) sample_id: u32)
    -> @location(0) vec4<f32> {
    return textureLoad(background, vec2<i32>(position.xy), i32(sample_id));
}
