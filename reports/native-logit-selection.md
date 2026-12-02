# Logit selection-only stages

The new pure formatter stages select minor tick locations without calling the label formatter. `facade_logit.logit_set_locs` retains the standard array copy, in-place `_labelled.clear()`, original scalar objects, short-circuit return points, and final set update. The outer source method remains inactive pending the remaining input-domain audit.

Spacing diagnostics publish before rereading the owner's `_locs` length. Sorting completes before reading the final `_minor_number`, so a failed key lookup leaves that later attribute unread. Replacing `_locs` in a warning callback affects that later length; mutating the original input affects the scalar objects published by the final update. Callback exceptions preserve identity and the already-cleared set.

Real CPU wheel acceptance: **1,965 cases** frozen independently from Matplotlib 3.11.2. The matrix covers F16/F32/F64, major/minor modes, empty/ideal/nonideal/duplicate/NaN/infinite locations, four NumPy policies, negative and zero minor counts, 65/129-element arrays, callback mutations of original and owner arrays, late property access, callback exception identity, and 24 signaling-NaN cases. `native-logit-selection.json` records the fixture and native binary hashes.

The shared typed ndarray visitor retains storage bits. Its explicit `Scalar.float_preserving_nan()` conversion widens F16/F32 NaN payload and quiet/signaling bits without arithmetic. Existing `float()` callers retain their prior conversion contract. Reciprocal/subtract operations quiet signaling NaNs before the logarithm stage; the added tests verify their original invalid-event order. This acceptance does not claim general NumPy `log` replacement.

The Rust index sorter follows the CPython 3.12 run schedule, binary insertion, forward/backward gallops, and merge tie rules. It handles long unordered NaN keys without a size-based rejection. A separate **750-case** frozen ordering oracle passes, covering lengths through 2,049, signed zero, infinities, duplicates, NaN placement, and long runs. The baseline interpreter is CPython 3.12.1; the implementation reference is CPython 3.12.10. The source reference and license are recorded alongside `sort.rs`. Both source-file hashes appear in `native-logit-selection-keys.json`. These 750 standalone checks are separate from the wheel matrix.

Commands with baseline Python:

```text
tools/logit_selection_oracle.py --fixture tests/fixtures/logit-selection.json
tools/logit_selection_oracle.py --fixture tests/fixtures/logit-selection.json --site <unmodified-wheel-site> --report reports/native-logit-selection.json
tools/logit_selection_keys_oracle.py --fixture tests/fixtures/logit-selection-keys.json --scratch <C-temp-dir> --report reports/native-logit-selection-keys.json
```

Accepted wheel/site: `C:/Users/曾艺彬/AppData/Local/Temp/gx-logit-selection/snan-wheels` and adjacent `snan-site`. The independent temporary worktree was used for a compile check only; the accepted wheel was built from the main integration workspace. CPU strict clippy and standalone sorter clippy are separate checks.

Remaining before standard source activation: integer scalar overflow/abs semantics, mixed custom numeric scalars and arbitrary-size policy integers, broader native logarithm selection stress, convergence of the older batch `LogitFormatter.format` selection path onto these stages, and the rest of the direct numeric Formatter/Locator contract. No source recipe is activated by this increment, and `log_layout_frame` remains pending full axis/ticker cutover. This report does not declare C4 or C7 complete.
