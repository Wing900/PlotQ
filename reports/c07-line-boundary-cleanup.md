# C07 First Offscreen Line Backend: Boundary Cleanup

**Status: FIRST_PROFILE_BOUNDARIES_VERIFIED. Overall C07 remains open.**

This checkpoint finishes the tested first-profile offscreen line API boundaries, not full Matplotlib compatibility, performance acceptance or all native-engine acceptance. Next subsystem is comprehensive multiAxes/sharex/sharey coverage; other2D Artists,3D and interaction remain separate follow-ons.

## Fixed and verified

1. **Text resources sized from shaped demand.** The previous `label_capacity *8` guess caused descriptor exhaustion and instance arena failures with only a title/footer. `gx-python/src/render_text.rs` now sums the actual per-label power-of-two chunks using core's exported `MIN_CHUNK`, checks integer arithmetic, and initializes an appropriately sized resident overlay. A content/style/position/turn epoch change replaces that overlay, preventing historical descriptors and old chunk size classes from accumulating across text changes. Stable labels/color changes reuse it. This is conservative rebuild behavior, not optimized incremental axis-text performance. Font/target changes and close reset resource bookkeeping. Native atlas/device/font limits remain real explicit failures.
2. **Visibility differs from membership.** Hidden or animated content is not validated/recached/drawn. Hiding a supported line retains its adapter/session identity; only removal from the Figure releases it. Hidden malformed data and hidden unsupported annotations remain harmless until made visible. Invisible Figures do not submit or emit draw_event.
3. **Close lifecycle.** Exactly one CloseEvent is emitted; closed flag is set before callbacks to guard reentrancy. Resource teardown runs in finally even when a callback raises. Adapter references/session/native renderer release; close is idempotent; draw after close cannot revive resources.
4. **Callback semantics.** A successful submission precedes DrawEvent; a callback exception does not erase submitted pixels. Guards reset in finally. Callback changes remain stale; recursive draw/idle does not submit another frame. Headless draw_idle is synchronous outside a draw; there is no GUI scheduler. The next external draw/idle consumes current state.
5. **Failure/resize semantics.** Mismatched Setter data fails at draw; same-target last successful pixels survive. Successful target replacement invalidates old pixels even when subsequent semantic resolution fails; correction redraw restores readable pixels at the new dimensions.
6. **Quarter-turn baseline conversion.** A new region test exposed a real rotated ylabel displacement, not caught by the earlier pixel-shape tests. Native resident rotation uses cosmic line-top glyph Y; Python descriptors use the official baseline anchor. The ABI now converts the native ascent contribution on turns90/180/270. This derives from `place_rotated`, `make_uniform` and the resident shader; no reference-image constant or global native rotation change. All four text turns now have ink in official layout boxes. This does not close historical OR01 or promise glyph/metrics equivalence.
7. **Image edge cases.** Real pixels verify color changes, rectangular clipping, linestyle None, empty/singleton lines, nonfinite path breaks, zero width, reversed limits,72/144DPI dimensions/point-width scaling, and default title/x/y label regions.

## Actual tests and environment

Raw logs `output/c07-cleanup/`; selected logs/evidence archived under `reports/c07-data/line-cleanup-*`.

- Red on previous MSAA wheel:8 lifecycle tests →2 PASS,3 FAIL,3 ERROR. Failures: few-label long text, hidden/animated validation, hide/show identity and missing close events/exception cleanup.
- Final real render wheel: **24 product PASS,0 skip**; **35 binding PASS**. Gate requires new lifecycle/image test names as well as a minimum count, so an omitted file cannot silently green the gate.
- Official Agg reference process: **20 PASS**, separate from GX product. That historical probe still labels its own route `GX binding NOT_IMPLEMENTED`; the new product backend has its separate evidence.
- Rust store13 / line model8 / mandatory Figure12 / selection3 PASS; explicit ignored Figure recovery4 PASS (sample1/4,PerLine/SharedArena).
- Core all-features compilation PASS. Bridge render and CPU `--all-targets --no-deps -D warnings` PASS. No claim of dependency-inclusive or whole-library strict lint PASS; the existing33 core gpu,text diagnostics remain recorded at the preceding MSAA checkpoint.
- Product runs use `.venv-baseline` with extracted wheel on process PYTHONPATH; no installation or GUI. Baseline distribution inventories match before/after. Actual Intel Iris Xe/DX12/sample4, no adapter skip.
- Repeated redraw test submits42 frames with no implicit readback and checks draw_idle callback mutation/reentrancy. An additional diagnostic100 stable redraws succeeded without readback; this is not a load/fence/resource saturation guarantee.
- Final standard example: two600x400 detached RGBA frames,14132 changed channel bytes after set_ydata, closed=True. `output/c07-cleanup/example-final/{first,updated}.png`; final first frame inspected after baseline correction. Pillow only encodes returned pixels.

## Historical regression audit: fixture changes, not product engine fixes

### Ordinary upload-image pair

The unchanged tests reproduced their original0/2 result and the same9338-byte mismatch (`actual be205c039b496a0f`, `expected 38a55dbe7daeae59`). Reading the fixture showed that A and B were separately constructed `Scene::new` models with identical IDs and initial revision0 but different solid/path geometry. The native renderer deliberately caches by ID+committed revision; replacement data must use `LineUpdate`/`PathUpdate`, as the Python session does.

The corrected fixture retains A's models and commits B's actual geometry before product draw; revision1 is asserted for both solid and curve, and the expected image still comes from an independent cold B renderer. Both PerLine/SharedArena cases now PASS with exact pixel equality. Production upload/recovery code is unchanged in this cleanup. This proves this valid update sequence; it does not make recycled ID/revision aliases supported or certify every upload case. The original failing logs are retained.

### Resident publication suite

Unchanged full35-case run reproduced33 PASS/2 FAIL, and a diagnostic full run34/1. The failure was `published=false` with uploads Encoded; the same bucket test also passed in isolation. The serial cost helper submitted multiple GPU frames without establishing completion while the atlas allows only3 in-flight batches. `finish_resident_text` can refuse publication after this budget is reached; submit is not completion.

The cost helper now explicitly polls for queue completion after submit, before finish. It tests serial incremental costs; the dedicated in-flight ceiling/refusal test remains unchanged. Full hardware suite with this explicit fence: **35 PASS**. No wait was added to product draw, no ceiling was increased and no publication assertion was removed. True GPU backlog/backpressure remains a typed native condition; this change does not certify saturation behavior or resolve the broader post-submit publication/refusal design.

### Image test setup

An initial4x3-inch default-furniture image test expected an xlabel inside the canvas. GX placed its box at y=-10.95px; official Agg at y=-10.50px on the same environment. Both clip the label. The fixture now uses6x4 inches with room for labels, without adding an automatic layout engine or relaxing ink assertions. That uncovered the distinct real rotated-label bug described above. Initial image failures and both inspected source/metric facts are retained in raw logs.

## Implemented contract / plan reconciliation

- Actual implementation is smaller than the original proposed runtime/session/transaction package tree: Canvas owns lifecycle, `semantics.py` reads official semantics, `_LineAdapter` owns data/style synchronization, native `rendering.rs` owns conversion/submit/readback, and `render_text.rs` owns text epoch resources. No empty planned scaffolding is created.
- `_native.pyi` now documents actual primitive descriptor and receipt/stat schemas. Rect/clip coordinates are **extents `(x0,y0,x1,y1)`**, not the original proposed width/height tuple. configure_target carries size/DPI/background/font; draw_frame carries ordered primitive items and references session-owned lines. Small official spine/tick control paths become stroke descriptors; user line coordinates do not traverse Python loops.
- `buffer_rgba()` returns an independent NumPy uint8(H,W,4) array, not a live Agg memoryview. This backend-specific extension makes ownership explicit; ordinary public Artist Setter/Getter/return behavior remains official. No manual sync/commit API is introduced.
- Reentrant draw is a no-op rather than the original Task5 proposed exception; existing and expanded tests pin no recursive submission and stale mutation preservation. Headless draw_idle has no scheduling/coalescing guarantee.
- Product uses `render = [core/gpu,core/text]`, with dedicated depthless Rect, not general `gpu-fill`/experimental-depth. Native Figure required-feature tests still use gpu-fill,text by their existing registration.
- One submit remains true; staged recovery may use2 command buffers/encoders. Stronger one-encoder objective remains open and must not be checked off as complete.

## Remaining scope and limits

This is a tested experimental first-line profile, pinned to Matplotlib3.11.2. Private official layout hooks require compatibility work for other versions. DejaVu Sans Regular/plain text/quarter turns only; linear rectilinear axes, opaque solid marker-free user lines, rectangular clips. In-place Path.vertices edits have no notification and remain outside the Setter-based profile. No claim of Agg pixel equivalence or performance improvement. Background color changes currently recreate the renderer; size-only changes reuse its device. GPU/device-loss/true in-flight saturation/OOM, broader OR01/marker/fill risks and full native acceptance remain independent.

No GUI/show/savefig/general layouts/math/fonts/other2D/3D/interaction are added here. C09/C10 closed native declarations are unchanged. MultiAxes examples remain smoke coverage, not the comprehensive next-subsystem acceptance. Self-review only; no independent reviewer interface was available.

## Reproduce

```bash
CARGO_NET_OFFLINE=true .venv-gx-build/Scripts/maturin.exe build --release --locked --features render --interpreter .venv-baseline/Scripts/python.exe --out output/c07-cleanup/wheels
PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe -m tools.c07_drawing_check --wheel output/c07-cleanup/wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl --output output/c07-cleanup/my-fresh-check
PYTHONPATH=output/c07-cleanup/my-fresh-check/artifact PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe examples/c07_offscreen_plot.py --output output/c07-cleanup/my-fresh-example
```

Use fresh checker/example directories. Final wheel SHA256 `520c343bff544357716a7fa67aca2b4bc23e74a0ce3edb8207ea9d0285e4b9be`; native SHA256 `c0a903eb5895a29cde403d994690662cc6fea8062eaf7054d9cca3e87c592f47`. Raw build evidence records precommit HEAD and dirty source honestly; final source is committed afterwards, without rewriting old evidence.
