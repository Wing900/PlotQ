# Explicit complex logarithm runtime

The complex runtime reuses the existing `scope.h` environment/errno lifecycle and the existing Rust status/error mapping. Its checked slice interface validates lengths before entering C. `Implementation::System` and `Implementation::Source` are explicit declarations; no automatic fallback occurs.

The system C99 implementation differs from the pinned NumPy source on 1,685 of 3,016 independent cases. It remains an independently identified comparison implementation and must not be substituted for the accepted source mode.

Source mode preserves the rescaling, near-unit log1p expression, signed-zero branch, and component precision of [NumPy 2.5.4 npy_clog](https://github.com/numpy/numpy/blob/v2.5.4/numpy/_core/src/npymath/npy_math_complex.c.src). The original file's BSD notice is retained in `native/LICENSE-numpy-complex.txt`. The implementation uses owned C math code with the existing scoped FENV boundary; it does not call Python or link NumPy's solver.

The annotated v2.5.4 tag resolves to commit `a3d0ef1df045b858e68115001fdabc930bb3b68c`. `native-complex-log-upstream.json` records the full upstream SHA-256, Git blob identity, fixed-commit URL, excerpt ranges and hashes. The fixed-commit bytes were checked against the tag URL. `native-complex-log-upstream-excerpt.c` retains the complete introductory license and the selected clog section. The license file retains every copyright/condition/disclaimer line from that introductory notice and the selected section's CPython revision attribution; unrelated functions from the upstream file are not incorporated.

Independent NumPy 2.5.4 comparison passes all 17,992 output-bit and status-bit cases: binary32/binary64, random component storage, signed zeros, subnormal and extreme finite values, infinities, NaN payloads/signaling inputs, and near-unit circular samples. Reports retain the initial failed system probe separately. This is acceptance of the tested Windows runtime/source loop, not a claim about every platform's libm.

All eleven runtime tests pass with `test-hooks`, including same-length/empty declarations, zero-log status, and eight threads preserving rounding modes, pending flags and errno. Strict Clippy passes for all targets with `test-hooks`. System mode's signaling-NaN status is deliberately not assumed to match source mode; the environment test checks source status independently.

Reproduce the source comparison with `tools/complex_log_runtime_oracle.py --fixture tests/fixtures/complex-log-source-extended.json --probe <complex_probe.exe> --implementation source --report <report.json>`. Build the probe with `cargo build --locked --offline --manifest-path src-core/gx-numeric-runtime/Cargo.toml --example complex_probe`. Test and lint the same manifest with `--features test-hooks`; lint also uses `--all-targets -- -D warnings`.

No formatter or scale is switched by this component. Core adapters, complex Logit spacing, and source-specific log2/log10 constant arithmetic remain separate integration work. Existing real logarithm SIMD acceptance is independent of this complex loop.
