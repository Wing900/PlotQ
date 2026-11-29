# C07 Centered Miter Rectangle Border Implementation Plan

**Goal:** Add real native rectangular bar borders using the existing Rect primitive, preserving official Artist APIs.
**Architecture:** Emit face first, then one centered miter rectangular ring partitioned into four nonoverlapping Rect strips. This prevents repeated alpha compositing at corners. Only axis-aligned nondegenerate Rectangle with linewidth_px <= min(display_width,display_height); overly thick/self-intersecting and degenerate borders explicitly refuse. Existing no-border zero-size behavior retained. Official Agg probe shows thick/self-intersecting rectangles cannot be replaced by a filled outer box.
**Spec:** reports/c07-bars.md; official matplotlib.patches.Rectangle and Patch defaults probed against Matplotlib3.11.2.
**Tech stack:** Existing Python adapter and Rust Rect; no new shader/ABI/dependencies.
**Execution:** Native/self-review, already authorized; no independent reviewer available.

## Constraints / Review focus
- Point width converted exactly once via figure DPI /72; signed transforms normalize before border partition.
- Face+border alpha overlap expected; strips have no overlap with each other, corners blend once. Existing MSAA sample coverage retained, no Agg pixel parity claim.
- Solid miter only, no custom cap, hatches/effects/nonfinite widths, antialiasing=False or snap=True. Snap=None/False accepted, automatic Agg snapping not replicated.
- Degenerate/thick borders reject before GPU frame; previous successful pixels retained; retry/hidden behavior tested.
- Existing render/scatter feature behavior, no baseline install, all wheel builds locked/offline, no arbitrary user-point loop.

## Steps
- [x] Add independent official Agg reference for normal centered opaque and alpha miter corners (separate process from product).
- [x] Add mandatory bar tests for border pixels, corners/face alpha, width+DPI updates, negative dimensions, hollow fill, clipping, unsupported/refusal/retry; correct previous visible-edge refusal fixture to still test an unsupported style.
- [x] Capture failing new tests on previous bar wheel.
- [x] Extend rectangle adapter with DPI argument/finite style validation and constant-size ring partition; connect both preflight and traversal callers.
- [x] Expand --bars exact required catalog, rebuild fresh wheel and run bars plus existing36 original/9 scatter/15 ABI/36 binding gates; independent reference must pass separately.
- [x] Generate real bordered bar PNG, inspect; archive source hashes/logs/artifact identity and explicit limits; selective commit. C07 part3 remains open, general Fill/Image/3D/output/interaction independent.

## Result

BOUNDED_MITER_RECT_BORDER_PASS:9 bar/36 original/9 scatter/15 ABI/36 binding PASS, independent official Agg reference1 PASS. Actual1080x480 image inspected. No native code changes or new native gate/lint claims. Separate render-only wheel not rebuilt this checkpoint; exact limits/source/wheel identity in reports/c07-bar-borders.md.
