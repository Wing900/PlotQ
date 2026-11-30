# C07 Standard Axes.imshow

**Status: STANDARD_IMSHOW_FIRST_PROFILE_PASS. C07 overall remains OPEN.**

## Supported profile and standard usage

```python
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend')
from matplotlib import pyplot as plt
fig, ax = plt.subplots()
image = ax.imshow([[0., 1.], [1., 0.]], interpolation='nearest',
                  origin='lower', cmap='viridis', vmin=0, vmax=1)
fig.canvas.draw()
rgba = fig.canvas.buffer_rgba()  # explicit detached uint8 readback
image.set_data([[1., 0.], [0., 1.]])
image.set_clim(0, 2)
fig.canvas.draw()
plt.close(fig)
```

Build with `--features render` (now includes core/gpu-image); `scatter` still adds native markers and includes render. No installation or user sync/commit API. Official Axes.imshow returns exact Matplotlib AxesImage; official transforms, aspect, autoscale, limits, shared/reversed axes and painter order remain authoritative. No monkeypatch, product Agg fallback, Python per-user-pixel loop or per-texel Rect substitution.

First profile: nonempty finite 2D real numeric scalar input converted by NumPy to native f32, exact Normalize with finite ordered f32-representable bounds/range/inverse, standard exact ListedColormap/LinearSegmentedColormap with native2..4096 bins; or uint8 RGB/RGBA input. `interpolation='nearest'` is required (default antialiased is explicitly rejected). Upper/Lower origin, finite nondegenerate signed extent, independent finite affine scales, rectangular clip, scalar alpha, official visibility/remove/clear/close, resize/DPI supported. Artist alpha multiplies source alpha once.

Masked/nonfinite pixels, empty matrices, float RGB/RGBA, non-nearest interpolation, LogNorm/BoundaryNorm/custom Normalize/Colorizer/colormap subclasses, alpha arrays, nonaffine/shear/rotation, effects/filter/rasterization/sketch and nonrectangular clip are explicitly outside this profile. Nonfinite input becomes an official MaskedArray and is rejected before native payload acceptance. Hidden artists skip validation/sync and retain ownership; membership removal releases ownership on the next successful description, close releases all finally. In-place edits through getter arrays without a Setter are outside the retained-cache contract.

Scalar f32 conversion and native f32 normalization are bounded numerical semantics, not float64-equivalent color-boundary precision or full Agg pixel parity. Native fixed LUT limit4096 and f32 range validation remain explicit device/data-path restrictions. Low-alpha encoded-premultiplied u8 storage is lossy; straight original RGB cannot be recovered from snapshots. No performance/full-colormap/device-loss/OOM claim.

## Owned ABI and transaction

`ImageSession` owns ImageScene and monotonic session-local IDs, optimistic aggregate revisions, optional max_images/max_bytes budgets, closed state and accepted_data_bytes accounting. create_image/set_data copy logical ndarray order into Rust-owned data, supporting negative/noncontiguous/Fortran/zero strides and read-only input; private ABI requires unmasked native f32(H,W) or uint8(H,W,3/4). RGB/RGBA is premultiplied exactly once in Rust using rounded integer multiplication; scalar/LUT mapping stays native GPU. LUT supplied by adapter consists of only official colormap bins+under/over/bad, with official bytes quantization, then Rust premultiplication. Python never maps the user scalar matrix to RGBA.

Snapshots are detached arrays of native retained storage: f32 scalar or **encoded-premultiplied RGBA**, not original straightRGB. accepted_data_bytes counts successful logical source payload (scalar4N/RGB3N/RGBA4N), not normalization temporaries, storage expansion, LUT bytes, total copies or GPU traffic. Budgets count live matrix storage4N. Removing/closing does not decrement accepted cumulative bytes. No-op style keeps revision; set_data advances it. Revision conflicts and bad input cannot silently recreate IDs or change the accepted payload. GPU frame transactions and successive CPU setters are distinct: successful data/style setters are cached immediately for correct retry, not falsely cross-setter atomic.

Inherited ImageScene65536 fixed slot cap removed; checked u32 index and fallible slot reserve replace it. Explicit optional budgets remain, residency256 is an eviction threshold. The removal is source-reviewed and ordinary handle tests rerun; no claim that65537 GPU-resident images were stress-tested.

FigureRenderer binds image owner Arc once, rejects foreign/closed/unbound authorities, parses typed image id/ranges/extent/alpha/clip and borrows ImageSession only for the call. Existing FigureResources combines images and optional marker authority. Same ordered native Image transaction from reports/c07-mixed-figure-images.md; no extra clear/pass/submit or ordinary draw readback/wait. Receipt exposes image_matrix/lut/params/upload_bytes and draw_calls. Adapter strong-holds official get_array identity: stable/style/view-only draws never re-accept the matrix; only small LUT construction is repeated. No GPU initializes on module import or ImageSession construction.

## Real wheel and test evidence

Environment: baseline CPython3.12 / Matplotlib3.11.2, Intel Iris Xe/DX12 driver31.0.101.4502. Locked offline maturin builds and fresh extracted artifact, process-only PYTHONPATH, no pip/system/baseline mutation. Source precommit HEAD2be5f55 plus dirty working source; JSON source hashes do not pretend clean-source build.

Delivery `output/c07-standard-imshow/wheels-delivery/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl`:
- wheel SHA256 `1852d77f7daba0b096cab59d29e25d05c0a8b480cda30b77de3e2bef2b4b1b9a`
- native SHA256 `8190b6c24cd0de53e4ef0d8219fe08536cde2f9bbc8ca96fde0db9d3958ef018`

Same delivery wheel gates: **12 imshow real-GPU product,7 owned image ABI,36 original drawing,9scatter,9bar,15collection ABI,36binding PASS**, zero skips, all checker inventories unchanged. `--images` requires exact12 product identities and7 boundary identities; boundary includes compiled .pyd path under extracted artifact. Native boundary is not mislabeled7 GPU tests.

Product tests: official RGB/RGBA return/pixels and set_data, stable0 upload and source accounting; scalar LUT/clim/cmap updates no matrix acceptance; origin/extent/reverse views; source alpha + line/image painter order; shared axes+DPI resize with zero matrix upload; hidden invalid interpolation/remove/clear/close; refusal retains old pixels and corrected result=cold byte-for-byte; masks/floatRGB/nonfinite refusal; authority missing/foreign/closed/duplicate refusal; noninteger viewport nearest texel-center row plus clip; under/over/Normalize.clip and resized semantic failure forbidding old readback; custom mapping subclass rejection. Default sample4 asserted; product path does not import backend_agg.

Boundary tests: stride/ownership/detached snapshots, optional count/byte budgets, monotonic IDs/revision conflict/closed lifecycle, dtype/mask/shape/nonfinite rejection, straightRGBA premultiplication exactly once, style no-op and zero matrix acceptance, invalid style range rollback and scalar→RGB resize, extracted native binary identity. Snapshots check storage semantics, not user-facing straight-color roundtrip.

Separate render-only wheel `wheels-render` also runs **12 product+7 boundary PASS**, proving imshow does not require scatter. Other old catalogs were not rerun on that separate render-only artifact. Native mixed Image7 required GPU /legacy Image28CPU+5 explicitly ignored-GPU cases PASS after slot change. all-features core check and scoped Python scatter+render strict all-target/no-deps lint PASS. Full-core strict lint was not rerun this round and remains an open prior finding; scoped lint does not grant full-core green.

## Red tests and honest intermediate results

Old bar-border artifact:8 initial methods run,7 expected imshow rejection errors and1 existing unsupported-input rejection PASS. First new wheel:7/8 PASS; remaining fixture failed in **official Matplotlib array-alpha→None setter**, whose comparison uses ndarray truth. Reset via official one-element alpha array before None, no monkeypatch/private mutation. Expanded11-method run passes.

First final checker observed11 successful runtime methods but returned1: deprecated cmap.set_under/set_over warnings interrupted unittest's exact `... ok` transcript. Keep strict checker and use official `with_extremes` fixture instead. New custom mapping guard increased product gate12; integrated boundary gate7. Original intermediate logs retained, no rewritten false green or counting those fixture errors as native rendering regressions.

## Actual image demonstration

`examples/c07_imshow.py`, standard official APIs; output `output/c07-standard-imshow/example-delivery/{first,updated}.png`,1080x480. Left scalar heatmap+white Line2D+yellow PathCollection, right uint8 RGB with reverse-X. Official setters change cmap/clim/RGB data.

Stable frame image_upload_bytes0 and marker_upload_bytes0. Update accepted source10368 bytes, native image matrix13824 bytes (RGB expands to RGBA), LUT1036, params80, image upload14940;2 image draws,1 marker draw,1 submit/1 command buffer.470708 changed channel bytes; closed=True. These are one scenario's counters, not a performance benchmark.

Updated image inspected directly. Inspected `example/updated.png` and final delivery PNG have identical SHA256 `e00853b9e89bad248578146ccce8b753b16fb382413027129eeb75dd71955dc8`. Edge explicitly opened example/index.html with both frames; delivery has matching pixels. Browser display is an explicit readback PNG demo, not GUI/savefig support.

Raw logs `output/c07-standard-imshow/` unchanged. Archived logs/evidence `reports/c07-data/imshow-*` normalize trailing whitespace and terminal blank lines only. Native execution/self-review, no independent reviewer interface.

## Five-part checkpoint

1. Basic drawing loop: bounded first version retained.
2. MultiAxes/shared axes: bounded first version retained.
3. Main2D: scatter/bar/barh/borders plus this nearest imshow profile delivered; broader scatter/general Fill/fill_between/other2D still open.
4. Required3D: not delivered by this work.
5. Export/window/interaction: not delivered; RGBA readback demonstration only.

C09/C10 closed declarations untouched. No C07 overall closure, broad fidelity or performance grant.
