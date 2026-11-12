# C03 closed-path resource probe

Status: implemented, statically compiled, **NOT RUN**. This standalone package
does not run on import or build. It currently covers five closed/mixed Path2D
inputs, not all Line2D/Dash/multi-Figure resource behaviour.

`probe` creates a GPU renderer and draws; run only on explicit user instruction.
It requires a release build. Phases are cold, identical redraw, update of all
paths, clear/empty, rebuild, then cold-start churn rounds. Driver status reads
are diagnostic copies; this is a resource probe, not a no-readback benchmark.

The gate uses the exact adapter in `tools/gx-acceptance/src/resources/`. Result
hashes are sealed separately and the evaluator compares them to independently
supplied expected standard/source identities. Local envelopes are provenance
records, not authenticated execution attestations.

Future command shapes (not executed in this review), from the repository root:

```text
cargo run --release --locked --manifest-path experiments/2026-11-12-c03-resources/Cargo.toml -- probe <spec.json> <NEW-result.json>
cargo run --release --locked --manifest-path experiments/2026-11-12-c03-resources/Cargo.toml -- seal <result.json> <NEW-envelope.json> <standard-sha256> <source-sha256>
cargo run --release --locked --manifest-path experiments/2026-11-12-c03-resources/Cargo.toml -- gate <spec.json> <result.json> <EXPECTED-standard-sha256> <EXPECTED-source-sha256> [envelope.json] [budget.json]
```

For `gate`, PASS=0, FAIL=1, REVIEW_REQUIRED=2, NOT_RUN=3. Invalid arguments or
malformed files return an error. Do not derive the expected identity from the
envelope being checked. Do not relabel old results to a new source.

Without a frozen budget, healthy evidence remains REVIEW_REQUIRED. No current
official profile was changed to approve resource budgets. The optional
`Standard.resources` adapter reads existing external evidence and never starts
this probe automatically.
