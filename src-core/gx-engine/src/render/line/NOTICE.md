# GPU line algorithm source and modification notice

Integration modification: interior Round joins use the exterior signed-turn sector, rather than a full disc. This prevents coverage outside adjacent short Butt-ended runs. Cap discs and static vertex budgets are retained. Runtime/image/performance validation of this modification is pending.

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
- Butt and Round caps; Miter/Bevel/Round joins. Round joins replace the join strip with a triangle-list fan at each selected node.
- The Round fan is generated geometry, not pygfx-style fragment distance discard or alpha antialiasing. MSAA4 antialiases the fan edge.
- Opaque output; no fragment shape discard and no alpha antialiasing.
- Anchor/local f32 encoding and f64 CPU precision guard are GX-specific.
