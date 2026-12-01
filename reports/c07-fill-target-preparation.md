# C07 Fill Figure Target Preparation

**Status: NATIVE_FILL_TARGET_PREPARATION_PASS. Native mixed Figure Fill and Python fill_between remain unconnected.**

## Implemented

Internal Fill Pipeline gains `new_for_target(device, format, Option<depth>, sample_count)` and a shared builder. `Pipeline::new` retains Rgba8Unorm, Depth32Float Less+write and legacy sample count via the same builder. None-depth target follows actual pass order; sample_count is honored exactly and sample3 is rejected through wgpu validation. Layout/16B vertex/48B artist descriptor/16B viewport ABI unchanged.

Legacy fs_main retains straight authored encoded RGB multiplied by alpha. New fs_linear decodes straight authored sRGB into linear light and premultiplies once; the sRGB attachment performs output transfer. This differs from Image's already-premultiplied texture input, so Image's unpremultiply conversion was not blindly copied. Vertex mapping, mesh, triangulation, storage, upload, Scene coordination and geometry budgets unchanged.

## Evidence

- Red compilation:2 missing `Pipeline::new_for_target` errors, preserved raw log. No fictitious runtime red.
- **2 explicit hardware tests PASS**, sample1 and sample4, Intel Iris Xe/DX12 driver31.0.101.4502. Actual optional resolve target, color-only pass, real buffers/bindings and explicit readback.
- Opaque128gray ->128; half-alpha128gray over white≈205, over red≈205,93,93 (RGB tolerance2); alpha0 magenta leaves background; outside quad clear; alpha255 result. Reversed draw order with deliberate z0.1/0.9 yields final red and confirms no-depth ordering. Center pixel lies on shared triangle diagonal; alpha checks also reject repeated triangle-edge contribution there.
- Legacy gpu_fill_contract **3CPU PASS**,4 default ignored; **4 explicitly executed GPU PASS**.
- Existing mixed Figure hardware gates **Figure12/Image7/Marker5 PASS** with gpu-fill,gpu-image,gpu-marker,text features. They contain no new FigurePrimitive::Fill and do not certify mixed Fill integration.
- `cargo check --all-features` PASS. Full-core strict lint not rerun; previous open diagnostics remain. gpu-fill-only build warns existing unreachable match/unused scene token; lib tests also existing unused upload helpers. No new production allow.
- Filtered `--lib render::primitives::fill` ran **0CPU /2 ignored**; this log is not counted as extra CPU acceptance. Explicit target2 methods above really executed separately.

Raw logs output/c07-fill-target unchanged; reports/c07-data/fill-target-* text archives normalize trailing whitespace/final blank lines only. Evidence records precommit HEAD2eee4e2+dirty source hashes; no clean-source/wheel claim. Native self-review only, no independent reviewer interface.

## FillBetween audit and remaining work

Official Matplotlib3.11.2 `FillBetweenPolyCollection` creates official paths for where/interpolate/step; `set_data` performs unit processing/_make_verts then set_verts. Future adapter must retain those paths as authority, including multi-region and degenerate cases; do not reconstruct user curves or loop user vertices in Python.

Current FillRenderer has one global transform,128MiB geometry ceiling and65536 depth-rank restriction. Before Python exposure, support independent Figure transforms and shared prepare/abort/commit semantics, remove inherited arbitrary geometry/rank ceilings from the depthless Figure path in favor of checked integer/device/memory budgets, and pin simple polygon/self-intersection/holes domain against the existing earcut mesh contract. This checkpoint does not alter those old restrictions or claim they meet the new public domain.

No Python wheel rebuild or fake fill_between demo. Previous imshow delivery artifact/example preserved. Required3D, output/window/interaction, broader2D, general fidelity/performance/OOM/saturation remain open. C09/C10 declarations unchanged.

## Disk-conscious execution

User approved development after deleting ~22GB old Rust compilation artifacts. This round all cargo commands used `CARGO_INCREMENTAL=0`; rebuild initially~1GB (later feature test artifacts add some), available D space remained~28GB. No project-wide cache policy/config changed and no dependencies downloaded/installed. Python environments, old raw logs, wheels and unrelated experiment retained.

```bash
CARGO_INCREMENTAL=0 cargo test -p matplotlib-gx-core --features gpu-fill --lib depthless_fill_target --locked --offline -- --ignored --test-threads=1 --nocapture
CARGO_INCREMENTAL=0 cargo test -p matplotlib-gx-core --features gpu-fill --test gpu_fill_contract --locked --offline -- --ignored --test-threads=1
```
