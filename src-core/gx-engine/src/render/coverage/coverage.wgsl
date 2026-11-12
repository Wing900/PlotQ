// GX C04 coverage pass fragment stage (experimental, independent implementation).
//
// This module is the fragment stage of pipelines whose vertex stage is one of
// the existing stroke entries in `render/line/line.wgsl`: `vs_segment`,
// `vs_join`, `vs_disc_cap` and `vs_disc_join`. Those entries output only
// `@builtin(position)`, so no inter-stage varyings exist and the existing
// geometry, point buffers, run-id buffers and bind groups are reused unchanged.
//
// The output is a constant, which makes coverage writes idempotent: overlapping
// body, join and cap primitives that hit the same sample all store 1.0 instead
// of accumulating. With `BlendState::REPLACE` and a zero clear, the stored
// sample mask is therefore the union of the artist's primitives, and the artist
// alpha is applied exactly once by the composite pass. Per-pixel antialiasing
// comes from the multisample rasterization mask, not from this shader.
//
// The coverage target is `R8Unorm`, so only the red component is stored.

@fragment
fn fs_coverage() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 1.0, 1.0, 1.0);
}
