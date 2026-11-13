// GX C04 composite pass (experimental, independent implementation).
//
// One invocation per artist. The vertex stage emits a single supersized
// triangle; the fragment stage reads the artist's resolved coverage with
// `textureLoad` (1:1 texel fetch, no sampler, no filtering), multiplies it by
// the source alpha once, and returns premultiplied **encoded** colour. The
// pipeline uses `PREMULTIPLIED_ALPHA_BLENDING` (`One`, `OneMinusSrcAlpha`, `Add`)
// on an `Rgba8Unorm` target, so the blend arithmetic runs on stored bytes:
//
//   A_out = A_src + A_dst * (1 - A_src)
//   C_out = C_src + C_dst * (1 - A_src)
//
// With an opaque background the destination is straight and the storage stays
// straight. With a transparent background the clear and every accumulated value
// are premultiplied encoded bytes, and readback divides by alpha in the encoded
// domain. That divide is only valid for this storage; a linear premultiplied
// value must be divided in linear light before encoding.
//
// Applying the source alpha here, once, is what prevents overlapping body, join
// and cap primitives from compounding it.
//
// Clip is the integer scissor resolved by draw::clip for the same slot, passed
// as half-open pixel indices: x in [clip.x, clip.z), y in [clip.y, clip.w). The
// pass scissor carries the identical rectangle; this test exists so the shader
// cannot paint outside it even if a caller sets a wider scissor.
//
// `tile` is the artist's top-left texel in a shared coverage atlas, in the same
// top-down framebuffer row space as `clip`. Scene pixel `p` reads atlas texel
// `p + tile`; the clip test stays in scene space.

struct CompositeUniform {
    // Encoded straight colour; `a` is the resolved source alpha.
    color: vec4<f32>,
    // Framebuffer-space clip: (left, top, right, bottom), half-open.
    clip: vec4<u32>,
    // Top-left texel of this artist's tile in the coverage atlas.
    tile: vec2<u32>,
    _pad: vec2<u32>,
};

@group(0) @binding(0) var<uniform> u: CompositeUniform;
@group(0) @binding(1) var coverage: texture_2d<f32>;

@vertex
fn vs_composite(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    // Vertex 0 -> (-1,-1), 1 -> (3,-1), 2 -> (-1,3): one triangle covers the target.
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_composite(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<u32>(position.xy);
    let inside = all(pixel >= u.clip.xy) && all(pixel < u.clip.zw);
    let cover = textureLoad(coverage, vec2<i32>(pixel + u.tile), 0).x;
    let alpha = select(0.0, clamp(u.color.a, 0.0, 1.0), inside) * clamp(cover, 0.0, 1.0);
    return vec4<f32>(u.color.rgb * alpha, alpha);
}
