// Test-only reconstruction of the 4k direct-draw path.
struct Edge {
    a: vec2<f32>,
    b: vec2<f32>,
    flags: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
};
@group(0) @binding(0) var<storage, read> edges: array<Edge>;
@group(0) @binding(1) var<storage, read_write> points: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read_write> runs: array<u32>;
var<workgroup> scan: array<vec2<u32>, 64>;

fn visible(i: u32) -> bool {
    let edge = edges[i];
    return (edge.flags & 1u) != 0u && any(edge.a != edge.b);
}

fn connected(left: u32, right: u32) -> bool {
    return visible(left) && visible(right) &&
        (edges[left].flags & 4u) != 0u && (edges[right].flags & 2u) != 0u;
}

@compute @workgroup_size(64)
fn compact_direct(@builtin(local_invocation_index) lane: u32) {
    let n = arrayLength(&edges);
    var base = vec2<u32>(0u);
    for (var chunk = 0u; chunk < n; chunk += 64u) {
        let i = chunk + lane;
        var counts = vec2<u32>(0u);
        if i < n && visible(i) {
            let first = i == 0u || !connected(i - 1u, i);
            let last = i + 1u == n || !connected(i, i + 1u);
            counts = vec2<u32>(1u + u32(last), u32(first));
        }
        scan[lane] = counts;
        workgroupBarrier();
        for (var stride = 1u; stride < 64u; stride *= 2u) {
            var previous = vec2<u32>(0u);
            if lane >= stride { previous = scan[lane - stride]; }
            workgroupBarrier();
            scan[lane] += previous;
            workgroupBarrier();
        }
        let inclusive = base + scan[lane];
        if counts.x != 0u {
            let at = inclusive.x - counts.x;
            points[at] = edges[i].a;
            runs[at] = inclusive.y;
            if counts.x == 2u {
                points[at + 1u] = edges[i].b;
                runs[at + 1u] = inclusive.y;
            }
        }
        base += scan[63];
        workgroupBarrier();
    }
    for (var i = base.x + lane; i < 2u * n; i += 64u) {
        points[i] = vec2<f32>(0.0);
        runs[i] = 0u;
    }
}
