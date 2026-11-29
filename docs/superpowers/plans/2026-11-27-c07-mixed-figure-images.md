# C07 Mixed Figure Images Implementation Plan

> **For agentic workers:** Execute task-by-task using available native tools; no subagent/reviewer interface is available.

**Goal:** Draw native resident ImageScene images in the same ordered Figure pass and upload transaction as Rect/Stroke/Text/Marker.
**Architecture:** Preserve FigureFrame literals and existing entrypoints. Add optional authorities through FigureResources plus independent FigureImage(handle, draw, transform) requests. Preflight identity/coverage/clip and prepare all image uploads through the stroke plan's shared FrameUploads before compute flush. Reuse ImageRenderer revisions/abort/commit and new depthless sRGB factory, isolated from legacy depth scene renderer.
**Tech Stack:** Rust/wgpu30, gpu-image feature; locked/offline existing dependencies.
**Spec:** reports/c07-image-target-preparation.md; docs/superpowers/plans/2026-11-27-c07-python-drawing-integration.md.

## Global Constraints
- unsafe_code forbid; no install/dependency/system Python change, no Python pixel loops/Agg fallback.
- One clear/pass/submit, sample1/4 resolve; ordinary draw has no wait/readback.
- Existing Figure APIs/literals and legacy Image Scene contracts remain valid. No artificial image-count cap.
- Python imshow remains unsupported until separate owned ABI/adapter gates pass.

## Review Focus
- Missing/foreign/stale/duplicate/unreferenced image authority rejects before submission (test authority method).
- Independent transforms, reversed views/origins and draw clip intersect item clip (test ordered residency method).
- Same cached uniform cannot serve two draws of one image handle: reject duplicates (test authority method).
- Partial prepare failure leaves pixels unchanged; abort invalidates speculative params/data/LUT, retry equals cold (test rollback method).
- Empty selection, scene swap, resize and stable/style/data changes cannot publish stale pixels (test lifecycle method).

## Task 1: Native mixed Figure image gate
**Files:** chart/figure/{types,prepare,mod,images}.rs; offscreen/{figure,figure_images,renderer,mod}.rs; primitives/image/prepare.rs; tests/unit/c07_figure_image.rs; Cargo.toml.
**Interfaces:** FigureImage {handle:ImageHandle, draw:ImageDraw, transform:LinearTransform}; FigureImages {scene:&ImageScene,requests:&[FigureImage]}; FigureResources::default() optional image/marker authority; OffscreenRenderer::draw_figure_with_resources(frame,service,resources)->Result<FigureFrameReceipt,RenderError>; receipt.images:Option<ImageStats>. ImageRenderer::new_for_target(device,format,depth,samples).
- [x] Write mandatory real GPU integration tests and register cfg gpu-image,text target.
- [x] Execute tests to capture missing-interface red.
- [x] Implement typed authority preflight and additive entrypoint; preserve old entrypoints forwarding absent image authority.
- [x] Prepare/encode/abort/commit images using shared collector, metadata scissors intersected with draw clip, global counters from shared upload collector where available.
- [x] Run sample1/4 integration gate, legacy image28 CPU/5 explicit GPU, Figure12/mixedMarker5/selection3, target2 GPU; feature compile checks and scoped Python lint.
- [x] Self-review source/error paths; archive raw logs and precommit source hashes, update bounded capability report; selective commit.

No Python wheel or official AxesImage product acceptance in this task. Text+image failure cross-product, device loss/OOM and saturation stay open unless explicitly tested.

## Executed checkpoint

7 combined-feature mandatory GPU methods /6 image-only PASS. Legacy28 CPU+5 explicit GPU, Image40 library CPU+2 explicit target GPU, Figure12/mixedMarker5/selection3/recovery4 PASS. all-features/gpu-only check and bridge scatter strict scoped lint PASS; core all-target strict lint FAIL34 library/71 lib-test diagnostics outside modified production files, no same-feature HEAD control. Missing-interface red included fixture compile mistakes; genuine reverse-view and omitted-LUT failures separately preserved. Both corrected; signed-view2x2 spatial matrix and all-five-primitives cold retry pass at sample1/4. No Python image ABI/wheel/product support. Existing ImageScene65536-slot cap found; remove before Python image-session exposure. reports/c07-mixed-figure-images.md and reports/c07-data/mixed-images-evidence.json preserve bounded evidence.
