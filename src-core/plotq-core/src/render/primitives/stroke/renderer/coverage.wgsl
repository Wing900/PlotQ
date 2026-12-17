// One bit per Metal 4x sample in a 2x4 pixel window. A quarter turn
// permutes the sample pattern, so the same code also covers 4x2 windows.
fn orient(p: vec2<i32>, rotate: bool) -> vec2<i32> {
    return select(p, vec2(p.y, i32(u.viewport.x) * 256 - p.x), rotate);
}

struct ProjectionBounds {
    center4: vec2<i32>,
    normal_s: vec2<i32>,
    normal_t: vec2<i32>,
    inner: vec2<i32>,
    outer: vec2<i32>,
}

fn projection_bounds(a: vec2<i32>, b: vec2<i32>, c: vec2<i32>, d: vec2<i32>,
                     delta: i32) -> ProjectionBounds {
    let u = (c - a) + (d - b);
    let v = (b - a) + (d - c);
    let z = (d - c) - (b - a);
    let ns = vec2(v.y, -v.x);
    let nt = vec2(-u.y, u.x);
    let det = abs(ns.x * u.x + ns.y * u.y);
    let residual = abs(vec2(ns.x * z.x + ns.y * z.y, nt.x * z.x + nt.y * z.y));
    let norm = vec2(abs(ns.x) + abs(ns.y), abs(nt.x) + abs(nt.y));
    let margin = residual + 4 * delta * norm;
    return ProjectionBounds(a+b+c+d, ns, nt, vec2(det)-margin, vec2(det)+margin);
}

fn projection_masks(q: ProjectionBounds, x: vec4<i32>, y: vec4<i32>) -> vec2<u32> {
    let dx = 4 * x - vec4(q.center4.x);
    let dy = 4 * y - vec4(q.center4.y);
    let s = abs(q.normal_s.x * dx + q.normal_s.y * dy);
    let t = abs(q.normal_t.x * dx + q.normal_t.y * dy);
    let inner = (s < vec4(q.inner.x)) & (t < vec4(q.inner.y));
    let outer = (s <= vec4(q.outer.x)) & (t <= vec4(q.outer.y));
    let bits = vec4(1u, 2u, 4u, 8u);
    let l = select(vec4(0u), bits, inner);
    let h = select(vec4(0u), bits, outer);
    return vec2(l.x | l.y | l.z | l.w, h.x | h.y | h.z | h.w);
}

struct Coverage {
    inner: u32,
    outer: u32,
    keep: bool,
}

fn coverage(anchor: vec2<i32>, viewport: vec2<i32>, a: vec2<i32>, b: vec2<i32>,
            c: vec2<i32>, d: vec2<i32>) -> Coverage {
    let lo = min(min(a,b), min(c,d)) - 1;
    let hi = max(max(a,b), max(c,d)) + 1;
    let extent = vec2(256, 512);
    let unknown = Coverage(0u, 0u, true);
    if any(lo < vec2(0)) || any(hi >= viewport * 256) || any(viewport > vec2(8192)) ||
       any(lo < anchor - extent) || any(hi >= anchor + extent) {
        return unknown;
    }
    let bounds = projection_bounds(a-anchor,b-anchor,c-anchor,d-anchor,1);
    let row0 = (anchor.y - 512 + 31) >> 6u;
    let xmin = anchor.x - 256;
    let first = (lo.y + 31) >> 6u;
    let last = (hi.y - 32) >> 6u;
    var masks = vec2(0u);
    for (var row = first; row <= last; row += 2) {
        let phase = array<i32,4>(96,224,32,160);
        let x0 = xmin + ((phase[row & 3] - xmin) & 255);
        let x1 = xmin + ((phase[(row+1) & 3] - xmin) & 255);
        let x = vec4(x0, x0+256, x1, x1+256);
        let y = vec4(32,32,96,96) + 64*row;
        let m = projection_masks(bounds,x-vec4(anchor.x),y-vec4(anchor.y));
        masks |= (m & vec2(select(3u,15u,row < last))) << vec2(u32(2*(row-row0)));
    }
    return Coverage(masks.x, masks.y, false);
}

// The first actual hit of any sample survives because no earlier inner
// mask contains it. All lanes participate, including padding at the tail.
fn prior_coverage(bits: u32, lane: u32) -> u32 {
    var merged = bits;
    for (var step = 1u; step < 32u; step *= 2u) {
        let prev = subgroupShuffleUp(merged, step);
        merged |= select(0u, prev, lane >= step);
    }
    return select(0u, subgroupShuffleUp(merged, 1u), lane != 0u);
}

@compute @workgroup_size(256)
fn select_coverage(@builtin(global_invocation_id) gid: vec3<u32>,
                   @builtin(subgroup_invocation_id) lane: u32,
                   @builtin(subgroup_size) lanes: u32) {
    let i = min(gid.x, u.point_count - 2u);
    let direct = direct_block(i);
    let corners = body_corners(i);
    let a = corners[0];
    let b = corners[1];
    let c = corners[2];
    let d = corners[3];
    let lower = subgroupMin(min(min(a,b), min(c,d)));
    let upper = subgroupMax(max(max(a,b), max(c,d)));
    let extent = upper - lower;
    let rotate = extent.x > extent.y;
    let center = orient((lower + upper) / 2, rotate);
    var r = Coverage(0u, 0u, true);
    if direct && gid.x == i && lanes == 32u {
        r = coverage(center, vec2<i32>(select(u.viewport, u.viewport.yx, rotate)),
                     orient(a,rotate), orient(b,rotate), orient(c,rotate), orient(d,rotate));
    }
    let prior = prior_coverage(r.inner, lane);
    if gid.x != i { return; }
    if direct {
        let draw = r.keep || (r.outer & ~prior) != 0u;
        record(i, SEGMENT_STREAM, draw, draw);
    } else {
        record(i, SEGMENT_STREAM, candidate(a,b,c), candidate(c,b,d));
    }
    select_join(i);
}
