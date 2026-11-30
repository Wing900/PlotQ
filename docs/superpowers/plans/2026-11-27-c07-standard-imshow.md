# C07 Standard imshow Implementation Plan

> **For agentic workers:** Execute task-by-task with native tools; no independent reviewer interface.

**Goal:** Support official Axes.imshow/AxesImage through Rust-owned ImageScene and the ordered GPU Figure.
**Architecture:** Extend render with gpu-image and an owned ImageSession with monotonic IDs/revision checks. Exact AxesImage adapter validates supported official semantics, copies image payload only on data identity changes and samples only the small official colormap LUT on style checks. Typed image descriptors borrow session authority for native mixed Figure draw.
**Tech Stack:** Existing PyO3/numpy/wgpu/Matplotlib3.11.2, locked/offline maturin wheel; no new dependency/install.
**Spec:** reports/c07-mixed-figure-images.md and C07 integration design.

## Global Constraints
- Official objects/return/setters, no user pixel loop in Python, no Agg product fallback, no manual sync API.
- Rust owns straight input converted to legacy encoded-premultiplied bytes; scalar f32 norm/LUT on GPU. Default sample4, one ordered pass/submit, no draw readback/wait.
- First profile: nonempty finite scalar numeric2D represented as f32 (exact Normalize, finite representable norm bounds, LUT2..4096), or uint8 RGB/RGBA; nearest only, scalar alpha, Upper/Lower origin, finite signed extent, axis-aligned affine, rectangular clip, official aspect/limits. Other profiles explicitly reject.
- Remove inherited65536 image-slot cap; checked integer/allocation and explicit optional session byte/count budgets only. Existing residency256 remains eviction.
- Do not alter baseline/system environments, install/download, C09/C10 or unrelated experiment.

## Review Focus
- NumPy negative/zero/Fortran/noncontiguous strides/read-only, invalid dtype/mask/channel/nonfinite and detached snapshots (boundary gate).
- Data setter identity vs style/view changes, accepted CPU bytes vs GPU bytes (product residency gate).
- Authority mismatch/closed/repeated descriptors and optimistic conflict cannot silently replace ownership (boundary/product gate).
- Official origin/extent/axis reversal/texel centers and independent/shared axes, one DPI scaling (product pixel gate).
- Failed visible input keeps pixels; resized semantic failure invalidates old pixels; hidden/remove/clear/close release semantics (product lifecycle gate).

## Task 1: Owned image ABI and official adapter
**Files:** gx-python/src/images.rs, rendering.rs, lib.rs, Cargo.toml; engine image/scene.rs; frontend/artists/axesimage.py, backend.py, semantics.py; _native.pyi; tests/python/test_imshow_c07_product.py and test_image_c07_boundary.py; tools/c07_drawing_check.py.
**Interfaces:** ImageSession.create_image(data,config)->id; set_data(id,expected_revision,data)->info; set_style(id,expected_revision,config)->info; info/snapshot/remove_image/close/stats. Config origin/norm(vmin,vmax,clip)/lut straightRGBA uint8(N+3,4). FigureRenderer.bind_images; description.images plus kind=image/id/ranges/extent/alpha/clip; image_matrix_bytes/lut_bytes/params_bytes/upload_bytes/draw_calls receipt.
- [x] Add real wheel product/boundary tests, capture old wheel missing-image-feature red.
- [x] Implement checked owned ABI and remove fixed native slot cap, preserving old handle semantics.
- [x] Implement authority bridge and official adapter; validate before sync; stage image requests into existing shared FigureResources.
- [x] Add exact required --images catalog and typed stubs.
- [x] Fresh locked/offline scatter wheel, mandatory image/boundary gates plus existing36drawing/9scatter/9bar/15collections/36binding; baseline inventories unchanged.
- [x] Native mixed Image7/legacy Image28CPU5GPU, all-features check and scoped Python strict lint; distinguish full-core lint.
- [x] Generate real official imshow example via wheel, inspect image, open Edge, archive raw logs/source/artifact hashes and bounded report, selective commit.

Native self-review only. Low-alpha premultiplied8-bit storage precision, mask/nonfinite support, arbitrary normalization/interpolation and full Agg parity remain separate gates.

## Executed checkpoint

STANDARD_IMSHOW_FIRST_PROFILE_PASS. Delivery scatter wheel12 required GPU product+7 owned image ABI /36 drawing/9scatter/9bar/15collection/36binding PASS, zero skips and inventories unchanged. Separate render-only wheel12+7 PASS. Native mixedImage7/legacy28CPU+5 explicitGPU, core all-features and scoped bridge scatter/render strict lint PASS. Core full strict lint remains previous open finding, not rerun here.12 identities plus7 boundary identities enforced by --images checker, including extracted.pyd path. Original11-pass checker exit1 retained: deprecated fixture warnings interrupted exact unittest transcript; official with_extremes fixes fixture, checker not weakened. Custom Colorizer/cmap guard added and runtime-tested. Example1080x480 inspected, matching delivery pixel hash; Edge opened both frames. Raw/source/artifact evidence and bounded report reports/c07-standard-imshow.md archived; no independent review/fullfidelity/performance/C07 closure claim.
