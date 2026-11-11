# GPU line algorithm source and modification notice

`line.wgsl` and the Rust join/cap layout are an independent 2D subset derived
from ideas and equations in pygfx's line shader.

- Source: https://github.com/pygfx/pygfx
- Reference commit: `ef3907c3c7e8767b9028318b0be8cde63358ea9e`
- Reference file: `pygfx/renderers/wgpu/wgsl/line.wgsl`
- License: BSD-2-Clause, copyright (c) 2019-2023 Almar Klein & Korijn van Golen.
  The full license text is in `LICENSE-pygfx.txt`.

GX modifications:

- Static WGSL, no Python template or generated Varyings/FragmentOutput.
- 2D linear view only; no 3D camera, perspective, dashes, picking, clipping,
  colormap, loops or instance buffers.
- Two triangle strips per finite run: a segment strip and a join strip.
- Butt caps only; Miter/Bevel joins with explicit miter-limit fallback.
- Opaque output; no fragment shape discard and no alpha antialiasing.
- Anchor/local f32 encoding and f64 CPU precision guard are GX-specific.
