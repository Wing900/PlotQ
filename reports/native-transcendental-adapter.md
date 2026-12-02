# Native transcendental adapter

The core exports a closed Exp2 / Sinh / Asinh adapter backed by one runtime evaluation per input. F32 and F64 use the audited runtime batch boundary; F16 expands storage with pure integer bit conversion to F32, evaluates once, and combines pure-bit final half cast flags with that operation. No existing scale or color solver has been replaced in this batch.

## Validation

- NumPy 2.5.4 independent oracle: all 65,536 half bit patterns for each operation, 196,608 scalar results with exact output bits and flags.
- Three full-length vector cases also match every output bit and aggregate flag.
- The initial three value/length adapter tests pass in debug and release. The corrected release run passes all 15 numeric tests, including six adapter and three storage groups described below. Length rejection preserves the destination.
- Runtime environment tests: 6/6, including F32/F64 state restoration, invalid-operation paths, concurrent threads and panic restoration.
- Strict Clippy passes for runtime with test-hooks and core/Python with no default features.
- Release runtime probe retains the full 10,500-case comparison: 134 flag mismatches and 81 value mismatches across the wider candidate operation set. The adapter exposes only the three proven operations; those match all 2,250 F32/F64 scalar, contiguous, and strided cases. No universal CRT equivalence is claimed.

## Half signaling NaNs

The generic half codec quiets signaling NaNs before evaluation. Explicit storage-bit expansion and packing preserve the source operation: Exp2 and Asinh retain the signaling payload without invalid, while Sinh quiets it and reports invalid. Exhaustive scalar and vector fixtures cover these differences. This codec performs no second mathematical evaluation.

## Evidence and limits

Fixture hashes and NumPy version are recorded in native-transcendental-half-oracle.json. The release-wide comparison is native-numeric-runtime-release-probe.json. The oracle generator is tools/numeric_transcendental_half_oracle.py. Evidence applies to the current Windows/MSVC runtime and pinned NumPy environment; other platforms remain unverified. Actual solver integration and source-operation publication remain subsequent work.

## Whole-half environment failure and correction

The initial half adapter passed all value/status oracles but failed the new whole-adapter environment check: Exp2 over all 65,536 half patterns, round-to-nearest, no initially pending exceptions, changed the caller fenv bytes (probe status 1). The native C batch restored its own scope; Rust conversions outside that scope leaked floating status. Earlier F32/F64-only environment tests did not cover this boundary.

The correction adds numeric::half_storage with pure integer binary16 expansion and binary32 packing (nearest/ties-to-even), including exact cast flags. The adapter performs no floating comparisons or casts outside the runtime scope. NaNs retain source payload/signaling bits. This narrow codec does not replace cast_float(f64, F16), whose direct F64 rounding must avoid a double-rounding path.

The whole adapter now passes debug verification under four rounding modes, both empty and preexisting divide-by-zero pending state. Release verification passes all 15 numeric tests, including the six whole-half/operation tests, three pure-bit storage tests, and existing binary/cast/integer/unary/power oracles. The 190,472 independent NumPy F32-to-half midpoint/overflow cases pass exact bits and flags under all eight environments. Empty/error paths and eight concurrent thread environments also pass. Runtime tests pass 6/6, including panic restoration; runtime all-target strict Clippy and core strict Clippy pass. Test-only synchronous callbacks catch panic before returning through C, restore the outer environment, then resume unwinding on the Rust side.
