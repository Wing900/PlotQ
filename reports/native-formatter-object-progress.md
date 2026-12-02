# Explicit object arithmetic and multidimensional storage

The original 48-case domain audit found 33 differences in the gx.14 candidate. That failed snapshot remains in `native-formatter-domain-audit.json`. The candidate recipe is now `.pending`; its isolated source wheel is a test artifact, not the supported default build.

The adapters now use the shared raw ndarray visitor for typed multidimensional predicates and subtraction. Boolean selection gathers C-order data. Object arrays use native orchestration of explicit object arithmetic/comparison/rint/log hooks. No original Python formatter solver is called. Offset preserves its second minimum conversion for sign; order prepares the complete absolute-value array, then reads offset before deciding whether to reduce the maximum. The transient products retain the necessary source objects across the original publication points.

Logit object spacing reuses the existing PowerSort index algorithm through an explicit comparison closure. Tuple identity/equality/less-than checks follow source order. After a comparator raises, the closure performs no more Python callbacks and the bridge returns the original exception. There is no second sorting implementation or persistent cache.

Actual wheel validation:

- 450 Scalar object cases: three stages, callback traces, first-error injection, exception identity, and partial state; all pass.
- 150 Logit object cases: spacing/log/negation/key arithmetic and comparator traces with first-error injection; all pass.
- 750 existing partial-order/NaN sort cases pass after the comparator extraction.
- 6,352 existing static-source stage cases, virtual dispatch, and actual Agg draw pass.
- CPU strict Clippy passes.

Native wheel: `C:/Users/曾艺彬/AppData/Local/Temp/gx-formatter-domain/logit-callback-final-wheels`; SHA-256 of its binary is `1029464e301d868820e96c420fd8c4c7dca5856b44685fe2fb195f7769a6e5c9`. The 48-case domain matrix is down to two differences, both Logit multidimensional error paths. `selection.rs` received whitespace-only rustfmt after this wheel; subsequent strict Clippy passed.

Activation remains pending. The two array errors, in-operation array resizing/broadcasting, broader float/int subclass overrides, custom ndarray/ufunc dispatch, and callbacks returning non-scalar objects still need independent source-domain closure. Passing these explicit object matrices does not establish arbitrary Python object compatibility or complete C4/C7 migration.

Reproduce with `tools/formatter_object_callbacks_oracle.py`, `tools/logit_object_callbacks_oracle.py`, and `tools/formatter_domain_oracle.py`, using each corresponding `tests/fixtures/*.json`, the isolated gx.14 source extraction, and the native wheel extraction. Each report includes fixture/native hashes. The initial failed report is retained separately from the current progress report.
