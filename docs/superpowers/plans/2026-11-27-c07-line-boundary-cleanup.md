# C07 First Line Backend Boundary Cleanup Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Finish the initial offscreen solid-line Python backend boundaries before adding multiAxes coverage, other2D Artists,3D or interaction.
**Architecture:** Keep official Artist objects and native owned models. Backend owns event/lifetime policy, semantic adapter filters visible nonanimated objects, Rust owns demand-sized text resources and frame validity. No generic Painter or new framework.
**Tech Stack:** existing Python3.12/Matplotlib3.11.2/PyO3/wgpu/DX12; offline wheels, isolated process imports.
**Spec:** `reports/c07-python-drawing-design.md`, main integration plan Tasks3–6; user requests clean first-line interface before expansion.

## Global Constraints
- No installations, Agg product fallback, GUI testing, unsafe allowances or arbitrary user count ceilings.
- Preserve existing dirty closure implementation and unrelated experiments; commit intended files only.
- Tests against actual extracted render wheel, no skip or software adapter fallback.
- Historical resident publication, ordinary-upload image and core lint failures must stay explicit unless diagnosed and fixed.

## Review Focus
- Few labels with many/repeated/changed glyphs must not exhaust guessed per-label8 instance capacity.
- Invalid data preserves successful pixels; successful resize invalidates old pixels even if subsequent semantic preparation fails.
- Hidden/animated content is neither validated nor recached; hiding must not recycle line identities.
- Callback mutation stays stale, recursive draws do not submit; callback exceptions do not prevent close cleanup.
- remove/axes clear/figure clear/close release runtime references, and closed resources cannot revive.

### Task1: Demand-sized resident resources
Files: `src-core/gx-python/src/rendering.rs`, a focused capacity helper if needed; `tests/python/test_product_c07_lifecycle.py`.
Interfaces: unchanged FigureRenderer API; diagnostics report actual capacity. Native arena reserves next_power_of_two(max(glyphs,MIN_CHUNK)) per label; descriptor identities include old glyphs until overlay replacement.
- [x] Add tests for long one/few-label text, content changes and grow/shrink/regrow.
- [x] Run against previous MSAA wheel and capture actual capacity refusal.
- [x] Derive capacity from shaped glyph counts with checked arithmetic and actual GPU limits, track content epochs to prevent stale descriptor/fragmentation buildup; no guessed glyph bound.
- [x] Build fresh wheel and require all new and existing tests PASS.

### Task2: Canvas lifecycle and official filtering
Files: `frontend/backend.py`, `frontend/semantics.py`, product lifecycle tests.
Interfaces: existing Canvas.draw/buffer_rgba/close; close emits CloseEvent exactly once and cleanup in finally. Direct reentrant draw stays a no-op per current tested behavior; no second submit.
- [x] Add tests: hidden bad line/unsupported artist, animated filtering, hide/show stable IDs, hidden Figure no submit/event, clear/remove/ref release, data error/recovery, resize+error readback invalidation, draw/close callback behavior.
- [x] Capture uncovered failures, fix only owned frontend/native boundaries.
- [x] Run actual wheel full product+binding catalogs, reference20 and relevant Rust tests; preserve raw logs.

### Task3: Regression risk audit and reproducible delivery
Files: runner, stubs, README, plan status and closure report; exact names reconciled with actual implementation.
- [x] Rerun/diagnose resident publication and ordinary upload image failures separately; if still unresolved do not mark native full gate clean.
- [x] Audit descriptor schema/return types/error profile/ownership and resolve differences from original plan explicitly.
- [x] Compile feature boundaries and strict bridge lint; report core strict lint separately.
- [x] Archive artifact hashes/environment inventory, update plans with remaining scope, commit first-profile implementation without unrelated files.

Authorized Native execution, no repeat approval. No independent reviewer interface; self-review only. Each checked item requires actual evidence, not implementation presence.

## Executed checkpoint

FIRST_PROFILE_BOUNDARIES_VERIFIED. Actual final wheel24 product/35 binding PASS; official-reference20 separately PASS. Initial8 lifecycle tests had6 failures/errors. New image tests exposed a rotated baseline conversion error, fixed with all4 quarter-turn regions passing. Native store13/model8/Figure12/selection3/explicit recovery4 PASS. Historical resident35 and ordinary upload2 now PASS only after documented fixture premise corrections; no product wait or upload fix claimed. See reports/c07-line-boundary-cleanup.md for exact actual contract amendments, artifact identity and stronger native gates left open. Plan execution completion does not close C07 or certify all native-engine saturation/failure behavior. Native execution/self-review only.
