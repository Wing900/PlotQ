# C07 Marker preparation: shared geometry checkpoint

**Status: PARTIAL / general marker capability remains OPEN.**

This checkpoint implements the shared native geometry prerequisite, following approval of CPU template preparation plus GPU-instanced drawing. It adds no generic marker drawing, half-fill rendering, private glyph binding or frontend acceptance. The marker product gate still fails. No C07 completion, full 2D coverage, general raster fidelity or performance success is claimed.

## Implemented

- One validated `OwnedPathGeometry` / adaptive Bezier-flatten implementation in `src-core/gx-engine/src/render/primitives/path_geometry.rs`.
- Shared geometry is a low-level Rust API; it has no Fill/earcut/text/Python/GPU inputs or imports. The existing `gpu-marker` feature remains independent of the tessellator and text dependencies.
- Fill retains its `OwnedPath`, `FlattenedPath`, public rings and `FillError` vocabulary. Thin wrappers delegate validation/flattening and map all error variants; triangulation stays in Fill. Outline emission reuses a borrowed ring slice without a new ring-vector clone.
- Six new CPU tests cover owned source, quadratic/close dummy semantics, STOP suffix, close-then-line continuation, malformed/nonfinite inputs, scale/error budgets and Fill compatibility.
- Six official Matplotlib reference methods pass. The broader plan's snap/miter runtime comparison remains open; source audit is not presented as raster validation.
- Ten future standard API/owned-ABI methods and a real-wheel exact runner are written. They remain working-tree RED files, outside this checkpoint's source commit. The ABI snapshot assertion was corrected to the existing direct ndarray return.

## Architecture correction

The initial plan proposed reusing descriptor byte offset28. Source inspection established that this field already addresses vector per-point attributes. The plan now preserves it and assigns generic glyph lookup to separate metadata indexed by collection and primary/alternate role. This metadata and the glyph renderer are still pending.

## Verified on the current checkpoint source

| Gate | Actual result |
|---|---|
| Official baseline reference | 6 PASS |
| Shared CPU geometry, all features | 6 PASS |
| Existing Fill Path, minimal fill-only | 10 PASS |
| Shared CPU geometry, minimal marker-only | 5 PASS; sixth test is Fill-specific |
| Native ordered Figure / Image / Fill / Marker | 14 + 7 + 4 + 6 = 31 GPU PASS |
| Fresh scatter wheel, curves catalog | 9 PASS |
| Same fresh wheel, transparent strokes | 6 PASS |
| New general marker catalog, same wheel | 10 methods executed, RED with 29 errors including builtin subtests |
| Marker-only normal dependency closure | no earcut / cosmic-text / glyphon |
| Marker-only cargo check | PASS, warnings retained in raw log |
| Workspace all-features/all-targets cargo check | PASS, warnings retained in raw log |
| Scoped bridge all-features/all-targets clippy, no-deps, -D warnings | PASS |
| Four touched Rust files, scoped rustfmt check | PASS |

The first shared-geometry CPU run deliberately failed with unresolved new types. Two AST migration attempts stopped on unmatched Rust type/impl patterns before tests ran; explicit identifier/type_identifier rules and a single-method rewrite completed the extraction. Initial missing-documentation warnings in the thin wrappers were fixed. Original failed logs remain untouched. Tool-only AST stdout remains in the session transcript; no reconstructed raw tool log is asserted.

Full core strict lint / same-feature clean-head lint comparison, all legacy Python catalogs, independent render wheel, new-glyph GPU tests and gallery were not executed for this extraction checkpoint. This report does not promote an ordinary cargo check to warning-free or whole-library strict-lint acceptance. Existing marker shader, point residency, submission and readback code are unchanged.

## Artifacts and provenance

- Fresh wheel: `output/c07-marker-paths/wheels-geometry/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl`.
- Curves extraction/evidence: `output/c07-marker-paths/curves-geometry/`.
- Alpha extraction/evidence: `output/c07-marker-paths/alpha-geometry/`.
- Future marker RED: `output/c07-marker-paths/geometry-product-red/`.
- Raw logs: `output/c07-marker-paths/`; normalized archived evidence and hashes: `reports/c07-data/marker-geometry-*`.
- Wheel source is precommit `af7b830+dirty`, not the later clean checkpoint commit. Sealed source hashes distinguish the actual built code from subsequent documentation updates.
- Isolated locked/offline build; baseline execution by subprocess PYTHONPATH. No install/download/upgrade, new dependency or baseline mutation. Passed runner receipts require unchanged baseline inventory.
- Every packaged Python/stub file is checked against current source bytes; the native wheel member is checked against both extracted artifacts. Counts and hashes are recorded in the ledger.
- No gallery was produced/opened and no visual acceptance is claimed. Native execution/self-review only; no independent reviewer interface.

Archive normalization removes trailing whitespace, terminal blank lines and converts to LF; empty fmt logs remain empty. Raw bytes and hashes are preserved separately in the ledger. Unrelated `experiments/2026-11-20-gx-text-core-route/` and `reports/interactive-math-review/` are untouched.

## Next implementation boundary

Task2 remains open: owned glyph/affine source and bounds; cached scale-dependent derived edges; same FrameUploads metadata/segment buffers; GPU nonzero fill and union stroke; official local snap/comma/miter behavior; primary-all then alternate-all draws sharing points; failure/retry ownership. Only then add the private native binding and standard Line2D/scatter dispatch, drive the ten-method gate green, and run the full delivery matrix. CPU geometry availability alone does not enable any additional Matplotlib marker.
