# Native complex Power source loop

The shared runtime now exposes paired F32/F64 `power_f32` / `power_f64` batches. The core adapter retains raw NaN storage with the shared bit codecs, validates lengths, and publishes caller output only after successful runtime completion. Runtime errors propagate; no numerical fallback is selected.

The pinned NumPy source supplies zero handling and integer exponent shortcuts; general exponents call system `cpowf` / `cpow` once inside the shared floating environment scope. The implementation and upstream excerpt retain BSD attribution. This source branch is an inference supported by the fixed Windows baseline comparisons and observed binary imports; the upstream HAVE_CPOW compile macro was not directly read. Cross-platform CRT equivalence is unverified.

Validation: 3,036 independent NumPy 2.5.4 cases compare every component bit, including signed signaling/quiet NaNs, and raw floating flags. The set contains 988 edge pairs and 2,048 seeded finite random pairs. Two combined precision batches reproduce all expected bits and union flags. Empty/invalid-length/F16 declarations and eight thread-environment modes are covered. All three targeted core tests and CPU Python strict Clippy passed.

The separate pending LUT consumer passed 3,136 direct queries and 2,116 initialization cases against the fixed Matplotlib 3.11.2 baseline. Provider and existing static facade initialization passed, including a guard poisoning former NumPy numerical entrypoints. These consumers and their remaining object-domain work are excluded from this foundational commit.
