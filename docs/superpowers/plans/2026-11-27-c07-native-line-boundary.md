# C07 B1 Native Line Boundary Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build and test the private NumPy-to-Rust Line2D boundary, including owned data, revisions, errors, resource release and a standard Matplotlib Line2D adapter, before adding Canvas rendering.

**Architecture:** A new gx-python crate owns a bounded session of existing core Line2D models; it does not duplicate their commit rules. A thin PyO3 layer validates inputs and copies NumPy data into Rust-owned storage. A private Python adapter observes existing Matplotlib objects without replacing their Setter/Getter methods.

**Tech Stack:** Existing Rust1.99 / Windows x64 / CPython3.12.1; exact PyO30.30.1, rust-numpy0.30.0 and maturin1.16.0. Reference runtime Matplotlib3.11.2 / NumPy2.5.4.

**Spec:** `reports/c07-binding-readiness.md` (internal contract), `reports/c07-semantic-gates.md`, `reports/c07-api-integration-investigation.md`.

**Parent plan:** [Python drawing integration](2026-11-27-c07-python-drawing-integration.md). These three tasks are internal steps of its first task; completion is not a user-facing plotting milestone. The parent plan owns Canvas, GPU output, updating and closing. The quantity caps in the original revision are withdrawn.

## Global Constraints

- C09/C10 stay closed within their domains. No GPU/GUI, Canvas.draw, scene-layout changes, Agg product fallback or interaction API in B1.
- Core has no PyO3/NumPy/Python callbacks or retained Python objects. Inherit workspace unsafe_code=forbid; do not relax it to accommodate binding macros.
- Pin PyO3=0.30.1 and numpy Rust crate=0.30.0. Maturin1.16.0 already installed in `.venv-gx-build`. Necessary Cargo downloads are approved; do not run broad cargo update or upgrade unrelated packages.
- Never install GX/build tools into `.venv-baseline` or system Python. Build a wheel and test its extracted contents through process-scoped PYTHONPATH.
- Initial artifact: Windows x64 cp312, non-abi3. Product support on other Python/platform versions is NOT_RUN, not inferred from upstream support.
- No binding-defined default line/point count ceiling. Optional max_lines/max_points default to None; explicitly configured nonnegative budgets are validated with checked arithmetic (zero is valid). Fallible allocations and actual native/device limits remain enforced and reported, never bypassed. Test counts are fixtures, not product limits. No ID reuse per session. Default Python version metadata for this initial artifact is >=3.12,<3.13; future support is a separate compatibility decision.
- Native-endian float64 shape(N,2), including readonly/strided/negative-stride input; hold the GIL while copying. No pointer retained, no detach while borrowed, no zero-copy promise. Caller must not mutate the same array concurrently via external native threads.
- NaN/Inf preserved as breaks, empty input allowed. Validate shape, style, budget and expected revision before copying. Allocation failures map to MemoryError.
- Standard Matplotlib objects, Setter and Getter semantics remain unchanged. Private snapshots are detached copies, distinct from public Getter contracts.
- Preserve unrelated text experiments and old evidence. No package publication. Self-review is not independent review.

## Review Focus

- Incorrect dtype/rank/column count and negative strides must not become unsafe reinterpretation: Task2 tests.
- Failed updates must preserve the last native data/style/revision, even when Python originals already changed: Tasks1/2/3.
- remove/close and repeated ID allocation must not alias retired identities or retain live payload: Task1 tests.
- Missing Python NumPy must produce ImportError before rust-numpy's lazy C-API panic path: Task2 subprocess test.
- Style-only changes must not recopy coordinates; Getter mutation must follow official recache semantics rather than trigger silent hashes: Task3 tests.

---

## File Map

- Modify root `Cargo.toml`/`Cargo.lock`: add gx-python member, preserve existing dependency choices unless required by new pins.
- Create `src-core/gx-python/Cargo.toml`, `src/lib.rs`, `src/store.rs`, `src/store_tests.rs`, `src/bindings.rs`: package/module entry, CPU session and tests, safe PyO3 adapter.
- Create root `pyproject.toml`, `python/matplotlib_gx/__init__.py`, `_native.pyi`, `frontend/__init__.py`, `frontend/artists/__init__.py`, `frontend/artists/line2d.py`: private mixed package and adapter. Root init remains inert; no new public plotting API.
- Create `tests/python/test_binding_c07_session.py`, `test_binding_c07_line_adapter.py`: require compiled artifact; no skip/mock replacement for missing extension. Naming avoids changing the20-test `test_c07_*.py` reference suite.
- Create `tools/c07_binding_check.py`: inspect and extract the owned wheel into a fresh ignored directory, run binding tests in a child interpreter with artifact PYTHONPATH, preserve test logs.
- Create `reports/c07-native-line-boundary.md` and `reports/c07-data/native-line-boundary-tests.txt` after actual execution.

### Task 1: Bounded CPU LineStore consuming core models

**Interfaces (crate-private):** `LineStore::new(max_lines: Option<usize>, max_points: Option<usize>) -> Result<Self, StoreError>`; `preflight_create(n: usize, style: LineStyle)`; `create(points: Vec<[f64;2]>, style: LineStyle) -> Result<u64, StoreError>`; `preflight_update(id: u64, expected: u64, n: Option<usize>, style: Option<LineStyle>)`; `update(id, expected, points: Option<Vec<[f64;2]>>, style: Option<LineStyle>) -> Result<LineRevisions, StoreError>`; `get(id) -> Result<&core::model::Line2D, StoreError>`; `remove(id) -> Result<bool, StoreError>`; `close()`; `stats() -> StoreStats`.

All preflight methods return `Result<(), StoreError>`. StoreStats is `{closed: bool, live_lines: usize, live_points: usize, accepted_data_bytes: u64}`. Counts refer to CPU registry/payload, not process RSS or GPU resources. Validate style through the existing core validator using empty temporary LineData; do not duplicate numeric rules. StoreError distinguishes closed/unknown/conflict/quota/exhaustion/invalid-model-input/allocation. Wrong expected revision is checked against the model before constructing LineUpdate with its actual Revision token.

- [x] Add crate/workspace registration and failing Rust tests for creation at revision0; empty/nonfinite preservation; style-only update keeps coordinate allocation and data stamp; stale/invalid update rollback; point replacement quota accounting; no ID reuse after remove; unknown remove returnsfalse; close twice clears live counts and rejects get/create/update/remove; last u64 ID exhaustion and accepted-byte overflow refuse without mutation. Tests may arrange counters near exhaustion privately, never through product test hooks.
- [x] Run `cargo test -p matplotlib-gx-python --offline` and retain the missing-store/interface red result. Task1 has core only; no PyO3 dependency yet.
- [x] Implement LineStore with core Line2D/LineUpdate, a per-session map, checked counters and owned data. Successful copied payload adds16N accepted bytes; style-only commits add0. close preserves this cumulative accepted-byte counter while clearing live counts. Fallible reservation of a new map slot must precede insertion. Rejected updates retain all committed state/counters. Snapshot export is deferred to Task2.
- [x] Run Rust tests and `cargo test -p matplotlib-gx-core --offline --test line2d_contract`; verify coordinate allocation identity privately in Rust, no exported pointer token. No source changes in gx-engine.
- [x] Commit Task1 with plan progress and package files only: `feat: add bounded native line session for Python bridge`.

Task1 evidence: `output/c07-binding/implementation-001/store-{red,green}.log`, `core-line-regression.log`, `store-clippy.log`. 13 store tests and8 unchanged core tests PASS; bridge all-target strict Clippy PASS. Store is doc-hidden Rust API inside an unpublished binding crate so the CPU contract can compile without dead-code allowances before ABI consumers exist; it adds no public Python API.

### Task 2: Safe NumPy ABI, wheel and error mapping

**Consumes:** Task1 LineStore and fixed dependency identities.

**Private Python interface:** `_native.LineSession(max_lines=None,max_points=None)` exposes `create_line(xy, color=(0.,0.,0.,1.), width_points=1., visible=True)->int`; `update_line(line_id, expected_revision, xy=None, color=None, width_points=None, visible=None)->dict`; `info(line_id)->dict`; `snapshot(line_id)->ndarray[float64,(N,2)]`; `remove_line(line_id)->bool`; `close()->None`; `stats()->dict`.

`info` and update return keys `id,revision,data_revision,style_revision,point_count,color,width_points,visible`. Stats keys match StoreStats. Optional style fields merge with current style. RGBA validates finite [0,1] in f64 before f32 conversion, avoiding out-of-range values rounding into the allowed range. Exceptions follow the readiness spec. After close only stats/close remain valid; stats shows closed=true and live counts0. Python integers outside u64 raise OverflowError.

- [x] Write failing `test_binding_c07_session.py` imports and fixed assertions: module file is a compiled .pyd under the extracted artifact; real NumPy roundtrip; original/result mutation cannot alter stored points; readonly/positive/negative-stride input; empty/NaN/Inf; dtype/rank/columns rejection; style/no-op/data stamp behavior; unknown ID/negative ID/closed/error rollback; non-native-endian float64 rejection; bounded repeated create/remove; missing NumPy subprocess produces ImportError without PanicException/process crash. Baseline package inventory must remain unchanged.
- [x] Run these tests with no artifact; require import failure, never skip. Capture red output.
- [x] Add exact PyO3/numpy pins, mixed-package metadata and safe binding macros. Set lib name `_native`, crate types cdylib+rlib, Python module `matplotlib_gx._native`, build backend maturin==1.16.0, runtime pins matplotlib==3.11.2/numpy==2.5.4 for this profile. Explicitly import NumPy in module init before any typed NumPy/C-API access. Copy array rows after shape/preflight checks with fallible Vec reservation; no unsafe blocks. Return snapshots via owned ndarray allocation/IntoPyArray, not a retained view into core memory.
- [x] First run `PYO3_PYTHON=<absolute baseline python> cargo check -p matplotlib-gx-python`. Review the minimal Cargo.lock extension and exact pins; stop for an ABI/lint design decision if macros conflict with forbid, rather than weakening core lints. Then use locked/offline builds once dependencies are cached.
- [x] Implement `tools/c07_binding_check.py --wheel <path> --output <new-dir>`. Reject directory reuse/path traversal, verify wheel SHA/filename tags, extract to fresh artifact root, set MPLBACKEND=Agg/private MPLCONFIGDIR/PYTHONNOUSERSITE, prepend that root to PYTHONPATH, run tests in `.venv-baseline` without installation. Its missing-NumPy test uses `.venv-gx-build` with the same extracted artifact, not uninstalling NumPy anywhere. Preserve stdout/stderr and return nonzero on any failure.
- [x] Build using `.venv-gx-build/Scripts/maturin.exe build --release --locked --interpreter .venv-baseline/Scripts/python.exe --out output/c07-binding/wheels` from root pyproject. Verify actual cp312/win_amd64 wheel and native import; run Rust session tests and binding tests. No claim of matplotlib backend/draw support yet.
- [x] Commit Task2: `feat: bind owned NumPy line sessions through PyO3`.

Task2 evidence: `output/c07-binding/abi-run-002/{binding-tests.txt,evidence.json}`; 21 tests PASS (14 actual-extension cases +7 runner safeguards), zero skips; Rust13 and bridge strict Clippy PASS. First macro/forbid check passed without lint exemptions. An 8-parameter method lint was fixed through a PyRefMut receiver, preserving Python arguments. Cargo adds13 necessary pinned/transitive packages and changes no existing package records; first maturin metadata additionally cached89 locked cross-platform entries, then builds use CARGO_NET_OFFLINE=true. Baseline freeze unchanged.

### Task 3: Private standard Line2D synchronization and boundary audit

**Interface:** `frontend/artists/line2d.py` defines private `_LineAdapter(artist: matplotlib.lines.Line2D, session: _native.LineSession)`; `sync()->int` returns its native line ID, updates existing record or creates it on first success; `close()->None` removes its native record and releases held references. This is an internal future Canvas hook, not a public user commit requirement. Exact Line2D type only; supported profile is default drawstyle, solid/no-line linestyle, no marker. Unsupported profile raises ValueError before native mutation; other Artist types raise TypeError.

Use standard get_path/Getters without replacing them. Keep prior Path strongly referenced and compare identity for data invalidation; keep color/width/visible signature separately. Use matplotlib.colors.to_rgba with Artist alpha, and effective native visible=false for no-line. Cache signatures only after success. Do not hash arrays. Original Getter mutation remains cached until official recache; arbitrary Path.vertices in-place writes remain explicitly unsupported. Session closures and adapter closure must not silently re-create resources.

- [x] Write failing tests against actual compiled module for set_data changes Path/data revision; color/linewidth/visible/alpha leave native data allocation/payload unchanged; repeated sync is no-op; Getter orig identity/type remains official; input mutation after Setter is isolated; orig mutation remains cached until recache_always; style/data failure keeps prior native state; two adapters/sessions stay isolated; remove/recreate IDs differ; close twice and closed-session sync cannot revive data. Pin supported/unsupported profile cases rather than ignoring extra styles.
- [x] Run tests before line2d adapter exists; require missing-interface failure. If get_path identity behavior contradicts the candidate protocol, stop and revise the design with evidence rather than changing reference expectations.
- [x] Implement the adapter and `_native.pyi` with ownership, units, exceptions and internal status. Use a valid float64 array only when data changes; style-only updates do not invoke coordinate conversion/copy. No draw loop, callback subscription or global registry.
- [x] Rebuild wheel and run all binding tests through the artifact runner. Re-run20 reference tests, Rust LineStore/core Line2D contracts and no-GPU core strict Clippy; include bridge lint/build results separately. Re-compare baseline package inventory and confirm only intended source paths changed.
- [x] Archive raw test logs and exact wheel/source identities; write boundary audit distinguishing completed ABI/store/adapter from NOT_IMPLEMENTED Canvas/GPU/multiAxes/window APIs. CPU counters are not RSS/leak/throughput measurements. Verify document links and git diff --check.
- [x] Commit Task3: `feat: sync standard Line2D state to native owned snapshots`.

Task3 evidence: `output/c07-binding/adapter-run-001/{binding-tests.txt,evidence.json}`: 35 tests PASS, zero skips (14 adapter,14 native-session,7 runner). `implementation-001/adapter-red.log` records missing frontend red. Path identity/strong retention, Getter recache, error recovery and external-commit conflict all pass. Reference20, Rust13+8, CPU core/bridge strict Clippy PASS. Baseline inventory unchanged. Internal boundary complete; Canvas and GPU product integration remain open.

## Self-review and execution handoff

Scope is the B1 internal boundary, not full P1 drawing. All five review risks have owned tests. Types/counters/errors are shared explicitly; packaging never installs into the official baseline. Tests exercise actual compiled artifacts, no Python fallback. The missing-NumPy path is tested without modifying either environment. Follow-on Canvas/multiAxes plan must consume these contracts and keep the remaining mandatory API work visible.

**Status: SUBORDINATE_TO_DRAWING_PLAN.** Native method and necessary dependency downloads remain approved. Execute these internal tasks under parent Task1 after the complete drawing plan is reviewed; no separate B1 quantity-budget approval. Test explicitly that defaults are None and that a small opt-in budget refuses transactionally. The previously proposed 1024-line/1,000,000-point ceilings are withdrawn, not retained as hidden defaults. Stop for a new contract/ABI decision or the five-failed-attempt rule. Independent review requires a separately arranged reviewer; current tools provide no delegation interface.
