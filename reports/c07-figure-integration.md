# C07 Figure integration progress

## Selective resident text — implemented, Figure composition still open

Added `ResidentText::validate_selection` and `encode_selected` for an open prepared frame. Full TextLabelId generation is validated before any selected draw; caller order controls label ranges in the existing indirect table. Empty selection, empty labels and intentional duplicate draws are legal. Unknown, retired, stale-generation and closed-frame references refuse explicitly. Existing encode-all path delegates its full range to the same binding setup.

No extra glyph rebuild, order-buffer rewrite, upload or submission is introduced by selection. Existing upload flush/commit/abort and atlas lifecycle remain owned by the caller. Input bindings must be the current frame's bindings from this ResidentText; this low-level API does not advertise arbitrary cross-renderer/binding interchangeability. Range lookup uses existing OrderTable::slot_range and scans selected-label rows; no O(1) claim.

## Evidence and limits

- Red: missing selection methods, `output/c07-figure/implementation-001/selection-red.log`.
- New required-hardware target `c07_resident_selection_contract`: **3 PASS**, no disabled-GPU branch, Intel Iris Xe / DX12 / Rgba8UnormSrgb / sample_count1. The GPU readback verifies red/blue label reorder, omission against independently preparing only the selected label, empty/duplicate selection and rejection lifecycle. Stable prepared frame stages0 bytes.
- A first test incorrectly expected opaque red-over-blue text to equal red-only pixels. Glyph-edge fractional coverage invalidates that expectation. Corrected to independently prepared red-only reference; original failing log retained. This is not an image-tolerance relaxation.
- Existing `gx_resident_overlay_contract`, `GX_GPU_TESTS=1`, test-threads1: first run34 PASS/1 FAIL at `a_bucket_change_leaves_glyph_identity_alone_and_moves_the_descriptor`, test helper line1421 (`a cost frame publishes: Encoded`). Isolated rerun1 PASS. A full control with the two modified source files replaced temporarily by HEAD originals also produced34 PASS/the same1 FAIL; current source restored byte-for-byte, subsequent modified full rerun35 PASS.
- This establishes failure on original source too, not a root-cause diagnosis. Retain an **INTERMITTENT_REGRESSION_RISK** for publication in that test. No historical failure erased, no test ignored or assertion removed.
- `cargo check -p matplotlib-gx-core --all-features --locked --offline`: PASS.
- Scoped `cargo clippy -p matplotlib-gx-core --features gpu,text --lib --locked --offline -- -D warnings`: FAIL with33 diagnostics; original-source control produces identical ordered diagnostic messages. This feature scope differs from historical full-GPU35 diagnostics. No GPU-wide strict-lint pass claimed; no new allowance.
- No GUI, desktop input, dependency update, Python environment install or Web Canvas route change in this slice. Existing closed C09/C10 declarations unchanged.

Raw logs in `output/c07-figure/implementation-001/`: selection-red.log, selection-green.log (incorrect test expectation), selection-green-2.log, selection-final.log, selection-final-2.log; resident-regression.log, resident-failure-isolated.log, resident-original-control.log, resident-regression-2.log; selection-all-features.log, selection-clippy.log, selection-original-clippy.log. Final selected-label and full resident logs archived in `reports/c07-data/`.

## Stroke/Text Figure coordinator — initial slice implemented

`render/chart/figure/{types,prepare}.rs` defines borrowed typed stroke/text references and validates every item/clip before GPU transactions. `OffscreenRenderer::draw_figure` owns prepare, upload flush, one clear/color pass, painter-ordered per-slot stroke/text encoding, submit, commit and abort. Every stroke retains its own LineView; reverse request order is tested. `LineRenderer::encode_slot_tracked` preserves the existing plan owner/generation/target/alpha and clip contracts. The validated abort helper is available without experimental-depth as Figure uses it too.

Current profile: sample_count1; resident overlay explicitly initialized when labels exist; each stroke exactly once, labels may be omitted/repeated. Rect/fill and MSAA Figure composition remain pending. Draw does not wait/read back. `frame_submissions=1` counts the draw-bearing frame submission only: inherited parked stroke-upload recovery can submit separately. **The complete Task2 one-submit contract under recovery is not yet delivered.** Text publication is reported in the resident receipt, not assumed from submit.

Evidence in `output/c07-figure/implementation-002/`:

- `figure-red.log`: missing Figure module/methods (also exposed incorrect test readback method, corrected to existing `readback().rgba`).
- `figure-green-1.log`: 2 PASS, one test failed on u8 addition overflow in blue-pixel counting. Widened both operands to u16 with identical intended comparison; `figure-green-2.log`: 3 PASS.
- `final-gpu.log`: **5 Figure tests + 3 selective-text tests PASS**, mandatory Intel Iris Xe/DX12 hardware, no skip. Covers actual stroke/text occlusion in both orders, per-item clip/empty clip/full-target reset, explicit empty clear, invalid/stale reference pixel preservation, independent transforms/reverse request order, duplicate/missing strokes, native validation refusal after text preparation and successful subsequent text publication.
- `frame-regression.log`: **30 clip + 13 frame + 13 order/clip + 18 line + 5 Figure PASS**. CPU contracts are not GPU image evidence.
- Feature checks all-features, CPU text-only (no-default-features), and gpu-only PASS. Initial gpu/text without experimental-depth compile failed because abort helper had a feature gate; gate removed and that feature combination now compiles/runs tests.
- `resident-regression-2.log`: **33 PASS / 2 FAIL** at existing helper line1421 (`a cost frame publishes: Encoded`) in `a_stable_frame_is_a_no_op_and_every_input_defeats_the_shortcut` and `a_whole_pixel_pan_stages_only_the_label_uniform`. Full HEAD control `resident-original-control.log` reproduces the **same two failures**, 33 PASS/2 FAIL. Every modified tracked Rust source restored byte-for-byte afterwards. Modified rerun `resident-regression-3.log`: **34 PASS / 1 FAIL**, whole-pixel-pan publication. This suite is **NOT GREEN**. Baseline reproduction does not diagnose root cause; publication risk remains open.
- `clippy-final.log`: scoped gpu,text strict Clippy still FAIL,33 messages identical in order/content to implementation-001 scope. Removed one newly detected collapsible-if; no lint allowance added.
- `reports/c07-data/figure-frame-tests.txt` archives final GPU evidence; resident failures/control archived separately. No GUI, dependency changes or Python environment installation.

## Depthless Rect integration — implemented

`FigurePrimitive::Rect(FigureRect { bounds, color })` now participates directly in painter order, without borrowing user line/text identity. Bounds are finite ordered display pixels (zero extent legal); color is finite straight sRGB RGBA in [0,1]. A dedicated depthless instanced rectangle primitive leaves the depth-based general fill route unchanged. Geometry clamps to target before f32 conversion; CPU decodes RGB to linear, shader premultiplies once and source-over blends into the ordinary Rgba8UnormSrgb target. This is explicitly the ordinary target's color contract, not encoded-space depth blending or a claim of byte-identical Matplotlib alpha.

Immutable packed data uses existing `wgpu::util::DeviceExt::create_buffer_init`, a safe mapped-at-creation initialization helper already used by other primitives. Identical payload reuses its buffer; changed payload gets a new buffer, avoiding overwrites of in-flight data. `rect_buffer_bytes` counts newly initialized bytes, not queue traffic or every CPU copy. Size is checked against actual device max_buffer_size and u32 instance addressing; no arbitrary rect count/rank cap. Existing main frame recovery limitations unchanged.

Evidence: `output/c07-figure/implementation-003/rect-red.log` missing Rect type/receipt fields, then `rect-green-1.log` and `rect-final.log`: **9 mandatory Figure GPU tests PASS**, including four new tests: Rect/Stroke/Text ordering in a single pass, fractional alpha in both orders against analytical linear-light source-over (2-byte tolerance for successive sRGB8 quantization), independent scissors and empty/offscreen/huge finite bounds, invalid input pixel preservation and buffer reuse/color update. Intel Iris Xe/DX12, no skip. Final log archived at `reports/c07-data/figure-rect-tests.txt`.

`regression.log`: clip30/frame13/order-clip13/line18 CPU contracts PASS, selective-text3 GPU PASS, fill3 CPU PASS with4 explicitly ignored hardware tests. These4 were then deliberately executed using `--ignored --test-threads=1`; `fill-hardware.log`: **4 hardware fill tests PASS**, no remaining ignored cases in this feature scope. No new execution of the unstable35-test resident suite in this slice; its previous publication failures remain open. all-features, gpu,text without depth, CPU text-only and GPU-only checks PASS; GPU-only retains the preexisting unused validated-abort helper warning. `clippy-final.log`: strict gpu,text still FAIL33 messages identical to implementation-002; one new chunk-iteration lint fixed without allowances. A test-target probe with only gpu,text correctly refuses because Cargo registration still requires gpu-fill,text; this is not a runtime failure or test PASS. Rect code itself compiles in gpu,text.

## Remaining

One-submit recovery integration, target resize/valid-frame handling, multisampling, Python FigureRenderer/Canvas/backend and integrated default-Axes drawing remain **NOT_IMPLEMENTED**. Rect/Stroke/Text assembly does not complete Task2 or the Python plotting delivery. Existing resident publication failures remain recorded. Continue [main plan Task2](../docs/superpowers/plans/2026-11-27-c07-python-drawing-integration.md).
