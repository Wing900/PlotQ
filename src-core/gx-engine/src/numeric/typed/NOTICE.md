# NumPy scalar arithmetic semantics

`scalar.rs` implements the pinned NumPy 2.5.4 scalar operation protocol.
The signed-64 `AbsoluteGuard` diagnostic reproduces the source's compiler
fallback, including its asymmetric signed-minimum behavior. It expresses
signed wrapping explicitly in Rust; `Checked` retains intrinsic semantics.

References (NumPy tag `v2.5.4`, BSD-3-Clause):

- `numpy/_core/src/umath/scalarmath.c.src`, lines 52–145, 290–343,
  379–411, and 1180–1310: arithmetic, dtype dispatch and diagnostic boundaries.
  SHA-256 `de88e3cb72bae1f44f7e1eab9ec8473ce5a36b3dadec297abf091ac23e3211b3`.
- `numpy/_core/src/common/templ_common.h.src`, lines 27–49: multiplication
  overflow guard. SHA-256
  `dedc454689bab90b208d4ee949b1138488f69c1cd2a0b284873af4ca6c05375c`.

Source URLs:
https://raw.githubusercontent.com/numpy/numpy/v2.5.4/numpy/_core/src/umath/scalarmath.c.src
https://raw.githubusercontent.com/numpy/numpy/v2.5.4/numpy/_core/src/common/templ_common.h.src

Copyright (c) 2005-2025, NumPy Developers. All rights reserved.
The complete license is retained in
`src-core/gx-numeric-runtime/native/NUMPY-LICENSE.txt`, included alongside this
notice in the native wheel's license metadata and archive.

The real and complex NaN operand priorities are pinned Windows wheel behavior,
verified independently; the portable source formulas alone do not specify
NaN payload selection. Scalar complex arithmetic uses independent products,
separate from the existing array SIMD/overlap FMA execution modes.

The builtin Python complex branch also checks CPython v3.12.1
`Objects/complexobject.c`, lines 23–55, SHA-256
`9259f0c0d411abd31ca914b08609b1a089149769dd5997ff2e40623480104c92`:
https://raw.githubusercontent.com/python/cpython/v3.12.1/Objects/complexobject.c
Its license is retained in
`src-core/gx-engine/src/solve/axis/logit_selection/LICENSE-cpython.txt` and is
included in the wheel. The Python branch suppresses NumPy event publication;
its arithmetic shares the explicit scalar operation sequence.
