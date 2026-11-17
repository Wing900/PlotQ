# Image product integration report, 2026-11-17

Task C: wire the reviewed Image Nearest / RGBA8 / R32Float / GPU Normalize-LUT
capability into the product's shared scheduling path. Outcome: **PARTIAL**. The
product path is built, wired and compiling across every required feature
combination; CPU contracts pass. Product pixel comparison against Agg 3.11.2 and
the Release performance matrix were not run before the time box expired.

## Base

- Git HEAD `170cc75eaecfbcc238cf1add50ee244884b0cd3c`.
- The workspace already contained the main agent's uncommitted Fill
  integration. No reset, clean or checkout was performed; the startup snapshot
  is in `tmp/image-product-integration/before/`.
- Toolchain: `cargo` offline, `wgpu = 30.0.1`, baseline Matplotlib 3.11.2.

## What was built

### Shared texture upload

`render/core/memory/upload/` gained a general `TextureOperation` riding the
existing `FrameToken` transaction. `Collector::write_texture_region` records the
description and packed bytes inside a transaction, or writes directly to the
queue outside one. `pool::encode_slot` lays the payload out at the 256-byte row
pitch and encodes a `copy_buffer_to_texture` in the frame's own staging slot.
`UploadRecovery` carries parked texture operations so an aborted frame can
replay them. Frame budgets: 32 MiB and 64 operations, both typed rejects.

### Image primitive

`render/primitives/image/` is a resident primitive: CPU preparation, resident
textures and WGSL encoding only. It never submits, presents, polls, reads back
or opens a render pass. The publish rule (`prepare` records, `commit` publishes,
`abort` invalidates) is what makes an aborted frame re-upload instead of reading
bytes the GPU never received.

### Scene lift

`render/backends/scene/mod.rs` now owns painter order for every primitive.
`SceneItem::Image(usize)` indexes both the handle list and the draw list.
`SceneFrame::new(transform, order)` takes two arguments. `prepare()` branches on
the `(fill, image)` cfg tuple so each build compiles without phantom
collections.

## Verification run

All commands ran from `D:/project_2/matplotlib-GX-dev/matplotlib-GX` with
`--offline`. Logs are in `output/image-integration/logs/`; the manifest with
argv, timestamps and log hashes is `output/image-integration/handoff.json`.

| Command | Result |
|---|---|
| `cargo check` on all 7 feature combinations | exit 0, 0 warnings |
| `cargo fmt --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` on all 7 combinations | exit 0 |
| `cargo test --features gpu-image,gpu-fill --lib --test gpu_image_contract --test gpu_fill_contract --test depth_route_contract --test gpu_line_contract --test gpu_curve_contract` | 208 + 1 + 23 + 3 + 16 + 18 passed, 0 failed |

`tests/unit/gpu_image.rs` has 16 CPU cases that pass and 5 device cases that are
`#[ignore]`d behind the authorized-DX12 gate. The CPU cases pin the Agg nearest
index sequence, cross-checked against a real 3.11.2 Agg render:

| src → dst | index sequence |
|---|---|
| 3 → 5 | `[0, 0, 1, 2, 2]` |
| 5 → 3 | `[0, 2, 4]` |
| 3 → 7 | `[0, 0, 1, 1, 1, 2, 2]` |
| 4 → 2 | `[0, 2]` |

They also pin the under/over/bad quantization boundaries, the 256-byte row
pitch, dirty-rect merging, and the typed rejects for length, dimension,
bilinear, `vmin > vmax` and stale handles.

## Known failure outside this task

`scheduling_abi_contract` fails 7 of 8 cases: `tests/unit/scheduling/
abi_contract.rs` reads `src/render/line/...`, a path absent from the tree (the
code is under `render/primitives/stroke/`). The file is unmodified by this task
and the stale path is present at base commit `170cc75`, so the defect predates
this work. It belongs to the stroke line ABI and is left for its owner.

## Not run

- I2 product pixel matrix against Agg 3.11.2: non-square, sub-quad,
  Upper/Lower, reversed extent, RGBA8 alpha and transparent pixels,
  NaN/Inf/Under/Over/Bad, LUT endpoints, degenerate norm and clip,
  Fill→Image→Stroke interleaving, Text overlay, Surface window.
- Device lifecycle: abort→A retry against a cold renderer, in-flight frame
  reuse, and the 32 MiB budget reject on a real device.
- I3 Release performance matrix at 256², 1024² and 4096².

## Risks

- `prepare.rs` is 502 lines, just over the 500-line review threshold. The
  responsibilities are still one frame's preparation, but it is the first file
  to split if it grows.
- The 32 MiB frame budget means a single 4096² R32Float image is rejected. This
  is a deliberate product limit; the existing 16 MiB pool cannot hold it either.
- The device cases are written but unexecuted, so the encode and recovery paths
  have compile-time evidence and no runtime evidence yet.

## Next step

Run the five ignored device cases under the GPU lock, then the Agg pixel matrix,
then the Release benchmark. The self-check exits 1 until those three items are
DONE with evidence.
