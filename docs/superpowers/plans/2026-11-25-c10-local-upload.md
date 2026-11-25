# C10 Local Geometry Upload Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Update fixed-topology resident 3D point records in place, with measured writes and resource creation counters, then use this route in the picking window.

**Architecture:** Validate complete sparse patches before writing. Keep the original anchor and GPU bindings; source buffers gain COPY_DST and retained encoded records for no-op detection. DepthOrder supports one source position replacement and invalidates its sort cache. Renderer lifetime counters retain retired-resource totals; backend routes share the primitive implementation.

**Tech Stack:** Rust, existing wgpu/DX12, no added dependencies.

**Spec:** `docx/32-c10-native-interaction.md` C10.5

## Global Constraints

- Rust 核心不依赖 winit、Python 或同步 GPU 回读。
- 数据身份、CPU 数组位置、GPU 存储位置与 Painter 顺序分离。
- 更新接口中的 usize 是当前 resident 槽位；拥有者稳定 ID 的映射留在接入层。
- 首轮数值实验使用正交相机，透视支持须另验。
- 不只报有效坐标载荷：单独记录 source/index/uniform bytes、上传调用、buffer/bind-group 创建及排序重算。

## Review Focus

- Entire patch validation precedes writes; duplicate/out-of-range slots and nonfinite/unrepresentable records cannot partially modify source or sort state.
- Editing source slot zero must keep the fixed anchor; compare output against freshly rebuilt geometry.
- Color-only patches must preserve depth cache; xyz patches invalidate it even if f32 encoded values round to the same bytes.
- No-op patches must perform zero source writes; replacing/retiring resources must not reset lifetime counters.
- Uniform and resize adapter work must be counted separately; these counters cover only data line/scatter, exclude targets, axes/grid/mesh/text, device-internal staging and driver memory.

---

### Task 1: Statistics contract and failing GPU tests

**Files:** Create `src-core/gx-engine/src/render/core/diagnostics/transfer3d.rs`; modify `render/core/diagnostics/mod.rs`, `render/mod.rs`, `tests/unit/gpu_scatter3d.rs`.

**Interfaces:** `Transfer3dStats` exposes cumulative bytes and calls for source/index/uniform uploads, buffer/bind-group creation counts and sort rebuild count. Additive totals include create_buffer_init data; queue writes count submitted API byte slices, not PCIe/driver allocation. Both renderers expose `update_scatter3d_points(&[(usize,Scatter3dPoint)])`, `update_line3d_points(&[(usize,[f64;3])])`, `scatter3d_transfer_stats()`, `line3d_transfer_stats()`.

- [x] Add ignored real-GPU contract covering fixed-anchor updates, no-op/color-only edits, rollback on invalid multi-patch, sorted overlap pixel change and equality with rebuilt images at 1x/4x MSAA.
- [x] Compile test before implementation; confirm missing update/stat interfaces fail.

### Task 2: Resident patches, ordering and cumulative counters

**Files:** Modify `solve/scatter3d.rs`, `render/primitives/scatter3d/mod.rs`, `render/projection3d/mod.rs`, `render/primitives/stroke/projected3d/mod.rs`, both `backends/{surface,offscreen}/{scatter3d,line3d or scene3d}.rs`.

**Interfaces:** `DepthOrder::set_point(index,xyz)->Option<bool>` validates and invalidates camera stamp only on changed f64 position. Primitive sparse patches validate all encoded records and unique indices first. Surface/offscreen lifetime counters include old replaced/removed resources; resize records retired line draw adapters, retaining source bindings.

- [x] Implement statistics and sparse patches, preserving fixed anchors and linear/encoded blend mode.
- [x] Add pure DepthOrder tests for invalid/no-op updates and stable source slots.
- [x] Run GPU tests; assert exact bytes/calls and zero resource creations for updates, including a 100k-point one-point update. Geometry update may upload the full sorted index array; report that cost explicitly.
- [x] Verify stats on remove/replacement and resize without resetting history.

### Task 3: Window integration and review

**Files:** Modify `examples/native3d_window/picking.rs`; create `reports/c10-local-upload.md`; update C10 status and this checklist.

**Interfaces:** First Demo upload installs collections. Subsequent uploads diff display records and map explicit line endpoint IDs to resident slots, using only sparse renderer methods. Shadow display state is example-local, bounded to three points/two endpoints. Smoke asserts per-drag 32 scatter +16 line source bytes, no buffer/binding creation; logs index/uniform work separately.

- [x] Run window tests, actual DX12 smoke, all-features check and existing camera/GPU regressions.
- [x] Record CPU cache overhead (retained encoded records: scatter32N, line16N bytes excluding Vec overhead and sort state), counter scope and missing end-to-end latency/driver-memory/large-scale picking evidence.
- [x] Commit scoped changes only; keep unrelated experiments and active user demo untouched.
