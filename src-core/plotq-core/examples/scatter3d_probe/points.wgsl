struct Point { xyz: vec4<f32>, color: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: mat4x4<f32>;
@group(0) @binding(1) var<storage, read> points: array<Point>;
@group(0) @binding(2) var<storage, read> order: array<u32>;
struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
};
@vertex fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
    let p = points[order[i]];
    let q = camera * p.xyz;
    let local = vec2<f32>(f32(v & 1u), f32(v >> 1u)) * 4.0 - 2.0;
    return Out(vec4<f32>(8.0 * q.xy / q.w + local / 256.0, 0.0, 1.0), local, p.color);
}
@fragment fn fs(in: Out) -> @location(0) vec4<f32> {
    if circle_distance(in.local, 4.0) > 0.0 { discard; }
    return in.color;
}
