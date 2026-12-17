// Apple M3, standard Metal 4x sample positions in units of 1/256 pixel.
// Preserve clipped and large triangles. Bias the edge equations outwards
// to keep samples close to a rounding boundary.
@group(0) @binding(3) var<storage, read_write> records: array<u32>;
@group(0) @binding(4) var<storage, read_write> indirect: array<atomic<u32>>;

fn snap(p: vec4<f32>) -> vec2<i32> {
    let half_size = 128.0 * u.viewport;
    let offset = clamp(p.xy * vec2(128.0, -128.0) * u.viewport, -half_size, half_size);
    return vec2<i32>(floor((offset + half_size) + 0.5));
}

fn edge(a: vec2<i32>, b: vec2<i32>, base: vec2<i32>) -> vec4<bool> {
    let d = b - a;
    let delta = base - a;
    let bias = abs(d.x) + abs(d.y);
    let center = d.x * delta.y - d.y * delta.x + bias;
    return vec4(center) + d.x * vec4(32, 96, 160, 224)
        - d.y * vec4(96, 224, 32, 160) >= vec4(0);
}

// Intersect the expanded half-plane with two samples on the same row.
fn row_edge(a: vec2<i32>, b: vec2<i32>, x: vec2<i32>, y: i32) -> vec2<bool> {
    let d = b - a;
    return vec2(d.x * (y - a.y) + abs(d.x) + abs(d.y)) >= d.y * (x - vec2(a.x));
}

fn candidate(a: vec2<i32>, b0: vec2<i32>, c0: vec2<i32>) -> bool {
    let lower = min(a, min(b0, c0)) - 1;
    let upper = max(a, max(b0, c0)) + 1;
    if any(lower < vec2(0)) || any(upper >= vec2<i32>(u.viewport) * 256)
        || any(upper - lower > vec2(2048)) {
        return true;
    }
    // Sample projections lie at 32 + 64*k on either axis.
    let first = (lower + 31) >> vec2(6u);
    let last = (upper - 32) >> vec2(6u);
    if any(first > last) { return false; }
    let lo = first >> vec2(2u);
    let hi = last >> vec2(2u);
    let u0 = b0 - a;
    let v0 = c0 - a;
    let reverse = u0.x * v0.y < u0.y * v0.x;
    let b = select(b0, c0, reverse);
    let c = select(c0, b0, reverse);
    // One row and less than two pixels across gives at most two samples.
    if first.y == last.y && upper.x - lower.x < 512 {
        let y = 32 + 64 * first.y;
        let phase = array<i32, 4>(96, 224, 32, 160)[first.y & 3];
        let start = lower.x + ((phase - lower.x) & 255);
        let x = vec2(start, start + 256);
        return any((x <= vec2(upper.x)) & row_edge(a, b, x, y)
            & row_edge(b, c, x, y) & row_edge(c, a, x, y));
    }
    for (var y = lo.y; y <= hi.y; y++) {
        for (var x = lo.x; x <= hi.x; x++) {
            let base = vec2(x, y) * 256;
            if any(edge(a, b, base) & edge(b, c, base) & edge(c, a, base)) {
                return true;
            }
        }
    }
    return false;
}

// Each stream owns N records. A node writes either one tagged triangle
// from the front or one pair from the back. The writes cannot collide.
const JOIN_STREAM = 0u;
const SEGMENT_STREAM = 1u;

fn record(node: u32, stream: u32, left: bool, right: bool) {
    if !(left || right) { return; }
    let base = stream * u.point_count;
    if left && right {
        let pair = atomicAdd(&indirect[stream * 8u + 4u], 6u) / 6u;
        records[base + u.point_count - 1u - pair] = node;
    } else {
        let single = atomicAdd(&indirect[stream * 8u], 3u) / 3u;
        records[base + single] = 2u * node + u32(right);
    }
}

fn direct_block(i: u32) -> bool {
    // The last four words hold the CPU's direct-draw mask (8192 segments/bit).
    let block = i >> 13u;
    let mask = atomicLoad(&indirect[16u + (block >> 5u)]);
    return (mask & (1u << (block & 31u))) != 0u;
}

fn body_corners(i: u32) -> array<vec2<i32>,4> {
    let start = segment_corners(i);
    let end = segment_corners(i + 1u);
    let a = snap(to_ndc(start[4]));
    let b = snap(to_ndc(start[5]));
    let c = snap(to_ndc(end[0]));
    let d = snap(to_ndc(end[1]));
    return array(a,b,c,d);
}

@compute @workgroup_size(256)
fn select_joins(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if i + 1u >= u.point_count { return; }
    if !direct_block(i) {
        let p = body_corners(i);
        record(i, SEGMENT_STREAM, candidate(p[0], p[1], p[2]), candidate(p[2], p[1], p[3]));
    }
    select_join(i);
}

fn select_join(segment: u32) {
    if segment == 0u {
        // Two DrawIndirect commands per stream. Pairs start at vertex 3*N.
        for (var i = 0u; i < 16u; i += 8u) {
            atomicStore(&indirect[i + 1u], 1u);
            atomicStore(&indirect[i + 5u], 1u);
            atomicStore(&indirect[i + 6u], 3u * u.point_count);
        }
    }
    let node = segment + 1u;
    if node + 1u >= u.point_count { return; }
    let corners = join_corners(node);
    let a = snap(to_ndc(corners[1]));
    let m = snap(to_ndc(corners[2]));
    let p = snap(to_ndc(corners[3]));
    let c = snap(to_ndc(corners[4]));
    record(node, JOIN_STREAM, candidate(m, a, p), candidate(m, p, c));
}

// The render pass reads the same buffer through a read-only binding.
@group(1) @binding(0) var<storage, read> hits: array<u32>;

fn triangle_id(vertex: u32, stream: u32) -> u32 {
    let t = vertex / 3u;
    let n = u.point_count;
    if t < n { return hits[stream * n + t]; }
    let pair = t - n;
    return hits[(stream + 1u) * n - 1u - pair / 2u] * 2u + pair % 2u;
}

// Match the strip winding and diagonal in indexed.rs.
@vertex
fn filtered_segment(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    let t = triangle_id(v, SEGMENT_STREAM);
    let corner = array<u32, 6>(4u, 5u, 6u, 6u, 5u, 7u)[(t % 2u) * 3u + v % 3u];
    let index = (t / 2u) * 6u + corner;
    return to_ndc(segment_corners(index / 6u)[index % 6u]);
}

@vertex
fn filtered_join(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    let t = triangle_id(v, JOIN_STREAM);
    let corner = array<u32, 6>(2u, 1u, 3u, 2u, 3u, 4u)[(t % 2u) * 3u + v % 3u];
    return to_ndc(join_corners(t / 2u)[corner]);
}
