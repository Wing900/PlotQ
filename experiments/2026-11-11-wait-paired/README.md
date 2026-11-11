# Paired wait-strategy confirmation

This experiment asks one narrow question: is the transient 3–4 ms completion
stall caused by the blocking DX12 fence wait, or is it a property of the GPU
queue/fence itself?

## Design

- **A/A control**: `diagnose-split` against `diagnose-split`, 5 alternating
  process pairs per workload. This measures run-to-run noise for p50/p95.
- **A/B**: `diagnose-split` against `diagnose-callback`, 10 alternating process
  pairs per workload. The callback path polls `on_submitted_work_done` and
  avoids the per-iteration `SetEventOnCompletion`/`WaitForSingleObject` path.
- Each process warms up 10 frames and records 40.
- Every process renders two verification frames; all RGBA SHA-256 hashes for a
  workload must match across every process.
- Slow-frame counts use fixed 2 ms and 3 ms thresholds.

## Analysis

`analyze.py` reports paired p50/p95 differences, exact sign tests, bootstrap
95% confidence intervals for the median paired difference, and stage medians on
the slowest 10% of frames. The A/A block provides the noise floor; an A/B
difference inside that floor is not treated as evidence.

## Files

- `analyze.py`: reads `raw/*.json`, validates identities, writes `analysis.json`
  and `summary.md`.
- Task card and one-off commands live in `tmp/ds-wait-paired/`.

Raw runs go to `output/YYYY-MM-DD/HHMMSS-wait-paired/`.

> **RETIRED 2026-11-11:** the `gx-gpu-offscreen` target and the CPU/lyon mesh pipeline were deleted. This analysis is historical; it cannot run against the current tree and does not validate the GPU line route.
