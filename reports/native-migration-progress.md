# Native computation migration execution ledger

## Scope and source identity

The complete C0–C9 contract in `gx-native-computation-replacement-plan.md`
remains the acceptance authority. Execution began on 2026-12-02 with explicit
authorization for tests and parallel implementation. No performance gate has
passed, and the frontend still invokes official Python solvers.

Branch: `native-computation-replacement`, in sibling worktree
`matplotlib-GX-native`. Starting HEAD: `17f96346357d577bc57df593fec332a7566dc56d`.
`native-migration-baseline.json` freezes 2,239 tracked/untracked source paths,
their bytes and SHA-256 (or deletion), and the original dirty status. The local
backup `../native-migration-baseline/source.zip` preserves those bytes. The
original worktree remains available. Existing historical reports describe the
source identities recorded in their own manifests, not subsequent commits.

## Work in progress

| Step | State | Evidence / outstanding work |
| --- | --- | --- |
| C0 | In progress | Source snapshot frozen; function/operation and supported-capability inventory being reviewed. Runtime counts/bytes/time remain unmeasured where explicitly null. |
| C1 | In progress | Existing composition/bridge source imported; CPU planner moved to `model/composition`, with compatibility re-export and normal core dependency in the metadata probe. Dedicated protocol test added. Clean candidate validation pending. |
| C2 | In progress | Native domain revisions, owned immutable snapshots and partial consumption acceptance under implementation. Frontend wiring pending. |
| C3 | In progress | Native finite/minpos bounds, linear/log autoscale and scale transforms under implementation. Layout/subplot/shared integration pending. |
| C4–C9 | Pending | Full axis/text/geometry/navigation replacement, frontend cutover, deletion guards, full performance and clean-checkout acceptance remain required. |

## Preliminary checks (integration worktree, before candidate commits)

- `cargo check --locked -p matplotlib-gx-python --features window`: exit 0.
- `cargo test --locked -p matplotlib-gx-core --features gpu-fill,gpu-image,gpu-marker,text --lib`:
  exit 0, 334 passed, 40 hardware tests ignored by their existing declarations.
  This ran before the CPU planner relocation and new C2/C3 modules.
- `cargo test --locked -p matplotlib-gx-core model::composition --lib`:
  exit 0, 1 passed. Covers identity, generation rejection, painter order,
  independent depth epochs, clipping, schema/target and resource-budget refusal.
- `cargo check --offline --manifest-path experiments/mixed-axes-plan/Cargo.toml`:
  exit 0 after replacing direct source inclusion with a normal core dependency.

These checks provide component evidence only. They do not establish frontend
cutover, GPU recovery, window behavior, equivalent rendering or the 5 ms gate.
