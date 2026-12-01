# C07 Standard fill_between / fill_betweenx

**Status: STANDARD_FILL_BETWEEN_FIRST_PROFILE_PASS. C07 remains OPEN.**

## Standard entry and supported domain

```python
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend')
from matplotlib import pyplot as plt
fig, ax = plt.subplots()
band = ax.fill_between([0, 1, 2], [.2, .5, .2], [1., 1.3, 1.],
                       color='steelblue', edgecolor='none')
fig.canvas.draw()
rgba = fig.canvas.buffer_rgba()  # explicit readback, independent array
band.set_data([0, 1, 2], [.1, .3, .1], [.8, 1., .8])
band.set_facecolor('purple')
fig.canvas.draw()
plt.close(fig)
```

Both `render` and `scatter` wheels now include core/gpu-fill. Exact official FillBetweenPolyCollection objects and their Paths remain authoritative: Axes handles broadcasting/unit processing/where/step/interpolate, official set_data creates replacement Paths, and official Axes transforms/aspect/autoscale determine placement. Python supplies one ndarray descriptor per Path; Rust owns logical f64 vertices, validates simple rings and triangulates with existing earcut. No Python user-vertex loop, user curve reconstruction, per-pixel Rect substitution, Agg fallback or public sync/commit API.

Bounded first profile: finite **simple, nondegenerate linear closed polygons**, multiple regions in official path order, one uniform authored sRGB8 facecolor, scalar alpha, no visible edges, identity offsets/no per-path transforms, AA enabled, finite independent affine scales and rectangular clip. Supports fill_between and fill_betweenx, where-separated regions, step='post' and an interpolate=True crossing fixture whose official output is simple. Other step variants/where data are accepted only when resulting paths meet the same native simple-ring contract; no exhaustive step/interpolation/mask matrix acceptance is claimed. Official preprocessing may split masked data into finite regions; support is decided by final Paths, not a new raw-data mask algorithm.

Self-intersection/self-touch/compound paths/holes, nonfinite coordinates, fewer than3 distinct points and zero area explicitly reject. Empty collection (e.g. all-false where) is legal and has zero mesh handles; a **degenerate path** is different and rejects. Overlapping regions within one collection draw in official path order; no artificial union. Visible edges, hatches/effects/filter/rasterization/sketch, scalar-mapped/per-path face colors, alpha arrays, forced snap=True, offset/per-path transforms, rotation/shear/nonaffine and other PolyCollection/Patch kinds are unsupported. Native geometric rejection surfaces ValueError; profile rejection uses Figure/GX UnsupportedProfileError. No general Axes.fill/Polygon/contour support is granted.

Getter-array in-place mutation without standard setters is outside the retained identity contract. Adapter strong-holds official Path objects; stable/style/view-only sync never reaccepts vertices or retessellates. Vectorized code validation scans Path.codes and small appearance descriptors; no O(1) CPU or zero-allocation claim. Hidden objects skip profile/sync and retain identity. Removed/cleared collections release native handles on the next successful description; canvas.close finally releases all session ownership.

## Native mixed Figure implementation

`FigureFill {handle,transform}`, `FigureFills {scene,requests}`, FigureResources.fills and FigurePrimitive::Fill(u32) are additive. Existing frame literals and draw entrypoints retain their signatures. Authority preflight checks exact owner/slot/generation, request/index coverage, duplicates and full reference validity before any frame preparation. Missing/foreign/stale/duplicate/unreferenced authority refuses without submitting. Style clip and Figure item clip resolve through the same clip machinery and intersect as target scissors.

Existing FillRenderer remains the single shared geometry/index/table resource owner. Add explicit-target constructor using the already verified depthless/sRGB sample1/4 pipeline. Shared prepare_inner accepts optional independent view slice: legacy prepare retains global transform, old rank/depth encoding and batching; depthless Figure prepare maps each mesh independently, writes depth0 and forces one range per mesh so a Fill cannot merge across interleaved Rect/Stroke/Text/Image/Marker items. Geometry packing/storage diff uploads remain reused.

Prepare writes into the **same stroke-plan FrameUploads before compute/upload flush**, then every item encodes in one Figure color pass/clear, sample4 resolves once, one Queue::submit. Receipt.fills reports geometry_bytes/parameter_bytes/draws. On error line/Fill/Image/Marker/Text owners abort; after successful submit their native states commit. Commit means queued publication, not GPU completion/readback/scanout. Ordinary draw adds no wait or readback. A recovery prefix may add a command buffer in the existing single submit; the new normal fixtures assert1buffer, not recovery saturation coverage.

## Owned CPU boundary and limits

Private FillSession owns FillScene, monotonic session-local IDs and expected aggregate revisions. A collection owns zero or multiple full handles. create_collection/set_paths first copy and triangulate **all** paths; provisional native inserts are rolled back on reported insert failure; old entry remains until replacement handles exist. set_color checks handles before mutating styles. Successful setters cache immediately for retry; successive CPU setters are not falsely described as one atomic transaction. Invalid dtype/shape/mesh/revision does not advance accepted_data_bytes or collection revision. Foreign/unbound/closed authority and duplicate collection descriptors reject, including duplicate descriptors of an empty collection.

Private ABI: native-endian float64(N,2) ndarray list, logical stride order copied in Rust; negative/Fortran/read-only data exercised. Snapshot API was not invented. accepted_data_bytes is cumulative successful **source Path payload16N**, including official closing duplicates; not GPU geometry bytes, tessellation work, current memory or total copying. Style no-op preserves revision; removal/close does not decrease cumulative bytes. No GPU initializes at session construction/import.

Inherited arbitrary FillScene65536-slot and simple-ring16384-point caps removed in favor of checked u32 index limits and fallible slot reserve. Depthless Figure geometry uses device.max_buffer_size instead of old128MiB ceiling, and no65536 depth-rank gate. Parameter byte size checked before allocation against actual max_storage_buffer_binding_size; reserve is fallible. Legacy depth route retains its rank/128MiB domain. Residency is collection-wide, so changing one mesh can rebuild/reupload shared geometry; no per-fill fine-grained upload performance claim. Simple-ring intersection validation remains **O(N²)**; removing a point cap does not certify large-polygon speed. Large-count/OOM stress and all fallible allocation paths are not exhaustively tested.

## Tests and artifacts

GPU Intel Iris Xe / DX12 driver31.0.101.4502, baseline CPython3.12 / Matplotlib3.11.2. Existing build environment, locked/offline, fresh extracted artifact and process-only PYTHONPATH; no pip/install/download/system/baseline change. Precommit HEAD173cb30 plus dirty source; hashes recorded without clean-source claim. No independent reviewer interface; native execution/self-review only.

Final scatter wheel `output/c07-standard-fill-between/wheels-final/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl`:
- wheel SHA256 `d9310dbf7ee3404ec300a3a57fc3fadc153352346138c4268a2432527f196632`
- native SHA256 `388f31614d237621c9aa8e24c1c93fc3b598a5f4842e2c881da9308ce797a40c`

**8 required real-wheel GPU product methods PASS** under --fills, exact method identities, zero skips. Methods cover official return+pixels, stable0 upload, set_data/facecolor no geometry on style-only, two where regions/step/fill_betweenx, linear-light half-alpha+line order/shared reversed axes/DPI resize, hidden invalid hatch/remove/empty/clear/close, unsupported edges+self-crossing geometry preserves full old pixels and correction identical, owned ABI negative stride/conflict/bad paths/monotonicID/closed/missing-foreign-duplicate authority, image/scatter/text+Fill order/rectangular clip, interpolate intersection+shape/dtype/nonfinite/degenerate/read-onlyFortran boundaries. Boundary assertions are subcases within8 hardware product methods, not a separate8 ABI catalog.

Same final wheel: **12 imshow+7 owned image ABI /9scatter /9bar /36 original drawing /15collection ABI /36binding PASS**. Product checker inventories unchanged, final sequence inventory compared to initial. Separate render-only wheel also runs **8 fill product methods PASS**; optional scatter subcase absent by feature detection (no skipped method), Image/Text/Fill still exercised. That artifact does not receive all other catalogs by transfer. Original six-method old imshow artifact run failed6 expected errors; first new six-method artifact passed6; expanded final catalog8 passed. One compile iteration caught a Rust field-borrow error in set_color, corrected by disjoint field borrows; no runtime regression count invented.

Native **4 required mixed Fill GPU methods PASS** with combined features: sample1/4 independent/reversed views, Rect interleave, stable/style/view geometry0, mesh updates; missing/foreign/stale/duplicate/unreferenced authority/empty/recycledslot/resize; precision failure before staging retains pixels/cold retry; an additional case **stages changed Fill geometry/style then later Image NaN alpha refuses**, validating shared collector abort/retry=cold at samples1/4. Other primitive combinations are covered by actual Python mixed tests, not an exhaustive native failure cross-product.

Existing Figure12 /Image7 /Marker5 PASS. Legacy Fill3CPU PASS; gpu-fill-only4 explicit GPU PASS; combined gpu-fill,image,marker,text5 explicit GPU PASS, including image-specific batching case compiled only with image feature. Four vs five denotes feature catalog difference. All-features and gpu-only checks PASS. Scoped Python bridge scatter/render strict all-target/no-deps lint PASS. Full-core combined-feature strict library lint **FAIL34** diagnostics all outside current changed production files; no same-feature HEAD control or full-library green claim. Existing unused scene token/pattern and latin_only fixture warning retained; production adds no lint exemption.

## Demonstration and disk usage

`examples/c07_fill_between.py`, output `output/c07-standard-fill-between/example/`,1080x480. Standard APIs create left fill_between with line and right translucent fill_betweenx with reversedY. Standard set_data/facecolors update both. Stable geometry/params bytes0; update accepts3888 source bytes, shared GPU geometry13388/params144,2 Fill draws,1 submit/1buffer;323664 changed channel bytes, closed=True. These counters are one scenario, no performance benchmark.

PNG generated and sent to image read tool; tool returned an image attachment but this session's model reports image rendering unavailable, so human visual inspection is not claimed. Pixel/color/clip tests above are actual readback assertions. Edge explicitly opened index.html showing first/updated frames for human inspection. PNG/browser demo is explicit RGBA readback, not savefig/window backend support.

All cargo commands in this round use CARGO_INCREMENTAL=0; build directory~3.5GiB and D available~26GiB, far below deleted22GiB previous cache. No disk policy changed and no old raw/artifact evidence deleted.

Raw logs `output/c07-mixed-fill/` and `output/c07-standard-fill-between/` retained. Archived reports/c07-data/mixed-fill-* and fill-between-* normalize trailing whitespace/final blank lines only, plus source/wheel/native/inventory hashes. Full C07, full Matplotlib parity, performance, broad geometry/OOM/device loss/saturation, required3D and export/window/interaction remain open. C09/C10 unchanged.

## Next

The third part now includes bounded line/scatter/bar/barh/imshow/fill_between profiles. Next2D expansion requires explicit general Patch/Polygon or richer scatter domains, while required3D remains a separate major part; no bottom-up primitive milestone is reported as an extra top-level phase.
