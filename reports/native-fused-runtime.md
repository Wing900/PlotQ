# Shared fused multiply-add runtime

The checked runtime now exposes binary32 and binary64 ternary slice queries. Each element executes exactly one `fmaf` or `fma`; values and status come from that evaluation. Core `numeric::fused::fma_f32/fma_f64` returns a fallible `Outcome`. Callers propagate environment errors and retain source operation ordering. The F32 wrapper widens its result using the shared pure-bit storage codec.

Unary/binary and ternary entries share `gx_scope_begin/gx_scope_finish`, which save and restore the thread's floating environment and errno. Three initialized input slices and the output must have equal lengths. Safe Rust borrows prevent output aliasing; the C entry validates pointers for nonempty input, retains none, and performs no callback. Invalid lengths leave output unchanged. Core remains free of unsafe code; the existing runtime FFI module owns the audited boundary.

The API deliberately exposes a fused primitive, without choosing a NumPy complex-loop mode. Complex scalar/overlapping and SIMD loops can fuse different operand orderings. The color integration's independent fixtures own that ordering and aggregate intermediate and fused status into the original `multiply` event. This foundation does not claim their integration is complete.

Verification includes all nine runtime tests: fused cancellation where a separately rounded product would overflow or lose the residual, overflow/underflow/invalid status, empty and mismatched declarations, eight threads with rounding/pending flags, errno and panic restoration, and the prior unary source-layout tests. A core test checks the whole typed FMA wrapper, including F32 output widening, in all eight FENV modes. CPU strict Clippy passes.

The unverified-integration LnFma32 source mode, its NumPy-derived C header/license, and its oracle files remain in the isolated worktree and are excluded from this foundation.
