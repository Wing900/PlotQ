# Bivariate lookup source-operation stages

The standard BivarColormap call now declares masked coordinate scaling, endpoint assignment, index selection, live LUT lookup, outside/bad row assignment, selected-color byte multiplication/casting, and alpha assignment as separate native operations. The convenience Rust mapper reuses the same coordinate/index/row kernels.

Float32 promotion uses the shared exact `float_storage::cast_single` codec. Small/0D ufunc inputs publish cast errors before multiplication; multidimensional or over-buffer inputs combine conversion status into the multiplication event. Multiplication retains its entry policy snapshot, while callback lookup follows the shared publisher. Prepared values and masks survive callbacks, and native writes complete before multiplication publication. Endpoint assignment and subsequent declarations observe live coordinate state. Non-native coordinate storage is structurally rebound at the original source point, and non-native LUT output dtype is retained.

The general color reader now shares `numeric_array::visit` for native/endian/noncontiguous ndarray transport. Legacy readers keep their previous widening behavior; bivariate coordinates and LUT declarations request signaling-preserving widening explicitly. No duplicate NaN codec or Python numerical fallback was introduced.

## Evidence

- 192 independently captured official Matplotlib 3.11.2 / NumPy 2.5.4 cases: three float precisions, sixteen scenarios, four error policies. Cases cover ordinary/overflow scaling, SNaN 1D/2D/over-buffer inputs, callback policy/data mutations, masked coordinates, selected-color bytes, live bad/outside colors, array/scalar/masked alpha, and endian input/output.
- 192 provider cases and 192 direct static-source calls passed against the same fixed fixture.
- Existing six Bivar boundary/old-numerical-path guards passed on the unchanged gx.12 source wheel.
- Three existing Bivar Rust oracle aggregates passed (192 tables, 144 coordinate cases, 120 lookup cases).
- Full core color aggregates, CPU strict Clippy, and Norm/Power 675, Linear inverse 303, and Power source-loop 216 regression cases passed.

## Remaining domains

This batch closes the lookup pipeline covered above. Circular clipping still uses the existing fused native geometry; its individual masked arithmetic events remain to be staged. Image/segmented LUT initialization diagnostics, broader alpha promotion/SNaN/callback combinations, general subclass protocol semantics, query/resampling/export, and callers of convenience APIs that do not publish returned diagnostics remain separate work. No full-domain completion claim is made.

The binary depends on the shared raw transport, `float_storage::cast_single`, and publisher `policy` parameter from the parallel numeric-stages batch. The manifest records the actual combined wheel and static-source identities.
