# C09.2 Resident Segment Projection Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Validate resident 3D point projection, finite breaks and a homogeneous w guard on DX12 before handing segments to Stroke.

**Architecture:** Projection owns a fixed data anchor and the storage/uniform ABI; callers own the command encoder and submission. Each source edge has one deterministic output slot including visibility and original-endpoint flags. The output remains GPU resident; diagnostic tests alone copy it out.

**Tech Stack:** Rust f64, wgpu 30, WGSL, DX12.

**Spec:** [C09](../../../docx/13-native-3d-compatibility-plan.md), C09.2.

## Global Constraints

Keep 2D stroke math intact. Subtract the fixed data anchor in f64 before encoding positions; compose the camera relative to that anchor with f64 arithmetic. w guard is not a general viewport/Matplotlib clip policy. No implicit readback or submit.

## Review Focus

NaN breaks, both endpoints behind the guard, one endpoint behind, degenerate input, large translation and A→B→A camera changes. Test on a physical DX12 adapter; report unavailability explicitly.

## Task 1: Resident projection boundary

- [x] `render/projection3d/mod.rs`: implement `ResidentSegments::new`, `write_camera`, `encode` and `output`; separate fixed point upload from frame uniform update. Check buffer and workgroup limits before allocating.
- [x] `render/projection3d/segments.wgsl`: map source edges to output slots, clip at explicit `min_w` before divide and retain original-endpoint flags.
- [x] `tests/unit/gpu_projection3d.rs`: read output explicitly in the test, compare with a f64 camera oracle for finite points; require zero output across NaN, correct clipping and rotation without recreating geometry. Run `cargo test -p matplotlib-gx-core --offline --features gpu --test gpu_projection3d_contract -- --ignored`.

## Follow-up integration gate

The current Stroke input is a 2D point array plus run IDs, not clipped segment slots. Add a dedicated adapter preserving the retained endpoint flags, visible-run adjacency and cap/join semantics before validating output pixels. Do not call the projection-only slice a rendered 3D line or put it on the end-to-end leaderboard.

## Validation receipt

The explicit GPU contract passed on Intel Iris Xe, DX12 (driver 31.0.101.4502). It checks both crossing directions, rejection behind the w guard, NaN breaks, a 1e12 offset and a same-buffer A→B→A camera replay against the f64 oracle. This is a diagnostic readback test, not a timing result. Per-edge compute currently transforms both endpoints; a shared per-point transform pass requires its own timing comparison.

## Task 2: First pixel through existing Stroke

- [x] `render/primitives/stroke/projected3d`: compact source-order visible edge slots into points and run IDs on GPU. Shared endpoints join only if both endpoint-retention flags are set. First slice bounds the single-workgroup compaction and uses opaque butt-cap miter/bevel stroke; other styles explicitly reject.
- [x] Use the existing 2D segment/join pipelines and uniform ABI. The caller owns the render pass, clear and submission; the adapter must not map any intermediate buffer.
- [x] Add a DX12 pixel contract for connected corners, NaN gaps and a clipped endpoint. Keep the leaderboard closed until the production frame route and performance workload are wired.

DX12 first-pixel contract passed on Intel Iris Xe: corner across the 64-edge boundary, NaN gap and butt termination at the w cut. Current prototype uses a bounded single-workgroup scan and expands the full compacted-buffer capacity. Degenerate projected edges are dropped and split the run in this slice. No production frame wiring or leaderboard timing yet.

## Task 3: Scale visible-run compaction

- [x] `projected3d/compact.wgsl`: independently scan each 128-edge block, scan block totals, then scatter compact points and monotone run IDs in parallel. Generate one four-word indirect draw record shared by both stroke passes. Clear only the run sentinel immediately after the last node.
- [x] `projected3d/mod.rs`: bind scratch and indirect buffers, check capacity, encode the three stages before the existing Stroke draw. Keep the production path readback-free.
- [x] `tests/unit/gpu_projection3d.rs`: cross a block boundary and a block-prefix chunk boundary in the pixel contract; exercise a second all-invisible frame to catch stale draw counts. Rerun DX12 and 2D regressions.
- [x] Run the same GX/Agg benchmark at 4k/10k/100k, recording separate host frame latency and nominal requested buffer bytes; keep original workload as the 4k control.

## Task 4: Offscreen product entry

- [x] Add renderer-owned one-line state with explicit replacement/removal; cache GPU pipelines independently. Rejected replacement leaves the active line intact.
- [x] Submit projection, compaction and stroke through the retained target, single clear/resolve and standard completion/readback APIs; return a frame receipt.
- [x] Verify A→B→A, failed replacement, removal, MSAA resolve and replacement through the same public entry. Move the release probe to the product entry and run paired 4k/100k. Keep unsupported surface, axes, Python and mixed frames out of acceptance scope.

## Task 5: Controlled 4k A/B

- [x] Restore the original single-workgroup/direct-draw variant behind `test-hooks` only, through the same offscreen frame entry and resident buffers.
- [x] Add a release probe that checks matching pixels outside timing, alternates order at each angle, and reports each path's p50/p95 over three batches.
- [x] Record evidence; leave production selection unchanged absent a repeatable improvement.
