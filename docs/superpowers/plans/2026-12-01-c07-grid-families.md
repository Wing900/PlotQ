# Standard Grid Families Implementation Plan

> Native execution/self-review; no independent reviewer interface. Continue under existing user authorization.

**Goal:** Standard pcolormesh/QuadMesh and pcolor/PolyQuadMesh: flat/nearest/auto, official scalar/RGB(A) mapping, masks, updates, clip/order/reverse/lifecycle; extend existing Figure transaction without a renderer fork.
**Architecture:** Private Rust RenderGrid owns the official coordinate snapshot and per-cell colors. One FillSession collection holds native per-cell FillMesh handles, preserving official cell order; no Python cell/vertex loop. Existing fill renderer encodes them in the unified Figure transaction. PolyQuadMesh uses its official filtered Paths and facecolors via the existing path adapter. No public plotting API, Agg product fallback, install, or download.
**Tech:** Matplotlib3.11.2, NumPy, existing PyO3/core FillMesh/FillScene, locked/offline cargo/maturin, CARGO_INCREMENTAL=0.
**Spec:** reports/c07-python-drawing-design.md; reports/c07-2d-capability-map.md remaining grid families. Official source: matplotlib collections.py _MeshData/QuadMesh/PolyQuadMesh, axes/_axes.py pcolor/pcolormesh.

## Constraints and explicit domain
- Flat geometry is authoritative; nearest/auto use official resolved coordinates. Gouraud remains explicit rejection pending vertex-color interpolation.
- Default pcolormesh snap=True: Rust rounds transformed coordinates to physical pixel boundaries then inverts the affine; retain original coordinates, rebuild from Rust source when snap transform changes. No source re-admission on view/DPI. Snap=False keeps existing primitive view-only updates.
- Fill faces support alpha and official scalar/RGB(A)/masked colors. QuadMesh visible edge strokes initially reject; PolyQuadMesh edges reuse existing opaque solid paths. Fixed target MSAA still applies; exact per-Artist AA switch remains open, disclosed alongside contour.
- Rust loops over cells; no arbitrary cell/point cap. Per-cell handles/draws are an explicit performance limitation, no one-draw or throughput claim. Device/integer/resource limits remain authoritative.
- Validate all source/style/snap geometry and revisions before replacing live entries; failed draw retains previous submitted pixels. No implicit readback/wait.

### Task1: Real-wheel standard API red
**Files:** tests/python/test_grid_c07_product.py; tests/python/test_grid_c07_boundary.py; tools/c07_grid_check.py.
- [x] Add exact acceptance for flat/nearest/auto, official return classes/cmap/clim/set_array/RGBA/alpha/masks, pcolor mask updates/edges, snap/view/source reuse, clip/order/reverse/DPI/remove/clear/close, invalid replacement rollback.
- [x] Run current curve delivery wheel for actual missing-family red.

### Task2: Native retained grid
**Files:** new gx-python/src/fills/render_grid.rs; fills.rs/lib.rs; existing render_paths.rs owned-fill helpers; _native.pyi.
**Interface:** RenderGrid(fills,coordinates,facecolors,snap_transform=None), sync(fills,coordinates=None,facecolors=None,snap_transform=None), info/close. f64 native-endian (H,W,2) and (0/1/cells,4), strided/read-only allowed; RGBA validated/quantized in Rust. FillSession admission counts source 16HW only, style excluded.
- [x] Native typed shape/dtype/mask/strides/color length/finite/revision/foreign-owner/close tests; coordinate edits require explicit replacement identity.
- [x] Implement checked counts, retained source, optional snapping, per-cell simple/concave triangulation, legitimate collapsed cells as empty geometry, and atomic prepared replacement via FillScene.
- [x] Scoped strict bridge lint and boundary tests.

### Task3: Official adapters and same-artifact delivery
**Files:** new frontend/artists/quadmesh.py; frontend/artists/paths.py and semantics.py/backend lifecycle map; examples/c07_grids.py; capability map/report.
- [x] Preflight default exact classes, appearance, affine/offsets and Gouraud/edge rejection. ScalarMappable remains official. Python only sends bulk changed coordinates/colors and small snap transform.
- [x] PolyQuadMesh exact class uses official filtered Paths/get_facecolors; accept its default filled AA flag with disclosed target MSAA.
- [x] Same fresh scatter wheel: new grid + curved9 + old2D16/drawing36/scatter9/bar9/imshow12+ABI7/fill8/collections15/binding36. Independent render wheel new grid and old2D mandatory. Native29GPU, CPU10 path, all-features and bridge strict lint; inherited core lint separate.
- [x] Source/wheel/native/inventory evidence; explicit RGBA gallery, real Edge open (no model visual-inspection claim), raw logs preserved; selective commit, preserve unrelated experiment.

## Execution record

- Product RED: six real unsupported-family errors on the prior curve wheel; product GREEN: mandatory exact nine methods on both sealed scatter/render wheels. Native boundary tests were added alongside native implementation; no strict per-interface RED claim.
- Added verified official set_array identity invalidation and top-left snap half-tie assertions.
- Self-review authority RED reproduced legacy setter mutation of a bulk ID; registry guard GREEN includes white no-op and zero side effects.
- All prior same-wheel catalogs, GPU29/CPU10, all-features and scoped bridge lint passed. Inherited core strict lint remains34 failures.
- Artifact/source/inventory proof and gallery: reports/c07-grid-families.md; Edge opened, model visual inspection not claimed.
