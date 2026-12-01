# Curved and Compound Standard Paths Implementation Plan

> Execute natively with the already approved method. No independent reviewer/delegation interface is available.

**Goal:** Render standard pie/Wedge/Ellipse and contour/contourf with official Paths, including nested holes, through retained Rust geometry and the existing ordered Figure transaction.
**Architecture:** A core OwnedPath validates official MOVETO/LINETO/CURVE3/CURVE4/CLOSEPOLY codes, adaptively subdivides curves in Rust against a display-space error budget and groups disjoint/nested noncrossing rings by nonzero winding. FillMesh reuses earcut holes; native FillSession retains original paths and generates LineSession outlines without a Python vertex roundtrip. No new renderer or public plotting API.
**Tech Stack:** Existing Matplotlib3.11.2/NumPy/PyO3/Rust/wgpu/earcut; no installation/download.
**Spec:** reports/c07-python-drawing-design.md 2D Artist families; reports/c07-2d-capability-map.md open curved/compound paths.

## Constraints
- Official vertices/codes/colors/layout/return objects authoritative; no Python user-point loop, synthetic public Artists, Agg fallback, implicit readback/wait.
- Original arrays copied into Rust only on official Path replacement; style and view changes reuse source. Increased physical scale may rebuild flattened geometry from retained Rust source, without reaccepting Python coordinates.
- Preserve old FillSession ndarray methods/simple polygon rejection contract. New native coded-path methods opt in explicitly. Nonfinite real controls, malformed codes, self-cross/touch and crossing rings reject before publishing replacement geometry.
- Fallible reservations, checked indices and actual device limits; no arbitrary point/depth count cap. Curve subdivision stops with a typed precision error if f64 midpoint subdivision cannot progress.
- Offline/locked/CARGO_INCREMENTAL=0, existing build venv, fresh extracted wheel and process PYTHONPATH. Preserve unrelated experiment and baseline inventory.

## Review focus
- CLOSEPOLY dummy coordinates are ignored; STOP terminates; malformed quadratic/cubic groups reject (Task1).
- Cubic with coincident endpoints or collinear overshoot still subdivides correctly (Task1).
- Opposite winding holes, same-winding nested fill, multiple islands, nested islands and ring order permutations obey nonzero winding; touching/crossing reject (Task1).
- Pan/reverse/style do not reaccept source; zoom-in/DPI increases respect the error budget (Task2).
- Native owner/revision failures and failed replacement preserve old submitted pixels; remove/clear/close release native outline and fill handles (Task2/3).

### Task1: Owned coded path and compound triangulation
**Files:** create core render/primitives/fill/path.rs and path_tests.rs; modify fill/{mod,mesh}.rs.
**Interfaces:** OwnedPath::new(vertices,codes), flatten(scale,error_px)->FlattenedPath; FlattenedPath::fill_mesh and outline_points. FillMesh::compound groups all simple noncrossing rings by nonzero winding; existing polygon/band unchanged.
- [ ] Add failing core tests for quadratic/cubic codes, dummy/STOP, degenerate/no-progress, signed scale, winding holes/islands and invalid intersections.
- [ ] Run tests to record missing interfaces red.
- [ ] Implement safe retained parser/subdivision and earcut hole indexing, checked output offsets and explicit geometry failures.
- [ ] Run CPU tests plus existing fill contracts.

### Task2: Native retained path binding
**Files:** new gx-python/src/render_paths.rs; modify fills.rs/lib.rs and _native.pyi.
**Interfaces:** FillSession coded-path create/sync/remove methods consume LineSession authority, native f64(N,2)/u8(N) and small style/scale; result exposes existing fill ID and optional line ID. Original source ownership, revision, scale envelope and rebuild counters retained in Rust.
- [ ] Add real-wheel malformed codes/strides/revision/foreign owner/stable/source reuse/failed-replacement tests.
- [ ] Implement prepare-before-mutation with existing FillScene/LineStore and idempotent teardown; never return vertex arrays to Python to reupload outlines.
- [ ] Run owned-boundary tests and strict scoped bridge lint.

### Task3: Official curved patches and contours
**Files:** frontend/artists/paths.py; frontend/semantics.py; tests/python/test_curves_c07_product.py; drawing checker catalog; examples/c07_curves.py.
**Interfaces:** supported exact Wedge/Ellipse/Circle/PathPatch and QuadContourSet feed official get_paths and update_scalarmappable; descriptors remain fill/line IDs and affine ranges.
- [ ] Add real-wheel pie/Wedge donut/Ellipse, curve boundary, compound holes, contour/f, cmap updates/clip/reverse/DPI/lifecycle/rollback tests; run previous delivery wheel for red.
- [ ] Route coded geometry through native methods, preserving simple-path existing APIs and class/appearance validation. Contour default filled AA flag does not imply missing fill coverage; document actual MSAA behavior.
- [ ] Run fresh scatter/render wheel new mandatory catalog and all previous 2D catalogs; native mixed Figure regression; all-features and scoped lint; separate inherited core lint.
- [ ] Generate real gallery/explicit RGBA evidence and open Edge, disclose model image-rendering limitation. Archive source/artifact/inventory/raw evidence and selective commit. Continue remaining grid images under a separate implementation plan without asking for repeat permission.
