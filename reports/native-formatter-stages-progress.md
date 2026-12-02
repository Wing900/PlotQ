# Formatter numerical stages: partial implementation

The standard set_locs virtual-dispatch sequence will remain in the source facade. Numeric methods are split at host-observable callback boundaries; no blanket atomic state update is substituted for the original partial-state behavior. No formatter stage source recipe is activated yet.

Scalar _set_format is implemented as four pure queries with immutable, invocation-local products:

1. Capture the source array and offset, convert the floating scalar, then publish cast diagnostics.
2. Reread the captured array after callbacks and perform subtraction. Publish its diagnostics before reading _orderOfMagnitude. Integer subtraction retains its checked typed path.
3. Read the current exponent, divide and calculate ptp/zero-range fallbacks. Publish diagnostics before rereading the current _locs length for trimming.
4. Refine decimal precision. Publish diagnostics, assign the plain _format, then read math/TeX flags and assign the wrapped form if required.

Each query returns preceding OperationEvents plus either a product or a deferred terminal exception. The adapter uses the existing numeric_diagnostics publisher before raising that exception. A callback can therefore change the exponent between subtraction and power evaluation, or fail before a later format assignment. Temporary ScalarCast/Difference/Normalized products have no Figure/session identity, persistent cache or mutable authority.

Arithmetic supports F16/F32/F64 with strong NumPy versus weak Python offset promotion. Weak scalar casts suppress storage underflow and retain overflow events. NumPy decimal rounding converts its scale before both multiply and divide; two conversion events remain distinct. Signed/unsigned 8/16/32/64 subtraction uses exact integer storage wrapping before floating true-divide promotion. Weak Python integer bounds are checked first against the host C-long/64-bit conversion domain and then the destination dtype. Boolean subtraction retains its source TypeError.

Independent Matplotlib 3.11.2 _set_format acceptance: 1,756 actual CPU-wheel cases pass. The matrix includes empty/singleton/duplicate locations, NaN/Inf, extreme/subnormal magnitudes, exponent power overflow, all four NumPy error policies, integer extrema and weak-scalar overflow errors. A dedicated callback case changes the exponent during cast overflow; the old _format survives and the subsequent power raises the correct OverflowError args. The final native SHA-256 is 179b6df490c4c47e9edbd6197a9aa535a26c7ce273dfc4e510aa102c9b0e83ff.

Reproduce: baseline Python runs tools/scalar_format_stage_oracle.py --fixture tests/fixtures/scalar-format-stages.json to capture. Add --site <unmodified-GX-wheel-extraction> --report reports/native-scalar-format-stages.json to check. The current wheel/site is under C:/Users/曾艺彬/AppData/Local/Temp/gx-scalar-selection/cast-site.

Offset/order stage evidence is recorded separately in native-scalar-selection-stages.md. Remaining: extended offset/order input domains, Logit selection-only, full user numeric/object/complex extension audit, integer/locale direct-label formatting, and static source activation. Existing batch format_labels must converge on the verified phase primitives after its established label-string matrix passes; both code paths are currently explicit during this migration. This report does not claim C4/C7 completion or removal of log_layout_frame.

The cast-before-array-loop regression independently mutates the original array to Inf or NaN, and separately replaces the owner array. The previous wheel failed the Inf case with overflow → exponent read → invalid, while official NumPy publishes overflow → invalid → exponent read. The current wheel matches all three cases; replacing the owner retains the original local array reference.
