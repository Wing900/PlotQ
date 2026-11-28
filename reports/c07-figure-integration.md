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

## Remaining

Typed Figure Rect/Stroke/Text coordinator, one-clear/one-submit integration, target resize/valid-frame handling, Python FigureRenderer/Canvas/backend and integrated default-Axes drawing are **NOT_IMPLEMENTED**. This text selection slice is a prerequisite, not Task2 completion or a Python plotting delivery. Continue [main plan Task2](../docs/superpowers/plans/2026-11-27-c07-python-drawing-integration.md).
