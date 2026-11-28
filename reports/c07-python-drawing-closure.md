# C07 first Python → Rust → GPU offscreen closure

**Status: FIRST_OFFSCREEN_CLOSURE_PASS. C07 overall remains open.**

**Latest checkpoint: FIRST_PROFILE_BOUNDARIES_VERIFIED.** The initial closure below is historical evidence. Current default is4x MSAA; text demand sizing, visibility/membership, close/error/callback boundaries and quarter-turn baseline conversion are verified by24 real-wheel product tests. See [boundary cleanup](c07-line-boundary-cleanup.md) for current artifact hashes, fixture corrections, typed descriptor schema and remaining scope. Earlier single-sample/count/risk paragraphs below are superseded only where that report explicitly provides newer evidence.


The delivered standard backend is `module://matplotlib_gx.frontend.backend`. A real CPython3.12 Windows render wheel now executes `plt.subplots()` → `ax.plot()` → standard Setter update → `canvas.draw()` → explicit RGBA readback → `plt.close()`. The real-wheel test catalog passes with no skips. This replaces the previous “Python drawing not implemented” status for the declared profile only.

## Implementation

- `src-core/gx-python/src/rendering.rs`: feature-gated, creator-thread-bound PyO3 `FigureRenderer`. Construction retains a Rust Arc owner token only, not Python objects. Configure explicitly creates hardware GPU/TextService resources; foreign/closed LineSession drawing refuses. Draw borrows authoritative Rust-owned line models. Python dictionaries are fully converted to typed data before Figure encoding; no Python callback or ndarray borrow reaches core.
- `python/matplotlib_gx/frontend/backend.py`: noninteractive FigureCanvas/Manager, automatic LineAdapter synchronization, draw events, detached explicit `buffer_rgba()` readback and idempotent teardown. Import/package selection does not initialize a GPU. First configure/draw includes device/pipeline setup; ordinary frame encoding does not explicitly wait for completion/readback. No GUI is created.
- `frontend/metrics.py`: RendererBase metrics from Rust TextService, exact resolved DejaVu Sans Regular profile. Width=advance; height=ink height; descent=max(0,-ink.min_y); empty/no-ink height/descent0. No RendererAgg fallback.
- `frontend/semantics.py`: official Figure/Axes/Axis/Artist objects remain authoritative. Official aspect, limits, locator/formatter and label-position resolution run through official methods. Axis.draw is scoped under RendererBase._draw_disabled. Official Text._get_layout supplies multiline/alignment/rotation offsets; native shaping draws glyphs. Figure.draw and user Line2D.draw are never called. User-point conversion/copy occurs in the existing native owned-line boundary, not Python point loops. Small official spine/tick control paths become typed decoration descriptors.
- Each Figure owns its session/renderer. Lines use official Path identity and small style signatures; stable/style-only redraw does not accept another coordinate payload. Line cap/join values are passed explicitly to core. Decorations have a separate collision-checked native ID allocation and are recreated as small models; they are not an optimized resident decoration layer. All potentially prepared transient IDs are tracked even after refusal so retry cannot retain a revision-zero stale decoration cache.
- Native `resize_target` preserves device/pipelines, creates replacement attachments before publishing, checks actual device dimensions, invalidates old readback and drops target-dependent resident overlay. ABI initializes it for the new target. Invalid resize preserves old pixels. The native first-new-renderer low-level readback policy is unchanged; FigureRenderer separately requires a successful frame before any readback.
- Native target resize is committed independently as `81c856c`. No dependency or Cargo.lock change, unsafe allowance, baseline installation, monkeypatch or Agg product path.

## Declared initial profile

Supported: ordinary rectilinear linear Axes; opaque solid/no-line exact Line2D with independent finite axis-aligned affine transforms; default rectangular spines/ticks and solid grid decoration paths; plain DejaVu Sans Regular text with quarter-turn rotation, titles/xlabel/ylabel; rectangular clips, rectangle backgrounds; automatic line data/style changes/removal; default autoscale/aspect resolution; multiple Axes/Figures and tested linear shared/reversed axes; explicit size/DPI changes and close. Single-sample GPU target, ordinary sRGB target's linear-light rectangle blending.

Explicitly outside this closure: GUI show/pause/input; savefig/export pipeline (use explicit RGBA readback); image/collection/patch artists, legends, annotations and layout engines; nonlinear/polar/3D axes; markers/dashes/drawstyles; translucent user strokes; TeX/math; arbitrary fonts, font style/weight, arbitrary-angle text; hatch/effects/sketch; general clipping paths. Unsupported tested profile choices refuse; this is not a universal Matplotlib backend compatibility claim. GPU edge rasterization/text metrics/image equivalence and historical OR01 issues are not marked PASS by these tests. Figure background must be filled, visible and opaque; background changes currently recreate the native renderer, while size-only changes reuse its device.

Known remaining native gates: recovery can use two encoders/command buffers in one submit (one-encoder objective open); MSAA Figure composition; broader renderer-state resize audits; general partial-allocation/device-loss behavior. CPU semantic-resolution overhead remains in the frontend; no performance claim or per-stage overhead benchmark is made.

## Verification

Baseline runtime: CPython3.12.1 / Matplotlib3.11.2 / NumPy2.5.4. Hardware: Intel Iris Xe, DX12, no software adapter fallback.

- Real wheel product catalog: **9 PASS,0 skip**. Includes standard plot/update/default axis decorations/readback/close, independent Figure and resize/DPI, line.draw patched to throw, Getter identity, stable/style-only accepted-coordinate bytes, draw_event, line removal, shared/reversed linear axes with pixels at official transformed positions, unsupported marker/log/math/font refusals, owner/close/target generation, font digest refusal, ink metrics and detached readback ownership. Product process asserts backend_agg was never imported.
- Actual example `examples/c07_offscreen_plot.py`: two600×400 RGBA frames,2 draw submissions/2 explicit readbacks,12104 changed channel bytes after set_ydata, closed=True. PNG previews derived afterwards through Pillow from returned pixels for inspection, not product savefig/Agg. Initial preview inspected: axes/ticks/title/x/y labels and red polyline present.
- Existing binding catalog on render wheel: **35 PASS**. Existing official-reference suite: **20 PASS**, kept separate from GX rendering proof. Its historical probe output still says GX binding NOT_IMPLEMENTED for that reference tool's route, not for this new backend.
- Rust owned store13 and Line2D model8 PASS. Native mandatory Figure target including resize: **10 PASS**. all-features core compilation PASS.
- `cargo clippy -p matplotlib-gx-python --features render --all-targets --no-deps --locked --offline -- -D warnings`: PASS; CPU variant without render PASS. `--no-deps` scope is explicit: attempting dependency-inclusive lint stops at the existing33 core GPU/text diagnostics. No all-library lint pass or allowances claimed.
- `tools.c07_drawing_check` reuses validated-wheel extraction (tag/hash/path/symlink/case-collision/.pyd checks), runs a separate baseline process, rejects skips/empty or omitted essential cases and compares importlib.metadata inventories before/after. **Baseline inventory unchanged.** Baseline has no pip module; the attempted read-only pip freeze was unavailable, so inventory comparison is the environment evidence. No pip install was attempted.

Raw execution logs: `output/c07-closure/run-001/` and fresh `wheel-check-*`/`binding-check-*` directories. Red: missing backend module (3 product errors), then development-overlay failure at a guessed nonexistent _set_canvas method corrected after reading official RendererBase; development overlay is not formal wheel evidence. Rust compile caught LayoutOutput.shaped.metrics ownership mistakes; fixed before successful wheel tests. Final verification and wheel identity are archived under `reports/c07-data/python-drawing-*`.

## Existing risks remain open

The earlier35-case resident publication suite and two ordinary draw upload-image recovery failures described in `reports/c07-figure-integration.md` are not resolved or reclassified by this product closure. No fresh full resident-suite run is claimed here. Existing marker/fill/OR01 and full-GPU lint risks remain. No independent reviewer was available; self-review and actual tests only. C09/C10 closed declarations unchanged. The unrelated untracked experiment directory is preserved.

## Run without installing into baseline

From the repository, after building/extracting the render wheel with the checker:

```bash
CARGO_NET_OFFLINE=true .venv-gx-build/Scripts/maturin.exe build --release --locked --features render --interpreter .venv-baseline/Scripts/python.exe --out output/c07-closure/wheels
PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe -m tools.c07_drawing_check --wheel output/c07-closure/wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl --output output/c07-closure/my-fresh-check
PYTHONPATH=output/c07-closure/my-fresh-check/artifact PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe examples/c07_offscreen_plot.py --output output/c07-closure/my-fresh-example
```

Both checker and example output directories must be fresh. No GUI or package installation is needed. Standard application code:

```python
import matplotlib
matplotlib.use("module://matplotlib_gx.frontend.backend")
from matplotlib import pyplot as plt

fig, ax = plt.subplots()
line, = ax.plot([0, 1, 2], [0, 1, 0], color="red")
ax.set(title="GX", xlabel="x", ylabel="y")
fig.canvas.draw()
first = fig.canvas.buffer_rgba()  # detached NumPy uint8(H,W,4), explicit GPU readback
line.set_ydata([1, 0, 1])
fig.canvas.draw()
updated = fig.canvas.buffer_rgba()
plt.close(fig)
```
