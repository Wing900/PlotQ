# Figure input acknowledgement and render submission

The render bridge initially captures the native Figure registry before converting
Python composition declarations. Camera intake may publish an atomic input batch
at that expected revision and freeze the resulting snapshot. Subsequent scene
solving and acceptance use this snapshot; it does not yet replace Python layout
or artist preparation.

Before GPU preparation, the bridge validates every live view identity against
the current registry and prepares the existing FigureInputs acceptance guard.
The guard remains held through native submission. Failure or deferral drops it
without consuming input domains. Successful submission commits the guard and
the already allocated composition registry.

Structure is consumed for planned views with a nonempty target scissor. Their
3D camera solver also consumes Camera from the same native snapshot; 2D views
do not consume Camera. Hidden, empty and off-target views retain pending work.
Data, range, layout, style, font and target remain pending until their own solvers
consume declarations. A callback after camera intake may publish a newer input
revision; acceptance acknowledges the captured version and preserves newer
pending stamps. Retired/reused identities, including hidden live entries,
invalidate the frame before submission.

`accepted_revision` is the renderer's composition sequence. The separate
`accepted_input_revision` identifies the native input snapshot used by a
successful frame. It does not mean every domain in that snapshot was consumed.
`NativeFigureSession.input_status(id)` reports domain stamps and pending domains
without capturing another snapshot. These diagnostics do not mutate inputs.

The regression entrypoint is `tests/python/native_frame_input_acceptance.py`.
It covers visibility/empty-view recovery, a newer input published by a decode
callback, visible and hidden generation replacement, failed-frame retention and
successful recovery with real GPU readback. Artifact-specific verification is
recorded separately after the clean-checkout build. Surface deferral, the full
native dependency scheduler, and whole-frame performance remain open gates.

The initial `99a75b3` artifact consumed only Structure. Camera ownership and its
additional boundary checks are described in `native-camera-input-ownership.md`.
