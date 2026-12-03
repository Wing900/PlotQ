# Scene layout solving from Figure snapshots

3D view declarations own viewport intent and demanded axis-label text, point
size and RGBA. The scene input receiver publishes camera and layout changes in
one atomic batch and freezes the resulting Figure snapshot. Stable inputs keep
their stamps. Color changes affect Style; text/viewport changes affect Layout;
size changes affect Font and Layout. Labels and their strings use owned Arc
storage, and camera-only updates retain those handles without copying strings.

The decoration solver receives typed layout and camera inputs from that snapshot.
It no longer reads a Python dictionary for viewport, labels, sizes or colors.
The compiler's scene scissor and the adapter's transient triad update command
are retained in typed frame metadata. Changing a dirty command does not change
input stamps, and the compiler no longer copies Python scene dictionaries to
round-trip its native scissor through Python.

Successful demanded scene solving acknowledges Layout alongside Camera and
Structure; enabled on-target labels also consume the owned Style/Font inputs.
Failure preserves accepted revisions and pixels. A parsing failure publishes no
partial scene-input batch; a numerical solve failure leaves received input
pending. Off-target/disabled labels are not parsed or validated prematurely.
Camera/layout acknowledgement also requires the solved scene viewport to have
nonzero extent. An on-target outer composition clip cannot consume off-target
scene inputs.

These domains describe captured 3D scene declarations. Figure-wide target/font
face state, 2D layout, range/tick dispatch, persistent scene-geometry input
ownership and native replacement of the adapter's triad dirty hint remain open.
The change does not add a second text cache or claim full scheduler acceptance.

`native_scene_layout_inputs.py` checks independent stamps, immutable current-frame
pixels under later Python mutation, atomic intake, solve failure/recovery and
off-target demand. Existing camera, lifecycle and pixel guards cover integration.
