# C07 Owned Collection NumPy Boundary

**Historical ABI checkpoint: OWNED_COLLECTION_NUMPY_ABI_PASS.** At that artifact, standard Python scatter was NOT_IMPLEMENTED. Later integrated scatter acceptance is documented in `c07-standard-scatter.md`.

## Delivered

Optional bridge feature `scatter = [render, core/gpu-marker]` exports private `_native.CollectionSession`. Default CPU-only and existing `render` feature retain their previous exports; neither enables this new ABI. No dependency additions or baseline installation. Construction/import and the new catalog are CPU-only; they do not create a GPU.

`CollectionSession` owns one native MarkerScene as the sole retained coordinate store. Session-local monotonic u64 IDs map to full owner/slot/generation MarkerHandle values; IDs never reuse native recycled slots. Each entry has a local optimistic commit revision, while data/style/shape revisions come from MarkerScene. There is no second retained coordinate vector or user-point Python loop.

ABI:

- `CollectionSession(max_collections=None,max_points=None)` — no default arbitrary caps.
- `create_collection(xy,geometry=('o',36.,72.),face=(0,0,0,255),edge=None,linewidth=0.) -> int`.
- `set_offsets(id,expected_revision,xy)`, `set_style(id,expected_revision,face,edge=None,linewidth=0.)`, `set_geometry(id,expected_revision,shape,size,dpi)` return typed info dicts.
- `info(id)`, independent-copy `snapshot(id)`, `remove_collection(id)->bool`, permanent idempotent `close()`, `stats()`.

Geometry tuple is `(shape, area_points_squared, dpi)`. Only circle `o` and square `s`, scalar finite nonnegative size and finite positive DPI. Colors are the existing primitive's **u8 straight sRGB/alpha channels**, not a new float-color approximation. Collection alpha stays1; authored per-color alpha is retained. Optional uniform edge and finite nonnegative point width reuse native validation. This is a private transport ABI, not a new public drawing API. Triangle/per-point/cmap semantics are not granted by its presence.

NumPy input is native-endian float64(N,2), copied in logical row order holding the GIL into Rust-owned storage. Negative/non-contiguous/Fortran/zero strides and read-only inputs are accepted. Masked arrays (including all-false masks) are explicitly refused to prevent silently dropping the mask; conservative rejection uses a `mask` attribute check. Nonfinite coordinates are refused by MarkerScene before mutation. Caller must not mutate the input concurrently from external native threads. Empty arrays and zero size are legal. Snapshot is a new owning NumPy array, never a view into native state.

Before payload copy the session checks open state, ID, expected revision, explicit live-point/collection budgets and checked16N cumulative accounting. Each separate setter commits independently, with validation failures preserving previous data/revisions/counters; style/geometry no-ops keep local and native revisions unchanged. There is no claim of one transaction covering several separate Python setter calls. Successful offset replacement increments its revision even for equal data, matching the native data-setter contract. Missing IDs raise KeyError; stale expected revision/budget/profile/nonfinite values raise ValueError; closed state raises RuntimeError. Typed extraction rejects incompatible dtype/rank/endian; out-of-range u8 integers raise OverflowError. No comprehensive device/allocator-OOM recovery guarantee is added.

`accepted_data_bytes=16N` per successful create/offset payload. This is cumulative accepted CPU payload, **not** measured physical copying or GPU traffic. Styles/geometry and snapshots do not add accepted bytes. Removal/close reduce live totals but retain cumulative accepted bytes.

## Native geometry copy audit

Existing MarkerScene::set_geometry cloned every existing point and revalidated it on each size/shape/DPI change. Points are already finite-validated on insert/set_positions and never exposed mutably. Changed set_geometry to validate unchanged style and new geometry with an empty point slice before mutating. This eliminates both coordinate cloning and coordinate traversal for geometry updates while retaining validation/revision rules. This O(1)-in-point-count observation is from the source path; no allocator instrumentation or performance benchmark was run. Runtime tests assert geometry/data revision independence and actual native rendering still passes.

## TDD / artifact acceptance

Raw logs: `output/c07-owned-collections/`; archived selected logs/evidence: `reports/c07-data/owned-collection-*`. Raw logs remain untouched, archived text only strips trailing whitespace and normalizes final newline.

1. Initial10 new methods against previous mixed-marker render wheel:10 errors, each missing CollectionSession,0 skip. Original file name in red transcript is test_binding_c07_collections; renamed to test_collection_c07_boundary so optional-feature tests cannot break the default/render binding catalog.
2. First strict bridge lint rejected8-argument create method. Bundled geometry into one typed tuple, retaining all three values without adding a lint allowance. Initial and final lint logs retained.
3. First new wheel10 PASS; extended14 PASS; final required-artifact collection catalog **15 PASS/0 skip**, with actual `.pyd` under extracted artifact pinned.
4. Extended existing artifact checker with opt-in `--collections`: validates same archive safety/tag/hash/fresh-output rules, discovers separate catalog and requires all15 exact test identities. A new mock gate test proves a fake successful15-count transcript containing only one required method is refused. Mocks are checker validation evidence, not native execution evidence.
5. Same final scatter-feature wheel: **36 existing binding PASS**, including new checker test; **36 existing line/multiAxes product PASS**,0 skips, baseline distribution inventory unchanged. This tests ABI/feature compatibility, not PathCollection rendering. Old35-binding gates retain their historical count.
6. Native changed-source regressions: mixed Figure5 mandatory hardware PASS; legacy Marker20 CPU PASS and10 explicit GPU PASS (default ignored device tests are not counted until explicitly executed).
7. Bridge default check, render strict all-targets no-deps lint, scatter strict all-targets no-deps lint and core all-features check PASS. No full-core strict-lint rerun/green claim; prior mixed-feature34 diagnostics remain independently tracked.

Final wheel `output/c07-owned-collections/final-wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl` SHA256 `c5cb9faad035a5e5ebb310941ff9373682710138c3798456f1201818da97cc78`; native SHA256 `800ef65179e85438416405e4b4dc016d5feaa53895c9acb6604234cc653428ab`.

Artifact evidence records precommit HEAD `fb4dc10638c580ccee1c88f08447807ae2fd621a` plus dirty source. Raw-log hashes and recorded artifact status are archived. An exact intermediate source-hash snapshot was not captured before the later integration edits; current integrated source hashes cannot reconstruct this earlier wheel. No clean-source build claim. Baseline CPython3.12.1/Matplotlib3.11.2/NumPy2.5.4 unchanged. All builds locked/offline using existing maturin environment, wheel extracted per-process without pip install. Intel Iris Xe/DX12 hardware gates use existing native setup.

## Remaining boundary

**FigureRenderer does not yet accept CollectionSession or collection descriptors.** New scene ownership is intentionally private until renderer session-owner binding, typed independent per-Axes transforms/clips, shared native Figure marker transaction and failure rollback are connected. No official PathCollection adapter exists yet, and standard Axes.scatter remains explicitly refused by the frontend even with this wheel. No scatter image/demo was generated this round, so native ABI acceptance cannot be reported as visual Python scatter acceptance.

Next bounded task: extend FigureRenderer ownership/schema to accept collections, then official PathCollection synchronization using NumPy bulk offsets and revisions; real wheel checks for draw/update/limits/reversed/multiAxes/remove/clear/close/unsupported inputs and a visible example. Keep scalar circle/square scope and reject per-point sizes/colors, masks, cmap and arbitrary paths until each contract is implemented.

C07 overall open; C09/C10 declarations unchanged. Existing device loss/OOM/backpressure/post-submit-publication risks remain open. Native execution and self-review only, no independent reviewer interface available.

## Reproduce

```bash
CARGO_NET_OFFLINE=true .venv-gx-build/Scripts/maturin.exe build --release --locked --features scatter --interpreter .venv-baseline/Scripts/python.exe --out <fresh-wheel-dir>
PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe -m tools.c07_binding_check --collections --wheel <wheel> --output <fresh-check-dir>
PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe -m tools.c07_binding_check --wheel <wheel> --output <fresh-binding-dir>
PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe -m tools.c07_drawing_check --wheel <wheel> --output <fresh-drawing-dir>
```
