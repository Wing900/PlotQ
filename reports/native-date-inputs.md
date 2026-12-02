# Immutable date query inputs

`NativeDateInputs` owns copied timezone history/rules, locale tables/patterns and
three CRT process-timezone states. Its direct and batched methods use the shared
ordinal, local-time, formatting and TeX-wrapping kernels. Queries create no host
datetime and call no strftime. The resource owns no result cache; its caller
must supply the input revision and lifetime policy.

The Python declaration helper reads fixed and dateutil TZif metadata. C-locale
input construction is explicit and guarded. These helpers are preparation for
the eventual Figure input integration; no DateFormatter source recipe is active.

An independently captured Matplotlib 3.11.2 DateFormatter fixture contains 4,752
products/errors, using twelve timezone resources, three epochs, years 1..9998,
locale/ISO/clock/offset directives, TeX wrapping, Unicode, percent and NUL names.
All direct queries and 720 batched queries match. Additional checks retain the
input resource after its original declarations are mutated and preserve NaN/Inf
exception messages. Strict core/Python Clippy passes. The targeted unchanged
wheel binary hash is in native-date-inputs.json; other concurrent wheel changes
are outside this targeted claim.

Reproduce with baseline Python:

- `tools/date_inputs_oracle.py --fixture tests/fixtures/date-inputs.json`
- `tools/date_inputs_oracle.py --fixture tests/fixtures/date-inputs.json --site <wheel-extraction> --report reports/native-date-inputs.json`

The subsequent date-input-errors matrix closes 575 scalar boundary cases:
NaN/Inf, finite multiplication overflow, timedelta overflow, checked datetime64
addition overflow, NaT propagation, invalid UTC calendar messages and valid UTC
values whose local conversion overflows. UTC failures use the same shared wide
Gregorian calendar and Python float representation as other numeric queries.
The 4,752 formatting and 720 batch-query cases continue to pass, together with
75,457 typed representations, 88 template errors, 3,040 locale outputs and
3,296 extended formatter cases. Core date comparisons and strict CPU Clippy pass.

Non-C locale ingestion and Python surrogate-codepoint transport, native Figure
input/resource registration, general epoch dtype/parsing and typed NumPy-scalar
warning/callback semantics, custom timezone callback boundaries, date recurrence
and static public formatter activation remain open. The current source matrix
uses Python float ordinals and microsecond/coarser epoch declarations; it does
not establish every datetime64 unit's conversion behavior. This component adds
no fallback or activation flag.
