# C09 Native 3D Finish Implementation Plan

> **For agentic workers:** Use executing-plans. Steps use checkboxes for tracking.

**Goal:** Ship a complete interactive GX-native 3D chart.

**Architecture:** Resident opaque indexed mesh with GPU depth; existing lines and scatter as overlays in the first mixed frame. Reuse the same camera and primitives when adding the interactive host.

**Tech Stack:** Rust, wgpu, WGSL.

**Spec:** [C09](../../../docx/13-native-3d-compatibility-plan.md) for module scope; native output supersedes Agg pixel and permutation parity per product decision.

## Global Constraints

No Agg runtime; no camera-time geometry uploads; do not claim shared depth for overlays or transparent surfaces. Keep existing experimental APIs intact.

## Review Focus

Reject invalid indices without replacing a valid mesh. Validate projection, depth independent of submission order, MSAA, and a mixed frame that preserves mesh pixels.

- [x] `set_mesh3d(&[Mesh3dVertex], &[u32])`: install opaque mesh resident buffers. `draw_scene3d(Camera3dRequest)` draws active mesh plus linear scatter and stroke. Verified `native_mesh3d_depth_and_mixed_frame` in `gpu_scatter3d_contract` on DX12.
- [ ] Add 3D axes, grid, tick/label projection, then one native drag/zoom demo with a surface and overlays.
- [ ] Connect data updates and Python entry, add complete-scene GPU timing and lifecycle validation.
