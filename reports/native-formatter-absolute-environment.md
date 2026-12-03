# Post-absolute pure-stage environment protection

`logit_array::absolute_decade` now runs its complete logarithm, cast and tolerance calculation through the shared `scoped_kernel` guard. Explicit Python absolute-value callbacks execute before the guard; diagnostic publication and later user operators execute after restoration. No Python callback enters the C scope. Save/restore failure has a distinct `StageError::Environment` and becomes a Python RuntimeError rather than a source numeric error.

The independent core example checks 120 combinations: binary16/32/64, finite/zero/negative/infinite/SNaN, and all eight rounding/pending-flag modes. Every caller environment and errno check passes. The actual unmodified `absolute-wheels` native wheel also matches 150 complex operator callback cases and 2,412 array checkpoint cases. CPU strict Clippy passes. This batch does not change the source values or warning policy of the phase.

Reproduction: build `formatter_absolute_environment` with `--features test-hooks`; run `tools/logit_environment_oracle.py --cases 120 --probe <executable> --report <report>`. The tool's default remains the earlier 48-case whole-spacing contract. Product and wheel hashes are in `native-formatter-absolute-source-manifest.json`.

The source recipe remains pending. This result protects the measured pure tail, and does not assert that every formatter computation or explicit extension path has received a whole-wrapper FENV audit.
