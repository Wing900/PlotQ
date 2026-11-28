# C07 Python Drawing Integration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Run ordinary Matplotlib Figure/Axes/Line2D programs through GX: render default axes and plain labels on GPU, update data/styles/limits, obtain pixels explicitly, resize and close correctly.

**Latest checkpoint: MULTIAXES_LINEAR_PROFILE_MATRIX_PASS (C07 overall open).** Real wheel36 product/35 binding PASS; separate official-reference23 PASS. New tests pin16 sharing combinations, initial row/column autoscale unions, GridSpec/mosaic, twins, overlap painter order, removal/re-add, offcanvas/aspect, resize and Figure isolation. One real locator/aspect overwrite was corrected; nested Axes rejection is now explicit. See `reports/c07-multiaxes.md`. Other2D Artist integration is next; nested/subfigures/layout engines and arbitrary shared-aspect combinations remain outside this checkpoint.

**Earlier delivery checkpoint: FIRST_PROFILE_BOUNDARIES_VERIFIED.** A real render wheel passed24 product tests (including9 lifecycle and5 pixel-region contracts),35 binding tests and the first standard pyplot line/update/draw/RGBA/close program. Default4x MSAA, long-text demand sizing, visibility/membership, failure/resize, close callbacks and quarter-turn baseline conversion were verified. See `reports/c07-line-boundary-cleanup.md` for actual schema/return-type amendments, raw red/green evidence, fixture corrections and remaining native acceptance scope. The original task checklists below retain their stronger historical contracts; do not equate these declared-profile gates with all of those boxes or full C07 closure.

**Architecture:** A standard module:// backend keeps official objects and consumes their resolved semantics through typed adapters. PyO3 owns the language boundary; the Rust engine owns geometry, text and ordered GPU composition. One independent runtime/session per Figure; no generic Painter, global monkeypatch, Agg fallback or Python point-processing loop.

**Tech Stack:** Rust1.99, Windows x64 CPython3.12.1, Matplotlib3.11.2, NumPy2.5.4, exact PyO30.30.1/rust-numpy0.30.0/maturin1.16.0, existing wgpu30.0.1 and native resident text/fill/stroke.

**Spec:** [Python drawing contract](../../../reports/c07-python-drawing-design.md), [reference semantics](../../../reports/c07-semantic-gates.md), [dependency readiness](../../../reports/c07-binding-readiness.md). The former B1 plan is subordinate implementation detail of Task1. Only Task6's integrated gate counts as the first user-visible plotting delivery.

## Global Constraints

- Preserve Figure/Axes/Artist identities, standard Setter/Getter and return values. Backend entry: `module://matplotlib_gx.frontend.backend`; no public manual sync/commit.
- Preserve workspace unsafe_code=forbid, core Python independence and closed C09/C10 domains. Core changes below add typed Figure composition; no full Agg/Painter compatibility project.
- Bindings have no default line/point count ceiling. Optional budgets default None; explicitly set nonnegative budgets, fallible allocation, checked counts and actual native/device limits remain enforced. Do not replace withdrawn limits with another magic number.
- CPU private wheel first, then product wheel built with gx-python feature `render = ["matplotlib-gx-core/gpu", "matplotlib-gx-core/text"]`; dedicated depthless Rect rendering avoids gpu-fill/experimental-depth in the product. No test-hooks in product. No new direct dependencies beyond approved pins; no unrelated dependency upgrades.
- `.venv-gx-build` runs maturin; `.venv-baseline` runs reference/product tests through process PYTHONPATH without installation. First artifact cp312-win_amd64, non-abi3. Never change system/baseline packages.
- First integrated gate is hardware GPU offscreen, no window/input. show/pause/window Resize/PNG save API are separate follow-ons, never inferred from draw/buffer success.
- Freeze first profile exactly as spec §1; unsupported visible content produces path-qualified NotImplementedError before frame submission. Unknown hidden/animated content is not drawn, following official filtering.
- Normal draw performs no readback/wait. Report submit, completion, readback and GPU timestamp availability separately. No performance ratios without controlled comparable evidence.

## Review Focus

- Metrics-only official Axis resolution must not invoke user Line2D.draw or a hidden Agg path: Task3/4 instrumented tests.
- A line above tick/title zorder and overlapping rectangles must preserve ordering, beyond the existing final-overlay text route: Task2/6.
- draw_event callback mutation/reentrancy must not be erased by a late stale reset or recursively submit: Task4/5.
- Bad data, unknown visible content and device refusal must not publish partial output as successful draw: Task1/2/5.
- Resize, remove/recreate and close must invalidate GPU plans/identities without retaining Python Artists after teardown: Task1/5.

---

## Code Map and Task Ownership

| Owner | Exact paths | Responsibility |
|---|---|---|
| Task1 | root Cargo.toml/Cargo.lock/pyproject.toml; src-core/gx-python/{Cargo.toml,src/lib.rs,src/store.rs,src/store_tests.rs,src/bindings.rs}; python/matplotlib_gx/{__init__.py,_native.pyi,frontend/__init__.py,frontend/artists/__init__.py,frontend/artists/line2d.py}; tests/python/test_binding_c07_{session,line_adapter}.py; tools/c07_binding_check.py | Follow internal boundary subplan: owned coordinates, core revisions, actual extension/wheel, standard Line2D adapter |
| Task2 | src-core/gx-engine/src/render/mod.rs; src-core/gx-engine/src/render/chart/{mod.rs,figure/mod.rs,figure/types.rs,figure/prepare.rs,figure/encode.rs}; src-core/gx-engine/src/render/backends/offscreen/{mod.rs,figure.rs}; src-core/gx-engine/src/render/primitives/text/resident/{overlay.rs,gpu.rs}; tests/unit/c07_figure_frame.rs; src-core/gx-engine/Cargo.toml | Typed native Figure composition, ordered text selection, resize and GPU contract tests |
| Task3 | src-core/gx-python/src/{lib.rs,bindings.rs,figure.rs,metrics.rs}; src-core/gx-python/Cargo.toml; root pyproject.toml; python/matplotlib_gx/frontend/{metrics.py,axes.py,support.py}; python/matplotlib_gx/runtime/{__init__.py,descriptors.py}; tests/python/test_product_c07_semantics.py | Native renderer/metrics ABI, frozen descriptor schema, supported semantic preparation |
| Task4 | python/matplotlib_gx/frontend/backend.py; python/matplotlib_gx/runtime/{session.py,transaction.py}; tests/python/test_product_c07_backend.py | Canvas/Manager, object reconciliation and complete draw pipeline |
| Task5 | same backend/runtime plus tests/python/test_product_c07_lifecycle.py | Errors/reentrancy/resize/close and resource/ID audit |
| Task6 | tools/c07_product_check.py; tests/python/test_product_c07_images.py; examples/python/c07_line_update.py; reports/c07-python-drawing.md; reports/c07-data/python-drawing-tests.txt; README.md | Actual user program, image evidence, reproducible full gate and supported-status documentation |

Do not create future collection/image/3D/window source files until their tasks begin. Register each new Rust integration test under its exact target in gx-engine/Cargo.toml; do not rely on an unregistered file under root tests/.

## Shared Interfaces and Units

Python `runtime/descriptors.py` defines TypedDicts mirrored by Rust parsing and `_native.pyi`; equality of serialized keys is tested. Float geometry uses f64 physical pixels with bottom-left/+Y-up, RGBA authored straight sRGB, line width/font size in points; native conversion applies dpi/72 once.

- `RectPx = tuple[float,float,float,float]` is left,bottom,width,height; `RGBA = tuple[float,float,float,float]`.
- `TickSnapshot = {value:float,label:str,label_anchor:tuple[float,float],label_ha:str,label_va:str,label_visible:bool,tick1_visible:bool,tick2_visible:bool}`. Only already-resolved ticks enter this structure.
- `TickStyle = {length_pt:float,width_pt:float,pad_pt:float,direction:str,color:RGBA}`; direction is in/out/inout. `SpineStyle = {visible:bool,width_pt:float,color:RGBA}`.
- `AxisSnapshot = {axis_id:int,bbox:RectPx,xlim:tuple[float,float],ylim:tuple[float,float],visible:bool,axison:bool,facecolor:RGBA,x_ticks:list[TickSnapshot],y_ticks:list[TickSnapshot],tick_style:dict[str,TickStyle],spine_style:dict[str,SpineStyle]}`. Style keys are exactly x/y and bottom/top/left/right, respectively; default spine positions only. No Python object/callback enters Rust.
- `RectItem = {kind:"rect",item_id:int,bbox:RectPx,color:RGBA,clip:RectPx|None}`.
- `LineItem = {kind:"line",item_id:int,line_id:int,axis_id:int,cap:str,join:str,clip:RectPx|None}`. The corresponding core Line2D already lives in Task1 LineSession. Public projecting cap maps to native Square. No per-frame coordinate list in LineItem.
- `TextItem = {kind:"text",item_id:int,text:str,anchor:tuple[float,float],ha:str,va:str,rotation:int,size_points:float,color:RGBA,clip:RectPx|None}`; rotations0/90/180/270, font from the renderer's validated DejaVu manifest. Tick labels/offset text/title/xlabel/ylabel become ordered TextItems.
- `TickItem = {kind:"tick",item_id:int,axis_id:int,which:"x"|"y",tick_index:int,side:int}` identifies one snapshot tick and side1/2. `SpineItem = {kind:"spine",item_id:int,axis_id:int,side:"bottom"|"top"|"left"|"right"}`. Native expansion derives segments from range/rect/style, never a Python geometry algorithm. Emit items in actual tick1/tick2/label order per tick; do not group every tick segment before every label. Unsupported grid/style variants are preflight errors in this first profile.
- `FrameDescription = {width_px:int,height_px:int,dpi:float,background:RGBA,axes:list[AxisSnapshot],items:list[RectItem|LineItem|TextItem|TickItem|SpineItem]}`. Items are final nested Matplotlib painter order: Figure children by zorder then creation order; each Axes' selected children likewise. Axes order stays grouped; do not globally sort all descendant zorders.
- `FrameReceipt = {frame_id:int,width_px:int,height_px:int,clear_count:int,submit_count:int,readback_count:int}`. Success means submission only; clear_count=submit_count=1/readback_count=0 for an actual ordinary frame.

Rust chart `FigureTarget{width_px:u32,height_px:u32,dpi:f64,background:[f32;4]}`, `FigureFrame<'a>{target:FigureTarget,items:&'a [FigureItem<'a>]}` and `FigureItem::{Rect,Stroke,Text}` are pure-native prepared inputs; Stroke borrows LineRenderRequest with explicit clip, Text references prepared resident label(s). TickItem/SpineItem expand before this layer. Core creates no PyO3/Python types. Decoration strokes use a separate typed registry/cache namespace from user lines; do not truncate IDs or assume high-bit reservation in Task1's full-u64 ID domain.

## Task 1: Actual owned-array/Line2D bridge (internal, not a plotting milestone)

**Files/interfaces:** Consume and implement [native line boundary subplan](2026-11-27-c07-native-line-boundary.md) Tasks1–3. It defines LineStore/LineSession, info/revision/stat schemas, wheel runner and `_LineAdapter.sync/close`. No default quantity ceilings. Add to its tests: None defaults, explicit zero/small budgets, many live empty lines crossing the former1024 fixture threshold, and safe checked admission beyond1,000,000 points without asserting that physical allocations always succeed.

- [ ] Write and run the subplan's failing store/binding/adapter tests; retain red logs. Identify missing implementation rather than treating command/config failure as semantic red.
- [ ] Implement the three internal stages, preserving their small commits and genuine compiled-.pyd assertions. Candidate get_path identity behavior must pass exact data/style/Getter/recache tests before adoption; if it fails, report and revise protocol.
- [ ] Verify `cargo test -p matplotlib-gx-python --offline`, core line2d_contract and actual extracted-wheel Python tests. Step failure does not authorize changing public Setter/Getter or unsafe policy.
- [ ] Mark the internal plan progress and commit as specified there; parent remains open until Task6.

## Task 2: Native Figure coordinator and arbitrary ordered text/stroke

**Progress: FIRST_PROFILE_NATIVE_PASS / STRONGER_GATE_OPEN.** Rect/Stroke/Text coordinator now passes12 mandatory Figure GPU tests plus3 selective-text tests, including target resize/valid-frame handling and4x MSAA. Four explicitly run Figure recovery cases PASS across sample1/4 and PerLine/SharedArena. One Queue::submit remains true; recovery may use two command buffers/encoders, so the one-encoder objective remains open. Historical resident/ordinary-upload failures were reproduced and audited in boundary cleanup: serial cost fixtures now explicitly establish completion, and the upload fixture commits new model revisions rather than aliasing revision0 IDs. Corrected resident35 and upload pair2 PASS; these are test-premise corrections, not production fixes or all-native acceptance. Core strict GPU Clippy retains33 historical diagnostics. See `reports/c07-line-boundary-cleanup.md`, `reports/c07-figure-msaa.md` and the prior raw failing evidence.

**Interfaces:** Add `OffscreenRenderer::draw_figure(&mut self, frame: FigureFrame<'_>, service: &mut TextService) -> Result<FigureFrameReceipt, RenderError>` in offscreen/figure.rs and `resize_target(&mut self,width:u32,height:u32)->Result<(),RenderError>`. FigureFrameReceipt contains actual counters underlying FrameReceipt plus resident/prepare diagnostics. Add `ResidentText::validate_selection(&self, ids:&[TextLabelId])->Result<(),OverlayError>` during prepare and `encode_selected(&self, pass:&mut wgpu::RenderPass<'_>, bindings:&OverlayBindings, ids:&[TextLabelId])->Result<(),OverlayError>` during encode. Selection must belong to the current prepared frame and retain caller order; unknown/stale labels fail validation before any frame encoding. Preserve existing encode-all APIs/receipts.

- [ ] Write tests/unit/c07_figure_frame.rs: two differently transformed lines coexist, ordered Rect/Stroke/Text overlap, alpha compositing, independent scissors including empty clip, no decoration/user-ID collision, empty scene clears once, stale text/target plan fails, resize creates correct dimensions without new device, invalid oversized target returns error before wgpu validation panic. Last successful texture remains intact on pre-submit refusal under a healthy device within the same target generation. A successful target resize invalidates the previous attachment and clears has_valid_frame; no readback is allowed until the new target's first successful submission.
- [x] Register c07_figure_frame_contract with required features gpu-fill,text. Run `cargo test -p matplotlib-gx-core --features gpu-fill,text --test c07_figure_frame_contract --locked`; verify missing coordinator red.
- [ ] Implement typed prepare/encode separation, reuse existing fill/stroke/resident resources. Validate/prepare all items first; one encoder/clear/submit, with load-only subpasses if ordering requires. Add selective resident-label encoding preserving glyph order and after_submit/abort contracts. Validate actual device dimensions before texture creation in both new/resize; create replacement targets before publishing them. Reuse device/pipelines on resize.
- [ ] Run new GPU contracts and existing affected frame/clip/text/upload tests (discover exact registered names from Cargo.toml, record each actual command). Run a gpu-fill,text locked cargo check; save adapter/info and counters. No GUI or performance claims.
- [ ] Commit: `feat: compose typed figure frames with ordered native text`.

## Task 3: Native rendering/metrics ABI and official semantic preparation

**Consumes:** Task1 LineSession, Task2 FigureFrame/coordinator and shared descriptors.

**Produces:** `_native.FigureRenderer(lines:LineSession)` creates no GPU at construction; it owns a Rust owner-token clone, no Python reference. `configure_target(width_px:int,height_px:int,dpi:float,background:RGBA,font_file:str,font_sha256:str)->None` initializes/reconfigures explicitly. `measure_text(text:str,size_points:float)->tuple[float,float,float]` returns physical width,height,descent. `draw_frame(lines:LineSession,description:FrameDescription)->FrameReceipt` borrows the same owner's models for the call; foreign/closed sessions raise RuntimeError. `readback_rgba()->ndarray[uint8,(H,W,4)]` is explicit and detached. `stats()->dict` returns closed,frame_count,readback_count,resident_line_count,resident_label_count; `close()->None` idempotently drops owned resources. Caller holds GIL through this first CPU/prepare ABI; no retained NumPy borrow, no Python callback inside core drawing.

Python `_MetricsRenderer(RendererBase)` implements get_text_width_height_descent(s,prop,ismath), points_to_pixels(points), width/height/dpi, flipy and canvas association. Reject math/font outside profile before native measure. `validate_support(figure)->None` checks rendered types/features without data recache or GPU. `resolve_axes(ax,renderer,axis_id)->AxisSnapshot` runs spec §3's exact scoped official resolution, extracts snapshots, and supplies ordered label/spine descriptors to Task4; it never calls Figure.draw or user Line2D.draw. Plain text baseline/ha/va translation is native, not a new Python layout algorithm.

- [ ] Write test_product_c07_semantics.py: lazy limits and equal limits resolve identically to official fixtures; reverse axes/aspect/bbox/DPI; standard tick values/strings/visibility and label positions populated; default title/xlabel/ylabel; metrics finite/empty/space/descenders/Unicode minus and72/144 DPI; foreign session/unsupported math/font; record original/public Getter identities. Patch only test-instance Line2D.draw to throw and prove it is never invoked. Assert Agg renderer is absent from product process imports.
- [ ] Run with CPU-only artifact; require missing FigureRenderer/metrics/profile interfaces, not skip. Preserve red.
- [ ] Add render feature to gx-python and product wheel command (`maturin build --release --locked --features render ...`). Implement owner checks, strict descriptor parsing, TextService/font manifest keyed by file SHA, Rust TextMetrics-to-width/ink-height/descent conversion and font identity validation. Per text/metrics.rs, ink is baseline-relative +Y-up: return (advance_px, ink.max_y-ink.min_y, max(0,-ink.min_y)); absent ink gives height=descent=0. Do not substitute font line_height/ascent/descent for glyph ink. Compile/import guard remains ahead of any rust-numpy lazy access.
- [ ] Implement metrics/support/axes modules. Use official Axis.draw only inside renderer._draw_disabled; preserve Python compatibility cost counters. Extract resolved positions via official transforms, no per-point/locator/layout algorithm. Do not invoke C05 auto tick generation again. Keep title/offset updates in the official order and validate no duplicate DPI scaling.
- [ ] Rebuild real product wheel; run semantic tests and Task1 tests. Record both GX-native metrics and official Agg reference separately, including ink deltas; do not convert historical OR01 review into PASS from finite metrics alone.
- [ ] Commit: `feat: resolve standard axes through native text metrics`.

## Task 4: Standard backend and actual draw/update/close path

**Produces:** `frontend.backend.FigureCanvasGX(FigureCanvasBase)` and `FigureManagerGX(FigureManagerBase)`, aliases FigureCanvas/FigureManager for module://. Canvas implements draw()->None, draw_idle()->None, get_renderer()->_MetricsRenderer, buffer_rgba()->memoryview and private _close_gx()->None. Noninteractive manager show raises the standard NonGuiException; no fake window support.

`runtime.session.FigureSession(figure)` owns LineSession, FigureRenderer, metrics, stable weak/object identity bookkeeping and adapters, with prepare_renderer()->_MetricsRenderer, draw()->FrameReceipt|None, pixels()->ndarray, close()->None. Runtime may hold Artist adapters strongly while alive; close clears them. `runtime.transaction.build_frame(figure,session,renderer)->FrameDescription` preflights, resolves semantics, reconciles supported object membership, syncs changed visible data/styles and builds ordered items using shared descriptors. Detect removals separately from visibility; hidden/animated data isn't recached/drawn. Full Figure CPU-cache rollback is not promised; only complete submitted frame becomes visible.

- [ ] Write test_product_c07_backend.py: import via module:// and plt.subplots creates official classes/Line2D; no GPU at import/Figure creation; default ax.plot with visible furniture returns real pixels; set_data/style/limits update; draw returnsNone; event count1 with renderer identity; event disconnect; invisible Figure produces no submit/event; animated/invisible lines filtered; style-only draw has zero additional user coordinate copies; unknown visible Artist/effect rejects instead of disappearing.
- [ ] Run before backend/runtime implementation, retain missing backend red. No fake native module or mocked GPU counts to pass integrated tests.
- [ ] Implement full entry pipeline: visible check → support preflight → renderer configure → official semantic resolution → reconcile/sync → native ordered submit → publish receipt/clean consumed stale → DrawEvent. Guard recursive draw; keep guard through callbacks. A callback changing Artist leaves Figure stale; do not clear after event. draw_idle outside draw is synchronous for this headless backend, inside draw sets pending without recursive submit; next outer draw/idle consumes it. No claim of GUI coalescing.
- [ ] Implement explicit buffer_rgba over a Python-owned native readback ndarray; raise clear RuntimeError before first frame, after target replacement but before its first successful frame, or after close. Normal draw does not call pixels/readback. Manager.destroy delegates idempotent close with CloseEvent exactly once and cleanup in finally.
- [ ] Run product backend and semantic tests plus the actual standard-API update program. Require native counters for each stage, correct pixel shape and changing data/color. Commit: `feat: draw standard Matplotlib figures through GX backend`.

## Task 5: Error, removal, Resize and callback lifetime gate

**Consumes:** Task4 backend/runtime; no new public plotting API.

- [ ] Add test_product_c07_lifecycle.py: mismatched x/y Setter succeeds then draw raises while last successful frame stays intact within the same target generation; fix data and redraw recovers; unsupported later Artist preflight submits0 frames; hidden bad data isn't recached until visible; foreign/closed native owner refuses; style-only no coordinate copy; line.remove/ax.clear/fig.clear followed by draw release retired GPU IDs; recreate doesn't reuse ID; different Figure sessions remain isolated even before multiAxes delivery.
- [ ] Add figsize/DPI resize tests for target shape, coordinate conversion once, stable Artist IDs and no new device; unknown oversized target gives bounded failure. Resize plus invalid data must leave the replacement target unreadable (RuntimeError) until a corrected frame succeeds, never return uninitialized pixels. Hold weakrefs and show remove/close drops runtime-held Artist references (do not require collection while caller/figure still owns them). Repeat create/draw/remove/close; distinguish owned handle counts from process RSS/leak proof.
- [ ] Add callback tests: direct recursive draw raises with no second submit; mutation keeps stale; draw_idle during callback defers; callback exception after successful submission does not forge failed GPU receipt; close callback exception still tears down; close twice emits once; operations after close cannot revive GPU/resources.
- [ ] Run these tests against Task4 to capture genuine uncovered reds. Fix only owned backend/runtime or the precise native invariant; keep public Matplotlib data and error timing. A failed frame is not reported as DrawEvent; device loss is explicit without Agg fallback.
- [ ] Run all product/binding tests; inspect counts and teardown logs. Commit: `fix: preserve GX draw lifecycle under errors and resource changes`.

## Task 6: User-visible delivery and evidence, not a binding-only milestone

**Produces:** `tools/c07_product_check.py --wheel <path> --output <new-dir>` verifies/extracts a fresh actual product wheel using Task1 runner helpers, launches `.venv-baseline` subprocesses with artifact PYTHONPATH, returns nonzero on test/GPU/environment failure and preserves strict metadata/logs. Reference subprocess uses Agg independently; GX subprocess never loads RendererAgg. Report versions, source commit+dirty state, wheel/native/font SHA, GPU identity, counts and exact commands; exclude nonfinite floats from JSON.

- [ ] Write test_product_c07_images.py assertions for spec example: default axes/furniture present; red→blue dominance changes in line region; data geometry shifts; no color outside clip; inverted limits; title/xlabel/ylabel occupy expected regions; user line above/below label order; blank/hidden/removed scenes;72/144DPI dimensions and point widths. Use geometry/region assertions first, preserve original PNGs (existing Pillow encoding only, no CPU rendering). No unreviewed whole-image tolerance presented as fidelity acceptance.
- [ ] Run image tests before declaring delivery; keep failing evidence. Implement remaining integration corrections and executable examples/python/c07_line_update.py with copied before/after pixels and plt.close in finally.
- [ ] Build the product wheel and run complete artifact suite with no skips. Re-run original20 tests with `-p 'test_c07_*.py'` in Agg reference process and binding/product suites with their distinct patterns. Record actual counts, not planned API totals.
- [ ] Run scoped Rust line/axes/frame/text contracts, locked all-features check, CPU core/bridge strict Clippy and affected feature builds; report GPU strict Clippy separately with existing35 historical diagnostics, never claim whole workspace clean. Verify baseline freeze unchanged, git diff --check and only intended files staged.
- [ ] Publish reports/c07-python-drawing.md, raw test log and README example. Status columns must distinguish NATIVE / PYTHON / SEMANTICS / PERFORMANCE; no C07 closure or show/savefig/multiAxes/3D support inferred. Commit: `test: verify standard Python GX drawing and update lifecycle`.

## Follow-on Handoff: Preserve Mandatory Scope

After Task6, immediately prepare/execute next detailed subsystem plan in agreed order. These are mandatory tracked follow-ons, not already completed detailed plans:

1. **MultiAxes/Figure + sharex/sharey:** frontend/axes.py, runtime registry and native composer;1×1/1×N/N×1/2×2/squeeze/ratios/overlap; none/all/row/col, shared major/minor Ticker/scale and label hiding; limits and delete/close isolation; out-of-canvas rectangles need real clipping support or explicit refusal until implemented. No per-Axes full clear/present.
2. **2D Artist families:** typed collections/image/patch/text adapters; scatter offsets/sizes/colors, imshow origin/extent/norm/LUT, Patch/Path containers, creation+update+remove for each; old marker/fill risks independently revalidated. Complex legends/layout have separate denominators.
3. **Required 3D:** axes3d adapter bypassing duplicate Python projection, multi-instance mesh/line/scatter and per-Axes camera/viewport; plot/scatter/plot_surface, view_init/projection/ranges, updates and2D/3D mixtures. Existing single Native3d camera/slots must be extended before claiming this.
4. **Output/window/interaction:** PNG/DPI/alpha and explicit readback; separate winit main-thread/GIL/multi-window show/pause/Resize design; then event conversion/navigation/C10 proposal-owner bridge; cross-view selection follows. Announce desktop testing period before GUI actions.

## Self-review / Human Review Gate

Contract coverage: spec §§1–5 map to Tasks1–5; §6 first delivery maps to Task6 and mandatory follow-ons. Shared descriptor/receipt schemas are explicit; typed native draw never imports Python. Every Review Focus has tests. No arbitrary default quantity caps remain. Metrics-only Axis compatibility work and its O(Artist+tick) costs are disclosed; no full-Painter or zero-callback claim. New files are owned by tasks, not empty scaffolding.

**Status: APPROVED_NATIVE / IN_PROGRESS.** 博士以OK确认进入实现。Task1内部CPU store与NumPy ABI已通过；标准Line2D适配随后进行。Preserve existing dependency authorization and proceed continuously toward the user-visible gate, stopping only for a new contract/ABI decision or five failed attempts. No repeat choice of execution method or internal quantity-budget approval. Current tools have no delegation; self-review is not an independent reviewer pass.
