# Affine inverse scalar and masked operations

Standard Normalize inverse now publishes its captured bound difference, source multiplication and final addition independently. Scalar inputs retain NumPy scalar event names and public scalar result types. Iterable inputs retain MaskedArray results. Native `MaskedAffine` keeps the intermediate numeric buffer resident through multiplication, masked restoration and addition, with one final public ndarray query.

Masked multiplication publishes under the original local divide/invalid-ignore policy. After callbacks return, shared `color::masked::restore` reads the current left-input data and captured source mask semantics. The subsequent NumPy-scalar-left addition uses ordinary ufunc semantics and its own global policy; it preserves the multiplication mask snapshot without restoring underlying values again. Masked scalar results retain the canonical masked constant.

The facade calls process_value and source array constructors at their source positions and retains captured bound scalars when callbacks replace norm properties. In-place changes to original values and masks are read at the required stages. Existing core affine arithmetic supplies each numerical value/status pair; the new masked helper handles structural restoration only.

## Evidence

303 independent official cases cover 300 combinations of binary16/32/64, scalar/0D/array/masked-array/masked-scalar input, ordinary/span-overflow/span-invalid/add-invalid bounds, and five error policies, plus three callbacks mutating data, masks and norm properties during span, multiply and add. Output type, dtype, shape, values, masks, errors, warnings, callback flags and callback-visible policy match.

Both provider and the unchanged gx.12 static-source wheel pass the two inverse groups. The previously pending 15 linear-inverse cases are now enabled, making the existing Normalize/PowerNorm suite 675 passing cases in four groups. Standard facade two-group and color facade six-group regressions and strict CPU Clippy pass. Exact wheel/source/fixture hashes are recorded in the checks manifest.

## Remaining work

Bivar operation scheduling, generated transform integration, LUT initialization and public LUT/resampling/export query paths remain separate work. Arbitrary scalar or ndarray subclass arithmetic overrides, process_value implementations changing the builtin arithmetic model, signaling-NaN payload propagation and malformed callback metadata mutations are outside this batch's verified domain. This closes the named affine inverse policy gap without claiming all color APIs are complete.
