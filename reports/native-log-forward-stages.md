# Native real logarithm forward stages

LogTransform forward now executes the selected native log2/log10/Ln unary and source MaskedArray domain wrapping, followed by one shared selected-assignment path. General bases execute Ln(values), then read the live base for Ln(base), then source-typed divide. The former independent hard-mask clipping formula is removed; the shared assignment preserves masked-index restoration for log2/log10 as well.

NumPy scalar bases retain their own logarithm dtype. Whole-transform declarations therefore use ordered stages for NumPy scalar bases, decreasing bases, nonfinite bases and integers requiring object storage. This fixes native aspect precision and decreasing-base event inversion without introducing a registry or numeric cache.

`frontend/numeric_source_modes.py` is the shared host metadata selector. It receives resolved loop dtype after integer promotion. For pinned NumPy 2.5.4 Windows binary32 Ln, X86_V3 selects the verified FMA source and baseline(X86_V2) selects the verified system loop; other advertised targets are explicit unverified declarations. Binary16/binary64 use their verified system source. The selection uses NumPy process introspection metadata, including fresh-process NPY_DISABLE_CPU_FEATURES behavior. Arbitrary tampering with that internal metadata dictionary is not claimed as validated. No original np.log solver is called for numeric or object input.

The native object declaration boundary preserves exact missing-method TypeError and AttributeError cause for immutable builtin scalar objects, including very large Python integer bases. It executes no user method and makes no change to the pure-kernel FENV scope. Full callable-object iteration/policy/FENV ownership remains separate work. The source method-failure protocol is documented in NumPy v2.5.4 `numpy/_core/src/umath/loops.c.src`, PyUFunc_O_O_method.

## Validation

An independent official generator captured 11520 real forward cases across base precision, half/single/double and integer/bool input, byte order, raw/full methods, extreme/sNaN values, hard/soft/absent masks, empty/scalar/strided shapes. All exact bytes, metadata and diagnostics pass. A separate fresh process with X86_V3 disabled captures the same 11520 products; all pass. Its 436 differing expected rows are stored as an overlay tied to the default fixture SHA, avoiding a second full fixture copy.

54 underflow callback cases preserve policy/data/shape/mask/fill/clip/base mutation and errors. 151 large-base/object-method failure cases (including ndarray.item override bypass) preserve error type/message/cause. 28 new standard camera/aspect cases pass. Existing 216 standard callers, 720 overrides, 2016 prior logarithmic cases, 2880 callback-storage cases, 36 prior callbacks and 5 camera tests pass. CPU no-default strict Clippy passes. The recorded wheel is a standalone default-Text build, extracted unchanged and paired with the existing static Matplotlib gx.10 source wheel.

## Explicit remaining work

The independent general-caller fixture also retains 14 event-inverse cases. Four float16/float32-base cases still differ in the prior inverse aggregate path; see native-log-general-inverse-pending.json. `scale_log_general_caller_oracle.py check --forward-only` checks the 28 completed forward callers; an unfiltered check intentionally reports the remaining four inverse mismatches. Exp source-loop integration is next. Complex logarithmic transform stages and complete callable-object loops are not claimed complete by this real-forward batch.

All check tools added in this batch accept --report to keep clean-checkout validation output outside tracked files. The general generator additionally accepts --baseline and verifies the baseline process profile before consuming or producing its SHA-bound overlay.

The object scalar storage read calls the exact numpy.ndarray.item descriptor. An ndarray subclass whose item override raises is read without executing that override, matching the source object loop. The incremental standalone wheel reran all 151 missing-method cases and CPU no-default strict Clippy; its hash is recorded separately from the preceding full-matrix wheel.
