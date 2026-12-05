struct Camera {
    local_to_clip: mat4x4<f32>,
    min_w: f32,
    edge_count: u32,
    padding: vec2<u32>,
};

struct ProjectedEdge {
    a: vec2<f32>,
    b: vec2<f32>,
    flags: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
};

@group(0) @binding(0) var<uniform> camera: Camera;
// w=0 encodes a source break; xyz are fixed-anchor local coordinates.
@group(0) @binding(1) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> edges: array<ProjectedEdge>;

// Bit classifications avoid relying on ordered floating-point comparisons
// against NaN/Inf after GPU arithmetic.
fn finite4(v: vec4<f32>) -> bool {
    return all((bitcast<vec4<u32>>(v) & vec4<u32>(0x7f800000u)) != vec4<u32>(0x7f800000u));
}

@compute @workgroup_size(64)
fn project(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let i = invocation.x;
    if i >= camera.edge_count { return; }
    var edge: ProjectedEdge;
    let src_a = points[i];
    let src_b = points[i + 1u];
    if src_a.w != 0.0 && src_b.w != 0.0 {
        var a = camera.local_to_clip * src_a;
        var b = camera.local_to_clip * src_b;
        if finite4(a) && finite4(b) {
            let a_inside = a.w >= camera.min_w;
            let b_inside = b.w >= camera.min_w;
            if a_inside != b_inside {
                // Rescale w before the ratio to keep the crossing math finite.
                let scale = max(abs(a.w), abs(b.w));
                let t = clamp((camera.min_w / scale - a.w / scale) / (b.w / scale - a.w / scale), 0.0, 1.0);
                let hit = vec4<f32>(mix(a.xyz, b.xyz, t), camera.min_w);
                if a_inside { b = hit; } else { a = hit; }
            }
            if a_inside || b_inside {
                let xy = vec4<f32>(a.xy / a.w, b.xy / b.w);
                if finite4(xy) {
                    edge.a = xy.xy;
                    edge.b = xy.zw;
                    edge.flags = 1u | select(0u, 2u, a_inside) | select(0u, 4u, b_inside);
                }
            }
        }
    }
    edges[i] = edge;
}
