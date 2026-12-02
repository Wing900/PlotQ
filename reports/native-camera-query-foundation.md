# Native camera query and decoration foundation

The existing f64 `Camera3d` now exposes inverse-matrix and unprojection queries.
Unprojection inverts the origin-relative matrix before restoring the data
origin, preserving precision for large offsets. Scaled partial pivoting avoids
a fixed absolute singularity threshold. Nonfinite inputs/results and singular
matrices return the existing typed camera error.

`solve_axis_decorations3d` consumes the native camera, directed limits, projected
target bounds and native text metrics. It returns the existing fixed-corner
triad and endpoint label baselines, including the current six-pixel displacement
and target-edge constraints. Missing labels remain absent. The solver owns no
cache, Python objects or GPU resources; view clipping does not alter projection.

Verification on 2026-12-02:

- Independent oracle: `../matplotlib-GX/.venv-baseline/Scripts/python.exe tools/native_camera_query_reference.py`.
  Matplotlib 3.11.2 and NumPy 2.5.4; 24 cases covering perspective/orthographic,
  reversed limits, elevations on both sides of the vertical, multiple azimuths,
  and labels larger than the target. Source and fixture hashes are recorded in
  `native-camera-query-reference.json`. The generator never imports GX.
- `cargo test --locked -p matplotlib-gx-core --lib solve::camera3d::query`:
  3 tests passed, including all 24 matrix/label references, local inverse at a
  1e14 data offset, hidden labels and invalid input refusal. Reference tolerance
  is fixed at `5e-12 * max(abs(expected), 1)`.

This is C6 component evidence. Frontend `get_proj`, NumPy inverse, label
projection and navigation still require C6/C7 integration. It does not establish
query callback parity, window navigation or complete performance acceptance.
