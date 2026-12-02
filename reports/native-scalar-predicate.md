# Scalar visibility predicate stages

The formatter adapter captures the original array reference, prepares each bound, publishes scalar-cast diagnostics, and then reads the array for that comparison. It publishes the left comparison before preparing the right bound. Original storage is gathered using native-selected indices after both comparisons; the offset/order reductions consume that selected product without applying a second visibility predicate.

This order matters when NumPy's weak-scalar conversion callback writes NaN into the array. It also preserves the distinction between mutation of the captured array and replacement of the owner's `_locs`. A callback exception propagates as the identical exception object, before either selection attribute is overwritten.

The independent official Matplotlib 3.11.2 fixture has 240 cases: float16/32/64 locations, weak Python versus NumPy float64 bounds, four error policies, mutation of each array element, owner-array replacement, and callback exception identity. All pass on the unmodified CPU wheel recorded in `native-scalar-predicate.json`. The same binary passes the existing 1,158 offset/order and 1,756 format-stage cases. CPU strict clippy passed.

The shared accepted wheel is at `C:/Users/曾艺彬/AppData/Local/Temp/gx-scale-overrides/accepted-wheels`; its extraction is the adjacent `accepted-site`. No wheel bytes were modified for this check. Reproduce with baseline Python:

```text
tools/scalar_predicate_oracle.py --fixture tests/fixtures/scalar-predicate.json
tools/scalar_predicate_oracle.py --fixture tests/fixtures/scalar-predicate.json --site <wheel-site> --report reports/native-scalar-predicate.json
```

This increment does not activate source recipes. Arbitrary custom comparison objects, multidimensional or callback-resized arrays, and exact ordering of view integers beyond f64 precision need further contract coverage before activation. The declared integer comparison primitive retains i128 values, but the view-order declaration still uses f64. Long NaN Logit ordering and the complete logarithm loop remain separate unfinished work. No persistent layout or formatter cache is added.
