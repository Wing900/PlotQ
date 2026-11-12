// GX GPU dash: phase scan, triangle tessellation and indirect draw.
//
// Dash semantics follow Matplotlib 3.11.2 / Agg. The GPU algorithm is GX
// specific: screen-space segment lengths are scanned modulo the dash period so
// long paths do not accumulate f32 absolute length; one compute invocation per
// source point emits independent triangles for dash bodies, joins and caps.
//
// This file is an independent implementation. Matplotlib/Agg supplies the
// dash/cap/join semantics recorded in NOTICE.md; pygfx is not used for this
// shader's scan or tessellation.

const PI: f32 = 3.141592653589793;
const SCAN_THREADS: u32 = 256u;
const MAX_TESS_LOOP: u32 = 2000000u;

var<workgroup> scan_values: array<f32, 256>;

struct DashUniforms {
    anchor_offset: vec2<f32>,
    scale: vec2<f32>,
    viewport: vec2<f32>,
    half_width: f32,
    miter_limit: f32,
    color: vec4<f32>,
    point_count: u32,
    run_count: u32,
    cap_mode: u32,       // 0 butt, 1 round, 2 square
    join_mode: u32,      // 0 miter, 1 bevel, 2 round
    interval_count: u32,
    arc_segments: u32,
    vertex_capacity: u32,
    _pad0: u32,
    period_px: f32,
    offset_phase_px: f32,
    _pad1: vec2<f32>,
};

struct DrawArgs {
    vertex_count: u32,
    instance_count: u32,
    first_vertex: u32,
    first_instance: u32,
};

struct Counter {
    value: atomic<u32>,
};

@group(0) @binding(0) var<uniform> u: DashUniforms;
@group(0) @binding(1) var<storage, read> points: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read> run_ranges: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read_write> cumdist: array<f32>;
@group(0) @binding(4) var<storage, read_write> vertices: array<vec2<f32>>;
@group(0) @binding(5) var<storage, read_write> counter: Counter;
@group(0) @binding(6) var<storage, read> pattern: array<f32>;
@group(0) @binding(7) var<storage, read_write> draw_args: DrawArgs;
@group(0) @binding(8) var<storage, read> run_ids: array<u32>;

fn screen_local(local: vec2<f32>) -> vec2<f32> {
    return local * u.scale;
}

fn perp(v: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(-v.y, v.x);
}

fn cross2(a: vec2<f32>, b: vec2<f32>) -> f32 {
    return a.x * b.y - a.y * b.x;
}

fn safe_normalize(v: vec2<f32>) -> vec2<f32> {
    let len = length(v);
    if (len <= 1e-7) {
        return vec2<f32>(0.0, 0.0);
    }
    return v / len;
}

// Remainder in [0, p). p is strictly positive and finite (validated on CPU).
fn positive_mod(x: f32, p: f32) -> f32 {
    var v = x - floor(x / p) * p;
    if (v < 0.0) {
        v = v + p;
    }
    if (v >= p) {
        v = 0.0;
    }
    return v;
}

fn interval_len(index: u32) -> f32 {
    return pattern[index];
}

fn interval_prefix(index: u32) -> f32 {
    return pattern[16u + index];
}

fn interval_at(phase: f32) -> u32 {
    let p = positive_mod(phase, u.period_px);
    for (var i = 0u; i < u.interval_count; i = i + 1u) {
        if (p < interval_prefix(i + 1u)) {
            return i;
        }
    }
    return u.interval_count - 1u;
}

fn phase_is_on(phase: f32) -> bool {
    let p = positive_mod(phase + u.offset_phase_px, u.period_px);
    return (interval_at(p) % 2u) == 0u;
}

fn emit_triangle(a: vec2<f32>, b: vec2<f32>, c: vec2<f32>) {
    let base = atomicAdd(&counter.value, 3u);
    if (base + 3u <= u.vertex_capacity) {
        vertices[base] = a;
        vertices[base + 1u] = b;
        vertices[base + 2u] = c;
    }
}

fn emit_quad(
    origin: vec2<f32>,
    delta: vec2<f32>,
    normal: vec2<f32>,
    t0: f32,
    t1: f32,
) {
    if (t1 <= t0) {
        return;
    }
    let a = origin + delta * t0;
    let b = origin + delta * t1;
    let h = u.half_width;
    let a0 = a + normal * h;
    let a1 = a - normal * h;
    let b0 = b + normal * h;
    let b1 = b - normal * h;
    emit_triangle(a0, a1, b1);
    emit_triangle(a0, b1, b0);
}

fn emit_cap(center: vec2<f32>, direction: vec2<f32>, at_start: bool) {
    if (u.cap_mode == 0u) {
        return;
    }
    let dir = safe_normalize(direction);
    if (length(dir) <= 1e-7) {
        return;
    }
    let h = u.half_width;
    if (u.cap_mode == 2u) {
        // Square/projecting: extend half a width along the terminal direction.
        let normal = perp(dir);
        let tip = center + dir * select(h, -h, at_start);
        let a0 = center + normal * h;
        let a1 = center - normal * h;
        let b0 = tip + normal * h;
        let b1 = tip - normal * h;
        emit_triangle(a0, a1, b1);
        emit_triangle(a0, b1, b0);
        return;
    }
    // Round: a full disc is the union of the cap and the inward half already
    // covered by the body. It also fills the inner corner when a dash ends at
    // a vertex, matching the stroke of a subpath endpoint.
    let segments = max(u.arc_segments, 8u);
    for (var i = 0u; i < segments; i = i + 1u) {
        let angle0 = 2.0 * PI * f32(i) / f32(segments);
        let angle1 = 2.0 * PI * f32(i + 1u) / f32(segments);
        let p0 = center + vec2<f32>(cos(angle0), sin(angle0)) * h;
        let p1 = center + vec2<f32>(cos(angle1), sin(angle1)) * h;
        emit_triangle(center, p0, p1);
    }
}

fn emit_bevel(p: vec2<f32>, a: vec2<f32>, c: vec2<f32>) {
    emit_triangle(a, p, c);
}

fn emit_round_join(p: vec2<f32>, n_prev: vec2<f32>, n_next: vec2<f32>, sweep: f32) {
    let h = u.half_width;
    let segments = max((u.arc_segments + 1u) / 2u, 4u);
    let start_angle = atan2(n_prev.y, n_prev.x);
    for (var i = 0u; i < segments; i = i + 1u) {
        let angle0 = start_angle + sweep * f32(i) / f32(segments);
        let angle1 = start_angle + sweep * f32(i + 1u) / f32(segments);
        let p0 = p + vec2<f32>(cos(angle0), sin(angle0)) * h;
        let p1 = p + vec2<f32>(cos(angle1), sin(angle1)) * h;
        emit_triangle(p, p0, p1);
    }
    // Interior join triangle. It is hidden under normal-length segments and
    // becomes visible when adjacent segments are shorter than half_width.
    emit_triangle(p, p - n_prev * h, p - n_next * h);
}

fn emit_join(prev: vec2<f32>, p: vec2<f32>, next: vec2<f32>) {
    let u_dir = safe_normalize(p - prev);
    let v_dir = safe_normalize(next - p);
    if (length(u_dir) <= 1e-7 || length(v_dir) <= 1e-7) {
        return;
    }
    let turn = cross2(u_dir, v_dir);
    let dotv = dot(u_dir, v_dir);
    let h = u.half_width;
    if (abs(turn) <= 1e-7) {
        if (dotv > 0.0) {
            return;
        }
        // Exact reversal. Only Round has an exterior half-disc; Miter/Bevel
        // reduce to the flat union of the two terminal cross-sections.
        if (u.join_mode == 2u) {
            let n_prev = vec2<f32>(u_dir.y, -u_dir.x);
            let n_next = -n_prev;
            emit_round_join(p, n_prev, n_next, PI);
        }
        return;
    }
    let sign = select(-1.0, 1.0, turn > 0.0);
    let n_prev = safe_normalize(vec2<f32>(u_dir.y, -u_dir.x) * sign);
    let n_next = safe_normalize(vec2<f32>(v_dir.y, -v_dir.x) * sign);
    let a = p + n_prev * h;
    let c = p + n_next * h;
    if (u.join_mode == 2u) {
        let sweep = atan2(turn, dotv);
        emit_round_join(p, n_prev, n_next, sweep);
        return;
    }
    if (u.join_mode == 0u && dotv > -0.999999) {
        let t = cross2(c - a, v_dir) / turn;
        let m = a + t * u_dir;
        let ratio = length(m - p) / h;
        if (ratio <= u.miter_limit && ratio == ratio && abs(ratio) < 1.0e30) {
            emit_triangle(a, p, m);
            emit_triangle(p, c, m);
            return;
        }
    }
    if (dotv > -0.999999) {
        emit_bevel(p, a, c);
    }
}

@compute @workgroup_size(256)
fn cs_scan(
    @builtin(workgroup_id) workgroup: vec3<u32>,
    @builtin(local_invocation_id) local: vec3<u32>,
) {
    let run = workgroup.x;
    if (run >= u.run_count) {
        return;
    }
    let range = run_ranges[run];
    let start = range.x;
    let end = range.y;
    if (end <= start) {
        return;
    }
    if (local.x == 0u) {
        cumdist[start] = 0.0;
    }
    if (end <= start + 1u) {
        return;
    }
    var carry = 0.0;
    var base = start + 1u;
    while (base < end) {
        let index = base + local.x;
        var segment_length = 0.0;
        if (index < end) {
            let a = screen_local(points[index - 1u]);
            let b = screen_local(points[index]);
            segment_length = distance(a, b);
            if (!(segment_length >= 0.0) || !(segment_length < 1.0e30)) {
                segment_length = 0.0;
            }
        }
        scan_values[local.x] = segment_length;
        workgroupBarrier();
        var offset = 1u;
        while (offset < SCAN_THREADS) {
            var add = 0.0;
            if (local.x >= offset) {
                add = scan_values[local.x - offset];
            }
            workgroupBarrier();
            scan_values[local.x] =
                positive_mod(scan_values[local.x] + add, u.period_px);
            workgroupBarrier();
            offset = offset * 2u;
        }
        if (index < end) {
            cumdist[index] = positive_mod(scan_values[local.x] + carry, u.period_px);
        }
        carry = positive_mod(scan_values[SCAN_THREADS - 1u] + carry, u.period_px);
        base = base + SCAN_THREADS;
    }
}

@compute @workgroup_size(256)
fn cs_tessellate(@builtin(global_invocation_id) global: vec3<u32>) {
    let node = global.x;
    if (node >= u.point_count) {
        return;
    }
    let run = run_ids[node];
    if (run >= u.run_count) {
        return;
    }
    let range = run_ranges[run];
    let start = range.x;
    let end = range.y;
    if (node < start || node >= end) {
        return;
    }
    let p = screen_local(points[node]);
    let phase = cumdist[node];
    let has_prev = node > start;
    let has_next = node + 1u < end;
    var prev = p;
    if (has_prev) {
        prev = screen_local(points[node - 1u]);
    }
    var next = p;
    if (has_next) {
        next = screen_local(points[node + 1u]);
    }
    let eps = min(1.0e-4, max(u.period_px * 0.25, 1.0e-7));
    let left_on = has_prev && phase_is_on(phase - eps);
    let right_on = has_next && phase_is_on(phase + eps);

    if (has_prev && has_next && left_on && right_on) {
        emit_join(prev, p, next);
    } else if (has_next && right_on && !left_on) {
        emit_cap(p, next - p, true);
    } else if (has_prev && left_on && !right_on) {
        emit_cap(p, p - prev, false);
    }

    if (!has_next) {
        return;
    }
    let delta = next - p;
    let segment_length = length(delta);
    if (!(segment_length > 0.0) || !(segment_length < 1.0e30)) {
        return;
    }
    let direction = delta / segment_length;
    let normal = perp(direction);
    var distance_along = 0.0;
    var phase_cursor = phase;
    for (var guard = 0u; guard < MAX_TESS_LOOP; guard = guard + 1u) {
        if (distance_along >= segment_length) {
            break;
        }
        let effective = positive_mod(phase_cursor + u.offset_phase_px, u.period_px);
        let interval = interval_at(effective);
        let interval_end = interval_prefix(interval + 1u);
        var remaining = interval_end - effective;
        if (!(remaining > 0.0)) {
            remaining = u.period_px;
        }
        let step = min(remaining, segment_length - distance_along);
        if (!(step > 0.0)) {
            break;
        }
        let is_on = (interval % 2u) == 0u;
        let piece_end = distance_along + step;
        if (is_on) {
            emit_quad(p, delta, normal, distance_along / segment_length, piece_end / segment_length);
            if (distance_along > 0.0) {
                let center = p + delta * (distance_along / segment_length);
                emit_cap(center, direction, true);
            }
            if (piece_end < segment_length) {
                let center = p + delta * (piece_end / segment_length);
                emit_cap(center, direction, false);
            }
        }
        distance_along = piece_end;
        phase_cursor = positive_mod(phase_cursor + step, u.period_px);
    }
}

@compute @workgroup_size(1)
fn cs_finalize() {
    let total = atomicLoad(&counter.value);
    draw_args.vertex_count = min(total, u.vertex_capacity);
    draw_args.instance_count = 1u;
    draw_args.first_vertex = 0u;
    draw_args.first_instance = 0u;
}
