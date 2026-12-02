# Zero-size LUT and ordered initialization

The common CPU ColorLut now represents zero regular bins plus three sentinels. ListedColormap with no colors is valid. LinearSegmentedColormap with zero bins accepts callable channels (including a missing alpha declaration); segment-array channels retain the upstream ValueError boundary. Position queries accept a zero sample count.

Sentinel updates use one native function and execute under, over, then bad in order. This matters for zero-size tables: the default over row inherits the old last row before the new bad value is written. Explicit standard updates preserve ndarray identity. LUT indexing infers invalid values after scaling, so zero-bin Inf¡Á0 becomes bad without an explicit mask, while explicit-mask precedence still maps an unmasked NaN to raw row zero.

Segmented initialization is now a native transaction receiving channels individually. Each channel is validated before the next external callable runs. The LUT remains local until complete; an overridden extremes method sees the published raw table exactly once. Per-channel size and gamma are captured before its callback. This reuses the existing table kernel and adds no Python numeric initialization fallback.

Independent upstream fixtures cover 200 declarations across listed, segment-array, callable, scalar-callable and explicit-alpha tables; float16/32/64, signed and unsigned input; masks, alpha and bytes; and two successive bad-color updates. Direct and unchanged gx.7 static-source entrypoints use the same fixture. Additional checks cover stopping later callbacks on a failed channel and one-time custom extremes dispatch. Four core color oracle aggregates and strict CPU Clippy pass.

MultiNorm needs no duplicate numerical implementation: its existing structured-array validation, tuple dispatch and callback aggregation delegate to the native component norm facades. Three standard-source checks verify component numeric guards, one parent autoscale notification, and retained shape/clip errors. Prior 106 color and 456 ScaleNorm static cases are rerun against this GX wheel.

This closes the CPU zero-LUT boundary. The image GPU profile retains its existing LUT-bin validation. Multivar/Bivar composition and typed LUT behavior remain separate work, along with NumPy-compatible byte casts for explicitly mutated out-of-range LUT entries. The checks do not claim reproduction of NumPy floating-point warning emission.

Acceptance uses the unchanged earlier Matplotlib gx.7 source wheel (`a9cd6fc551df5207b7c11af8a07ab48e4f6ed5f0937367e15b87d913c27b1c0a`) and the new GX CPU wheel (`4762cc68043aa9280d7304c86008a49ffb2a3cb121e8c81f547fbffa955a1c0a`), both extracted without edits. `native-color-empty-lut-checks/` records artifact/fixture hashes and all five final Python logs. All new build output and Cargo target files are on C drive.
