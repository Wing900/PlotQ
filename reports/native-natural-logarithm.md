# Native natural logarithm source modes

This batch provides an explicit numerical primitive; scale dispatch remains a separate integration step. It does not replace unverified exponential or complex loops.

`Ln` evaluates the system source loop once. `LnFma32` evaluates the pinned NumPy 2.5.4 binary32 AVX2/FMA polynomial once, using scalar lanes with the same coefficient and rounding order. Binary16 and binary64 reject `LnFma32` before writing output. The Python private unary query accepts `source_mode="system"` or `source_mode="numpy_fma32"` for `log`; callers must declare the actual source loop.

The polynomial and coefficients derive from NumPy's `loops_exponent_log.dispatch.c.src` and `npy_simd_data.h`. The retained `native/NUMPY-LICENSE.txt` contains its BSD license. No system-log fallback is selected for failed FMA declarations.

## Independent validation

- NumPy 2.5.4 default X86_V3: 163869 records, including all 65536 binary16 bit patterns, 73742 binary32 and 24591 binary64 inputs. Exact output bits and operation flags agree.
- A fresh NumPy process with `NPY_DISABLE_CPU_FEATURES=X86_V3`: 73742 binary32 system-loop records agree.
- Contiguous, strided and reversed batches: 9 default layouts and 3 system layouts agree.
- Four rounding modes: 168 default and 56 system records agree, including signed zero.
- Whole core adapters preserve rounding/control/pending flags in 8 environment modes; invalid precision declarations preserve output.
- Isolated runtime 12 tests and all-target strict Clippy pass. After integration with the complex runtime, 14 runtime tests, core natural-reference 3 tests, and CPU no-default strict Clippy pass.

Generators: `tools/numeric_natural_logarithm_oracle.py` and `tools/numeric_natural_log_rounding_oracle.py`. Capture always uses the independent official environment. Runtime's FMA fixture is regenerated from the same default capture, with source mode recorded explicitly.

## Remaining integration

LogTransform and InvertedLogTransform must execute their original mapping `.get(base)` once, preserve hash/equality/errors, and distinguish returned builtin function identity from explicit user callbacks. The separate 120-case base audit currently records 106 differences in the prior aggregate path. No claim of complete transform integration is made by this primitive batch. SymLog/Logit and exponential source loops remain separately tracked.