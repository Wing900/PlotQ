# Native positional and percentage labels

`solve/axis/plain_formatter.rs` provides NullFormatter and ordered FixedFormatter
batch labels plus PercentFormatter's explicit/automatic decimals, signed scaling,
negative zero, nonfinite label strings, symbol escaping and Unicode minus policy.
The core receives rc policy explicitly. It allocates no renderer and performs no
Python calls. Shared TickBudget governs batch output; precision byte arithmetic
and string reservation reject unrepresentable requests before formatting.

`tools/percent_formatter_oracle.py` freezes 1,440 independent Matplotlib 3.11.2
configurations and 11,520 exact labels. The matrix covers signed scales, five view
spans including zero, four precision policies, literal symbols, both minus modes
and TeX escaping modes. Tests require exact string equality. Null/Fixed missing
positions and literal preservation, resource budgets, NaN/infinity and precision
overflow have additional contracts. Two tests and strict core Clippy pass.

TeX escaping is a formatter behavior only; it does not change the downstream
text admission policy. Fixed offsets, direct-call negative positions, remaining
builtin formatters and frontend query/composition wiring remain separate work.
The source/fixture hashes live in `tests/fixtures/percent-formatter-oracle`.
