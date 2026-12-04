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
@group(0) @binding(3) var<storage, read_write> local_prefix: array<vec2<u32>>;
@group(0) @binding(4) var<storage, read_write> block_prefix: array<vec2<u32>>;
@group(0) @binding(5) var<storage, read_write> args: array<u32, 14>;

const BLOCK: u32 = 128u;
var<workgroup> scan: array<vec2<u32>, BLOCK>;

fn visible(i: u32) -> bool {
    let edge = edges[i];
    return (edge.flags & 1u) != 0u && any(edge.a != edge.b);
}

fn connected(left: u32, right: u32) -> bool {
    return visible(left) && visible(right) &&
        (edges[left].flags & 4u) != 0u && (edges[right].flags & 2u) != 0u;
}

fn counts(i: u32, n: u32) -> vec2<u32> {
    if i >= n || !visible(i) { return vec2<u32>(0u); }
    let first = i == 0u || !connected(i - 1u, i);
    let last = i + 1u == n || !connected(i, i + 1u);
    return vec2<u32>(1u + u32(last), u32(first));
}

fn inclusive_scan(lane: u32, value: vec2<u32>) -> vec2<u32> {
    scan[lane] = value;
    workgroupBarrier();
    for (var stride = 1u; stride < BLOCK; stride *= 2u) {
        var previous = vec2<u32>(0u);
        if lane >= stride { previous = scan[lane - stride]; }
        workgroupBarrier();
        scan[lane] += previous;
        workgroupBarrier();
    }
    return scan[lane];
}

@compute @workgroup_size(BLOCK)
fn scan_edges(@builtin(global_invocation_id) id: vec3<u32>,
              @builtin(workgroup_id) block: vec3<u32>,
              @builtin(local_invocation_index) lane: u32) {
    let n = arrayLength(&edges);
    let prefix = inclusive_scan(lane, counts(id.x, n));
    if id.x < n { local_prefix[id.x] = prefix; }
    if lane == BLOCK - 1u { block_prefix[block.x] = prefix; }
}

// Scan only block totals, not individual edges. For 100k edges this stage
// processes 782 records, with seven workgroup-sized chunks.
@compute @workgroup_size(BLOCK)
fn scan_blocks(@builtin(local_invocation_index) lane: u32) {
    let n = arrayLength(&block_prefix);
    var base = vec2<u32>(0u);
    for (var chunk = 0u; chunk < n; chunk += BLOCK) {
        let i = chunk + lane;
        var value = vec2<u32>(0u);
        if i < n { value = block_prefix[i]; }
        let prefix = inclusive_scan(lane, value);
        let total = scan[BLOCK - 1u];
        if i < n { block_prefix[i] = base + prefix - value; }
        base += total;
        workgroupBarrier();
    }
    if lane == 0u {
        args[0] = 6u * base.x;
        args[1] = 1u;
        args[2] = 0u;
        args[3] = 0u;
        args[4] = args[12] * base.x;
        args[5] = 1u;
        args[6] = 0u;
        args[7] = 0u;
        args[8] = args[13] * base.x;
        args[9] = 1u;
        args[10] = 0u;
        args[11] = 0u;
        // Compaction capacity can exceed this frame's point count. Terminate
        // the final run before stale tail nodes from an earlier projection.
        if base.x < arrayLength(&runs) { runs[base.x] = 0u; }
        // Stroke can inspect one neighbor beyond the last submitted node.
        if base.x < arrayLength(&runs) { runs[base.x] = 0u; }
    }
}

@compute @workgroup_size(BLOCK)
fn scatter(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) block: vec3<u32>,
           @builtin(local_invocation_index) lane: u32) {
    let i = id.x;
    if i >= arrayLength(&edges) { return; }
    let local = local_prefix[i];
    var before = vec2<u32>(0u);
    if lane != 0u { before = local_prefix[i - 1u]; }
    let emit = local.x - before.x;
    if emit == 0u { return; }
    let base = block_prefix[block.x];
    let at = base.x + before.x;
    let run = base.y + local.y;
    points[at] = edges[i].a;
    runs[at] = run;
    if emit == 2u {
        points[at + 1u] = edges[i].b;
        runs[at + 1u] = run;
    }
}
