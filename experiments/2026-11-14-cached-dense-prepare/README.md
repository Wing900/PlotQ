# Cached dense prepare (GX-E6)

Measures where the 5000-line dense transparent frame's CPU prepare time goes,
then whether a slot+generation index, a cached logical layout and a fused
prepare loop reduce it.

## Scene

`cached-n5000-transparent-dense`: 5000 two-point lines, 640x480, 100 DPI, MSAA4,
fixed clip, every endpoint replaced each frame. Opaque, sparse, style and static
variants exist for the correctness matrix.

## Arms

| arm | product switches | mechanism |
|-----|------------------|-----------|
| `c0` | merge points on, legacy skip on | frozen U3 control |
| `e0` | same as `c0` | the same path with the observation-only prepare split |
| `e1` | same as `c0` | slot and generation index (refuses to run until implemented) |

`c0` and `e0` run the identical product path. `e0` only adds the split, so the
split can be read against a total measured on the same code.

## Endpoint

```text
update -> prepare -> encode -> submit -> wait
```

`total_ns` is the primary endpoint: from the first model commit of a frame to
the end of the wait for that frame's submission. `prepare_ns` is the product
prepare call. `split` divides that same call into `validate`, `reserve`,
`geometry`, `instances`, `legacy`, `upload` and `finish`; the fields are
disjoint and sum to `prepare_ns`. `wait_ns` is a CPU block and is never reported
as GPU time.

The control is U3 (1 draw / 2 copies). The old 15001-copy control is not used.

## Build and run

```text
cargo build --release --target-dir ../../output/build/cached-dense-prepare
cargo run --release --target-dir ../../output/build/cached-dense-prepare -- --list
cargo run --release --target-dir ../../output/build/cached-dense-prepare -- \
  --scene cached-n5000-transparent-dense --arm e0 --out ../../output/<date>/<run-id> \
  --warmup 60 --frames 200 --round 0 --capture-states
```

Every run writes `runs/<scene>.<arm>.r<round>.json` with the schema
`gx.cached-dense-prepare.result/1`, the raw samples, the per-stage percentiles
and the frame counters.

## Gates

Before any long timing, the small matrix must pass:

1. `state-a` and `state-a2` agree byte for byte (frame determinism).
2. `state-a` agrees across arms (control and candidate pixels).
3. `legacy_slots == 0` with the skip on, and `copies == 2`.
4. `data_changed` and `style_changed` match the scene's update class.

Nothing here is run as part of static development. Every number stays NOT_RUN
until an authorized run produces the files.
