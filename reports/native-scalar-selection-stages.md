# Scalar selection stages

This increment supplies independent offset and order stages through the existing pure `ticker_query` ABI. Source recipes remain inactive. It does not complete C4 or C7.

`formatter_offset` separates decimal-boundary discovery from the late `_offset_threshold` read. The adapter publishes discovery diagnostics before reading that mutable attribute, then publishes final arithmetic diagnostics before assigning `offset`. Early zero branches assign a Python integer; the computed branch assigns a NumPy float64 scalar.

`formatter_order` separates visible-location reduction, exponent arithmetic, and late `_powerlimits` reads. Integer input uses the existing checked IntegerPrecision declaration; zero/unsupported widths cannot enter arithmetic. Integer absolute values retain signed-minimum wrap before the reduction. Floating view subtraction preserves F16/F32/F64 storage. Domain and infinity conversion errors leave the previous exponent unchanged. The outer `set_locs` orchestration and virtual dispatch remain untouched.

Evidence is captured independently with official Matplotlib 3.11.2 using `tools/scalar_selection_stage_oracle.py`. The fixture covers 1,158 cases: float16/32/64 and int64/uint64 locations, four NumPy error policies, offset output scalar identity, view traces, callback mutation of threshold/power limits, zero-span domain failure, signed-minimum absolute value, and floating view overflow. `native-scalar-selection-stages.json` records the accepted fixture and native binary hashes. The expanded 1,756 `_set_format` cases are rerun on the same wheel.

Reproduction (baseline Python):

```text
tools/scalar_selection_stage_oracle.py --fixture tests/fixtures/scalar-selection-stages.json
tools/scalar_selection_stage_oracle.py --fixture tests/fixtures/scalar-selection-stages.json --site <unmodified-wheel-site> --report reports/native-scalar-selection-stages.json
```

Remaining acceptance boundaries before source activation:

- Weak Python scalar view comparisons, integer view subtraction, object/complex arrays, and user-defined scalar conversion callbacks need separate operation-stage coverage.
- The final threshold declaration currently uses an i32. Arbitrary Python integer thresholds and custom numeric policies need contract coverage.
- Offset search explicitly reports exhausted floating precision instead of entering an unbounded source generator when decimal conversion cannot distinguish locations. That exceptional domain is outside this fixture; no successful-source equivalence is claimed there.
- Existing batch formatter selection and these staged products must converge after their respective fixtures pass. No second persistent cache or owner has been introduced.
- Logit selection-only capture exists separately; its short-circuit, NaN ordering, and callback publication implementation remains pending.

No Python builtin solver fallback or dynamic source patch is added by this increment.
