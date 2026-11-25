# C09 Scatter Explicit Order Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans.

**Goal:** Replay upstream Painter permutations on the resident offscreen collection.

**Architecture:** Add an orthographic experimental explicit-order entry. Validate full permutations before GPU writes. Track GPU index ownership independently from the CPU camera cache.

**Tech Stack:** Rust, wgpu/DX12, Matplotlib 3.11.2 / NumPy 2.5.4 oracle.

**Spec:** [C09](../../../docx/13-native-3d-compatibility-plan.md).

## Global Constraints

No automatic Python fallback, source reupload, or new dependency; retain the existing automatic tie policy. No masking, perspective override or blend parity claims.

## Review Focus

Wrong length, duplicate ID, out-of-range ID, repeated explicit order, and return to automatic order on the same camera.

- [x] `ResidentScatter::prepare`: accept optional validated full index array; cache identical explicit order; force auto reupload after override.
- [x] `OffscreenRenderer::draw_scatter3d_ordered`: expose orthographic entry; retain shared clear, submit and receipt.
- [x] Validate official same-source 32-point replay and rejection/restore on DX12.
