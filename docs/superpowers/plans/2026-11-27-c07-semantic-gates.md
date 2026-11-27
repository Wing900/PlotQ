# C07 Headless Semantic Gates Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver reproducible headless tests of standard Line2D updates/Getters, multi-Axes/shared-axis semantics and draw behavior before choosing the C07 binding protocol.

**Architecture:** Observe the installed official Matplotlib objects directly, without monkeypatching their public methods. Small collectors return expected/observed facts; unittest checks those facts, and a command-line runner writes versioned evidence. Agg is an isolated CPU reference only, not a GX rendering fallback or a replacement for the native renderer.

**Tech Stack:** Existing `.venv-baseline/Scripts/python.exe`, CPython 3.12.1 environment, Matplotlib 3.11.2, NumPy 2.5.4, standard-library unittest/json/hashlib; no new dependencies.

**Spec:** `reports/c07-api-integration-investigation.md`, sections 3–8. This plan implements its three semantic probes only; actual bindings, multi-view GPU composition and GUI lifecycle need follow-on plans informed by these results.

## Global Constraints

- Preserve Figure/Axes/Artist APIs, Getter return semantics and existing Setter usage. No public commit API, global monkeypatch or replacement plotting API.
- Use Matplotlib 3.11.2 / NumPy 2.5.4 from `.venv-baseline`, never system Matplotlib 3.10.8. Check runtime imports as well as installation metadata; no automatic install/download.
- Reference checkout is `../matplotlib`, commit `d3ca9172e392048ec242b90e8423e88d1a3000b2`; record its identity separately from installed wheel identity.
- No GUI, desktop input, GPU, PyO3, maturin or Cargo dependency changes in this slice. C09/C10 remain closed within their declared domains; interaction APIs stay later.
- Set Agg and a private ignored MPLCONFIGDIR before importing pyplot. Use rc_context defaults and only figures created by each case; close/disconnect them in finally blocks.
- No fixed shared temporary PNG path. Compare explicit in-memory RGBA only where the case calls for it; no performance or pixel-equivalence claims.
- Evidence uses schema_version=1, strict JSON (`allow_nan=False`), non-finite masks rather than NaN/Inf literals, and a new output directory. Reject directory reuse; never overwrite failed runs.
- Every case stores expected and observed JSON-compatible facts. Compute passed from equality; unexpected exceptions or failed cases give CLI exit1. Environment mismatch fails before case execution.
- Report `gx_binding_status=NOT_IMPLEMENTED`; official-reference tests do not count as GX API support. Preserve the unrelated text experiment and all old probes/evidence.

## Review Focus

- Getter-returned writable originals can diverge from cached processed data; distinguish mutation from invalidation: Task1.
- Deferred shape errors can occur after Setter success; do not invent Python rollback semantics from Rust commit behavior: Task1.
- Shared axes affect tick labels and object relations, not just equal limits: Task2.
- Figure/Axes deletion and resize must not contaminate another Figure or reuse a stale label/geometry observation: Task2.
- Agg draw_idle is not a GUI coalescing proof; font/DPI metrics and draw events must have explicit endpoints: Task3.

---

## File Structure and Common Interfaces

Create a probe-only package `tools/c07_api_probe/`:

- `__init__.py`: inert package marker, no Matplotlib imports or side effects.
- `common.py`: environment validation, result type and JSON evidence output.
- `updates.py`: standard Line2D and Artist update observations.
- `axes.py`: official multi-Axes/shared-state observations.
- `draw.py`: Agg draw/lazy-work/events/metrics observations.
- `__main__.py`: CLI orchestration, configuration isolation and exit status.
- `tests/python/test_c07_updates.py`, `test_c07_axes.py`, `test_c07_draw.py`: unittest contracts.
- `reports/c07-semantic-gates.md` and `reports/c07-data/semantic-gates.json`: measured evidence and resulting design decisions, created only after successful execution.

`common.py` produces frozen `CaseResult(case_id: str, expected: dict[str, object], observed: dict[str, object], measurements: dict[str, object] = field(default_factory=dict))`, with read-only `passed: bool` computed by expected/observed equality, and `as_dict() -> dict[str, object]`. Nested values are ordinary strict-JSON values. Raw bbox/metric floats go in measurements; geometric predicates in observed use math.isclose against explicit expectations, so measured float rounding does not defeat the intended comparison. measurements are exported without affecting passed.

`validate_environment() -> dict[str, object]` checks runtime package versions, backend Agg and source reference commit; records executable/package paths, Python/NumPy/Matplotlib versions, selected runtime source SHA256s and the reference commit. Wheel files and reference checkout are distinct identities; neither is asserted to have been built from the other.

Collectors `collect_updates()`, `collect_axes()` and `collect_draw()` each return `list[CaseResult]`. They do not write files or mutate caller-owned figures. `write_evidence(output: Path, environment: dict[str, object], cases: list[CaseResult]) -> None` rejects reuse and serializes computed counts with binding status. CLI owns environment variables and creates a separate ignored config directory; output evidence directory must not exist before writing.

Commands below run from the GX repository root. Test invocation prefix in Bash:

```bash
MPLBACKEND=Agg MPLCONFIGDIR=output/c07-semantics/test-config PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe
```

### Task 1: Standard update and Getter facts

**Files:** Create package marker, `common.py`, `updates.py`, and `tests/python/test_c07_updates.py`.

**Consumes:** Existing official baseline; old `experiments/2026-11-10-python-boundary/probe.py` is reference material only, not executed or modified.

**Produces:** Common interfaces above and `collect_updates()`.

- [x] Write failing unittest imports and assertions for these nine case IDs: `updates.copy_input`, `updates.getter_identity`, `updates.cached_original_mutation`, `updates.strided_input`, `updates.empty_nonfinite`, `updates.style_preserves_data`, `updates.callbacks`, `updates.animated`, `updates.deferred_shape_error`.
  - Input mutation after set_data does not change stored original; repeated orig Getter returns the same stored object. Mutating that object changes original data but leaves a previously recached processed array unchanged until recache_always.
  - A six-element float64 strided view is not shared with stored original; empty xy has shape [0,2]; NaN/Inf are recorded by finite-mask facts, without invalid JSON.
  - set_color, set_linewidth and set_visible preserve original x/y identity; set_data replaces originals. Style and data mark stale; record repeated Setter behavior without assuming no-op suppression.
  - add_callback alone yields zero notifications for set_color/set_xdata; a temporary stale_callback observes nonanimated changes, not animated propagation. Restore observers and animation state.
  - Mismatched x/y lengths can survive set_data and fail during get_xydata; record exception type and changed Python originals, without claiming rollback.
  - Pin exact case IDs, true computed equality and strict JSON roundtrip; test wrong environment version rejection without executing any cases.
- [x] Run `... -m unittest discover -s tests/python -p test_c07_updates.py -v`; expect missing-module/interface failure before implementation. Save the red result to ignored output.
- [x] Implement common interfaces and the nine observations using explicit small fixtures, rc_context and scoped observer cleanup. Validate the runtime baseline before collecting evidence.
- [x] Run the same unittest command; require all assertions PASS, nine unique passing case results and strict JSON serialization. Use assertions on observed facts, not a literal success label.
- [x] Commit Task1 files only, with message `test: pin C07 standard update and getter semantics`.

### Task 2: Multi-Axes and shared-axis facts

**Files:** Create `tools/c07_api_probe/axes.py` and `tests/python/test_c07_axes.py`.

**Consumes:** `CaseResult` and validated baseline from Task1.

**Produces:** `collect_axes()` with exactly40 unique cases:8 shape cases,25 share-mode pairs and7 lifecycle/layout cases.

- [x] Write failing tests for shape cases from (1,1), (1,3), (3,1), (2,2), each with squeeze True/False. Expected squeezed shapes are scalar,[3],[3],[2,2]; False always[nrows,ncols]. Assert actual Figure/Axes identity and ownership.
- [x] Write failing tests for all25 pairs from sharex/sharey in `none/all/row/col/True`: check shared-group sibling sets, shared major/minor Ticker identity, programmatic limit propagation and expected outer tick-label visibility after draw. Use fixed finite limits to distinguish each sharing group.
- [x] Write seven failing cases: ratios2:1; overlapping add_axes preserves distinct identities/bboxes and zorder; resize changes pixel bbox but not normalized position; delete/recreate retires membership; Figure.clear removes all Axes; independent second Figure survives first-Figure mutation/clear; partly outside add_axes remains outside without silent repositioning. In the shared-limit cases also observe equal-limit warning plus finite expanded range.
- [x] Run `... -m unittest discover -s tests/python -p test_c07_axes.py -v`; expect missing collect_axes failure.
- [x] Implement collect_axes using public Figure/GridSpec/Axes observations, deterministic defaults and per-case close cleanup. Record bbox values and finite-range predicates; use math.isclose for geometric expectations, not raw equality of independently calculated floats.
- [x] Run both Task1 and Task2 suites with `... -m unittest discover -s tests/python -p 'test_c07_*.py' -v`; require49 unique case results with asserted observations, no skipped sharing combinations and no leaked figures/observers.
- [x] Commit Task2 with message `test: pin C07 multi axes and shared range semantics`.

### Task 3: Draw semantics, evidence runner and protocol decision

**Files:** Create `tools/c07_api_probe/draw.py`, `__main__.py`, `tests/python/test_c07_draw.py`, final report and JSON evidence.

**Consumes:** Task1 common interfaces, `collect_updates()` and Task2 `collect_axes()`.

**Produces:** `collect_draw()`, CLI `python -m tools.c07_api_probe --output <new-dir>`, measured report and revised binding recommendations; no binding implementation.

- [x] Write seven failing draw cases: deferred limits materialized by draw without explicitly calling get_xlim beforehand; processed xy reflects set_data; draw_event has expected FigureCanvas/renderer and fires once per draw; draw clears Figure stale; in-memory RGBA changes after a visible style mutation; two sequential Agg draw_idle calls produce two draw events rather than proving GUI coalescing;72/144DPI points_to_pixels(10) gives10/20 and fixed packaged DejaVuSans produces finite nonzero metrics with font SHA recorded. Use private stale-view flags only as labeled diagnostic evidence in the lazy-limit case.
- [x] Write failing CLI/evidence tests: expected56 unique case IDs; strict JSON; all counts computed; mismatch and case failure exit1; existing output directory remains byte-for-byte untouched; successful output says official semantics only and GX binding NOT_IMPLEMENTED. Tests use owned temporary directories and injected tiny case lists for failure paths.
- [x] Run `... -m unittest discover -s tests/python -p test_c07_draw.py -v`; expect missing draw/runner interfaces.
- [x] Implement draw collector and CLI. Set Agg/private MPLCONFIGDIR before loading collectors; record font identity, package/runtime identities and logical/physical units separately. Do not call show or reuse the old PNG probe.
- [x] Run all three test modules; then run `.venv-baseline/Scripts/python.exe -m tools.c07_api_probe --output output/c07-semantics/run-001` with PYTHONNOUSERSITE=1. Require56 unique PASS cases, zero skips, strict JSON and expected baseline. If run-001 exists use a new suffix; preserve failures.
- [x] Archive exact generated evidence to `reports/c07-data/semantic-gates.json`; write `reports/c07-semantic-gates.md` covering supported facts, data/style invalidation limits, shared-axis semantics, draw obligations, remaining thread/GIL/native-boundary questions and proposed first binding slice. No automatic decision that add_callback is sufficient, no measured performance claim and no C07 closure.
- [x] Validate report links, git diff --check and artifact case counts; commit Task3 with message `test: establish C07 headless semantic gate evidence`.

## Review and Execution Handoff

Self-review: the three probes in the investigation each have an owned task and exact outputs; all five Review Focus items have assertions. Shared types and collectors are consistent across tasks; no new native API or GUI work is hidden in this plan. Counts9+40+7 are reference observations, distinct from unittest test counts and from GX acceptance counts.

**Status: NATIVE_EXECUTION_APPROVED / SEMANTIC_GATES_COMPLETE.** Recommended execution: Native, sequential Tasks1–3 in this session, retaining separate red/green evidence and commits. The current tool set has no subagent delegation interface; self-review is not presented as independent review. An independent reviewer/session must be arranged separately if required before merging the future binding implementation.

After approval, execute these tasks continuously; ask again only on a dependency/install request, a scope/contract decision, or the five-failed-attempt stop rule. At completion propose the smallest standard Figure/Axes/Line2D binding plan that consumes the measured facts; do not jump to editing APIs.

## Execution result

Tasks1–3 complete: 20 unittest tests and 56 unique official-reference observations PASS, zero skips. Task2 repaired a restricted-RcParams fixture error without changing expectations. Final self-review strengthened the no-preflight-on-directory-reuse assertion; cumulative tests passed again. Native tests/self-review only, no independent reviewer. See [measured report](../../../reports/c07-semantic-gates.md); GX binding remains NOT_IMPLEMENTED.
