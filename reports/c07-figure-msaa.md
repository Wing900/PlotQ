# C07 Figure: existing 4x MSAA connected to Python drawing

Status: **NATIVE_AND_REAL_WHEEL_MSAA_PASS**, first-profile only. C07 remains open.

## Change

The existing OffscreenRenderer already creates a multisample attachment, checks actual adapter support and has a four-sample stroke pipeline. The new Figure composition path had explicitly refused sample counts other than1, Rect and resident text pipelines were single-sample, and the Python bridge explicitly selected Antialiasing::None. All three integration gaps are now addressed.

- `offscreen/figure.rs` uses renderer.info.sample_count, targets the existing multisampled view and resolves to the readback texture once at the end of its one ordered render pass. Rect receives that same sample count. No additional clear, pass, submit or readback is introduced.
- ResidentText retains its legacy sample1 pipeline and encode/encode_selected behavior. A separate sample4 pipeline is created lazily for Figure-selected text. Existing bindings, atlas, glyph/order buffers are reused; ordinary overlay draws to resolved targets remain compatible.
- `gx-python/src/rendering.rs` selects Msaa4 by default and exposes actual sample_count/antialiasing in stats. No silent sample1 fallback; unsupported hardware returns the existing typed native error.
- No dependency changes, unsafe allowances, hidden Agg use or Python environment installation.

## TDD / hardware evidence

Raw logs: `output/c07-msaa/`. Archived test/evidence files: `reports/c07-data/figure-msaa-*`.

- Native red: both new sample4 tests refuse at the previous explicit sample_count1 check.
- Native green: **12 Figure tests +3 legacy resident selection tests PASS**, no skips. The two new tests cover Rect/Stroke/Text painter order, one clear/pass/submit, successful text publication, retained pixels on invalid references, resize invalidation/new-size redraw, diagonal partial-coverage edge pixels, and empty frame resolve. The clipped rect-only scene has no dedicated sample4 test; existing sample1 clip tests remain passing.
- Explicitly executed ignored recovery tests: **4 PASS**, covering PerLine and SharedArena, both sample1 and sample4, three abort/update/recovery/stable rounds each. Recovery uses one submit/two command buffers; stable frame one/one; resolved pixels exactly match the corresponding cold renderer.
- Product red on the old wheel: sample_count assertion fails as expected (no such stats field); bridge source also explicitly contained Antialiasing::None.
- Fresh actual render wheel: **10 product tests +35 binding tests PASS**, no skip; stats show sample_count4 / msaa4-gpu-resolve / Intel Iris Xe / Dx12. Resize/DPI, default axes, shared/reversed axes, setter updates, event reentrancy and explicit readback contracts remain passing. Baseline distribution inventory unchanged.
- Core all-features and gpu-only compilation PASS. Bridge render all-targets strict Clippy with --no-deps PASS. Core gpu,text strict Clippy still FAILS with exactly the same ordered33 diagnostics as `implementation-004/clippy.log`; no allowance added. This is not an all-library green claim.

## Image comparison

Run `examples/c07_heart_comparison.py --backend gx --dpi 120 --output <dir>` with the fresh extracted wheel on process PYTHONPATH; use backend agg in a separate process for reference only. Repeated at240 DPI. Pre-AA artifacts remain untouched in `output/c07-closure/heart-comparison/`.

New comparison: `output/c07-msaa/heart-comparison/index.html`, overview `before-after-overview.png`. Columns are old GX / current GX4x / official Matplotlib Agg. Same data, 3pt width,8x7 inches and matching120/240 DPI. Browser launch issued successfully with Windows Start-Process. Overview inspected: visible edge stair steps at120 DPI are reduced by4x MSAA. Current rendering is not declared equivalent to Agg; text metrics/shaping and blend/raster differences remain.

Descriptive curve-ROI mean absolute RGB byte error against Agg (0..255 scale):120 DPI1.20178→0.82970;240 DPI0.60127→0.41064. The ROI includes dark background and is not an image acceptance threshold or perceptual quality score. This measures this one scene only. No performance claim: recorded one-shot timings include initialization/readback/PNG work and are unsuitable for speed comparison.

Fresh wheel SHA256: `e7341fe3fa2644605884d357321533b58563c842fbe99e7a2d66a5f950f5f499`; native .pyd SHA256: `64be9e7270e14b377a242404716f2750e45bb365bdfc8dc243a5d94aa7b3e274`. Extracted artifact: `output/c07-msaa/wheel-check/artifact/`.

## Unchanged risks

Known resident publication/ordinary-upload image regressions, font capacity errors with long text in few labels, OR01 and broader primitive/3D/GUI/export gaps are not fixed by this change. No new run of the historical35-case resident suite or ordinary-upload failing pair is claimed. Self-review only. Python closure remains uncommitted separately from the native-only AA slice; unrelated experiment directory preserved. C09/C10 declarations unchanged.
