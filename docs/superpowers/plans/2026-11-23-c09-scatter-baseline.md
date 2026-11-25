# C09 Scatter Baseline Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Measure an index-cached CPU f64 ordering and GPU circle-draw baseline.

**Architecture:** A device-independent depth-order cache accepts fixed points and compares camera depth rows. A Rust DX12 example uploads source points once and uses the sorted IDs for GPU vertex pulling. Explicitly experimental; no changes to the official Painter contract.

**Tech Stack:** Rust, wgpu 30, WGSL, Windows DX12.

**Spec:** [C09](../../../docx/13-native-3d-compatibility-plan.md).

## Global Constraints

No Python/readback in timing. Circle-only, opaque; use depth descending and source ID descending for repeated depth, as a diagnostic rule only. No depth shading, official mask clipping, NumPy exact ties, artist ordering, or product API claims.

## Review Focus

Invalid points and w, exact cache hits, camera changes, overlapping source colors, stationary/rotating timing.

- [x] Add `solve/scatter3d.rs`: `DepthOrder::new` owns finite source positions; `update` returns `Option<bool>` (invalid camera / cached / rebuilt via `None / Some(false) / Some(true)`); `indices` returns `&[u32]`. Test near ties, cache reuse and invalid w.
- [x] Add `examples/scatter3d_probe.rs` and shader. Reuse circle distance, test two coincident differently colored points whose depth order reverses, then run 10k/100k. Report p50/p95 and index upload bytes.

## Follow-up: unique cloud and translucent overlap

- [x] Use a deterministic non-repeating cloud in the same 10k/100k benchmark; preserve static cache assertions.
- [x] Freeze a two-marker Agg overlap witness at two azimuths. Feed official permutations into the GX probe and compare the center pixel; run the CPU permutation separately and require the same pixel.
- [x] Record three DX12 release runs and distinguish timing headroom from full compatibility.

## Offscreen integration

- [x] Add resident point/color buffers and index-driven circle pipeline; keep source geometry unchanged per draw.
- [x] Add explicit experimental offscreen set/draw/remove API; reuse target, clear, resolve and completion.
- [x] Verify tied overlap, A/B camera, cache, replacement, and dense translucent timings on DX12. Keep official tie compatibility open.

## Agg timing peer

- [x] Add `tools/c09_scatter3d_agg_probe.py` for pinned Agg at 512×512, 8 px circles, no AA/edges/depthshade/axes, same seeded positions and camera trajectory. Assert display transform and hash ordered f64 XYZ on both sides.
- [x] Run three pairs, alternate engine order, log p50/p95 and check 100k GX tail. Record raster/alpha semantic differences separately and keep off formal ranking.

## Official equal-depth overlap witness

- [x] Generate pinned Agg permutations for 2 coincident points and 32 coincident-in-projection points in two depth classes. Two colored alpha-0.5 markers isolate the visible tie permutation.
- [x] In `tests/unit/gpu_scatter3d.rs`, compare GX source ordering with a diagnostic copy reversed from the official permutation. Use the same linear blend pipeline for both and check channels with separate Agg quantization.
