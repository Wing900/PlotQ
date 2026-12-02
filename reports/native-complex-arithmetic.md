# Native complex source operations

The shared numeric module retains two component values, explicit F32/F64 precision, and the multiplication source loop. It calls the shared single-evaluation FMA runtime; runtime errors propagate. No Python arithmetic fallback is used.

Pinned references: NumPy 2.5.4 on the official Windows baseline environment. Source definitions are [complex SIMD arithmetic](https://raw.githubusercontent.com/numpy/numpy/a3d0ef1df045b858e68115001fdabc930bb3b68c/numpy/_core/src/umath/loops_arithm_fp.dispatch.c.src) and [complex division/comparison loops](https://raw.githubusercontent.com/numpy/numpy/a3d0ef1df045b858e68115001fdabc930bb3b68c/numpy/_core/src/umath/loops.c.src).

Pinned commit, both complete source hashes, exact excerpt line ranges, tag-byte verification, and the existing NumPy license are recorded in [upstream metadata](native-complex-arithmetic-upstream.json).

## Validation

- 9,800 independent array arithmetic cases for non-overlapping SIMD output and 9,800 for overlapping output: both components compared with strict `to_bits()` equality, including positive/negative signaling and quiet NaN payloads; operation flags compared exactly. There is no NaN-equivalence exemption.
- 968 comparison, search ordering, and clip cases include signaling/quiet NaNs, signed zero, infinities, and component ordering. Clip preserves NaN storage and chooses the declared bounds on equality.
- Random finite exponent ranges, cancellation, overflow, normal/subnormal boundaries, zero divisors, and explicit signaling NaN storage supplement ordinary values.
- Eight native floating-environment modes verify payload selection uses pure integer-bit predicates without leaking an INVALID flag. Source arithmetic/comparison stages retain their distinct status rules.
- Two float-storage tests passed, including 2,560 component bit roundtrips and explicit cast status checks.
- CPU Python bridge strict Clippy passed with `--no-default-features --features text`.

`MultiplyMode::Vector` rounds imaginary-component products before FMA. `MultiplyMode::Overlapping` uses the same real-component result order and rounds the real-times-imaginary product before the imaginary FMA. The caller retains this source declaration; dispatch does not infer it from value contents.

NaN operand precedence is an explicit storage rule for each source instruction order. Payload selection follows the single numerical evaluation and does not recompute arithmetic or synthesize flags. FMSUB preserves a propagated NaN addend sign; the two multiplication modes retain distinct precedence.

The shared single-storage codec now recovers widened F32 NaN storage without quieting. Explicit single-to-double casting remains a separate operation with its own invalid status.

## Integration boundary

This batch provides array arithmetic and comparison/clip primitives. Python scalar complex operators, complex power, magnitude, host warning publication and LUT integration are separate source stages. This report does not claim those stages are complete. The staged LUT initializer remains an uncommitted work in progress while its complex and mixed-dtype cast boundaries are connected.
