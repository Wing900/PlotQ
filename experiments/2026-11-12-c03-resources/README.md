# C03 resource-lifecycle probe and gate

Status: implemented, statically compiled, **NOT RUN**. Building this package,
running workspace checks, or running `plan`/`evaluate` never creates a GPU
device. Only an explicitly authorized `resources --execute` invocation can, and
that invocation has not been performed.

The driver and the acceptance adapter compile the exact same gate source:
`tools/plotq-acceptance/src/resources/` is included here by path. There is one
implementation of the invariants and one implementation of the verdict rules.

## Commands

All commands below are documented shapes, not a record of execution. From the
repository root:

```text
cargo run --release --locked --manifest-path experiments/2026-11-12-c03-resources/Cargo.toml -- \
  probe <spec.json> <NEW-result.json> <standard-sha256> <source-sha256> <lock-sha256>

cargo run --release --locked --manifest-path experiments/2026-11-12-c03-resources/Cargo.toml -- \
  seal <result.json> <NEW-envelope.json>

cargo run --release --locked --manifest-path experiments/2026-11-12-c03-resources/Cargo.toml -- \
  gate <spec.json> <result.json> <EXPECTED-standard-sha256> <EXPECTED-source-sha256> \
       [envelope.json] [budget.json]
```

`probe` takes the three identities from outside. It hashes the spec it reads and
the executable it is running, and stamps all five values plus the creation time
into `provenance` inside the result. `seal` can only copy a provenance block that
the probe already wrote; a result without one is refused. An envelope therefore
can never relabel an old result onto a new source, because the harness and the
gate compare the envelope against the result's own provenance.

`gate` recomputes `expected_lock_sha256` from this package's `Cargo.lock` and
freezes the drawable count as `paths.len() + lines.len()`. Do not derive an
expected identity from the envelope being checked.

Gate exit codes: PASS=0, FAIL=1, REVIEW_REQUIRED=2, NOT_RUN=3. Malformed
arguments or unreadable files exit nonzero with a diagnostic.

## Schemas

`ProbeSpec.schema_version` selects the coverage level.

| Schema | Drawable inputs | Verdict ceiling |
| --- | --- | --- |
| 1 | `paths` only, no lines | REVIEW_REQUIRED, always |
| 2 | `paths` + `lines`, paired `_alt` sets, `create_close_iterations` | PASS when budgets are frozen |

Schema 1 evidence stays readable and gated, but a healthy schema-1 result is
recorded as REVIEW_REQUIRED with an explicit "expanded coverage required"
limitation. Historical evidence is never rewritten into schema 2.

The expanded spec is `specs/gpu-line-resources-v2.json`: 640x480, 100 DPI, six
rounds, two closed paths (triangle, cubic+line+close), and two Line2D lines
(solid eight-point zigzag, twelve-point `[6, 3]` butt/miter dash), with matching
`paths_alt`/`lines_alt` geometry for the update phase.

## Scenario coverage

Schema 2 records seven scenarios, all required by the gate:

| Scenario | Steps | Asserted |
| --- | --- | --- |
| `line2d` | cold, steady, update, remove, recreate | cold allocates and uploads; steady is free and still draws; update re-uploads without allocating; remove returns residency to zero; recreate allocates again |
| `dash` | cold, steady, update | cold tessellates and uploads dash data; steady does neither; update does both once |
| `curve_close` | cold, steady, update | cold expands curves; steady expands none; update expands exactly one |
| `capacity` | small, grow, shrink, reuse | small/grow allocate, shrink/reuse reuse the buffer while still uploading; residency stays at one |
| `remove_clear` | draw, remove, clear, empty | residency 2, then 1, then 0, then zero draws |
| `multi_renderer` | a_cold, b_cold, a_clear, b_draw | two independent renderers each draw, clearing A leaves B drawable |
| `create_close` | create_draw_drop x `create_close_iterations`, after_drop | every create allocates and draws and releases |

Each step records resident objects, buffer creations, draw calls, point upload
bytes, data-point scans, curve expansions, dash tessellations, dash upload
bytes, and an RSS sample.

## Harness execution

`cargo accept resources` is read-only: it writes `resource-execution.json` with
`NOT_AUTHORIZED`, writes `resources.json`/`summary.md` as `NOT_RUN`, exits 3, and
starts nothing.

`cargo accept resources --execute` is the only path that can launch the probe.
It requires `Standard.resources`, a spec under
`experiments/2026-11-12-c03-resources/specs/`, and `timeout_seconds` in 1..=600.
The program, working directory and argument vector are fixed in
`tools/plotq-acceptance/src/resource_exec.rs`; a standard cannot supply a shell
command. The build is capped at 180 s and the probe at the configured timeout.

Execution exit codes: EXECUTED=0, FAILED=1, NOT_AUTHORIZED=3, UNSUPPORTED=4,
TIMEOUT=5, MISSING_RESULT=6, STALE=7, TAMPERED=8. EXECUTED means only that the
probe ran and its identities matched; the gate still decides PASS /
REVIEW_REQUIRED / FAIL / NOT_RUN.

STALE means source, spec, lockfile or program bytes changed between the
pre-execution record and the post-execution check. TAMPERED means the result and
envelope disagree with each other or with the recorded identities. Both are
distinct from NOT_RUN, which means no authorized execution exists.

Receipts are content-linked local records. They show which bytes produced which
evidence. They are not cryptographic attestations.

## Limitations recorded by the probe

- Process RSS is recorded. It is not VRAM and is not compared against a
  device-memory budget.
- Dropping a renderer releases the logical object. It does not prove the driver
  returned memory immediately, so no immediate-VRAM-zero claim is made.
- Per-line resident capacity is not observable through the public API. Capacity
  is inferred from `buffer_creations` transitions, and line residency is reported
  as a coarse `resident_line_count() > 0` marker.
- GPU in-flight submission counts are not exposed. Every recorded draw waits for
  completion, so no in-flight ambiguity is claimed.

## Budgets

Without a frozen budget, healthy schema-2 evidence remains REVIEW_REQUIRED. No
official profile was changed to approve resource budgets, and the pending items
are `max_peak_rss_bytes` and `max_churn_growth_bytes`.
