// GX GPU curve flattening: count -> scan -> emit -> args.
//
// Algorithmic reference: Agg 2.4 `curve4_div` in
// extern/agg24-svn/src/agg_curves.cpp (recursive_bezier, lines 390-599) as
// vendored by Matplotlib 3.11.2 under extern/agg24-svn/src/copying. Agg is
// permissively licensed (see NOTICE.md next to this file). This shader keeps
// Agg's flatness criterion and its collinear / fold-back classification
// exactly, and replaces the recursion with an explicit depth-bounded stack so
// the traversal is legal WGSL.
//
// Deliberate divergences from Agg, all recorded in reports/:
//   1. Agg's angle-tolerance and cusp-limit blocks are dead code for
//      Matplotlib, which never calls approximation_scale or angle_tolerance.
//      They are omitted.
//   2. Agg emits the middle control-point midpoint `x23` when a sub-curve is
//      accepted. This shader emits the exact on-curve midpoint B(0.5) instead,
//      which is strictly closer to the true curve at the same flatness bound.
//   3. A leaf identical to the previous accepted point is dropped so that a
//      duplicated vertex can never collapse two adjacent stroke quads.
//
// The count and emit entry points run the same function with the same inputs
// and the same operation order, so the base offsets from the scan cannot
// desync from the emitted points. No atomics are used for output placement.
//
// The flatness test runs in screen space, matching Agg, where `conv_transform`
// runs before `conv_curve`. Only differences of screen positions are used, so
// the expansion is invariant under the view translation (pan) and depends only
// on the local control points and the signed axis scale.

const STACK_MAX: u32 = 22u;
const SCAN_THREADS: u32 = 256u;

const STATUS_DEPTH: u32 = 1u;
const STATUS_LEAVES: u32 = 2u;
const STATUS_CAPACITY: u32 = 4u;

const CMD_LINE: u32 = 2u;
const CMD_FIRST: u32 = 1u;
const CMD_CLOSED: u32 = 4u;
// High bit of a generated run id: the run is a closed subpath. The stroke
// shader uses it to suppress end caps at the seam. Zero stays the invalid
// cleared-tail value, so the bit never makes a cleared tail look adjacent.
const RUN_CLOSED: u32 = 0x80000000u;

struct Cmd {
    p0: vec2<f32>,
    p1: vec2<f32>,
    p2: vec2<f32>,
    p3: vec2<f32>,
    run_id: u32,
    flags: u32,
};

// 48 bytes. The CPU layout is in `curve::resources::CurveParams`.
struct CurveParams {
    scale: vec2<f32>,
    tolerance_px: f32,
    max_depth: u32,
    command_count: u32,
    max_leaves: u32,
    point_capacity: u32,
    join_stride: u32,
    // Round-cap vertices for the whole path. The args pass publishes them only
    // when the expansion is clean, so a failed expansion cannot leave caps.
    cap_vertices: u32,
    // Scalar tail keeps the uniform block at 48 bytes; `vec3<u32>` would force
    // 16-byte alignment and grow the block to 64.
    pad0: u32,
    pad1: u32,
    pad2: u32,
};

struct Frame {
    p0: vec2<f32>,
    p1: vec2<f32>,
    p2: vec2<f32>,
    p3: vec2<f32>,
    level: u32,
};

struct Sink {
    count: u32,
    base: u32,
    write: bool,
    last: vec2<f32>,
    flags: u32,
    run_id: u32,
};

@group(0) @binding(0) var<uniform> params: CurveParams;
@group(0) @binding(1) var<storage, read> commands: array<Cmd>;
@group(0) @binding(2) var<storage, read_write> counts: array<u32>;
@group(0) @binding(3) var<storage, read_write> offsets: array<u32>;
@group(0) @binding(4) var<storage, read_write> points: array<vec2<f32>>;
@group(0) @binding(5) var<storage, read_write> run_ids: array<u32>;
@group(0) @binding(6) var<storage, read_write> stats: array<atomic<u32>, 4>;
@group(0) @binding(7) var<storage, read_write> args: array<u32, 16>;

var<workgroup> scan_sum: array<u32, SCAN_THREADS>;
var<workgroup> scan_base: array<u32, SCAN_THREADS>;

fn screen_of(local: vec2<f32>) -> vec2<f32> {
    return local * params.scale;
}

fn accept_point(local: vec2<f32>, sink: ptr<function, Sink>) -> bool {
    let state = *sink;
    if (state.count >= params.max_leaves) {
        (*sink).flags = (*sink).flags | STATUS_LEAVES;
        return false;
    }
    if (all(local == state.last)) {
        return false;
    }
    (*sink).count = state.count + 1u;
    (*sink).last = local;
    if (state.write) {
        let index = state.base + state.count;
        if (index < params.point_capacity) {
            points[index] = local;
            run_ids[index] = state.run_id;
        }
    }
    return true;
}

// Generated run tag: one-based run id plus the closed-subpath bit.
fn run_tag(cmd: Cmd) -> u32 {
    var tag = cmd.run_id + 1u;
    if ((cmd.flags & CMD_CLOSED) != 0u) {
        tag = tag | RUN_CLOSED;
    }
    return tag;
}

fn emit_start(cmd: Cmd, sink: ptr<function, Sink>) {
    if ((cmd.flags & CMD_FIRST) != 0u) {
        _ = accept_point(cmd.p0, sink);
    }
}

// Agg `curve4_div::bezier`: the start point is emitted by the caller, the
// recursion emits interior leaves and the endpoint is emitted here.
fn flatten_command(index: u32, sink: ptr<function, Sink>) {
    let cmd = commands[index];
    if ((cmd.flags & CMD_LINE) != 0u) {
        _ = accept_point(cmd.p3, sink);
        return;
    }
    var stack: array<Frame, STACK_MAX>;
    stack[0] = Frame(cmd.p0, cmd.p1, cmd.p2, cmd.p3, 0u);
    var top = 1u;
    loop {
        if (top == 0u) {
            break;
        }
        top = top - 1u;
        let frame = stack[top];
        if (frame.level > params.max_depth) {
            (*sink).flags = (*sink).flags | STATUS_DEPTH;
            break;
        }

        let p01 = (frame.p0 + frame.p1) * 0.5;
        let p12 = (frame.p1 + frame.p2) * 0.5;
        let p23 = (frame.p2 + frame.p3) * 0.5;
        let p012 = (p01 + p12) * 0.5;
        let p123 = (p12 + p23) * 0.5;
        let middle = (p012 + p123) * 0.5;

        let a = screen_of(frame.p0);
        let b = screen_of(frame.p1);
        let c = screen_of(frame.p2);
        let d = screen_of(frame.p3);
        let dx = d.x - a.x;
        let dy = d.y - a.y;
        let d2 = abs((b.x - d.x) * dy - (b.y - d.y) * dx);
        let d3 = abs((c.x - d.x) * dy - (c.y - d.y) * dx);
        let chord2 = dx * dx + dy * dy;
        let tol2 = params.tolerance_px * params.tolerance_px;

        // 0 = split, 1 = accept B(0.5), 2 = accept the current chord silently.
        var action = 0u;
        if (d2 > 1.0e-30 && d3 > 1.0e-30) {
            let sum = d2 + d3;
            if (sum * sum <= tol2 * chord2) {
                action = 1u;
            }
        } else if (d2 > 1.0e-30) {
            if (d2 * d2 <= tol2 * chord2) {
                action = 1u;
            }
        } else if (d3 > 1.0e-30) {
            if (d3 * d3 <= tol2 * chord2) {
                action = 1u;
            }
        } else {
            // All collinear or p0 == p3. Agg projects the control points onto
            // the chord; a fully interior projection means the chord is exact.
            var e2 = d2;
            var e3 = d3;
            if (chord2 == 0.0) {
                e2 = dot(b - a, b - a);
                e3 = dot(d - c, d - c);
            } else {
                let inv = 1.0 / chord2;
                let t2 = inv * dot(b - a, vec2<f32>(dx, dy));
                let t3 = inv * dot(c - a, vec2<f32>(dx, dy));
                if (t2 > 0.0 && t2 < 1.0 && t3 > 0.0 && t3 < 1.0) {
                    action = 2u;
                } else {
                    if (t2 <= 0.0) {
                        e2 = dot(b - a, b - a);
                    } else if (t2 >= 1.0) {
                        e2 = dot(b - d, b - d);
                    } else {
                        let projected = a + vec2<f32>(dx, dy) * t2;
                        e2 = dot(b - projected, b - projected);
                    }
                    if (t3 <= 0.0) {
                        e3 = dot(c - a, c - a);
                    } else if (t3 >= 1.0) {
                        e3 = dot(c - d, c - d);
                    } else {
                        let projected = a + vec2<f32>(dx, dy) * t3;
                        e3 = dot(c - projected, c - projected);
                    }
                }
            }
            if (action == 0u) {
                if (e2 > e3) {
                    if (e2 < tol2) {
                        _ = accept_point(frame.p1, sink);
                        action = 1u;
                    }
                } else if (e3 < tol2) {
                    _ = accept_point(frame.p2, sink);
                    action = 1u;
                }
                if (action == 1u) {
                    // Agg returns here, so no B(0.5) leaf is added as well.
                    continue;
                }
            }
            if (action == 2u) {
                continue;
            }
        }

        if (action == 1u) {
            _ = accept_point(middle, sink);
            continue;
        }

        if (top + 2u > STACK_MAX) {
            (*sink).flags = (*sink).flags | STATUS_DEPTH;
            break;
        }
        stack[top] = Frame(middle, p123, p23, frame.p3, frame.level + 1u);
        top = top + 1u;
        stack[top] = Frame(frame.p0, p01, p012, middle, frame.level + 1u);
        top = top + 1u;
    }
    _ = accept_point(cmd.p3, sink);
}

// One invocation per command. Writes the exact generated point count and the
// limit status. Nothing is truncated silently: a limit hit sets a status bit
// and the args pass suppresses the draw.
@compute @workgroup_size(64)
fn cs_count(@builtin(global_invocation_id) gid: vec3<u32>) {
    let index = gid.x;
    if (index >= params.command_count) {
        return;
    }
    let cmd = commands[index];
    var sink = Sink(0u, 0u, false, vec2<f32>(1.0e30, 1.0e30), 0u, run_tag(cmd));
    emit_start(cmd, &sink);
    flatten_command(index, &sink);
    if (sink.flags != 0u) {
        atomicOr(&stats[0], sink.flags);
    }
    counts[index] = min(sink.count, params.max_leaves);
}

// Single-workgroup exclusive scan over the command counts.
//
// Each thread owns one contiguous chunk of commands and scans that chunk in
// ascending index order, so `offsets` always follows command order. Chunking by
// residue class (tid, tid + 256, ...) would place the points of command 256
// between those of commands 0 and 1 once the path exceeds the workgroup size.
@compute @workgroup_size(256)
fn cs_scan(@builtin(local_invocation_index) tid: u32) {
    let total_commands = params.command_count;
    let chunk = max(1u, (total_commands + SCAN_THREADS - 1u) / SCAN_THREADS);
    let first = min(tid * chunk, total_commands);
    let last = min(first + chunk, total_commands);
    var sum = 0u;
    var index = first;
    loop {
        if (index >= last) {
            break;
        }
        sum = sum + counts[index];
        index = index + 1u;
    }
    scan_sum[tid] = sum;
    workgroupBarrier();
    var offset = 1u;
    loop {
        if (offset >= SCAN_THREADS) {
            break;
        }
        var carry = 0u;
        if (tid >= offset) {
            carry = scan_sum[tid - offset];
        }
        workgroupBarrier();
        scan_sum[tid] = scan_sum[tid] + carry;
        workgroupBarrier();
        offset = offset * 2u;
    }
    var base = 0u;
    if (tid > 0u) {
        base = scan_sum[tid - 1u];
    }
    scan_base[tid] = base;
    workgroupBarrier();

    var running = base;
    index = first;
    loop {
        if (index >= last) {
            break;
        }
        let command_count = counts[index];
        offsets[index] = running;
        running = running + command_count;
        index = index + 1u;
    }

    if (tid == 0u) {
        let total_points = scan_sum[SCAN_THREADS - 1u];
        var status = atomicLoad(&stats[0]);
        if (total_points > params.point_capacity) {
            status = status | STATUS_CAPACITY;
        }
        atomicStore(&stats[0], status);
        atomicStore(&stats[1], total_points);
    }
}

// One invocation per command. Duplicates the count traversal exactly.
@compute @workgroup_size(64)
fn cs_emit(@builtin(global_invocation_id) gid: vec3<u32>) {
    let index = gid.x;
    if (index >= params.command_count) {
        return;
    }
    let cmd = commands[index];
    var sink = Sink(0u, offsets[index], true, vec2<f32>(1.0e30, 1.0e30), 0u, run_tag(cmd));
    emit_start(cmd, &sink);
    flatten_command(index, &sink);
}

// One invocation. Publishes the four indirect draw records: segment strip,
// join (miter/bevel) or join disc, and round caps. Any limit status zeroes
// every vertex count, so no pass can draw a partial expansion.
@compute @workgroup_size(1)
fn cs_args() {
    let total_points = atomicLoad(&stats[1]);
    let status = atomicLoad(&stats[0]);
    var segment_vertices = 0u;
    var join_vertices = 0u;
    var cap_vertices = 0u;
    if (status == 0u) {
        segment_vertices = 6u * total_points;
        join_vertices = params.join_stride * total_points;
        cap_vertices = params.cap_vertices;
    }
    args[0] = segment_vertices;
    args[1] = 1u;
    args[2] = 0u;
    args[3] = 0u;
    args[4] = segment_vertices;
    args[5] = 1u;
    args[6] = 0u;
    args[7] = 0u;
    args[8] = join_vertices;
    args[9] = 1u;
    args[10] = 0u;
    args[11] = 0u;
    args[12] = cap_vertices;
    args[13] = 1u;
    args[14] = 0u;
    args[15] = 0u;
}
