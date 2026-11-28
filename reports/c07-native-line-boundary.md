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

## Remaining stages

| Layer | State |
|---|---|
| CPU session/core updates | PASS in Task1 domain |
| PyO3 extension / NumPy ABI | NOT_IMPLEMENTED |
| Standard Line2D Python adapter | NOT_IMPLEMENTED |
| Canvas/GPU drawing/multiAxes/window | NOT_IMPLEMENTED |
| Binding/drawing performance acceptance | NOT_RUN |

Continue under [drawing integration plan](../docs/superpowers/plans/2026-11-27-c07-python-drawing-integration.md); internal steps do not count as a user-visible plotting milestone. C07 remains open.
