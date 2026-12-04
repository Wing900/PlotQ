# Figure composition protocol

`FigureComposition` borrows adapter payloads and the full live-view registry.
`compile` validates the complete snapshot and creates a read-only `FramePlan`.
No renderer, Python, GPU object, callback, upload, submit or publication belongs
to this module. Generic payload references preserve native adapter types without
copying geometry or introducing executable callbacks.

`types.rs` owns the versioned request, identities, explicit target/budget and
typed errors. `plan.rs` owns validation, target clipping and painter-order plan
construction. Complexity is expected O(live views + nodes), including static
frames; no source geometry is inspected. Metadata allocation is bounded by
caller-supplied live-view/node limits and is released with the plan.

The caller allocates nonzero owner identities and slot generations. It retains
hidden/animated views in the live registry and retires removed views there.
Generation exhaustion must fail rather than wrap. The compiler has no registry
mutation authority and never accepts an older identity than the supplied live
entry. Reordering does not change identity or copy adapter payloads.

Viewports remain floating-point and unclipped. A clip is intersected with the
target in continuous space and rounded outward to an integer scissor. Empty
clips and zero-size viewports skip content encoding, while the view step remains
in painter order for decorations with independent clips. References still validate.
Each visible 3D view receives its own depth epoch in painter order; geometrically
overlapping views retain that same order. Figure decorations remain in place.

The consuming backend must match owner, target generation and the explicit
Figure sRGB contract against its actual resources. It clears the Figure once,
loads color for every subsequent view, clears depth at each 3D epoch, performs
final resolve, submits once and optionally presents once. The initial clear
color is opaque, matching the current Figure frontend profile. A plan alone
does not supply transactional uploads, isolate writable camera bindings, stage
text, guarantee device-loss recovery or prove these backend obligations.

Status: the Python bridge now consumes this protocol, and the native composition
backend owns the shared transaction. Performance evidence is versioned in the
mixed-Axes report; single-window/full-product acceptance remains outstanding.
