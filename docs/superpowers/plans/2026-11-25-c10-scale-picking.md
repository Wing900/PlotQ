# C10 Scale Picking and Dragging Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Measure and integrate correct stable-ID picking and sparse dragging at 2, 10,000, 100,000 and 1,000,000 points.

**Architecture:** Compare a screen-space linear oracle with a bounded uniform tile index, both returning actual draw-ordered IDs. Cache projected geometry by camera/data/viewport generation, never by pointer position. Generalize the existing window fixture without copying complete snapshots or scanning for source differences on every drag event. Reuse Editor, MotionMailbox, PointRefs and renderer patch APIs.

**Tech Stack:** Existing Rust, f64 Camera3d/DepthOrder, wgpu DX12 and winit; no new dependencies or GPU readback in the interaction core.

**Spec:** `docx/32-c10-native-interaction.md`, C10.6/T3/T4; `reports/c10-closure-readiness.md`. Shared reference implementation is defined in `2026-11-25-c10-shared-references.md`.

## Global Constraints

- Stable data IDs, CPU positions, GPU slots and Painter rank remain distinct.
- Record 1,000,000 actual points; no silent subsampling, viewport shrink or omitted sorting.
- Hold source geometry resident; report source/index/uniform bytes separately.
- First-version dragging remains orthographic screen-plane dragging; reject perspective editing explicitly.
- Keep existing CSV limits unchanged; synthetic scale input has its own explicit CLI path.
- No claimed frame-rate or latency gate has been frozen in the C10 spec; publish measured values and support limits instead of inventing a pass threshold.

## Review Focus

- All points overlapping must preserve draw-order selection without quadratic candidate de-duplication: Task 1.
- Points crossing viewport/tile edges must match the linear oracle: Task 1.
- Cache invalidates on camera, dimensions, data and ordering, including f64 changes with identical f32 encoding: Task 2.
- Drag release/cancel/ack operates on stable identity after source reorder: Task 2.
- Allocation and rebuild costs must remain visible; warm query timing cannot hide a costly first press: Task 3.

---

### Task 1: Pure screen picking and ordered candidates

**Files:** Create `src-core/gx-engine/src/interaction/{screen_index,screen_index_tests}.rs`; modify `interaction/{mod,selection}.rs` and existing candidate tests.

**Interfaces:** `ScreenPoint { id:u64,pixel:[f64;2],rank:u32 }`; radius is a shared finite physical-pixel value per index. `ScreenIndex::build(points:Vec<ScreenPoint>, viewport:[u32;2], radius:f64, cell_pixels:u32, max_bytes:usize)->Result<Self,PickError>` owns its projected cache. `query(pixel:[f64;2])->Result<Vec<u64>,PickError>` returns back-to-front IDs. `linear_pick(points:&[ScreenPoint],pixel:[f64;2],radius:f64)->Vec<u64>` is the independent scan oracle for valid inputs. `PickError::{Invalid,DuplicateId,Budget}`. Admission includes tile entries, cache and worst-case result storage; budget checked before allocation. Overflow or invalid inputs never install a partial index.

- [x] Write failing tests for exact radius/tile/viewport boundaries, nonfinite coordinates, duplicate IDs, zero viewport/cell size, budget rejection, draw rank unrelated to ID/slot and seeded oracle equivalence.
- [x] Run new tests to confirm missing-interface failure.
- [x] Implement index with uniform cells and radius-correct neighboring-cell queries; order all hits by draw rank. Replace quadratic Candidates membership checking with order-preserving set membership; retain its public interface.
- [x] Run unit tests including dense-overlap fixtures and existing selection/owner tests; verify complete candidate lists, no silent truncation.
- [x] Commit pure picker and tests independently.

### Task 2: Scalable window data and sparse dirty slots

**Files:** Modify `examples/native3d_window.rs`, `native3d_window/{picking,picking_tests}.rs`; keep the scene adapter and tests in the existing picking modules.

**Implementation adjustment:** PointScene/SceneError below were proposed private interfaces. Their responsibilities are implemented inside existing Demo (snapshots/map/generation/dirty slots/transactional replacement); no same-named file or exported API is claimed.

**Interfaces:** Add `--picking-points N` for exactly N synthetic owner snapshots, 2..=1,000,000, mutually exclusive with CSV/celebrate. Default `--picking` retains the existing three-point smoke. Host `PointScene` owns snapshots, ID-to-source-slot mapping and scene generation. Interfaces: `new(Vec<Snapshot>)->Result<Self,SceneError>`, `snapshot(id:u64)->Option<Snapshot>`, `install(Snapshot)->Result<(),SceneError>`, `replace(Vec<Snapshot>)->Result<(),SceneError>`, `dirty_slots()->&[usize]`, `clear_dirty()`, `generation()->u64`. `SceneError::{DuplicateId,NonFinite,UnknownId,Budget,GenerationExhausted}` rejects invalid installation before mutation. Business revisions come from the owner; generation is a separate checked host cache counter. Clear dirty slots only after successful upload. It records only changed scatter slots and registered dependent slots. Hover stamps use generation plus camera/order/viewport, without cloning source arrays. Source replacement reconstructs mappings, clears old explicit references and cancels capture. Retain one Editor and one MotionMailbox per scene. Index admission budget is 128 MiB, including documented query scratch/result storage; report other scene storage separately.

- [x] Write failing tests: noncontiguous/reordered IDs remain correct; unchanged cursor plus camera/data/order changes rebuild; pointer-only changes reuse projection; external replacement cancels; sparse patch lists contain only changed slots; perspective capture rejects.
- [x] Generalize the array fixture to dynamic Demo scene storage (PointScene responsibilities); no full clones in scale drag paths, bulk replacement remains explicitly O(N). Preserve protocol and default smoke.
- [x] Integrate actual renderer DepthOrder and explicit diagnostic strategy options `scan`, `tiles32`, `tiles64`. Keep the scan default until Task 3 measurements; no strategy is declared faster before measurement.
- [x] Run core/window/GPU regressions and real small-scene smoke before enabling larger data.
- [x] Commit integrated scalable input path.

### Task 3: Serial performance and real GPU evidence

**Files (implementation result):** CPU fixture/metrics helpers stay in `examples/c10_interaction_probe.rs`, moving/overlap in `c10_interaction_probe/cold.rs`; GPU update/completion uses `examples/c10_drag_probe.rs`. Actual OS trace is separate in the window plan. Report in `reports/c10-scale-picking.md`, accounting tests in `tests/unit/c10_local_upload.rs`.

**Interfaces:** Probe emits machine-readable CSV per size/strategy/workload: cold projection/build and warm pick p50/p95, sampled input-to-submit and input-to-queue-complete p50/p95, sorts, picks, consumed motions, API bytes/writes, buffer/binding creations and retained CPU storage estimates. Use deterministic dispersed/overlap scenes, a fixed 960x720 viewport and a declared diameter held constant across scale comparisons. CPU and offscreen comparisons use three serial batches of 12 warmups +120 measured samples. OS trace has separately declared one-batch 12+120 baselines and final ChecksOnly matrices in the window plan. Compute nearest-rank P50/P95 from sorted samples. Run one benchmark at a time, no concurrent compilation. Preserve user processes and disclose background contention.

- [x] Add failing regression for 1,000,000 points: updating one point writes 32 source bytes and 4,000,000 index bytes after sorting, creates zero buffers/bindings; no-op/invalid patches preserve state.
- [x] Implement bounded probe and run all four sizes for scan/grid, static/camera-changing views and single-point drag. Account for first-press projection/build and worst-case overlap separately; reject over-budget cases explicitly.
- [x] Run real dense GX window interaction smoke, including capture/move/release/owner acceptance and idle stop; label injected coordinates and measured timing endpoints. GPU timestamps or physical-display latency absent from instrumentation stay marked missing.
- [x] Record per-size stable-view recommendations from median warm-query P95 (ties retain scan). Measured adjustment: recommend tiles32 for warm 10k/100k/1M but retain window scan default because moving-camera cold rebuilding is slower; publish both, without a global-optimum claim. Write measurements, memory estimates, actual supported scales and limitations. If million stage fails, preserve failure logs and leave C10 blocked; do not close by removing the row.
- [x] Commit evidence/report and update closure readiness, without marking all C10 complete.

## Completion review

**COMPLETE / declared native v1 domain.** Final 69 scope tests, three scales each with 12 final OS checks, reader prefix tests, lifecycle and soak evidence reviewed. Scene/module placement and strategy adjustments are documented, not represented as exported APIs. Actual OS DPI144, numerical1/1.5/2, unavailable cross-monitor hardware, GPU time/scanout and 35 full-GPU lint diagnostics remain separate.

Final gate: [C10 closure report](../../../reports/c10-native-interaction-closure.md). C09 stays closed; next is C07 using the existing owner protocol.
