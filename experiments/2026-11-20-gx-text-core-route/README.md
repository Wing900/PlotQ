# PlotQ text core route experiment

Independent experiment crate for `tmp/gx-t4-t6/core-route-experiments-task.md`.
It answers one question with numbers: is the PlotQ text core route — bucket chosen on
the GPU, instance rows that survive sub-pixel motion, label uniforms carrying the
screen position — worth adopting, and where does it lose.

## Boundaries

- **The product is read-only.** `src-core/plotq-core` is a path dependency opened
  with `gpu-text`, `experimental-depth` and `test-hooks`. Nothing in this crate
  writes product sources. `scripts/run.ps1` re-checks
  `git diff --stat -- src-core tests Cargo.toml Cargo.lock` before and after every
  run and refuses to trust a run that moved it.
- **Fixed dependencies.** cosmic-text 0.19.0, glyphon 0.12.0, swash 0.2.10,
  wgpu 30.0.1, pollster 0.4.0, serde 1, serde_json 1, sha2 0.10, all under
  `--locked`. This crate's own `cargo` invocations may add `--offline`.
- **Output goes under** `output/<date>/gx-text-core-route/<run-id>/`.

## Suites

| Suite | What it measures |
|---|---|
| `oracle` | A1–A5: CPU reference vs two GPU spellings of the subpixel bucket |
| `clip` | A6: the open clip bound, from vertex → interpolation → predicate |
| `indirect` | B1–B3: indirect-addressing byte budget |
| `capacity` | C1–C4: phase count vs atlas and descriptor budget |
| `updates` | D1–D5: incremental vs bulk update cost curves |
| `lifecycle` | abort, grow, slot reuse, in-flight pinning, real GPU fence |
| `stream` | B3-stream: CPU build cost, build only (no fps claim) |
| `restore` | L7: change → update → restore, per-step pixel comparison |
| `diagnose` | L8: resident vs T3 on the first frame, ink boxes and counts |
| `baseline` | product resident/glyphon paired timing, 7 scenes |
| `all` | every suite above, each in `catch_unwind` so one broken stage cannot end the run |

## Running

```powershell
.\scripts\run.ps1 all
.\scripts\run.ps1 restore -RunId repeat-01
.\scripts\run.ps1 audit
```

```bash
cargo run --release --offline --manifest-path experiments/2026-11-20-gx-text-core-route/Cargo.toml \
  -- run --suite all --out output/2026-11-20/gx-text-core-route/<run-id>
python experiments/2026-11-20-gx-text-core-route/scripts/audit.py <run-dir>
```

## Reading the results

`scripts/audit.py` re-derives every claim from the raw rows under `runs/`. It
never reads the report. A number that appears in a report but cannot be
recomputed from raw rows is a defect.

Status vocabulary follows the task document: `FAIL` means *executed, and the
hypothesis was refuted* — it is a result, not an omission. A stage that did not
run is `BLOCKED` or `NOT_RUN`, and neither may be rewritten as `PASS`.

Two rules that came out of getting them wrong:

- **A blank image is not a match.** A pixel comparison needs ink in the
  reference. If the reference has no non-background pixel, equal images prove
  nothing and the stage must fail. L7 and L8 exist to enforce this.
- **An arm's own numbers are not a control.** A comparison arm that silently
  renders nothing, or that reads a stale frame, will happily agree with itself.

## Layout

```
Cargo.toml  Cargo.lock  README.md
src/
  main.rs           CLI only
  config.rs         fixed sizes, frames, scenes, seeds, budgets
  fixtures.rs       immutable frame inputs, frozen fonts, input hashes
  oracle.rs         real cosmic-text API, CPU/GPU numeric comparison
  gpu.rs            adapter/device, offscreen target, upload, readback, timestamps
  descriptors.rs    FamilyHandle, variant descriptors, full keys
  expanded.rs       32 B CPU-expanded control route
  indirect.rs       static instances, GPU bucket choice, quad generation
  indirect_suite.rs the B1–B3 byte-budget suite built on the above
  capacity.rs       1/4/16 phase capacity with real insert/evict observation
  updates.rs        incremental/bulk curves on one data model
  lifecycle.rs      abort, grow, slot reuse, in-flight protection
  metrics.rs        separate CPU / GPU / completion timing
  records.rs        JSONL schema, integrity, landing
  suite.rs          fixed execution list, failure isolation, continuous run
  restore.rs        L7 change-and-restore
  diagnose.rs       L8 resident-vs-T3 ink diagnosis
  stream.rs         CPU build cost for both routes
  phase_attribution.rs  keys and row writes per phase count
  nan_semantics.rs  device NaN comparison semantics, measured
  image.rs          image arms: T3 control and resident product path
  clip_bounds.rs    A6 probe
  baseline.rs       paired product timing
  shared.rs         shared helpers
  shaders/          bucket.wgsl, expanded.wgsl, indirect.wgsl
scripts/
  run.ps1           boundary check + run + audit
  audit.py          the nine checks from section 15
```
