// GX C04 composite pass (experimental, independent implementation).
//
// One invocation per artist. The vertex stage emits a single supersized
// triangle; the fragment stage reads the artist's resolved coverage with
// `textureLoad` (1:1 texel fetch, no sampler, no filtering), multiplies it by
// the artist alpha once, and returns a premultiplied linear colour. The pipeline
// uses `PREMULTIPLIED_ALPHA_BLENDING` (`One`, `OneMinusSrcAlpha`, `Add`), which
// is Source-over:
//
//   A_out = A_src + A_dst * (1 - A_src)
//   C_out = C_src + C_dst * (1 - A_src)
//
// Applying the artist alpha here, once, is what prevents overlapping body, join
// and cap primitives from compounding it. The clip test uses the pixel centre in
// framebuffer coordinates; the pass scissor carries the same rectangle and only
// removes work.
//
// The target is `Rgba8UnormSrgb`, so the stored bytes are sRGB-encoded and the
// blend happens on linear-light values (backend rule, not stated by WebGPU).
// The Agg reference blends the encoded bytes instead; see composite/blend.rs.

struct CompositeUniform {
    // Linear-light straight colour; `a` is the effective artist alpha.
    color: vec4<f32>,
    // Framebuffer-space clip bounds (top-left origin), inclusive at pixel centres.
    clip_min: vec2<f32>,
    clip_max: vec2<f32>,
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
    let pixel = vec2<i32>(position.xy);
    let cover = textureLoad(coverage, pixel, 0).x;
    let inside = position.x >= u.clip_min.x
        && position.x <= u.clip_max.x
        && position.y >= u.clip_min.y
        && position.y <= u.clip_max.y;
    var alpha = select(0.0, clamp(u.color.a, 0.0, 1.0), inside);
    alpha = alpha * clamp(cover, 0.0, 1.0);
    return vec4<f32>(u.color.rgb * alpha, alpha);
}
