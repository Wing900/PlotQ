# Camera solving from Figure input snapshots

The native view declaration now owns camera intent and the exact stored box
aspect needed by the standard view-basis query. `update_cameras` validates an
entire identity batch before publication, changes only Camera domain stamps,
and leaves identical declaration bits at their existing revision. Other input
summaries are retained. Numerical validity is checked when the solver runs;
failed solving retains the invalid input as pending and preserves acceptance.

The composition bridge receives camera declarations before freezing the solve
snapshot. Reentrant input mutations during this reception invalidate its
expected revision. Later Python conversion callbacks can publish newer inputs;
the frame still solves from its immutable snapshot, and acknowledgement leaves
newer Camera stamps pending. Scene geometry and decoration solving both receive
the snapshot's camera. Neither reparses the mutable Python camera dictionary.

Visible, nonempty, on-target 3D views acknowledge Camera with Structure after
successful submission. Hidden/off-target input remains pending. The explicit
CPU `NativeFigureSession.update_camera_inputs` boundary also accepts updates
without requiring a renderer or submitting a frame.

This is the render-camera input integration. Standard pre-draw camera queries
still accept direct declarations; arbitrary-scale/vertical-axis query ownership,
native range/tick/layout dependency dispatch, whole-frame input reception,
solver-result cache integration and performance acceptance remain open. Existing
native camera and scene caches remain in place; no second result cache is added.

Regression entrypoint: `tests/python/native_camera_inputs.py`, covering unchanged
and independent views, mutation of Python declarations after capture, newer
native camera inputs during decode, hidden updates, failure/recovery, and atomic
identity rejection. Artifact-specific GPU comparisons are recorded separately.
