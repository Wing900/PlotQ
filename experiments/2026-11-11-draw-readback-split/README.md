# Draw completion versus readback wait

Diagnostic-only experiment for the PlotQ offscreen stroke path. It answers one
question: on slow frames, is the CPU waiting before the GPU finishes the draw,
or after the draw while the texture copy and buffer map are outstanding?

## Paths

Existing `diagnose`:

```text
submit draw -> submit texture copy -> one wait -> mapped pixels
```

Split `diagnose-split`:

```text
submit draw -> poll draw submission, record draw_wait
            -> submit texture copy -> poll copy submission, record prepare/wait/copy
```

`draw_wait` is CPU wall-clock time spent in `Device::poll` for the exact
`SubmissionIndex` returned by the draw's `Queue::submit`. It includes queue
scheduling and any earlier outstanding GPU work. It is not a GPU timestamp.

## Protocol

- Release build of `gx-gpu-offscreen`, one executable for both paths.
- Inputs: `tests/fixtures/stroke-timing-v1/small.json` (128 points) and
  `dense.json` (16,384 points).
- Five alternating process pairs per workload; both orders occur.
- 10 warmup frames, 40 measured frames per process.
- After timing, each process renders two verification frames and reports their
  RGBA SHA-256. Existing and split hashes must match for every pair.
- Slowest 10% of frames per process (4 of 40) are summarized separately.

## Files

- `analyze.py`: reads `raw/*.json`, validates pair identity and pixel hashes,
  writes `analysis.json` and `summary.md`.
- Task card and one-off commands live in `tmp/ds-draw-readback-split/`.

Raw runs go to `output/YYYY-MM-DD/HHMMSS-draw-readback-split/`.

> **RETIRED 2026-11-11:** the `gx-gpu-offscreen` target and the CPU/lyon mesh pipeline were deleted. This analysis is historical; it cannot run against the current tree and does not validate the GPU line route.
