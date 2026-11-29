# C07 Standard Scatter: Circle / Square Product Acceptance

**Status: SCATTER_CIRCLE_SQUARE_PRODUCT_PASS. C07 overall remains OPEN.**

## User-visible result

Official `Axes.scatter()` now returns and renders the standard Matplotlib PathCollection through Rust-owned coordinates and the existing ordered GPU Figure pass. Use the existing backend entrypoint and build a wheel with **`--features scatter`** (implies render). Render-only wheels retain the earlier line profile and explicitly refuse scatter; CPU-only wheels remain unchanged.

```python
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend')
from matplotlib import pyplot as plt
fig, ax = plt.subplots()
points = ax.scatter([.2, .5, .8], [.4, .7, .3], marker='o', s=100, color='red')
fig.canvas.draw()
points.set_offsets([[.3, .6], [.7, .4]])
points.set_facecolor('blue')
fig.canvas.draw()
rgba = fig.canvas.buffer_rgba()  # explicit detached readback
plt.close(fig)
```

No new public plotting API, user-point Python loop, product Agg fallback, implicit readback or wait was added. Figure/Axes/PathCollection, autoscale, setters and affine transforms remain official objects/semantics. Plain text/axis deferred layout and line behavior retain the previously verified route.

## Deliberately bounded profile

- Canonical normalized circle `o` and square `s`, exact PathCollection, one scalar finite nonnegative area in points squared and one edge width in points. Scalar size/DPI use the native geometry revision; data revision is unchanged.
- Uniform authored face/edge colors, including transparent/none and alpha, converted to the existing native straight sRGB8+alpha8 representation. Quantization is explicit; float-color/bitwise Agg identity is not claimed. Existing native MSAA4/marker shader/coverage reused.
- Finite bulk offsets, independent finite x/y affine offset scales. Multiple linear Axes, shared/reversed limits, rectangular clips, visibility, removal/clear, resize/DPI and close.
- Official ordinary scatter supplies an all-false MaskedArray. On changed offsets only, adapter checks the mask and unwraps its base ndarray without silently dropping masked points. Actual masks and nonfinite values are explicitly refused. Native private ABI itself still refuses MaskedArray.
- Per-point sizes/colors/widths, scalar-mapped arrays/colormaps, arbitrary/multiple marker paths, custom marker transforms or cap/join styles, nonaffine/sheared offset transforms, dashes, effects/sketch/hatches, filters/rasterization requests and antialiasing=False are refused. Triangle native-helper discrepancy remains out of profile.
- Direct in-place editing of getters' arrays without a Setter is outside first profile, as for earlier Path identity caching. New offsets identity triggers native ownership copy; stable/style/geometry/view-only updates do not copy user coordinates to Rust.

## Wiring and ownership

`collections.rs` owns one MarkerScene and local monotonic IDs; full owner/slot/generation handles stay native. Optional budgets and accepted16N CPU payload accounting are checked before mutation. Setter revisions, independent snapshots, empty collections, permanent close and no ID reuse were verified in15 required ABI methods. Source audit removes an old geometry-setter clone/scan by validating new geometry/style without revisiting already validated points. No allocator benchmark was run.

FigureRenderer binds an Arc collection-owner token once with `bind_collections`; foreign rebinding fails. A typed optional `FrameDescription.collections` borrows the session only during a draw. Marker descriptors contain local ID, independent full-target ranges and optional extents clip. Rust resolves live handles/LinearTransform and invokes `draw_figure_with_markers`. Python references do not survive the call; the Arc token cannot keep Python/session coordinates alive. Missing/foreign/closed authority and bad references refuse without replacing previous pixels.

Private PathCollection adapter uses strong offsets identity, canonical constant-size path checks and scalar style signatures. It validates before syncing and records each successful individual setter revision for retry safety; separate CPU setters are not presented as one atomic combined session transaction. Figure frame preparation/encoding retains its native transaction boundary. Hidden membership retains adapters; actual removal releases scene ownership, and finally-close closes both stores and renderer even if CloseEvent raises.

No extra per-Axes clear, forced text-final overlay or separate scatter submit. Marker/Rect/Stroke/Text items obey official child zorder within Figure Axes zorder. Native shared FrameUploads/token/abort/recovery/commit are reused. Submit counters are not completion/scanout measurements.

## Real artifact evidence

Raw logs `output/c07-standard-scatter/`, ABI-stage logs `output/c07-owned-collections/`. Selected archives `reports/c07-data/standard-scatter-*` and `owned-collection-*`; raw files untouched. Archived text strips trailing whitespace/final empty lines only.

- TDD old owned-collection wheel:6 product methods fail with explicit previous collection rejection,0 skip. Initial native compilation caught a wrong stats field (`draws`, not draw_calls) and a PyRef lifetime issue; corrected the binding to retain its Bound session object for the call. Compile errors are not runtime bugs.
- Final delivery **9 scatter product PASS**, including actual pixels for canonical shapes, uniform alpha over white, stroke/scatter order reversal, clips, DPI size scaling once, two shared/reversed Axes, stable/style/data updates, removal/clear/close, invalid profile rollback/retry, and missing/foreign/duplicate native authority.
- Final same wheel **36 existing line/multiAxes product PASS**, **15 collection ABI PASS**, **36 binding PASS**. Zero skips; baseline inventory unchanged. Previous35-binding count grew by one checker anti-omission test at the ABI stage.
- New opt-in drawing gate `--scatter` requires all9 exact method identities and count>=9, not just exit0; original drawing gate retains count>=36 and its earlier required catalog. Binding `--collections` requires all15 identities. Existing wheel safety/tag/hash/fresh extraction and baseline process isolation retained.
- Actual rebuilt **render-only wheel36 original product PASS** on the current frontend confirms optional feature compatibility. Default bridge compile and scoped render/scatter all-targets no-deps strict Clippy PASS. Core all-features check PASS; no full-core strict lint green claim. Historical core diagnostics stay separately open.
- Native changed-source regression: Figure12, mixed Marker Figure5, resident selection3, Marker20 CPU PASS; Marker10 device cases explicitly executed PASS, and existing Figure recovery4 explicitly executed PASS. Default-ignored GPU tests are never counted before explicit execution. Hardware Intel Iris Xe/DX12, no software fallback. Broader marker saturation/driver fallback/device loss/OOM and simultaneous staged failures across every primitive remain unexhausted.

Final delivery wheel `output/c07-standard-scatter/wheels-delivery/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl`:

- wheel SHA256 `1d8da953a2f109f1aba57246b4e7df05595f681f31dfe2698361b9de124a1793`
- native SHA256 `c1a891d4fb0ec01e693db42c6de88e76b625b62a8955f07f53d1fc8b4cc56176`
- Evidence records precommit HEAD `fb4dc10638c580ccee1c88f08447807ae2fd621a` with dirty source. Current integrated runtime-source SHA256 and status archived; not rewritten as a clean committed build. The earlier ABI-only intermediate wheel did not capture a complete source hash snapshot before integration; current hashes are not assigned retrospectively to it.

All builds locked/offline using existing `.venv-gx-build`; wheels unpacked under fresh output directories and tested by process-local PYTHONPATH with `.venv-baseline/Scripts/python.exe`. No pip install/download/upgrade/system-Python change. Baseline CPython3.12.1 / Matplotlib3.11.2 / NumPy2.5.4.

## Visible demonstration

`examples/c07_scatter.py` uses only standard plotting/setter calls and explicit Pillow PNG saving after readback. Actual1080x480 images and HTML under `output/c07-standard-scatter/example-delivery/`; earlier identical-scene images were inspected and opened in Edge, and final artifact images/evidence regenerated. Left circle offsets and color change; right square size/color change, right X reversed, Y shared, stroke crossing behind markers. There is no GUI backend/savefig claim.

Stable frame: marker_upload_bytes=0, points_scanned=0. Update only left48 offsets: accepted CPU payload768 bytes, packed GPU point_bytes384, total marker staging640 bytes;2 collection draws; one submit/one command buffer. These are selected receipt counters, not total GPU/driver traffic or performance proof.96027 changed channel bytes in this scene, both returns PathCollection, session closed=True. Glyph metrics/line layout retain prior known differences; no broad image-parity claim.

## Remaining work

Broader scatter semantics, triangle audit, other2D families, mandatory3D and export/window/interaction remain separate tasks. General Fill/Image are not exposed by this work. C09/C10 closed declarations unchanged. Native/self-review only; independent reviewer interface unavailable.

```bash
CARGO_NET_OFFLINE=true .venv-gx-build/Scripts/maturin.exe build --release --locked --features scatter --interpreter .venv-baseline/Scripts/python.exe --out <fresh-wheel-dir>
PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe -m tools.c07_drawing_check --scatter --wheel <wheel> --output <fresh-scatter-dir>
PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe -m tools.c07_drawing_check --wheel <wheel> --output <fresh-lines-dir>
PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe -m tools.c07_binding_check --collections --wheel <wheel> --output <fresh-collections-dir>
```
