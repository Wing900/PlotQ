# C07 Mixed Figure Fill Implementation Plan

> **For agentic workers:** Execute task-by-task with native tools, no independent reviewer interface.

**Goal:** Draw resident FillScene meshes with independent transforms in the same Figure transaction as other primitives.
**Architecture:** Add FigureFill/FigureFills authority to existing FigureResources and Fill primitive index. Reuse FillRenderer shared geometry/table storage, upload collector, commit/abort; extend shared preparation with per-request transforms and depthless mode. Preserve legacy Scene prepare/depth/batching API.
**Tech Stack:** Rust/wgpu30, gpu-fill,text; locked/offline with CARGO_INCREMENTAL=0.
**Spec:** reports/c07-fill-target-preparation.md and C07 drawing integration design.

## Global Constraints
- unsafe_code forbid, no dependency/install/baseline changes, preserve old Scene behavior.
- One clear/pass/submit, sample1/4, no ordinary wait/readback.
- No arbitrary rank/geometry/count cap on new depthless route; checked u32/device/storage bounds. Legacy depth65536 rank remains explicitly limited.
- Python fill_between comes after native transaction gates; no premature product claim.

## Review Focus
- Full owner/generation authority, missing/duplicate/unreferenced indices reject before preparing.
- Different fill views/scissors/order cannot be merged across intervening Figure items.
- Stable/style/view-only changes reuse geometry; signed transforms preserve positions.
- Staged failure abort must restore upload validity and cache keys; corrected retry=cold.
- Empty selection, reused slot, scene swap/resize cannot expose stale geometry/params.

## Task 1: Native mixed Fill
**Files:** chart/figure/{fills,mod,types,prepare}.rs; offscreen/{figure_fills,figure,renderer,mod}.rs; fill/{scene,resources/mod}.rs; engine Cargo.toml; tests/unit/c07_figure_fill.rs.
**Interfaces:** FigureFill {handle,transform}; FigureFills {scene,requests}; resources.fills; receipt.fills; FillRenderer::new_for_target and prepare_transformed with FillFrameRequest(handle,transform). Legacy prepare retains global view/depth batching; depthless prepare forces one batch per request to preserve item interleave.
- [x] Write required real-GPU contracts for views/order/residency, authority/empty/resize, partial prepare retry; execute missing-interface red.
- [x] Add authority preflight and shared renderer independent transforms, checked scene slots and no depthless rank/128MiB ceilings.
- [x] Wire shared FrameUploads prepare before flush, ordered encode, post-submit commit/error abort.
- [x] Execute sample1/4 gate, legacy Fill3CPU+4explicitGPU, Figure/Image/Marker regressions and all-features compile; scoped lint observations separate.
- [x] Archive raw/source hashes, report capability checkpoint and selective commit.

## Task 2: Official fill_between adapter (executed in linked standard-fill-between plan)
Rust-owned paths/mesh session and typed descriptors, official FillBetweenPolyCollection.get_paths identity/set_data semantics, simple polygons and explicit self-intersection/degenerate domain, standard face style without edge/hatch/cmap; product real-wheel red/green, prior catalogs, example inspection and Edge. Keep official where/interpolate/step geometry as authority. Separate plan after mesh domain audit; no fake public API or Python per-vertex loops.

## Executed checkpoint

Native mixed Fill4 real GPU /Figure12/Image7/Marker5, legacy3CPU+4explicit gpu-fill GPU (combined features5) PASS. Standard exact FillBetweenPolyCollection8 required wheel GPU methods PASS, same artifact12imshow+7imageABI/9scatter/9bar/36drawing/15collectionABI/36binding PASS. Separate render-only8 PASS with optional marker subcase absent, no skipped methods. Inventories unchanged after all gates. all-features/gpu-only and scoped bridge scatter/render strict lint pass; core combined strict library FAIL34 diagnostics in unchanged paths, no same-feature HEAD control. Source/log/artifact hashes and bounded report reports/c07-standard-fill-between.md archived. Example generated, image attachment returned but model rendering unavailable, Edge opened for human viewing; no human visual acceptance claim. No full C07/fidelity/performance/3D/window/export closure. Incremental disabled; build~3.5GiB, D~26GiB available.
