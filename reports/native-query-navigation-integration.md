# Standard query and navigation: integration seam audit

Status: source-backed design, not an implemented capability. The C6 draw path
already publishes native camera matrices and decorations. This document specifies
the remaining standard-method and event entry points without runtime patching.
Fixed reference: local Matplotlib 3.11.2; exact files, hashes and symbol lines are
recorded in `native-navigation-source-audit.json`.

## Finding

Changing only the GX backend cannot redirect every existing standard Artist
method while preserving its class and identity. `Axes3D.get_proj` (lines
1453–1509) computes world/view/projection matrices directly and exposes no backend
provider call. `Axes3D.__init__` connects bound `_on_move`, `_button_press` and
`_button_release` callbacks directly to the canvas callback registry. Switching
the canvas does not replace those bound method implementations.

`LocationEvent._set_inaxes` (backend_bases.py lines 1305–1312) calls
`inaxes.transData.inverted().transform` directly. `FigureCanvasBase.inaxes` is an
overridable backend method, but overriding that hit-test alone leaves the inverse
transform and directly constructed public `MouseEvent` route in Python.

A registered replacement projection class affects newly constructed axes only.
Changing existing `__class__`, assigning methods to instances/classes, replacing
global projection registrations, disconnecting hidden callback IDs, or temporarily
overwriting functions would introduce the dynamic patches forbidden by C7. A
native-only alternate API would leave standard calls unconverted. These routes
therefore do not meet the full stated contract.

## Proposed product boundary

Use a maintained, fixed-source Matplotlib integration fork with thin API methods
that delegate computation to an explicit native Figure session. This is a source
change with normal build/review/versioning, not an import-time mutation. The class
names, constructor signatures, Artist instances, Figure ownership, callback
registry and Python event objects remain standard.

The strict product variant replaces the old numerical method bodies; it does not
keep a provider-missing numerical fallback. Unavailable built-in operations raise
the existing explicit capability error until implemented. Such errors cannot be
used to drop the previously supported domain: all required built-ins must be
implemented before final cutover. The official unchanged Matplotlib wheel stays
in a separate oracle environment. Retaining old official solver bodies behind
`if provider is None` would fail the final product deletion contract.

The integration source should have one small provider boundary with explicit
methods, rather than individual adapters importing backend internals. A product
version such as `3.11.2+gx.1` identifies the exact API fork. GX packaging must
require that exact variant and check its provider ABI; dependency resolution must
not silently accept an unmodified wheel. Fork source, license notices, upstream
source/wheel hashes and build commands belong in version control. Editing a
developer venv's installed files is insufficient as a deliverable.

## Session ownership and construction

1. Extract the C2 `FigureInputs` owner from render-gated `FigureRenderer` into a
   device-independent `NativeFigureSession` PyO3 class. Figure query/input lifetime
   then precedes the GPU renderer; creating a Figure must allocate no device.
2. The source-level Figure facade owns one lazy native session. Its provider can
   be initialized before Axes construction, `set_box_aspect`, `get_xlim` or other
   lazy queries. It imports a binding-only module, avoiding a cycle through the
   Python frontend/backend package.
3. `FigureCanvasGX` attaches a renderer to that existing session. It consumes the
   same owner IDs, declarations, shared groups and revisions; it does not allocate
   another Figure state. Existing Figures created before canvas attachment keep
   their Artist identities and can bulk-declare their initial inputs once.
4. Pure query solving records input/query versions separately from rendered
   acceptance. A query can resolve a newer setter state without publishing GPU
   acceptance, clearing hidden dirty nodes or firing draw callbacks.
5. Source facade state-write helpers install native results without recursively
   calling setters. Public setter callbacks retain their documented order and
   emit behavior; native kernels never invoke Python callbacks while holding a
   mutable transaction borrow.

This extraction also prevents query semantics from depending on a target having
already been configured. Font/extent queries need explicit font and DPI authority;
the existing TextService supplies metrics independently of GPU submission.

## Concrete dispatch surface

| Standard entry | Native request/result | Python responsibility |
| --- | --- | --- |
| `Axes3D.get_proj()` | Current camera declaration → projection matrix and view basis | Resolve current setter inputs, return ndarray, install basis as the standard query does |
| `set_box_aspect(aspect, zoom)` | Raw aspect/zoom → validated normalized aspect | Extract args, commit declaration, update API state and stale flags |
| `LocationEvent._set_inaxes` | Pointer/target/view identity → coordinate result | Populate `inaxes`, `xdata`, `ydata`; dispatch the ordinary event |
| `FigureCanvasBase.inaxes` | Pointer + current view order/visibility → topmost ViewId | Resolve ViewId to the existing Axes object |
| `_on_move` | Gesture state + ordered pointer event + policy → proposed camera/ranges | Keep method guards/callback plumbing; apply native proposal once and request draw_idle |
| `drag_pan` / `_set_view_from_bbox` | Pixel delta/rectangle + projection and axis policy → limits | Preserve toolbar history, share propagation and public callbacks |
| `_scale_axis_limits` / `_zoom_data_limits` | Scale intent + directed ranges/aspect policy → limits | Apply validated results and notify |
| `_calc_coord` / `_get_camera_loc` | Pointer + native inverse camera/panes → point/pane/eye | String formatting and UI message dispatch remain Python until their own formatter migration |
| GX `_gx_scroll3d` | Finite wheel step + existing clamping policy → XYZ ranges | Event ownership and draw scheduling |

The `get_proj` query must resolve current input, not simply return the last drawn
`ax.M`: changing `view_init` then querying before draw currently produces a new
matrix. Accepted `ax.M/invM` publication during draw remains transactional. The
source facade must define these two synchronization points explicitly.

## Navigation kernel decomposition

The current core `interaction` module contains point editing, candidate picking,
a screen index and a motion mailbox. It has no existing camera-pan/orbit kernel.
Add a separate device-independent `interaction/navigation3d` solver using the
existing camera/range/scale modules:

- A Figure/view-scoped gesture state: capture identity and generation, button,
  prior pointer, input revision, target generation and current policy.
- Pure commands for orbit, pan, wheel zoom, toolbar rectangle zoom and cancel.
  Native calculation returns a proposal; Python callbacks run only after its
  input transaction is committed.
- Native target-coordinate conversion, hit ordering and pane intersection.
  Use existing viewport/camera inverse functions. Keep data scans out of motion.
- A distinct ordered event sequence for press/release/wheel/gesture boundaries.
  The existing `MotionMailbox` explicitly excludes camera orbit gestures; do not
  reuse its latest-only coalescing without proving callback/trajectory equivalence.
- Explicit cancellation for focus loss, removal/generation change, target resize,
  close, toolbar-mode change and external camera/range updates during a gesture.

The current GX window adapter forces `azel` rotation in a temporary `rc_context`
because the supported camera profile fixes roll=0 and vertical Z. The native
policy must preserve that existing behavior and configurable mouse buttons. It
must not silently broaden/alter semantics by using another trackball mode. Any
additional rotation styles require their own explicit coverage and oracle cases.

Reference operation semantics to freeze before coding: `_on_move` uses projected
event deltas and `_pseudo_w/_pseudo_h`; `drag_pan` uses view basis, box aspect,
distance and directed transformed ranges; wheel zoom uses the GX 1.1 exponent
with step clamped to [-20,20]. Standard toolbar zoom also enforces constrained
aspects. Input/current/accepted basis choice must be verified using recorded
event sequences, including setters during a gesture, rather than inferred.

## Implementation and acceptance sequence

1. Freeze unchanged official source and public query/event oracle fixtures in an
   independent environment. Record values, callback order/count, stale flags,
   toolbar history and accepted/input revision boundaries.
2. Extract the CPU Figure session and implement current-input camera query and
   native navigation kernels without changing existing draw callers.
3. Build the explicit API facade source fork and redirect the listed methods at
   source level. The facade must remain thin, with no NumPy matrix/range math.
4. Connect standard backend-created and externally constructed public events,
   including queries before first draw, lazy setters and existing Figure attach.
5. Guard old functions in separate validation processes. Cover press/motion/
   release/wheel/toolbar/query, first frame, input updates, hidden/reappearing views,
   multiple Figures, overlapping views, shared groups, failure and recovery.
6. Package and inspect a clean product wheel/dependency set. Verify the targeted
   old numerical bodies and import-time patch machinery are absent; run the same
   fixtures against a clean installation before claiming C6/C7 complete.

This integration fork is a product architecture decision implied by the combined
standard-identity/no-patch/no-fallback requirements. It is not a reason to stop
independent native-kernel work. The finite C6 draw improvement already delivered
remains useful, while this seam is required to close the wider standard query and
navigation scope honestly.
