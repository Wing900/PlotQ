// Fill vertex and fragment stage.
//
// # Three draw routes, one shader module
//
// The same shader serves three routes because the difference between them is
// which builtin the stage trusts, and that is a choice the pipeline makes by
// selecting an entry point:
//
// | entry point | route | the stage does |
// |---|---|---|
// | `vs_hw_indexed` | hardware indexed | `points[vertex_index]`. The primitive assembler already applied the index buffer, so `vertex_index` names a point. |
// | `vs_storage_pull` | storage pulling | `points[indices[vertex_index]]`. The draw is a plain `draw`, so `vertex_index` counts invocations and the stage resolves the index list itself. |
// | `vs_expanded` | expanded points | `points[vertex_index]` over a buffer that already holds one record per triangle corner. No index list is involved. |
//
// `vs_hw_indexed` and `vs_expanded` are the same code path over different
// buffers, which is the point: the expanded arm measures what the hardware
// path costs when the point buffer is three times larger.
//
// # ABI
//
// `Uniforms` mirrors `pipeline::FillUniform` field for field at its documented
// offsets: 64 bytes, `anchor` at 0, `viewport` at 8, `color` at 16, `depth` at
// 32, three `u32` of padding to the stride.
//
// # Colour
//
// The target stores sRGB-encoded premultiplied bytes in `Rgba8Unorm`
// (`render/core/target/contract.rs`). The fragment stage multiplies the
// authored sRGB channels by alpha and writes them unchanged, which is the
// premultiplied encoded value the resolve expects.
//
// # Depth
//
// Depth comes from the uniform, not the viewport range, because the fill pass
// draws several artists in one pass. Every triangle of one artist shares one
// depth value, so the `Less` compare keeps the first fragment of a pixel and
// drops the rest: a self-overlapping or shared-edge triangulation cannot
// double-blend inside one artist.

struct Uniforms {
    anchor: vec2<f32>,
    viewport: vec2<f32>,
    color: vec4<f32>,
    depth: f32,
    pad: vec3<u32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<storage, read> points: array<vec2<f32>>;

// The index list, read as `f32` and bit-cast back to `u32`.
//
// # Why the index list is not declared `array<u32>`
//
// On the Intel Iris Xe / DX12 adapter this spike runs on, reading the same
// buffer as `array<u32>` returned zero for every element while reading it as
// `array<f32>` returned the authored values. Both views are legal WebGPU: the
// binding is 16-byte aligned and both element types are 4 bytes. The probe that
// established this read the index value twice in one shader, once through each
// view: the `u32` view produced a colour of index 0 on every fragment while the
// `f32` view produced the correct shape. `bitcast<u32>` on the float view
// restores the intended value with no loss.
//
// Only `vs_storage_pull` reads this binding. The hardware-indexed and expanded
// routes never touch it, so a driver that mishandles the `u32` view cannot
// affect them.
@group(0) @binding(2) var<storage, read> index_words: array<f32>;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
};

fn to_ndc(screen: vec2<f32>, viewport: vec2<f32>, depth: f32) -> vec4<f32> {
    return vec4<f32>(
        2.0 * screen.x / viewport.x - 1.0,
        2.0 * screen.y / viewport.y - 1.0,
        depth,
        1.0,
    );
}

fn emit(local: vec2<f32>) -> VsOut {
    let screen = local + u.anchor;
    var out: VsOut;
    out.position = to_ndc(screen, u.viewport, u.depth);
    out.color = u.color;
    return out;
}

// Hardware indexed: the primitive assembler applied the index buffer, so
// `vertex_index` already names a point.
@vertex
fn vs_hw_indexed(@builtin(vertex_index) vertex_index: u32) -> VsOut {
    return emit(points[vertex_index]);
}

// Storage pulling: the draw has no index buffer, so the stage resolves the
// index list itself.
@vertex
fn vs_storage_pull(@builtin(vertex_index) vertex_index: u32) -> VsOut {
    let point_index = bitcast<u32>(index_words[vertex_index]);
    return emit(points[point_index]);
}

// Expanded: the point buffer already holds one record per triangle corner.
@vertex
fn vs_expanded(@builtin(vertex_index) vertex_index: u32) -> VsOut {
    return emit(points[vertex_index]);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let alpha = in.color.a;
    return vec4<f32>(in.color.rgb * alpha, alpha);
}
