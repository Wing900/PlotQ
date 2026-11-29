# C07 Standard Rectangle / bar / barh Acceptance

**Status: RECTANGULAR_BAR_PRODUCT_PASS. C07 part3 remains OPEN.**

## Scope

Standard Axes.bar/barh now render official BarContainer/Rectangle Artists using existing ordered native Rect primitives. No core GPU/shader/ABI/dependency changes. Available in render and scatter wheels, backend entrypoint unchanged. Python processes two constant-size corners per Rectangle Artist; no scatter/line user-point traversal is introduced.

Exact Rectangle, axis-aligned finite affine transforms, filled faces including uniform alpha, negative/zero dimensions, bottom/left stacking, official units/autoscale/relim, independent/shared/reversed linear Axes, rectangular clipping, zorder, setters, visibility/removal/clear/resize/close. Extents are ordered after applying the official patch transform; no ad-hoc positive-width assumptions. Native sRGB/premultiplication and4x MSAA reused. Rectangle boundaries inherit the existing Rect pipeline; this round has no dedicated fractional-edge coverage comparison against Agg.

Explicit refusal: rotated/sheared/nonaffine/nonfinite geometry, visible borders, hatches/sketch/path effects, filters/rasterization requests, arbitrary Patch subclasses. This is filled Rectangle support, not general Fill/Polygon/fill_between support. `fill=False` with no visible border contributes no paint; visible borders are refused instead of dropped. Figure-level patches remain outside the profile. Default Matplotlib bar edgecolor is transparent in the tested environment; changing rcParams to a visible edge requires explicit edgecolor='none' until borders are implemented.

## Tests / artifact

Plan: docs/superpowers/plans/2026-11-27-c07-bars.md. New focused adapter frontend/artists/rectangle.py validates preflight before GPU work and emits typed Rect descriptors at official child zorder. Existing frame transaction and readback ownership remain unchanged.

TDD previous scatter wheel:5 errors, all expected earlier patch rejection,0 skips. New first wheel5 PASS. Expanded mandatory `tools.c07_drawing_check --bars` pins all6 exact methods, count>=6, no skips, safe fresh extraction/hash and unchanged baseline inventory:

1. Official BarContainer, red pixels, height/color Setter→blue pixels,1submit.
2. barh negative width, negative height, negative-width stacked placement, exact interior colors.
3. Line/Rect order reversal, gray half-alpha over white, rectangular clip exterior white.
4. Two shared-Y Axes/reversed X, hidden bar,80→120DPI, remove/clear and close.
5. Rotation/hatch/visible-edge/NaN refusal preserves successful pixels; correction recovers.
6. Initial official autoscale includes bars and sticky zero baseline, zero width/height draw, hidden invalid patch ignored, show rejects, relim/autoscale after height5 reflected in limits/pixels.

Same scatter-feature wheel: **6 bar /36 original drawing /9 scatter /15 collection /36 binding PASS**. Zero skips. Separate current render-only wheel: **6 bar PASS**, confirming no scatter dependency. Baseline inventory unchanged. No Rust source changed; prior native/lint results retained as historical results, not new all-library runtime/lint acceptance. No Agg product fallback, implicit readback/wait, install/download/upgrade or unsafe change. Native/self-review only; no independent reviewer.

Raw output/c07-bars/ retained unchanged; selected archived text in reports/c07-data/bars-* strips trailing whitespace/final empty lines only. Evidence records precommit HEAD e3ddf33 plus dirty source, current source hashes and raw-log SHA256 archived separately. No clean-source wheel claim.

Wheel output/c07-bars/wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl SHA256 `780d9e62c050a5fc2a914b7b7d76a26683721fa5d9833a77bcf8a9adf0e0156b`; native SHA256 `dedb68bc28db8af21cc5207e22ed48da1e0ca9bef05266ccfa135da1fed6f308`. Built locked/offline with existing maturin/CPython3.12.1 environment; tests use extracted process-local PYTHONPATH, no wheel installation. Matplotlib3.11.2/NumPy2.5.4 unchanged.

## Actual image

examples/c07_bars.py uses standard bar/barh/set_height/set_width/set_facecolor, explicit buffer_rgba and Pillow PNG output. output/c07-bars/example/{first,updated}.png are1080x480; updated image inspected. Left signed/stacked vertical bars, right reversed-Y horizontal bars; changed height/width/colors produce98107 changed channel bytes. Official return types both BarContainer, latest1submit/1command buffer, closed=True. This is scene evidence, not broad visual/performance parity or GUI/savefig support.

## Remaining

Visible bar borders, arbitrary patches/fill_between, Image/imshow, broader scatter semantics, mandatory3D, output/window/interaction remain separate work. No broadening of C09/C10 declarations. C07 parts1/2 retain prior bounded acceptance, part3 now includes scalar circle/square scatter and filled rectangular bars. All-feature/core strict lint and broader failure/backpressure/device/OOM risks remain independently open.

```bash
PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe -m tools.c07_drawing_check --bars --wheel <wheel> --output <fresh-dir>
```
