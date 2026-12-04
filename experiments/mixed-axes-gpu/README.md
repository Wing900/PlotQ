# Native mixed-view performance probe

Run from the repository root:

```powershell
cargo run --release --offline --locked --manifest-path experiments/mixed-axes-gpu/Cargo.toml
```

This is a dedicated performance executable with semantic guards outside timing;
it does not launch a test harness. Five cases are 2D×4, 3D×2, 2D+3D,
3D+2D+3D and 3D×4. Both sample1 and sample4 use the real core coordinator.
Each view has resident native geometry and a global label identity. Three
alternating rounds measure static frames, rotation of camera A, and a 2D line
style update. Cases without the relevant category remain explicit controls.

Each case/round/mode has ten warmup and 100 measured unprobed frames. CPU time
includes borrowed request construction and the native draw/submit call; caller
style mutation and subsequent completion wait are excluded. Completion samples
start with the same CPU endpoint and end after waiting for that exact frame.
Twenty separate diagnostic samples stamp GPU upload/compute/graphics/resolve;
their additional query copy/map submission is excluded from the GPU interval.
GPU intervals must never be added to completion waits.

Guards validate view-center pixels, independent camera/depth domains, overlap
order changes, static zero source/camera/sort traffic, camera A leaving B alone,
empty Figure restoration, duplicate view refusal and last-view preparation
rollback compared with cold construction. The single-3D compatibility wrapper
must produce byte-identical pixels to the unified entry.

Explicit refusal builds are separate from performance samples:

```powershell
cargo run --release --offline --locked --manifest-path experiments/mixed-axes-gpu/Cargo.toml --features hooks -- --guards-only
```

The hooks refuse after encoding the last scene and at shared staging admission;
both preserve accepted pixels and must recover to the same cold image. Admission
refusal simulates the pool's Parked branch; it does not prove natural device
memory exhaustion or text-atlas pressure. Hooks are absent from normal builds.
No reported timing alone establishes full-product acceptance or a speedup over
the previous single-view paths. Python and window coverage are separate gates.

## Python CPU attribution and font metrics

Use the build runtime `.venv-baseline/Scripts/python.exe` and set `PYTHONPATH`
to an extracted candidate wheel. `frontend_phases.py --output <file.json>`
measures exclusive CPU scopes around official layout and PlotQ adaptation; nested
scopes are subtracted before accounting. The sum plus `unscoped_ns` equals each
observed frame. This is an instrumented attribution run, separate from ordinary
frame acceptance. `native_call_ns` includes bridge/driver CPU work, never a GPU
query. Older artifacts also include the short Python composition commit in that
field; the current backend reports `frontend_commit_ns` separately.

`font_height_guards.py` compares the bound-face font-height hook with official
SFNT lookup through 108 combinations of DPI, mutable font size, line spacing and
quarter-turn rotation. Every comparison reads complete RGBA pixels outside the
timed benchmark. `pair_python.py --baseline <package A> --candidate <package B>
--output <directory>` runs three alternating process pairs and compares all five
case images after public camera/style/order mutations. Run performance processes
sequentially, without overlapping diagnostic workloads. Record p50/p95/max and
the observed count over 5 ms; a lower median alone cannot pass the user gate.
