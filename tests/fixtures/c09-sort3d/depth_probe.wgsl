// Diagnostic projection/reduction only. Production sort and clip are out of scope.
@group(0) @binding(0) var<storage, read> data: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> keys: array<f32>;

fn depth(i: u32) -> f32 {
    let p = data[3u + i];
    return dot(data[0], p) / dot(data[1], p);
}

@compute @workgroup_size(32)
fn project_keys(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&keys) { return; }
    let mode = u32(data[2].x);
    if mode == 0u {
        keys[id.x] = depth(id.x);
        return;
    }
    let i = id.x * 3u;
    let a = depth(i);
    let b = depth(i + 1u);
    let c = depth(i + 2u);
    switch mode {
        case 1u: { keys[id.x] = (a + b + c) / 3.0; }
        case 2u: { keys[id.x] = min(a, min(b, c)); }
        default: { keys[id.x] = max(a, max(b, c)); }
    }
}

// Read executed keys in diagnostic host-sorted index order. Radius is an
// experiment input, not an error bound established for arbitrary inputs.
@group(0) @binding(2) var<storage, read> ordered_ids: array<u32>;
@group(0) @binding(3) var<storage, read_write> needs_refinement: array<u32>;
@group(0) @binding(4) var<storage, read> radius: array<f32, 2>;

@compute @workgroup_size(32)
fn mark_boundaries(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i + 1u >= arrayLength(&ordered_ids) { return; }
    let a = keys[ordered_ids[i]];
    let b = keys[ordered_ids[i + 1u]];
    let budget = 2.0 * radius[0] + radius[1] * (abs(a) + abs(b));
    needs_refinement[i] = select(1u, 0u, a - b > budget);
}
