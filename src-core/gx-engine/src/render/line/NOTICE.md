# GPU line algorithm source and modification notice

Integration modification: interior Round joins use the exterior signed-turn sector plus the interior join triangle. The interior triangle is hidden under normal-length segments and becomes visible when adjacent screen segments are shorter than half_width, matching Agg's stroke outline. Caps use full discs. Join arcs use ceil(N/2) sectors because a join sweep is at most pi; the angular step and chord-sagitta target match the full-disc N. Cap and join strides are defined separately: cap `3*N`, join `3*ceil(N/2)+3`; CPU draw ranges, WGSL node decode and resource statistics share one source of truth. The 24-frame Round v2 image set and six paired workloads were executed on 2026-11-11; final correctness run `185313` remains REVIEW_REQUIRED for image/performance and NOT_RUN for resources.

`line.wgsl` and the Rust join/cap layout are an independent 2D subset derived
from ideas and equations in pygfx's line shader.

- Source: https://github.com/pygfx/pygfx
- Reference commit: `ef3907c3c7e8767b9028318b0be8cde63358ea9e`
- Reference files: `pygfx/renderers/wgpu/wgsl/line.wgsl`, `pygfx/renderers/wgpu/wgsl/mesh_slice.wgsl`
- License: BSD-2-Clause, copyright (c) 2019-2023 Almar Klein & Korijn van Golen.
  The full license text is in `LICENSE-pygfx.txt`.

GX modifications:

- Static WGSL, no Python template or generated Varyings/FragmentOutput.
- 2D linear view only; no 3D camera, perspective, dashes, picking, clipping,
  colormap, loops or instance buffers.
- Two triangle strips per finite run for segment and Miter/Bevel joins.
- Butt and Round caps; Miter/Bevel/Round joins. Round joins replace the join strip with an exterior arc fan plus an interior join triangle at each selected node; caps use a full-disc fan.
- The Round fan is generated geometry, not pygfx-style fragment distance discard or alpha antialiasing. MSAA4 antialiases the fan edge.
- Opaque output; no fragment shape discard and no alpha antialiasing.
- Anchor/local f32 encoding and f64 CPU precision guard are GX-specific.
