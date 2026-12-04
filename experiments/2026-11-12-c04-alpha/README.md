# C04 experimental alpha executor

Status: **executed on a real device / image comparison REVIEW_REQUIRED**.

This standalone crate compiles the coverage/composite scheduling, export and
presentation contracts and now also runs them. `--contract`, `--export` and
`--present` stay CPU-only demonstrations; `--run` creates the DX12 adapter and
executes the transparent frame path:

```text
cargo run --manifest-path experiments/2026-11-12-c04-alpha/Cargo.toml --offline --jobs 2 -- --run
```

Recorded result (2026-11-12, Intel Iris Xe / DX12 / MSAA 4 / Rgba8UnormSrgb):

```text
device adapter="Intel(R) Iris(R) Xe Graphics" backend=Dx12 device_type=IntegratedGpu driver="31.0.101.4502" samples=4 format=Rgba8UnormSrgb
export_before_draw=no experimental composite frame was submitted for the current scene
translucent_dash export=160x120 bytes=76800 scene_passes=2 coverage_draws=1 max_alpha=255
alpha_zero export=160x120 non_white=0 skipped_zero_alpha=1 scene_passes=1
transparent_background export=64x48 max_alpha=128 alpha_zero_pixels=2448
renderer_replaced export=128x96
```

Source: `src-core/plotq-core/src/render/composite/frame/`. It reuses existing GPU
stroke geometry and accumulates each artist once into a single-sample encoded
scene. Window presentation stays on the GPU; export requires explicit readback.
The ordinary opaque renderer continues to reject transparent inputs.

Static check:

```text
cargo clippy --manifest-path experiments/2026-11-12-c04-alpha/Cargo.toml --all-targets --locked --offline -- -D warnings
```

Evidence and per-phase verdicts are in
the validation record（历史记录已归档：`reports/2026-11-12-c04-validation.md`）; the phase-1
suite is green (377 passed / 0 failed / 6 ignored) after the nine failures were
dispositioned. The post-compute/pre-submit abort/retry contract is covered by
the ignored DX12 test in
`src-core/plotq-core/src/render/offscreen/composite.rs`. The implementation
history is in
this integration round（历史记录已归档：`reports/2026-11-12-c04-integration-ds.md`）. No
image threshold, performance figure or RSS budget is approved here.
