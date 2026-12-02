# Logit array diagnostic checkpoints and explicit complex storage

This component was built in the isolated `C:/Users/曾艺彬/AppData/Local/Temp/gx-logit-worktree` tree, based on 08e9b7b plus the subsequently committed object adapters. It does not activate the gx.14 recipe.

`numeric_array::visit_complex` explicitly transports both complex components. Its `ComplexScalar` uses the existing `Scalar` bit-preserving codec. Aligned typed storage and endian/unaligned storage share the existing serializer/component decoder. The real visitor, its scalar enum, and its rejection of complex arrays remain unchanged. The new API adds no cache or owner.

The array predicate retains its source array only within one invocation. Each diagnostic checkpoint publishes before the next read of that original array. Original `_locs` copying and `_labelled` clearing remain at their original Python publication points. In particular, an invalid integer logarithm can call a hook that replaces the original array value before `1-x` is computed. A scalar absolute overflow and a following invalid logarithm are separate ordered events.

0D ndarray arithmetic returns NumPy scalars; its round/second-multiply path is therefore distinct from nonzero-dimensional array round errors. Complement products retain their computed value across callback mutations, while later multiplications reread the original source.

Validation on the unmodified `array-v3-wheels` native wheel:

- 504 independent array predicate cases pass.
- 2,412 storage cases pass, including complex64/128, endian, unaligned and strided arrays, SNaN components, copied-state bytes, mutation callbacks, first-error identity, signed minima and complement-to-minimum transitions.
- All 48 original domain-audit cases now match this snapshot.
- 6,352 standard-source stage regressions and an actual Agg draw pass.
- Five shared raw-numeric transport tests pass; isolated CPU strict Clippy passes.

Wheel: `C:/Users/曾艺彬/AppData/Local/Temp/gx-formatter-domain/array-v3-wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl`; wheel SHA-256 `8d4259fcaa761383395b7200eb17e960da65a986807ab78a87cf5c008205bf94`; native binary SHA-256 `00149b3cd925d85caf7f69b27c6e7f98ebf649735728a0781c36f8c29a70ccfd`. The matching extraction is `array-v3-site`. The source wheel remains the isolated gx.14 candidate documented in the earlier object report.

Reproduction uses `tools/logit_array_checkpoint_oracle.py` with `logit-array-checkpoint.json`, and `--extended` with `logit-array-storage.json`. Initial failed audit and current accepted reports are retained separately. The report includes fixture and native hashes.

Remaining support closure includes scalar complex inputs and mixed Python lists that reach complex spacing, complex magnitude extreme-value diagnostics, Scalar array resizing/broadcasting, and explicit ndarray/ufunc overrides. The complex arithmetic here is restricted to `1-x` and `2*x`; it is not a general complex multiplication or logarithm implementation. Its constant-operand specialization must not be used to claim acceptance of arbitrary SIMD complex products. The source recipe remains pending until the original supported domain is closed.
