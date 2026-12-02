# Verified logarithm loop and first source-stage integration

The first completed domain is LogTransform forward at base 2 or 10 and InvertedLogTransform at base 2. Both raw non-affine and complete Transform entrypoints use ordered native unary, domain mask and selected-copy stages. Integer input promotion, masked fill/subclass metadata, clipped masked storage, raw zero-dimensional return classes and assignment exceptions follow the original source. The base-2 inverse publishes exp2 errors before reading mask/fill metadata for wrapping. Existing method hooks continue to dispatch before builtin stages.

The broader audit remains explicit: the initial independent 4,032-case Log/SymLog/Logit matrix found 2,831 differences in the previous ScalarMapping aggregate path. These include dtype, bit patterns, fill/mask metadata, missing diagnostics and original integer errors. `scale_logarithmic_oracle.py check` keeps the full unfinished matrix visible; `--proven-only` validates only the completed domain. The fixture now also contains 1,008 raw-method cases for that domain, giving 5,040 total cases and 2,016 completed cases. This is an incremental native replacement, not a claim that every logarithmic scale path is finished.

## Runtime evidence

The installed NumPy 2.5.4 reports baseline X86_V2 loops for log2/log10 and X86_V3 for log/exp. The source SIMD structure is documented in the pinned [NumPy 2.5.4 exponent/log loop](https://github.com/numpy/numpy/blob/v2.5.4/numpy/_core/src/umath/loops_exponent_log.dispatch.c.src). The older broad runtime probe retains the failed CRT Ln/Exp comparisons. Those functions have not been substituted by this change.

For log2/log10, 196,664 independent records cover every half storage pattern and deterministic random/special binary32/binary64 inputs. Values and error bits match exactly for each individual call and 18 contiguous/positive-stride/negative-stride batch layouts. The adapter executes one native function per input, using the existing scoped runtime and pure-bit half storage codec.

Whole-adapter FENV tests execute every reference in eight rounding/pending-flag modes and verify state restoration. An initial test incorrectly asserted nearest-mode result bytes under downward rounding: log2(half 1) returned negative zero. A separate official oracle now proves 336 values/status/rounding records across all four rounding controls, including that signed zero. Numerical results and environment restoration are checked independently; the runtime does not force nearest rounding.

## Source-stage acceptance

- 2,016 exact official raw/full Transform cases across seven dtypes, normal/extreme/SNaN values, scalar/vector/strided/empty, plain/masked inputs and clipping modes.
- 36 callback cases cover error policy, data/mask/fill changes and callback exceptions.
- Two core reference/FENV tests pass. The complete original probe remains available for unfinished Ln/Exp/Power work.

Remaining work includes arbitrary-base forward/inverse logarithms, SymLog and Logit source-stage migration, SIMD Ln/Exp proof, and mutable private function-dispatch dictionaries. This batch retains existing handling outside the verified domain and adds no registry or cache.
