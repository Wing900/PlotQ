# Bulk short-line update experiment

Measures whether the product can replace 15001 `copy_buffer_to_buffer`
commands per frame with at most 4, on 5000 two-point lines that update every
frame, without changing the image or the resource accounting.

**Status: NOT_RUN.** This package exists so an authorized run has a frozen
instrument. No number in this repository comes from it yet.

## Arms

Every arm runs the product depth route with MSAA4, the shared arena and the
instanced short-line fast path enabled. Arms differ only in two switches.

| arm | `set_merge_points` | `set_skip_legacy_uniforms` | what it isolates |
|-----|--------------------|----------------------------|------------------|
| `c0` | off | off | control: one copy per line |
| `u1` | off | on | dropping per-artist uniform writes a batch replaces |
| `u2` | on | off | merging arena point writes into legal spans |
| `u3` | on | on | both, the candidate |

`c0` is the historical product path with the arena and instancing on, so every
other arm is compared against the same baseline.

## Scenes

`--list` prints the matrix. The decisive scene is
`short-n5000-transparent-dense`: 5000 two-point lines, both points replaced
every frame, alpha 0.5, so the depth route draws every slot through a batch.

The sweep covers 1, 128, 500, 2000 and 5000 lines for dense and static updates,
plus sparse (every 10th and every 100th line) and view/style updates at 500 and
5000 lines. Both opaque and transparent variants exist for every combination.

## Endpoint

`total_ns` runs from the first model commit of a frame to the end of the wait
for that frame's submission. Input generation, warmup, tracing, PNG writes and
pixel readback stay outside the measured region. `wait_ns` is a CPU block that
includes driver and scheduling cost; it is never GPU execution time.

## Gates

| gate | criterion |
|---|---|
| dense copy count | `c0` 15001, `u3` at most 4 |
| dense legacy bytes | zero uniform bytes written for instanced slots |
| image agreement | `state-a` SHA-256 equal across all four arms |
| determinism | `state-a` equals `state-a2` within an arm |
| GO | median of the five per-round `u3/c0` p50 ratios at most 0.50, and the p95 ratio median at most 1.05 |
| regression | small, static and sparse scenes keep a p50 and p95 ratio median at most 1.10 |

## Running

Build with a dedicated target directory so the product workspace stays clean:

```
cargo build --release --target-dir ../../output/build/bulk-short-line-update
```

Then, per scene and arm, five rounds with alternating arm order:

```
target/release/bulk-short-line-update --scene short-n5000-transparent-dense \
    --arm u3 --round 0 --warmup 60 --frames 200 --out output/<run-id>-bulk-short-line-update
```

After all rounds:

```
python scripts/pair.py --dir output/<run-id>-bulk-short-line-update --out summary.json
python scripts/plot.py --dir output/<run-id>-bulk-short-line-update
```

## What the counters mean

`copies` counts `copy_buffer_to_buffer` commands the frame's upload flush
encoded. `writes` counts recorded upload writes. `merged_point_spans` is the
number of point copies the arena issued for the whole frame; one means every
dirty byte merged into a single span. `unowned_gap_bytes` is the size of the
gaps that forced a second span, so a frame needing more than one copy explains
itself.
