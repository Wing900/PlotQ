# Normalize forward source operations

`facade_normalization.linear` now schedules native subtraction, scalar bound subtraction and array division as separate source operations. `AffineArray` rereads its declared mutable array for each operation, writes the numerical result before returning diagnostics, and releases native borrows before Python publishes callbacks. Captured bound scalars remain stable when callbacks replace norm properties.

The reusable core `color::affine::assignment` uses the shared binary operation and output-cast primitives. Working precision and assignment precision are separate: a float32 array with a NumPy float64 bound computes in float64 and assigns back to float32. The existing core affine convenience function delegates to that same primitive; its existing aggregate value references remain unchanged.

Clipping fills masked channels in their original dtype before promotion. Fill-value conversion publishes separately, and the fill operation then reads current data and the captured mask object. It retains the difference between nomask and an explicit false mask. The shared scalar owner performs clipping. Array construction, widening storage and public mask wrapping remain explicit Python query boundaries.

## Evidence

40 independent official cases are exercised: 30 binary16/32/64 overflow/invalid policy cases, six masked clipping cases, two callback/raise cases observing subtraction writeback and retained local bounds, and two fill-conversion callback/raise cases. Both provider and unchanged gx.12 static-source entry points pass the two test groups. All ten core color aggregates, the existing two-group standard facade regression, six-group color facade regression and strict CPU Clippy pass. Exact wheel/source/fixture hashes are in the checks manifest.

The fixture additionally contains 60 captured linear-inverse/PowerNorm policy cases. Those cases are preparation for subsequent work and are explicitly excluded from this batch's passing count. Inverse, PowerNorm, Bivar, generated transforms and LUT construction diagnostics remain open; arbitrary malformed callback shape/dtype changes and signaling-NaN comparison behavior are not covered here.
