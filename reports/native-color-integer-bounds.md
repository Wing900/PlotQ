# Exact scalar difference for normalization bounds

PowerNorm receives Python integers when `_sanitize_extrema` calls `.item()` on NumPy integer extrema. Converting these bounds to ndarray declarations before subtraction caused integer dtype rejection; converting them to float before subtraction would lose small spans near large integer limits.

`numeric::integer::subtract_signed` now computes arbitrary signed integer subtraction directly from two's-complement little-endian byte declarations. Python `to_bytes`/`from_bytes` are transport only. The shared scalar-difference bridge preserves raw Python integer results until the existing weak conversion source point. Python float subtraction has Python exception/warning behavior; NumPy typed scalar subtraction retains dtype wrapping and scalar overflow notification, while ndarray/0D integer loops wrap silently. Weak integer operands retain native conversion-domain errors, including the Windows C long intermediate and 64-bit conversion boundaries. Floating typed subtraction continues through the shared affine arithmetic kernel.

Power forward/inverse pass their raw bounds to this module. Linear Normalize retains its already-processed floating scalar declarations. No Python arithmetic fallback was added.

## Validation

- 864 official Matplotlib 3.11.2 PowerNorm cases: int8/uint8 through int64/uint64, NumPy scalar and 0D constructor inputs, ordinary/full MIN–MAX/near-MAX spans, F16/F32/F64 data, forward/inverse, ignore/warn/raise.
- All 864 provider and 864 direct static-source calls passed.
- 345 independent scalar-difference cases passed, including Python integers exceeding 1000 decimal digits, exact cancellation, typed scalar/0D integer overflow, weak integer conversion errors, and floating scalar/array warning names.
- Existing 675 Norm/Power and 303 linear-inverse cases passed; CPU strict Clippy passed.

The fixed fixtures and combined binary/source wheel hashes are recorded beside this report. Wider mixed floating weak-operand promotion callbacks and user-defined scalar subclasses remain part of the general numeric-stage audit; this report covers the concrete constructor regression and the explicit source modes in its fixtures.
