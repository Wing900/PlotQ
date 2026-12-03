# Native 3D axes dependency and residency

The scene adapter declares whether axes and labels are requested. It no longer
stores `axes_key`, compares range/DPI/visibility tuples or emits a `dirty` hint.
Decoration solving emits typed `Axes3dInput` segments and physical width. The
existing scene line object retains that exact-bit key alongside its GPU source
and draw adapter. Unchanged keys skip geometry allocation/upload; camera and
label-only changes retain the line. Resize replaces only its draw adapter and
preserves both the source and axes key. Disable removes the object through the
existing active set; re-enable creates it without a host-side dirty instruction.

The key shares the object's existing transaction and lifetime. Failed staging
of a later scene rolls back both geometry and key through `SceneDelta`; no
second cache or separate post-submit allocation is introduced. The shared line
constructor handles both Artist lines and native axes. Duplicate change IDs
are checked even when an unchanged axes declaration skips replacement.

`native_scene_axes_residency.py` exercises real GPU receipts and pixels for
stable frames, camera/color/range changes, disable/re-enable, DPI/resize and a
late-scene precision failure followed by retry. Existing product/pixel guards
cover projection and frontend integration. This closes native triad update
ownership. Scene Artist data receipt now uses persistent Figure input snapshots;
standard Artist source bookkeeping, complete native Figure scheduling and
whole-frame performance remain open.
