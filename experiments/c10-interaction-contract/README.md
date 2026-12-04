# C10 independent interaction contract experiment

No third-party dependencies, no Python, and no product API changes. `main.rs` tests a single sparse preview, a pending edit proposal, owner confirmation/correction/rejection, stale/deleted targets, cancellation, and explicit Painter-ordered candidate cycling.

From the PlotQ repository root:

```bash
mkdir -p output/c10-interaction
rustc --edition 2024 --test experiments/c10-interaction-contract/main.rs -o output/c10-interaction/contracts.exe
output/c10-interaction/contracts.exe
rustc --edition 2024 experiments/c10-interaction-contract/main.rs -o output/c10-interaction/replay.exe
output/c10-interaction/replay.exe
```

The harness passes owner data explicitly into `resolve` to simulate the commit boundary; a future Python adapter would return an authoritative result. The editor does not hold a source array. IDs are supplied by the owner and must not be reused. One outstanding proposal per editor; cancellation invalidates its request identity. External replacement must cancel the preview at integration time; this harness also checks versions when confirmation arrives.

Candidate input is already geometrically hit-filtered, in back-to-front draw order. This experiment does not implement geometric picking, sorting, GPU selection, or projection caches. Candidate de-duplication uses a small vector and linear scans; this is not the million-point implementation.

See `docx/32-c10-native-interaction.md` for the scope and `reports/c10-interaction-first-experiments.md` for evidence. GUI integration, actual local buffer updates, resource/latency measurements, and Python integration remain open.
