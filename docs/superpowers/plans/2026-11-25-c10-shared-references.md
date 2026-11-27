# C10 Explicit Shared References Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the window's hardcoded shared endpoints with an explicit, budgeted data-ID-to-primitive-slot relation usable by future adapters.

**Architecture:** A sparse model registry stores only explicitly registered references; it owns neither authoritative coordinates nor GPU resources. The existing Editor continues to produce one point preview. The window resolves that stable ID to additional line/scatter slots and emits existing sparse patches.

**Tech Stack:** Existing Rust standard library, model/interaction modules, existing SurfaceRenderer patch APIs; no dependencies added.

**Spec:** `docx/32-c10-native-interaction.md`, C10.5 and identity/reference contract; `reports/c10-closure-readiness.md`.

## Global Constraints

- 数据拥有者持权威数据；GX 不静默修改 Python 原始数组。
- 共享端点由接入层显式注册；位置相同不推断共享。
- No mandatory dependency node for each unshared point, ECS, new crate, or Python API.
- IDs remain owner-allocated and session-nonreused; registry removal does not authorize ID reuse.
- Retain per-primitive patch validation; do not claim cross-primitive GPU transactionality.

## Review Focus

- Equal coordinates with different IDs must never acquire accidental links: Task 2 test.
- A primitive slot claimed by another ID rejects replacement without changing previous links: Task 1 test.
- Duplicate references and budget overflow reject the entire registry edit: Task 1 test.
- Removing or replacing references must not leave stale dependent slots: Tasks 1/2 tests.
- Cancel/reject/late confirmation restores only explicit dependents: Task 2 test.

---

### Task 1: Sparse reference registry

**Files:** Create `src-core/gx-engine/src/model/{point_refs,point_refs_tests}.rs`; modify `src-core/gx-engine/src/model/mod.rs`.

**Interfaces:** `PointRef { primitive:u64, kind:PointRefKind, slot:usize }`, `PointRefKind::{Line3d,Scatter3d}`. `PointRefs::new(max_links:usize)`, `replace(id:u64, refs:&[PointRef])->Result<(),PointRefError>`, `get(id:u64)->&[PointRef]`, `remove(id:u64)`, `clear()`, `link_count()->usize`. Primitive IDs are host identities, not GPU handles. `PointRefError::{Duplicate,Claimed,Budget}`. Empty replacement removes links. Registration replaces one ID's complete reference set transactionally. Renderer validates geometry bounds; registry validates ownership, uniqueness and total links.

- [x] Write tests: unregistered ID returns empty; one ID fans out to two primitives; duplicate, claimed slot and max_links+1 reject unchanged; replacement frees old claims; remove is idempotent; clear releases all claims; identical coordinates are outside this API.
- [x] Run `cargo test -p matplotlib-gx-core --offline --lib point_refs`; verify expected compile failure.
- [x] Implement the registry with sparse ordered maps and admission checking before installation.
- [x] Run registry tests and no-GPU core strict Clippy; verify PASS.
- [x] Commit only registry files and this plan's progress.

### Task 2: Replace demo endpoint coupling

**Files:** Modify `src-core/gx-engine/examples/native3d_window/{picking,picking_tests}.rs`; create `reports/c10-shared-references.md`.

**Interfaces:** Demo retains owner IDs 41/42/43. Its direct scatter identity lookup is separate from extra shared references. Explicitly register line primitive identity 1 slots 0/1 to IDs 41/42. Derive line preview values and dirty slots by registry lookup rather than position equality or two hardcoded identity comparisons. Keep owner-side line baseline coordinates so detach freezes the authoritative endpoint and cancel restores it. Update linked baselines when installing an authoritative owner snapshot, from either acknowledgment or external update; previews do not mutate baselines. Demo admission is 1,024 registered links.

- [x] Write tests: one point drives two registered line slots (multi-primitive fanout is covered by the pure registry test); an equal-coordinate unlinked point stays unchanged; unregister prevents later previews; accept/reject/cancel restore correct references. Verify failures against the old hardcoded mapping.
- [x] Wire registry lookups into display/patch construction; retain the three-point fixture and existing owner protocol.
- [x] Run core, window and real GPU local-upload tests plus picking smoke; preserve 32+16 source bytes for the existing single-endpoint example and zero buffer/binding creation.
- [x] Record scope, registry budget, fanout costs and lack of cross-primitive GPU transaction guarantee; commit scoped changes.

## Completion review

**COMPLETE / declared native v1 domain.** Final 69 scope tests, three scales each with 12 final OS checks, reader prefix tests, lifecycle and soak evidence reviewed. Scene/module placement and strategy adjustments are documented, not represented as exported APIs. Actual OS DPI144, numerical1/1.5/2, unavailable cross-monitor hardware, GPU time/scanout and 35 full-GPU lint diagnostics remain separate.

Final gate: [C10 closure report](../../../reports/c10-native-interaction-closure.md). C09 stays closed; next is C07 using the existing owner protocol.
