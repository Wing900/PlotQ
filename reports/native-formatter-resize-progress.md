# Scalar callback resizing and native boolean gather

The independent 252-case source audit found 30 differences when the second weak-scalar cast callback resized or reshaped the original locations. Flattening comparison masks lost their individual shapes and changed broadcast/boolean-index errors. The failed snapshot remains in `native-formatter-resize-audit.json`.

Each native mask now retains the dimensions captured by its comparison operation. A checked pure selection product resolves shape broadcasting through the existing `numeric::broadcast`, then validates boolean indexing against the live source shape. It preserves NumPy's broadcast-before-index error priority, zero-length boolean dimension behavior, trailing unmasked dimensions, and the original error messages. Products remain ephemeral; no owner or cache was added. Invalid product sizes and allocation failure have explicit errors.

`_visible_locations` now receives the native gather result. Its Python `ravel()` and advanced-index expression have been removed. Numeric storage is copied by logical C-order byte ranges using the existing shared `numeric_array::serialized_storage` transport, preserving endian, signed zero and NaN payload bytes. Object arrays retain the existing Python object references through typed readonly ndarray access; no element conversion or numerical Python callback is introduced. NumPy is used only to construct the result array and its shape. Bounds are checked before byte slices or object reference lookup.

The final unmodified `resize-final-wheels` binary passes all 252 resize cases, 6,352 standard-source regressions including virtual dispatch and actual Agg draw, 450 object callback cases, and the original 48 domain cases. CPU strict Clippy passes. Reports retain fixture and native hashes; exact source and wheel hashes are in `native-formatter-resize-source-manifest.json`.

The independent audit spans three Scalar methods, one- and two-dimensional starting arrays, empty/shrink/grow/matrix/reshape/replacement callbacks, first/second event mutation, and mutation followed by a sentinel exception. The observed `_set_format` paths already matched before this change; the fixed differences concern offset/order predicates.

This component keeps the gx.14 recipe pending. Explicit ndarray/ufunc extension hooks and complex subclass arithmetic still need their own source-domain closure. The 252 scenarios establish the tested resize checkpoints, not arbitrary user callback behavior.
