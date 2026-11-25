# C10 Window Protocol Integration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver a device-independent edit protocol consumed by a real GX window, with delayed owner replies, corrected coordinates and overlapped-point cycling.

**Architecture:** `interaction` validates previews and owner snapshots without mutating source data. The example owns data, schedules delayed replies and adapts projected point hits to the same `DepthOrder` used by scatter rendering. Window events cancel edits and invalidate selection when the view changes.

**Tech Stack:** Rust, existing winit/wgpu/DX12; no added dependencies or Python bindings.

**Spec:** `docx/32-c10-native-interaction.md`

## Global Constraints

- Rust 核心不依赖 winit、Python 或同步 GPU 回读。
- 首版同一编辑器最多一个进行中或待确认的编辑。
- 数据身份、CPU 数组位置、GPU 存储位置与 Painter 顺序分离。
- 数据拥有者持权威数据；GX 可保存显示快照及稀疏编辑预览，无权静默修改 Python 原始数组。
- 首轮数值实验使用正交相机，透视支持须另验。

## Review Focus

- Unknown or cancelled replies preserve a newer capture/request.
- Owner correction must include a finite authoritative snapshot with matching stable identity and a newer revision; core never invents owner revisions.
- Resize/DPI/focus loss invalidate hover and drag; pending edits lock camera and block Space rotation.
- Hit order follows actual `DepthOrder`, including equal depths, rather than a second tie policy.
- Candidate cycling survives a click with unchanged pointer/view/data; moving camera or data invalidates it.

---

### Task 1: Device-independent protocol and selection

**Files:** Create `src-core/gx-engine/src/interaction/{mod.rs,edit.rs,selection.rs,tests.rs}`; modify `src-core/gx-engine/src/lib.rs`.

**Interfaces:** `Snapshot {id:u64,revision:u64,xyz:[f64;3]}`, `Proposal {request:u64,base:Snapshot,xyz:[f64;3]}`, `Reply::{Accept(Snapshot),Reject}`, `Resolution::{Accepted(Snapshot),Rejected,Stale,Deleted,Ignored,Invalid}`. `Editor::{begin,motion,preview,phase,release,cancel,invalidate,resolve}`; `resolve(request:u64,current:Option<Snapshot>,reply:Reply)->Resolution` returns accepted owner state without mutating data. `Candidates::{new,selected,cycle}` receives stable IDs in actual back-to-front draw order.

- [x] Add tests before module creation; `cargo test -p matplotlib-gx-core --offline --lib interaction` must fail due to missing modules/types.
- [x] Implement finite-value checks, monotonic request IDs, request-matched resolution and conservative external-snapshot invalidation; document session lifetime/ID nonreuse.
- [x] Tests cover pending blocking, corrected snapshots, rejected/invalid/stale/deleted replies, duplicate/late replies, revision and request exhaustion, invalidation and empty/duplicate candidates.
- [x] Run the same command; all interaction tests must pass without GPU features.

### Task 2: Delayed owner and actual projected overlap in the window

**Files:** Modify `examples/native3d_window/picking.rs` and `examples/native3d_window.rs`.

**Interfaces:** `Demo` consumes the core protocol; stable IDs 41/42/43 map explicitly to source positions. `release_at(now:Instant)` enqueues a reply after 600 ms; `tick(now:Instant)->bool` resolves due replies. Modes A/D/C accept/reject/correct (owner clamps Z=0). `hover(camera,size,pixel)` projects points and uses `DepthOrder`; `cycle()` chooses another candidate; O creates an overlap scene by moving C along the current orthographic viewing ray through A. Shared line endpoint A references the same explicit ID as the point. Rendering still uses whole-collection replacement, clearly recorded.

- [x] Add deterministic tests for exact timer boundary, pending preview, corrected accept, reject, stale/late result, projected overlap ordering and cycling, off-center upward drag.
- [x] Implement adapter and delayed queue; ignore cancelled replies, apply accepted snapshots only when protocol returns Accepted.
- [x] Wire ticks before draw; wire hover/Tab/O/C; block camera/spin while active, invalidate candidates on view/data changes and cancel on Resize/DPI/focus loss/close.
- [x] Run example tests and real DX12 `--picking --smoke`; exercise all major states with actual frame submissions. Save logs.

### Task 3: Regression, review and evidence

**Files:** Create `reports/c10-window-protocol.md`; update `docx/32-c10-native-interaction.md` status and this checklist.

- [x] Run all-features check, camera/GPU contracts and both featureless interaction and example tests.
- [x] Review viewport sign, source ownership, actual draw-order/tie policy and stale-request paths; fix test gaps before marking done.
- [x] Record exact test counts and absent local-upload, million-point, Python and latency evidence. Do not declare C10 complete.
- [x] Commit scoped changes only; leave historical text experiments untouched.
