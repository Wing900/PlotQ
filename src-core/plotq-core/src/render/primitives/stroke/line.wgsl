// GX GPU line shader: 2D static expansion.
//
// Algorithmic reference: pygfx line.wgsl, commit
// ef3907c3c7e8767b9028318b0be8cde63358ea9e, BSD-2-Clause.
// See LICENSE-pygfx.txt and NOTICE.md next to this file. This is an independent
// static 2D subset; it does not use pygfx's Python shader templates or runtime.
//
// Butt/Miter/Bevel/Square use two triangle strips per finite run:
//   1. segment strip: six virtual vertices per node, only cross-node quads live;
//   2. join strip: six virtual vertices per node, only the join triangles live.
// Square caps move the first node's start cross-section backward and the last
// node's end cross-section forward by half_width along the screen-space
// segment direction; the existing segment strip covers the extension without
// extra vertices or draws. The formula follows Agg math_stroke::calc_cap's
// square_cap branch (Matplotlib solid_capstyle="projecting"). Round caps/joins
// replace the join strip with a triangle-list fan pass. End caps use a full
// disc of radius half_width. Interior joins emit the exterior arc sector plus
// the interior join triangle; the interior triangle is hidden under
// normal-length segments and becomes visible when both adjacent screen
// segments are shorter than half_width, matching Agg's stroke outline.
// No fragment shape discards or alpha AA are used; the outer MSAA target
// handles edge antialiasing.
//
// Closed subpaths carry `RUN_CLOSED` in their generated run id. Their point
// sequence repeats the last distinct vertex and the subpath start, so the seam
// is an ordinary interior join and the closing chord is an ordinary segment.
// A closed subpath that ends exactly on its start has no chord to repeat: its
// last node duplicates its first node and has no successor, so the join passes
// wrap that successor to the node after the run's first one and emit the seam
// join once, at the run's last node. The only other closed-specific rule is
// that a closed run never grows an end cap.

const RUN_CLOSED: u32 = 0x80000000u;

struct Uniforms {
    anchor_offset: vec2<f32>,
    scale: vec2<f32>,
    viewport: vec2<f32>,
    half_width: f32,
    miter_limit: f32,
    color: vec4<f32>,
    point_count: u32,
    join_mode: u32,      // 0 miter, 1 bevel, 2 round
    cap_mode: u32,       // 0 butt, 1 round, 2 square
    arc_segments: u32,   // triangle-list fan sectors per disc
    point_base: u32,     // first point/run index in the bound storage buffer
    coordinate_layout: u32, // 0 XY, 1 implicit X, 2 resident X after Y
    sample_step: f32,
    padding2: u32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<storage, read> points: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read> run_ids: array<u32>;

fn point_at(index: u32) -> vec2<f32> {
    if u.coordinate_layout != 0u {
        let y = points[u.point_base + index/2u][index%2u];
        if u.coordinate_layout == 2u {
            let k = index + u.point_count;
            return vec2(points[u.point_base + k/2u][k%2u], y);
        }
        return vec2(f32(index) * u.sample_step, y);
    }
    return points[u.point_base + index];
}

fn run_at(index: u32) -> u32 {
    return run_ids[u.point_base + index];
}

fn screen_point(local: vec2<f32>) -> vec2<f32> {
    return (local + u.anchor_offset) * u.scale;
}

fn to_ndc(screen: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(
        2.0 * screen.x / u.viewport.x - 1.0,
        2.0 * screen.y / u.viewport.y - 1.0,
        0.0,
        1.0,
    );
}

fn perp(v: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(-v.y, v.x);
}

fn cross2(a: vec2<f32>, b: vec2<f32>) -> f32 {
    return a.x * b.y - a.y * b.x;
}

fn safe_normalize(v: vec2<f32>) -> vec2<f32> {
    let len = length(v);
    if (len <= 1e-6) {
        return vec2<f32>(0.0, 0.0);
    }
    return v / len;
}

// A closed run repeats its first and last vertex, so its first node already
// has a live predecessor and its last node must not grow a terminal cap.
fn run_is_closed(run: u32) -> bool {
    return (run & RUN_CLOSED) != 0u;
}

fn run_base(run: u32) -> u32 {
    return run & 0x7fffffffu;
}

// First node of the run that owns `node`.
//
// Runs are contiguous and ordered, so every node of an earlier run carries a
// smaller base tag. The search stays at or below `node`, which belongs to the
// current expansion, so it never touches the cleared or stale tail that fills
// the rest of the capacity-sized point buffer.
fn run_first_node(node: u32) -> u32 {
    let base = run_base(run_at(node));
    var first = 0u;
    var span = node + 1u;
    loop {
        if (span <= 1u) {
            break;
        }
        let half = span / 2u;
        if (run_base(run_at(first + half - 1u)) >= base) {
            span = half;
        } else {
            first = first + half;
            span = span - half;
        }
    }
    return first;
}

// Neighbours of `node` for the join passes; a missing side is reported as the
// node itself.
//
// A closed run whose last curve returns exactly to its start ends on a duplicate
// of its first node. Its last node has a live predecessor and no successor, so
// the successor is wrapped to the node after the run's first one and the seam
// join is generated once, at the run's last node. Runs whose seam chord was
// inserted explicitly already carry both seam corners at interior nodes: their
// wrap lands on a vertex with the same position, so the join stays degenerate.
fn join_neighbours(node: u32) -> vec2<u32> {
    let run = run_at(node);
    var prev_index = node;
    var next_index = node;
    if (node > 0u && run_at(node - 1u) == run) {
        prev_index = node - 1u;
    }
    if (node + 1u < u.point_count && run_at(node + 1u) == run) {
        next_index = node + 1u;
    }
    if (run_is_closed(run) && next_index == node) {
        let first = run_first_node(node);
        if (first + 1u <= node) {
            next_index = first + 1u;
        }
    }
    return vec2<u32>(prev_index, next_index);
}

// Segment pass:
// V0=end_left, V1=end_right, V2=end_right,
// V3=start_left, V4=start_left, V5=start_right.
@vertex
fn vs_segment(@builtin(vertex_index) vertex_index: u32) -> @builtin(position) vec4<f32> {
    return to_ndc(segment_corners(vertex_index / 6u)[vertex_index % 6u]);
}

fn segment_corners(node: u32) -> array<vec2<f32>, 6> {
    let run = run_at(node);
    let p = screen_point(point_at(node));

    let has_prev = node > 0u && run_at(node - 1u) == run;
    let has_next = node + 1u < u.point_count && run_at(node + 1u) == run;

    var end_left = p;
    var end_right = p;
    var start_left = p;
    var start_right = p;

    if (has_prev) {
        let prev = screen_point(point_at(node - 1u));
        let dir = safe_normalize(p - prev);
        let n = perp(dir);
        end_left = p + n * u.half_width;
        end_right = p - n * u.half_width;
        // Square end cap: move the run's terminal cross-section forward by
        // half_width along the incoming screen direction. The extension keeps
        // the same side order, so the existing segment strip fills the square.
        if (!has_next && u.cap_mode == 2u && !run_is_closed(run)) {
            end_left = p + dir * u.half_width + n * u.half_width;
            end_right = p + dir * u.half_width - n * u.half_width;
        }
    }
    if (has_next) {
        let next = screen_point(point_at(node + 1u));
        let dir = safe_normalize(next - p);
        let n = perp(dir);
        start_left = p + n * u.half_width;
        start_right = p - n * u.half_width;
        // Square start cap: move the run's initial cross-section backward by
        // half_width along the outgoing screen direction. This is the start
        // edge consumed by the first live segment-strip quad; the node's
        // end_* pair is unused at a run start.
        if (!has_prev && u.cap_mode == 2u && !run_is_closed(run)) {
            start_left = p - dir * u.half_width + n * u.half_width;
            start_right = p - dir * u.half_width - n * u.half_width;
        }
    }

    var corners = array<vec2<f32>, 6>(
        end_left,
        end_right,
        end_right,
        start_left,
        start_left,
        start_right,
    );
    return corners;
}

// Join pass:
// V0=V1=A (outer end of previous segment), V2/V3=join points,
// V4=V5=C (outer start of next segment).
fn join_corners(node: u32) -> array<vec2<f32>, 6> {
    let p = screen_point(point_at(node));

    let neighbours = join_neighbours(node);
    let has_prev = neighbours.x != node;
    let has_next = neighbours.y != node;

    var a = p;
    var c = p;
    var m = p;
    var valid = false;
    var use_miter = false;

    if (has_prev && has_next) {
        let prev = screen_point(point_at(neighbours.x));
        let next = screen_point(point_at(neighbours.y));
        let u_dir = safe_normalize(p - prev);
        let v_dir = safe_normalize(next - p);
        let turn = cross2(u_dir, v_dir);
        let dotv = dot(u_dir, v_dir);

        if (abs(turn) > 1e-6) {
            let sign = select(-1.0, 1.0, turn > 0.0);
            let n_prev = safe_normalize(vec2<f32>(u_dir.y, -u_dir.x) * sign);
            let n_next = safe_normalize(vec2<f32>(v_dir.y, -v_dir.x) * sign);
            a = p + n_prev * u.half_width;
            c = p + n_next * u.half_width;

            let t = cross2(c - a, v_dir) / turn;
            m = a + t * u_dir;
            let miter_ratio = length(m - p) / u.half_width;

            valid = dotv > -0.999999;
            if (valid) {
                use_miter = u.join_mode == 0u && miter_ratio <= u.miter_limit;
            }
        }
    }

    var corners = array<vec2<f32>, 6>(p, p, p, p, p, p);
    if (valid) {
        if (use_miter) {
            corners = array<vec2<f32>, 6>(a, a, m, p, c, c);
        } else {
            corners = array<vec2<f32>, 6>(a, a, p, c, c, c);
        }
    }
    return corners;
}

@vertex
fn vs_join(@builtin(vertex_index) vertex_index: u32) -> @builtin(position) vec4<f32> {
    return to_ndc(join_corners(vertex_index / 6u)[vertex_index % 6u]);
}

// Round cap pass. End caps use a full disc; the adjacent segment covers the
// inward half. No interior triangle is emitted here.
@vertex
fn vs_disc_cap(@builtin(vertex_index) vertex_index: u32) -> @builtin(position) vec4<f32> {
    let stride = 3u * u.arc_segments;
    let node = vertex_index / stride;
    let local = vertex_index % stride;
    let tri = local / 3u;
    let corner = local % 3u;
    let p = screen_point(point_at(node));
    let arc_index = tri + select(0u, 1u, corner == 2u);
    let angle = 6.283185307179586 * f32(arc_index) / f32(u.arc_segments);
    let arc = p + vec2<f32>(cos(angle), sin(angle)) * u.half_width;
    let position = select(arc, p, corner == 0u);
    return to_ndc(position);
}

// Round join pass. Interior joins emit the exterior arc sector and the
// interior triangle. The join sweep is at most pi, so half the full-disc
// sectors preserve the same angular step and chord sagitta. A full disc would
// also fill the two quadrants beside the turn, which Agg does not.
@vertex
fn vs_disc_join(@builtin(vertex_index) vertex_index: u32) -> @builtin(position) vec4<f32> {
    let arc_vertices = 3u * ((u.arc_segments + 1u) / 2u);
    let stride = arc_vertices + 3u;
    let node = vertex_index / stride;
    let local = vertex_index % stride;
    let p = screen_point(point_at(node));

    let neighbours = join_neighbours(node);
    let has_prev = neighbours.x != node;
    let has_next = neighbours.y != node;

    // Interior-only guard. The curve route submits every generated node in one
    // range, so a run boundary must stay degenerate instead of emitting a full
    // disc. The solid route only ever submits interior nodes, for which this is
    // a no-op.
    if (!has_prev || !has_next) {
        return to_ndc(p);
    }

    var start_angle = 0.0;
    var sweep = 6.283185307179586;
    var n_prev = vec2<f32>(0.0, 0.0);
    var n_next = vec2<f32>(0.0, 0.0);
    if (has_prev && has_next) {
        let incoming = safe_normalize(p - screen_point(point_at(neighbours.x)));
        let outgoing = safe_normalize(screen_point(point_at(neighbours.y)) - p);
        let turn = cross2(incoming, outgoing);
        let side = select(-1.0, 1.0, turn >= 0.0);
        n_prev = vec2<f32>(incoming.y, -incoming.x) * side;
        n_next = vec2<f32>(outgoing.y, -outgoing.x) * side;
        start_angle = atan2(n_prev.y, n_prev.x);
        sweep = atan2(turn, dot(incoming, outgoing));
        // Normalize signed zero for the exact reversal: choose the exterior
        // half-disc beyond the incoming segment endpoint consistently.
        if (turn == 0.0 && dot(incoming, outgoing) < 0.0) {
            sweep = 3.141592653589793;
        }
    }

    if (local >= arc_vertices) {
        let inner_corner = local - arc_vertices;
        var inner_position = p;
        if (has_prev && has_next) {
            let inner_prev = p - n_prev * u.half_width;
            let inner_next = p - n_next * u.half_width;
            inner_position = select(
                select(inner_prev, inner_next, inner_corner == 2u),
                p,
                inner_corner == 0u,
            );
        }
        return to_ndc(inner_position);
    }

    let tri = local / 3u;
    let corner = local % 3u;
    let arc_index = tri + select(0u, 1u, corner == 2u);
    let join_segments = (u.arc_segments + 1u) / 2u;
    let angle = start_angle + sweep * f32(arc_index) / f32(join_segments);
    let arc = p + vec2<f32>(cos(angle), sin(angle)) * u.half_width;
    let position = select(arc, p, corner == 0u);
    return to_ndc(position);
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return u.color;
}

@fragment
fn fs_encoded() -> @location(0) vec4<f32> {
    return vec4<f32>(gx_encode_rgb(u.color.rgb), u.color.a);
}
