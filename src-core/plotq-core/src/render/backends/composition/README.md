# Figure transaction ownership

The existing 2D Figure and managed single-3D APIs are compatibility wrappers.
They delegate to this coordinator, as do native heterogeneous frames. One
coordinator prepares global text and all native authorities, compiles ordinary
primitive chunks and scene epochs in painter order, submits once, then publishes
the staged resources. The surface entry acquires once and presents once.

| File | Responsibility and state owner |
| --- | --- |
| `backdrop.rs`, `backdrop.wgsl` | Retain one MSAA4 2D prefix and restore its samples before foreground draws. The scene publishes its reuse key only after a successful submission. |
| `retained.rs` | Track a stable opaque first stroke. Restore MSAA samples outside the active edit window and redraw seam neighbours. Explicit backdrop use takes priority. |
| `mod.rs` | Resource contract, offscreen/surface entries and opt-in refusal hooks |
| `transaction.rs` | Shared preflight, preparation, uploads, commit/abort and sole frame submit |
| `encode.rs` | Ordered render chunks, scene insertion points and final resolve; no submit |
| `../scene3d/transparency.rs` | Optional shared optical-depth target for translucent meshes. Each run resolves before foreground lines and markers. |
| `figure_alpha.rs` | Existing lazy per-stroke coverage resource, separate from scene depth |
| `figure_{fills,images,markers}.rs` | Existing typed authority preflight, moved without new algorithms |
| `diagnostics.rs` | Explicit stamped completion endpoint, isolated from normal draws |

`Scene3dBatch` in `backends/scene3d/participant.rs` retains all previous scene
objects/adapters until submission. Dropping it earlier restores replacements,
retirements and resized adapters. Camera stamps publish only after submission.
Each mutable retained scene owns its camera uniforms, projected outputs and sort
state. One Figure depth scratch is reused and cleared for each visible scene
epoch; color always Loads inside scene participants. Axes order remains linear.
The last ordinary chunk resolves MSAA when possible; a scene at the end uses an
empty final resolve pass. A first scene uses one initial Figure clear pass.

Camera and index data use the existing stroke-owned FrameUploads pool with the
same frame token. These frame-local spans must fit its explicit single-slot
budget and never issue an immediate queue write. Their cancellation disposition
discards them from resident recovery; existing source-geometry spans retain their
prior recovery behavior. A refused staging acquisition yields FrameBusy before
submit. Scatter cancellation invalidates its CPU index cache for the next attempt.
Normal frames contain no blocking wait, pixel readback or timestamp query.

Static scene frames scan active identities but reuse source geometry, camera
uniforms, projected line outputs and scatter order. Camera changes stage 80 bytes
per affected object and update scatter ordering only when its depth key changes.
Resize rebuilds screen-dependent line adapters and the Figure depth scratch;
source XYZ stays resident. Registry lifetime and source revisions belong to the
caller. Bounds still describe the full framebuffer, preserving unclipped camera
projection with per-view scissors.

The transaction file is about 540 physical lines: preflight, all participating
resource lifecycles and their shared commit/abort stay together. Graphics
encoding and native scene rollback have separate files and state owners.

The Rust scene submits window and offscreen frames through this transaction.
Full window acceptance, cross-device validation and full-product performance
acceptance remain pending.


The first stroke can reuse samples when all original nodes occupy one complete
run. Its cache key includes identity, view, style, appearance, point count and
background. Resize and line removal discard the entry. A patch requires the
previous submitted data revision. The candidate belongs to the frame until
submission. A failed frame can discard cached work without publishing it.
A build adds one clear and one graphics pass. Prepared stroke counts describe
the complete plan. Encoded stroke counts include the actual stable and active
line draws, excluding the full-screen sample restore.
