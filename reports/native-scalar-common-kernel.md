# Scalar batch and staged selection share one kernel

`ScalarFormatter` batch formatting now calls the same offset boundary search, order-of-magnitude selection, subtraction/normalization, and decimal-precision stages used by the direct method adapters. The older duplicate searches and rounding loop are removed. Presentation remains separate from numeric selection.

The arbitrary 100-decimal ceiling is removed. A new independent 20-case official Matplotlib 3.11.2 oracle covers magnitudes from 1e-100 to 1e-320, with scientific notation and automatic offset enabled/disabled. The previous wheel fails the first non-scientific case with `axis numeric limit reached during tick label precision`; the new wheel matches labels, format strings, offset text and selected state in every case.

Validation on the new unmodified CPU wheel:

- 3,296 existing extended formatter cases pass, including 1,032 Scalar cases.
- 20 new extreme-precision cases pass.
- All 24 existing axis contract tests pass.
- CPU strict clippy passes.

`native-scalar-common-kernel.json` records the existing fixture, formatter source and native binary hashes; `native-scalar-common-extremes.json` records the new fixture and the same binary identity. Wheel/site: `C:/Users/曾艺彬/AppData/Local/Temp/gx-scalar-common/wheels` and adjacent `site`.

Reproduce with the baseline interpreter:

```text
tools/scalar_common_kernel_oracle.py --fixture tests/fixtures/scalar-common-kernel.json
tools/scalar_common_kernel_oracle.py --fixture tests/fixtures/scalar-common-kernel.json --site <wheel-site> --report reports/native-scalar-common-extremes.json
```

Set `PYTHONPATH` to that site before running `tests/python/native_extended_formatters.py`. Core contracts use `cargo test --locked --offline --manifest-path src-core/gx-engine/Cargo.toml --test axis_ticks_contract` with a C-drive target.

The side-effect-free batch API still maps phase failures to its existing AxisError contract and has no owner state to publish. Standard method adapters retain the finer callback/partial-state boundaries. Direct scalar call precision, integer Logit predicates, user extension domains and static source activation remain ongoing; this change does not declare C4/C7 complete.
