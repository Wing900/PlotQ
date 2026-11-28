# C07 native line boundary implementation

## Task1: CPU session — COMPLETE

- Native LineStore: 13 tests PASS, 0 ignored. Red: unresolved LineStore/StoreError imports, exit101; green: real CPU implementation.
- Existing core Line2D regression: 8 tests PASS, 0 ignored; gx-engine unchanged.
- `cargo clippy -p matplotlib-gx-python --offline --all-targets -- -D warnings`: PASS. This is scoped CPU bridge lint, not full GPU/workspace lint.
- Reuses core Line2D/LineUpdate; coordinates moved into owned Vec, style-only commits preserve its allocation. No default quantity ceiling. Explicit budgets, checked counts/bytes, last-u64 identity, remove/close and rollback covered.
- close drops payload and map capacity, retains only cumulative accepted-payload bytes. Counters are not physical copy, RSS, leak or GPU completion measurements.
- Cargo.lock adds only the local matplotlib-gx-python package at this stage; no new dependency fetched.
- Internal store uses doc-hidden Rust visibility in the unpublished crate; no public Python API or unsafe-code exemption.

Raw logs: `output/c07-binding/implementation-001/{store-red,store-green,core-line-regression,store-clippy}.log`.

## Task2: PyO3/NumPy ABI — COMPLETE

- Actual mixed wheel cp312-cp312-win_amd64 built/imported; 21 Python tests PASS (14 compiled-extension cases, 7 runner safeguards), zero skips. Owned copy, strided/readonly/negative strides, empty/nonfinite, dtype/endian/rank errors, atomic rejected updates, optional budgets, unknown IDs and teardown covered.
- Module explicitly imports NumPy before typed C-API access. A child in the NumPy-free build environment gets ImportError, no native panic. Neither environment was altered to make this test work.
- First pinned-dependency macro compile passes workspace unsafe_code=forbid unchanged. Strict bridge Clippy initially caught too_many_arguments; an AST-guided PyRefMut receiver removes the redundant interpreter argument, no lint allowance and no Python signature change. Final Rust13 and strict all-target bridge Clippy PASS.
- Cargo.lock adds13 ABI/transitive packages; semantic audit confirms every previous package record unchanged. First maturin workspace metadata additionally downloaded89 already-locked cross-platform cache entries; no package upgrade/feature enable was inferred. Subsequent builds explicitly use CARGO_NET_OFFLINE=true.
- Baseline freeze byte-identical to pre-install reference. GX is tested through an extracted artifact/PYTHONPATH, never installed into baseline or system Python.
- Runner refuses pre-existing output, unsafe ZIP names/symlinks/case collisions, mismatched tags, child errors/skips and empty discovery. Negative runner tests use only archive/subprocess fixtures, not mock native execution.

Evidence: `output/c07-binding/abi-run-002/{evidence.json,binding-tests.txt}`; archived test transcript in `reports/c07-data/native-line-boundary-tests.txt`. Red logs: `abi-red.log` and `runner-empty-catalog-red.log` under implementation-001; final builds/checks in the same directory.

## Task3: Standard Line2D adapter — COMPLETE

- `_LineAdapter` consumes official get_path/Getters, tracks Path identity with a strong reference and a small style signature. No global patch or public manual commit requirement. Supported internal profile: exact Line2D, default drawstyle, solid/no-line, no marker.
- Data changes copy the processed payload; color/linewidth/visible/alpha updates keep the native data stamp and accepted-coordinate-byte count unchanged. No array hash or coordinate conversion in style-only synchronization.
- Original Getter identity/type remains official. Input mutation after Setter is isolated; direct orig mutation stays cached until official recache. Arbitrary Path.vertices writes remain outside the supported notification contract.
- Failed style/data updates retain native state and adapter success-cache; correction retries work. Stale external commits fail, removed lines never silently recreate. close releases held Artist/Path/session references and is idempotent even after external session teardown.
- Real wheel:35 Python tests PASS (14 adapter +14 native-session +7 runner), zero skips. Reference20 PASS; Rust13 store +8 core PASS; CPU core lib and bridge all-target strict Clippy PASS. This does not change full-GPU lint history.
- Baseline freeze unchanged; gx-engine and dependency lock unchanged in this step. No GPU/window initialized.

Evidence: `output/c07-binding/adapter-run-001/{evidence.json,binding-tests.txt}` and `output/c07-binding/implementation-001/adapter-{red,reference-regression,rust,clippy}.log`. Archived ABI/adapter transcript and artifact hashes now refer to this latest wheel. Prior ABI-only evidence remains under abi-run-002.

## Remaining stages

| Layer | State |
|---|---|
| CPU session/core updates | PASS in Task1 domain |
| PyO3 extension / NumPy ABI | PASS in Task2 CPU domain |
| Standard Line2D Python adapter | PASS in Task3 frozen CPU profile |
| Canvas/GPU drawing/multiAxes/window | NOT_IMPLEMENTED |
| Binding/drawing performance acceptance | NOT_RUN |

Continue under [drawing integration plan](../docs/superpowers/plans/2026-11-27-c07-python-drawing-integration.md); internal steps do not count as a user-visible plotting milestone. C07 remains open.
