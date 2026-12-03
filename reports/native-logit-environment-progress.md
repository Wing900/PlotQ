# Whole complex-spacing environment guard

The whole spacing-plus-sort probe failed all 24 initial binary64 cases: ordinary finite values, zero division and SNaN, each under eight rounding/pending-flag modes. Failures therefore extend beyond a single NaN classification predicate. The recorded initial results and pre-guard reproducer are retained alongside the accepted report.

`numeric_runtime::scoped_kernel::run` now protects pure Rust kernels through the existing C `scope.h` lifecycle. It holds the caller environment, evaluates exactly one synchronous Rust closure, restores FENV and errno, then returns its value and captured status. No Python or user callback runs inside this guard. There is no second environment owner or global state. The FFI trampoline catches Rust panic payloads before returning through C; C restores the environment before Rust resumes the original payload. Nested scopes preserve their caller's pending flags.

Complex spacing and tuple sorting use this guard around their complete pure algorithms. Existing operation diagnostics remain the source of Python publications; captured incidental hardware status is not added as another warning event. A failed environment save/restore remains distinct from the source index error at the bridge.

Validation:

- All 48 final whole-wrapper cases pass for binary32/binary64, finite/zero/SNaN, eight environments, success and invalid-index return paths.
- Fifteen runtime tests pass, including a new eight-mode normal/nested/panic-identity test. Existing thread-local tests also pass.
- Runtime all-target strict Clippy with test-hooks and CPU bridge strict Clippy pass.
- The actual unmodified `guard-wheels` native wheel matches 972 complex scalar/mixed cases and 1,952 extended cases, retaining their warnings, values, copied state and callback identity.

The same wheel also includes the separately pending explicit complex-subclass adapter and passes its 150 callback cases. That extension is a distinct source batch; this guard does not claim closure of arbitrary extension hooks or activate gx.14. Exact source and wheel identities are in `native-logit-environment-source-manifest.json`.

Reproduce the accepted contract by building the `logit_environment` core example with `--features test-hooks`, then running `tools/logit_environment_oracle.py --probe <executable> --report <report>`. The script fails if any environment result is nonzero or the expected 48 cases are absent. The initial 24-case reproducer is `logit-environment-before-guard.rs` against commit `6fe5e2c`; its binary64 failure output was captured before the guard edit.
