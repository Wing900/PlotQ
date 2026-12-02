# Native 3D camera and decoration cutover

The standard GX 3D draw path now sends raw camera, Axes bbox, projected view-limit
and axis-label declarations to Rust. Python `scene3d/scene.py` no longer calls
`get_proj`, `proj_transform`, `np.linalg.inv`, `np.linalg.norm`, inverse transforms,
label text measurement, label pixel clamping or triad geometry construction.

`solve/camera3d/viewport.rs` derives zoom from the standard normalized box aspect,
maps the unclipped Axes/projected limits to full-target bounds and computes the
independent target-clipped scissor. `scene3d_decorations.rs` uses the existing
camera solver, inverse query, `TextService` and `solve_axis_decorations3d`. It
constructs native triad changes and resident labels in Figure painter order.
The existing backend camera stamp still owns GPU projection/upload invalidation;
no second cache was introduced.

The bridge returns the native absolute projection matrix, inverse and view basis
alongside each accepted scene receipt. `Composition.commit` installs these into
`ax.M`, `ax.invM` and `_view_u/_view_v/_view_w` only after successful submission.
Python performs only ndarray boundary conversion. An invalid final camera leaves
all earlier views' query state and the prior framebuffer unchanged. The old native
single-scene ABI continues forwarding its already-declared bounds/clip through the
same native camera and composition transaction.

## Verification

- `cargo test --locked -p matplotlib-gx-core --lib solve::camera3d`: 5 passed,
  including the existing 24-case fixed Matplotlib matrix/label oracle and new
  viewport/clip/zoom contracts.
- `cargo check --locked -p matplotlib-gx-python --features window`: passed.
- `tests/python/native_scene3d.py output/c6-reference --guard`: 32 cases,
  12,724,704 pixels exactly equal to the pre-cutover C2 debug wheel. Tests cover
  perspective/orthographic cameras, 100/144 DPI, partial Axes clipping, reversed
  ranges, camera/data/text updates, hidden labels, resize and axis-off changes.
  Old `Axes3D.get_proj`, `proj3d.proj_transform` and `np.linalg.inv` throw inside
  every tested draw, including each first draw. Native matrices, inverses and
  bases match independent fixed-version Matplotlib queries at rtol/atol 2e-13.
  A final invalid camera also verifies transactional query/framebuffer recovery.
- `experiments/mixed-axes-gpu/python_profile.py --lifecycle-only`: passed, including
  legacy scissor behavior, mixed views, hidden updates, replacement, shared axes,
  DPI changes, failed-frame recovery and empty Figure.

The pixel baseline was captured with the installed C2 wheel identified in
`native-input-validation.json`. The C6 wheel's source manifest was identical
before and after construction; its SHA-256 and runtime identity are recorded in
`native-scene3d-validation.json`. These are component correctness checks using a
debug wheel. They do not establish the full C6/C7/C8 acceptance or performance gate.

To reproduce the pixel comparison, build/install the pre-cutover source in a
separate environment and run the current test script with `--capture`; then build
the candidate source and run the same script against those files with `--guard`.
Keep both renderer configurations, fonts, device and Matplotlib version fixed.

## Remaining integration

Figure layout/aspect and range synchronization still use the pre-C7 frontend
route. Standard external `ax.get_proj()` and navigation are not redirected by
this change; the accepted native matrix is published through the scene receipt.
The bridge currently invokes the camera solver for query/decorations and the
backend invokes that same solver for GPU preparation. Sharing a pre-solved camera
through the backend frame request can eliminate this duplicate native work.
General native event navigation and all non-3D frontend computation remain in
the migration plan. No legacy Python computation fallback was added.

### Off-target label follow-up

The previous profile validated plain-text/font capability only for labels whose
Axes overlaps the target. This timing is preserved using comparisons of the four
existing bbox endpoints; Python computes no label position or clip. The native
viewport/scissor/decoration solve remains authoritative.

The follow-up regression places unsupported MathText and DejaVu Serif labels
fully outside the target and draws successfully. Moving the Axes into view
refuses each unsupported label independently while preserving accepted matrices
and pixels; correcting the labels recovers. The full 32-case pixel/legacy-call
guard suite also passed. This follow-up used the same verified native binary with
only the recorded Python scene source replaced in the isolated environment; the
manifest identifies this overlay separately from the original wheel. Core
`cargo clippy --locked -p matplotlib-gx-core --lib -- -D warnings` passed after
the coordinated lock-file update.
