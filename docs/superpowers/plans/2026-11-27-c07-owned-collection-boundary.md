# C07 Owned Collection NumPy Boundary Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Native execution is already authorized; this harness has no independent reviewer interface.

**Goal:** Add a private, tested NumPy boundary owning MarkerScene collections without exposing Python scatter yet.

**Architecture:** New optional `scatter = [render, core/gpu-marker]` feature exports CollectionSession only. Reuse native MarkerScene as sole coordinate owner; session maps monotonic local IDs to full handles, lifecycle and accounting. Separate offset/style/geometry setters each have optimistic expected-revision checks and atomic refusal, with no claim of combined multi-setter transaction. Existing render ABI remains unchanged.

**Tech Stack:** Rust/PyO3 0.30.1/rust-numpy0.30.0, existing CPython3.12.1/NumPy2.5.4. Locked offline build, existing environments only.

**Spec:** reports/c07-mixed-figure-marker.md; reports/c07-2d-capability-map.md

## Global Constraints

- No new dependencies/downloads, no system/baseline installation or unsafe changes.
- No Python point loop, no Agg product fallback; standard PathCollection integration deferred.
- No default collection/point caps; optional explicit budgets, integer overflow checked.
- Circle/square only, scalar nonnegative area size, positive DPI, uniform native u8 RGBA face/edge, finite offsets; reject unsupported shapes/nonfinites explicitly.
- Stats accepted_data_bytes count16N successful incoming payload, not physical copies/GPU upload bytes.
- Preserve unrelated experiments and legacy default/render feature behavior.

## Review Focus

- Wrong dtype/rank/endian and arbitrary strides: reject incompatible arrays, accept strided float64(N,2).
- Failed updates/conflicting revisions: preserve metadata, points and accepted bytes.
- External input/snapshot mutation: never changes Rust points.
- Style/size/DPI changes: preserve data revision; no coordinate traversal or cloning for geometry change.
- Close/remove/slot reuse: permanently closed session; idempotent close/remove and no public ID reuse.

### Task1: Native geometry validation without coordinate copy

Files: `src-core/gx-engine/src/render/primitives/marker/scene.rs`; existing marker contracts.
- [x] Confirm existing set_geometry clones all points; replace with geometry/style-only validation before mutation, retaining exact validation/independent revisions.
- [x] Run legacy CPU20/GPU10 and mixed Figure5 real-device tests, locked/offline.

### Task2: Private owned CollectionSession ABI

Files: create `src-core/gx-python/src/collections.rs`, `tests/python/test_collection_c07_boundary.py`; modify `src-core/gx-python/{Cargo.toml,src/lib.rs}`, `python/matplotlib_gx/_native.pyi`.

Interfaces: `CollectionSession(max_collections=None,max_points=None)`, `create_collection(xy,geometry=('o',36.,72.),face=(0,0,0,255),edge=None,linewidth=0.) -> int`; `set_offsets(id,expected_revision,xy)`, `set_style(id,expected_revision,face,edge=None,linewidth=0.)`, `set_geometry(id,expected_revision,shape,size,dpi)`; setters return info dict; `info(id)`, `snapshot(id)`, `remove_collection(id)->bool`, `close()`, `stats()`. IDs local to session; later renderer binds session owner explicitly. Info includes id/commit/data/style/shape revisions, point_count and native style/geometry. Empty points accepted; masked arrays rejected rather than underlying mask discarded.

- [x] Write mandatory unittest methods for ownership/strides, style/geometry revisions, data updates/empty restore, malformed arrays/nonfinites, explicit budget rollback, unknown/deleted IDs, conflicts, lifecycle, unsupported shapes/geometry/style and masking.
- [x] Run on previous real wheel: missing CollectionSession must FAIL (no skips).
- [x] Implement sole-owned scene/session boundary, checked payload/budget/accounting before Rust allocation and native mutation; no GPU initialization. Add typed stub and feature-gated registration. Reject masked ndarray subclass, wrong dtype/rank/endian before copy.
- [x] Build scatter-feature wheel offline; unpack process-local path; run new tests and existing35 binding/36 product tests against this artifact with unchanged baseline inventory. Existing gate need not falsely claim new tests in its catalog; run collection suite explicitly and archive separate log.
- [x] Verify default/render/scatter compile and scoped bridge strict lint, rerun native tests.
- [x] Archive precommit source status/hash and raw logs; report native ABI scope only and remaining PathCollection/render integration; selective commit.

## Executed checkpoint

Integrated standard scatter delivered with the owned collection ABI in this commit.9 required real-GPU scatter /36 original product /15 collection ABI /36 binding PASS; render-only wheel36 original product PASS. Native Figure12/mixed5/selection3/Marker20 CPU+10 explicit GPU/recovery4 PASS. Scoped bridge strict render/scatter lint and default/all-features checks PASS. Raw diagnostics and compile-authoring corrections retained. See reports/c07-standard-scatter.md for exact artifact identity, source dirty status, restricted profile, and independent open risks. Native/self-review only. No full-core lint/whole-Matplotlib or broader scatter acceptance.
