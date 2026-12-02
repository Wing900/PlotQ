# Logit batch selection shares the staged kernel

`LogitFormatter::format` now calls `logit_numeric::ideal`, `logit_numeric::spacing`, and `logit_selection::select`. The duplicate arithmetic, total-order sort, and tail selection were removed. Presentation still uses the existing published-state formatter. Batch terminal conversion failures remain explicit `AxisError::NumericLimit`; this pure aggregate API does not publish host diagnostic callbacks.

CPU strict Clippy passed. The actual wheel at `C:/Users/曾艺彬/AppData/Local/Temp/gx-formatter-domain/wheels` passed all 3,296 extended formatter cases. Its native binary SHA-256 is `1fbd40f52d011b84407367ba25f78c26954f59ec3271e5ed0720acea5b451600`. This parallel snapshot also contains the uncommitted domain adapters; batch selection is independently confined to `src-core/gx-engine/src/solve/axis/logit_formatter.rs`.

Run `tests/python/native_extended_formatters.py` with `PYTHONPATH` pointing to an unmodified extraction of that wheel. The same wheel passed the 6,352 staged source regressions and actual Agg draw; those checks verify the adapters and do not establish full source-domain acceptance. The separate domain audit still records unresolved errors and callbacks, so static source activation remains pending.
