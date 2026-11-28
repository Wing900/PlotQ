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

## Remaining

Rect/Stroke/Text completion, one-submit recovery integration, target resize/valid-frame handling, multisampling, Python FigureRenderer/Canvas/backend and integrated default-Axes drawing remain **NOT_IMPLEMENTED**. Initial stroke/text assembly does not complete Task2 or the Python plotting delivery. Existing resident publication failures remain recorded. Continue [main plan Task2](../docs/superpowers/plans/2026-11-27-c07-python-drawing-integration.md).
