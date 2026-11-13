# Negative cases for the C05 comparator

Status: runnable entry point added and statically checked; not executed. No
fixture has been mutated on disk, and no comparator run is claimed. These are
the errors the first authorized comparison must be able to detect before any
threshold is discussed.

## Entry point

```powershell
cargo run --manifest-path experiments\2026-11-12-c05-linear-axes\Cargo.toml --locked --offline -- `
  negative `
  --scenes experiments\2026-11-12-c05-linear-axes\scenes.json `
  --oracle output\2026-11-12\c05-oracle\oracle.json `
  --candidate output\2026-11-12\c05-candidate\candidate.json `
  --out output\2026-11-12\c05-negative\negative.json
```

The command loads the real fixture and runs one unmutated positive control
through the same gate set and comparison as `compare`. That control must be
`MATCH` with exit `0`; when it is `DIFF`, `FAIL_STRUCTURE`, `NOT_RUN` or
`REVIEW_REQUIRED`, no mutation is evaluated, the artifact status is `NOT_RUN`
and the command exits `4`. A fixture that already disagrees can therefore
never lend its existing errors to a negative case.

Only then does the command apply one deterministic in-memory mutation per
case. A case passes when the observed status equals the designed status and at
least one evidence entry is new relative to the control: a diff location such
as `diff:<scene>:x.ticks[0].segment_px` or an issue code such as
`candidate_provenance_input`. An arbitrary `DIFF` is not a detection. Exit
codes: `0` when every case is detected, `4` when any case differs, skips, or
the positive control fails, `1` for usage or IO errors. It never prints `PASS`
and never treats `MATCH` as success; the artifact's `acceptance` is always
`NOT_CLAIMED`.

A case that cannot find a mutation target reports `SKIP` and fails the run, so
a fixture that stops exercising the case is visible instead of silently
passing. The `--out` artifact carries the control status plus
`expected_status`, `observed_status`, `expected_evidence`, a capped
`new_evidence` sample, `new_evidence_total`, `detected` and a short detail for
every case.

## Runnable cases

### 1. `missing-dpi-conversion`

- Mutation: every drawn tick segment is scaled by `72/dpi` about its anchor,
  the shape a candidate produces when it keeps point lengths as pixels.
- Expected: `DIFF`, with a new `diff:<scene>:<axis>.ticks[i].segment_px`
  entry while anchors stay correct.
- Why it matters: the contract freezes one conversion at the display boundary.

### 2. `y-flip`

- Mutation: every solved display point is mirrored with
  `y' = canvas_height - y`.
- Expected: `DIFF`, with a new `diff:<scene>:spines.<side>.endpoints_px`
  entry, plus tick `segment_px` entries.
- Why it matters: a symmetric-looking plot can hide an inverted y axis.

### 3. `draw-out-of-range-ticks`

- Mutation: every undrawn located tick is marked `drawn = true` and receives a
  drawn neighbour's geometry, so the file still satisfies the output gate.
- Expected: `DIFF`, with a new `diff:<scene>:<axis>.ticks[i].drawn` entry.
  The comparison stops at that flag before comparing the fabricated geometry.
- Fixture: scene `out-of-range-ticks` uses ranges that place the locator's
  boundary ticks outside the view, so the case has real undrawn ticks to
  mutate. Without such a tick the case reports `SKIP` and fails.
- Why it matters: the located array is kept and visibility is marked; drawing
  every located value hides the official `_update_ticks()` split.

### 4. `tampered-identity`

- Mutation: one hex digit of `identity.scenes_sha256` is flipped while the
  `provenance.input_sha256` pair keeps the original digest.
- Expected: `FAIL_STRUCTURE`, with a new
  `issue:candidate_provenance_input` entry; the oracle/candidate hash
  cross-check also fails.
- Why it matters: a candidate assembled against different input bytes must not
  be compared at all.

### 5. `missing-candidate`

- Mutation: the comparison is run with no candidate file.
- Expected: `NOT_RUN`, with a new `issue:candidate_missing` entry. An empty
  result must never become `MATCH`.

### 6. `missing-input`

- Mutation: the loader is pointed at a path that does not exist.
- Expected: `IO_ERROR`, with evidence containing `failed to read`, before any
  status exists.

## Design-only cases

These remain documented designs; the entry point does not run them yet.
Adding them requires the same treatment: one deterministic mutation, one
designed status, no placement math in the harness.

- Reversed-axis misordering: sort ticks ascending and pair labels with the
  sorted order. Expected `DIFF` on `loc` order or `label_text`.
- Omitted outward tick padding: use `pad_pt` only. Expected `DIFF` on label
  anchors for `out`/`inout`.
- `inout` full-length stroke: move one endpoint by half a tick length.
  Expected `DIFF` on tick segments.
- Offset text inlined into labels: append the offset string to every label.
  Expected `DIFF` on `label_text` and `formatter.offset`.
- Spine moved inward by the tick length: shift every spine and anchor.
  Expected `DIFF` on spine geometry and both anchors.

## Threshold discipline

The comparator reports the exact pixel or ULP delta for every case. The
proposed `1e-6 px` geometry bound is justified by pure f64 affine math, not
calibrated against these mutations. Negative-case calibration and any formal
threshold remain pending explicit authorization. A negative run passing only
proves these mistakes are detectable; it does not prove the candidate
matches the oracle, and it says nothing about the fixture until the positive
control itself is `MATCH`.

## Positive-control regression

`crates/axis-compare/src/negative.rs` carries three `#[cfg(test)]` regressions
for the gate the runner consults:

- a structurally valid report carrying one `beyond_tolerance` diff must fail
  `preflight`, so a numerically DIFF fixture cannot run the cases;
- a clean `MATCH` report with no evidence must pass `preflight`;
- a `FAIL_STRUCTURE` report must fail `preflight`.

They are compiled by `cargo check --all-targets`; this round did not execute
them.
