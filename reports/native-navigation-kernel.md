# Native navigation kernel and official oracle

Status: pure native computation implemented and verified. Standard Matplotlib
query/event facade routing is still pending. No runtime patch or Python solver
fallback was introduced.

`interaction/navigation3d` separates four responsibilities:

- `rotation.rs`: azel, trackball, sphere and arcball, explicit sensitivity/border,
  Control snapping using ties-to-even, and antiparallel sphere diagnostics.
- `limits.rs`: basis-directed pan, constrained X/Y pan, transformed-space scaling,
  anisotropic view zoom with equal-axis policy, and existing GX wheel clamping.
- `gesture.rs`: view/generation/target-scoped press/motion/release/cancel state,
  strict event ordering, standard early returns and deferred-draw proposals.
- `shared.rs`: ordered limit mutations/callback boundaries and shared camera
  writes. The kernel never calls Python callbacks or submits GPU work.

The fixed 3.11.2 default is arcball, size 0.667, border 0.2 and snap 5 degrees.
These defaults are explicit configuration, independent of global Python rcParams.
The current window frontend's azel override remains until facade integration;
the new kernel implements all four standard styles rather than depending on it.

The gesture state machine does not use `MotionMailbox`. It retains every ordered
event boundary, ignores outside/missing-coordinate moves without advancing the
captured pointer, and preserves the difference between zero orbit (early return)
and zero zoom (setters plus draw_idle). For panning, full-precision `event.xdata`
and the inverse of integer `event.x/event.y` are distinct native inputs. The next
capture point uses the former, while the pan calculation uses the latter.
Resize/generation changes explicitly cancel capture; a new press can reacquire
on that same event. Invalid input leaves gesture state unchanged.

## Shared state and callback ordering

The official range setters expose intermediate state to callbacks. Native
`shared_range_actions` therefore emits source set/notify, each sibling set/notify
(and cross-Figure draw_idle), then the next XYZ coordinate. It does not atomically
overwrite every coordinate and dispatch notifications afterward. The facade must
execute this action sequence using input state-write operations and ordinary
callbacks. Autoscale intent is explicit: standard pan/drag zoom uses `None`
(preserve), while the current GX wheel setter path uses `Some(false)`.

Standard orbit calls `view_init(share=True)`. Shared angles/vertical axis propagate
to siblings, but `_dist = 10` applies only to the initiating Axes. Native
`shared_camera_actions` preserves this distinction and requires no recursive
public-method calls.

## Independent evidence

Generate fixtures only with the independent official environment:

```
python tools/navigation3d_oracle.py
cargo test --locked -p matplotlib-gx-core --lib interaction::navigation3d
cargo clippy --locked -p matplotlib-gx-core --lib -- -D warnings
```

The generator directly calls official `_on_move`, `drag_pan`, `_zoom_data_limits`
and `_scale_axis_limits`, recording numerical output, distance changes, callback
order and callback-visible intermediate ranges. It reads no GX native output.
`tests/fixtures/navigation3d.json` includes the upstream source hash and defaults;
`reference_cases.rs` provides deterministic Rust input/output fixtures.

Nine native tests passed: 192 rotation cases, 18 pan cases and 24 zoom cases,
shared-range callbacks including cross-Figure scheduling, shared-view distance,
event early returns/order, coordinate precision, cancellation and invalid-input
atomicity. Numerical tolerance was fixed at absolute/relative 2e-12 before running
the comparisons. Core library Clippy with `-D warnings` passed. Parallel symmetric
axis test fixtures emitted two unrelated visibility warnings in the lib-test
build; they did not affect navigation test results.

## Remaining facade work

- Extract device-independent NativeFigureSession ownership from FigureRenderer.
- Route standard methods and events through the maintained source facade.
- Resolve pixel-to-projected event coordinates natively before constructing the
  standard event; preserve the integer/full-precision distinction above.
- Apply native limit proposals through the shared-owner setter protocol, including
  locator nonsingular expansion, scale-domain handling and setter warnings.
  These pure navigation functions compute proposals; they do not replace the
  general setter validation layer. Zero factors can produce degenerate proposals.
- Connect toolbar rectangle clipping/centering and pane-coordinate hit queries.
- Validate real callback reentrancy, drag state writes, toolbar history, failures,
  hidden/shared views and end-to-end event latency through the assembled facade.

The read-only `matplotlib_facade_inventory.py` freezes four initial source files
and 17 method boundaries. `tools/MATPLOTLIB_FACADE_BUILD.md` specifies source
verification, static assembly, removed-body inspection, versioned packaging and
clean-wheel validation. It is explicitly an interface design; a source rewriter
and facade wheel have not yet been produced by this stage.
