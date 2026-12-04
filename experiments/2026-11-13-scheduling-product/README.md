# 2026-11-13 scheduling product verification (C)

Independent verification driver for the round-3 product integration. It builds
against the live product tree (`src-core/plotq-core`), never a frozen copy, and
reads the frozen `gx.scheduling.workload/1` inputs from round 2.

## Arms

| arm | semantic | resources | requested strategy | status |
|---|---|---|---|---|
| `old-transparent-independent` | transparent | independent | old composite | implemented |
| `depth-transparent-independent` | transparent | independent | ordered MSAA depth | implemented (`depth`) |
| `opaque-arena` | opaque | arena | opaque single pass | implemented (`arena`) |
| `opaque-independent` | opaque | independent | opaque single pass | implemented |
| `depth-transparent-arena` | transparent | arena | ordered MSAA depth | implemented (`depth,arena`) |

The independent opaque and old composite arms are the regression controls.
All five arms are wired to the product; feature flags select the candidate arms.
Historical product measurements precede the root closure fixes. See
`reports/2026-11-13-scheduling-product-closure.md` for current verification status.

## Build

```text
cargo build --release --locked --features depth,arena --target-dir ../../output/build/scheduling-product/c
```

The crate has its own empty `[workspace]` table so the product workspace never
gains it as a member.

## Run

```text
scheduling-product-verify <workload.json> <out.json> --arm <arm> --run-id <id>
scheduling-product-verify <workload.json> <out.json> --arm <arm> --verify <rgba>
scheduling-product-verify --list-arms
```

`--verify` draws one frame after the timed loop and writes raw straight RGBA
plus an `.image.json` sidecar. Nothing is read back inside the timed loop.

## Frozen input reproduction

The two standard-library-only scripts in `scripts/` preserve C's original input
generators. No rendering or benchmark runs while generating inputs:

```text
python experiments/2026-11-13-scheduling-product/scripts/make_inputs.py tmp/scheduling-product/repro-inputs
python experiments/2026-11-13-scheduling-product/scripts/make_probe_inputs.py tmp/scheduling-product/repro-probes
```

Compare generated input bytes against `tests/fixtures/scheduling/workloads-manifest.json`
before sampling. It retains 27 frozen input hashes; the roughly 299 MiB of generated
JSON stays out of Git. Regeneration was not executed during root closure.

GPU tests, image experiments, window smoke and benchmarks require explicit user
authorization. Build/check commands compile the drivers without executing them.

## Extension point

`render_once` and `read_image` in `src/main.rs` are the only places that touch
the product's strategy selection. Keep orchestration here and product rendering
inside `plotq-core`; avoid copying product algorithms into this driver.
