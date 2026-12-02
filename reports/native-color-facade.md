# Native standard color facade ¡ª first static cutover

The fixed-source recipes replace 20 methods in `colors.py` and 4 in `colorizer.py`. Standard Listed/LinearSegmented colormap initialization, gamma rebuild, sentinel mutation, LUT lookup, Normalize/PowerNorm/TwoSlopeNorm/BoundaryNorm queries, CenteredNorm autoscale, NoNorm identity and Colorizer RGB handling delegate to the shared CPU color authority. The original signatures, docstrings and decorators remain; executable numerical bodies are deleted by the AST recipe builder.

Native normalized queries retain dtype and masks. Explicit LUT queries read the current mutable `_lut` declaration, including direct caller edits. Sentinel updates mutate the same ndarray. RGB mode options share the existing kernel and preserve observable RGBA input identity and masked-alpha writes. Python keeps declaration conversion, compatibility object wrapping and user dispatch/callback ordering.

Validation uses an independent Matplotlib 3.11.2 / NumPy 2.5.4 environment. The core inverse fixture has 162 samples; `color::` has four aggregate oracle tests. `native_color_facade.py` has six direct provider groups, including 64 RGB modes. `color-facade.json` freezes 106 standard API cases independently; `native_color_source_facade.py` checks the rebuilt source wheel and forbidden old numeric-call guards. CPU bridge strict Clippy passed.

Remaining work is explicit: generated ScaleNorm (`LogNorm`, `SymLogNorm`, `AsinhNorm`, `FuncNorm` and arbitrary scale-derived variants) retains upstream executable bodies in this batch; MultiNorm/MultivarColormap/BivarColormap numerical methods have not been migrated. Custom transform callbacks need a native surrounding rescale/filter transaction before their generated methods can be cut over. This batch does not claim complete color API closure, resident-only standard ndarray getters, or zero-size colormap support. Source build evidence and wheel hashes are recorded separately.

Accepted artifacts: `matplotlib-3.11.2+gx.4-cp312-cp312-win_amd64.whl` SHA256 `4199f7cdbd731a07d0f9e64fea5a388e5076c2cabb05fbed0cd68665d76f2ebe`; GX CPU wheel SHA256 `bcf842be83f87ba84568c34306490e05630a00d0a1498824371c466b93df9186`. Both wheels were extracted unchanged for the final source-facade checks. `native-color-facade-checks/` stores the captured source build manifest and final direct/static logs. The later Text recipe is outside this captured source build.

The generated ScaleNorm follow-up is recorded in `native-color-scale-facade.md`; it supersedes that part of the remaining-work list above.
