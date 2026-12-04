// Per-instance physical rectangle converted to NDC by typed CPU preparation.
struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
};
@vertex
fn vs_main(@builtin(vertex_index) vertex: u32,
           @location(0) bounds: vec4<f32>,
           @location(1) color: vec4<f32>) -> VertexOut {
    let corners = array<vec2<f32>,6>(
        vec2<f32>(0.,0.),vec2<f32>(1.,0.),vec2<f32>(0.,1.),
        vec2<f32>(0.,1.),vec2<f32>(1.,0.),vec2<f32>(1.,1.));
    var out: VertexOut;
    out.position=vec4<f32>(mix(bounds.xy,bounds.zw,corners[vertex]),0.,1.);
    out.color=color;
    return out;
}
@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // sRGB decode occurred exactly once before packing; fixed blending is
    // premultiplied source-over, and the sRGB attachment encodes the result.
    return vec4<f32>(in.color.rgb*in.color.a,in.color.a);
}

@fragment
fn fs_encoded(in: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(gx_encode_rgb(in.color.rgb)*in.color.a,in.color.a);
}
