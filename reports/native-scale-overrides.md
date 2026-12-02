# Standard scale callback dispatch and actual callers

The scale helper follows Transform shape plumbing and the actual transform / non-affine / affine method boundaries. Inverse requests call the original inverted method first. Explicit instance-owned hooks execute with source shapes; builtin scale operations continue through native declarations. A user inverse hook on InvertedSymmetricalLogTransform can declare its linear threshold through the existing single native inverse kernel.

Camera, aspect, and navigation user-transformed limits now share this helper, including FunctionScaleLog composites. Builtin scale instances with active forward hooks are classified correctly instead of silently bypassing them. LocationEvent uses the stored blended-transform children and source non-affine callback boundary; its four-corner bounds reduction is native. It reuses the standard TransformedBbox _points/_invalid state, publishes only after a successful query, and retains the source retry behavior. The get_affine hook is honored through the existing affine-domain apply boundary, including original exception identity and shape errors. Blended event transforms reuse their standard affine cache. IdentityTransform continues to ignore get_affine. No second registry or cache is introduced.

## Validation

- 720 independent official Transform cases: ten families, root/child hooks including get_affine, inverse direction, scalar/vector/matrix/empty shapes, exact callback traces.
- 180 actual standard Artist cases: camera/aspect/events, five scale families including functionlog, reversed ranges and six hook modes. Repeated events and range invalidation preserve lazy callback counts.
- Five contracts: old builtin scale solver guards, accepted camera matrix preservation on callback failure, dirty Bbox retry, masked scalar assertion, existing affine composite domain.
- Three shared-scale regression tests, four standard-camera tests, 160 aspect cases, 78 navigation cases, 290 event cases / 2,320 points.
- Native directed/masked/NaN bounds test and strict CPU Text Clippy pass.

The first minimal CPU wheel lacked Text methods needed by navigation-triggered shared Figure redraw; the accepted wheel includes Text. Tests consume raw wheel extraction with the existing statically built Matplotlib gx.10 source wheel. Python product bytes are checked against the artifact; hashes are in native-scale-overrides-validation.json. Parent clean-checkout validation remains the final commit-identity proof for the parallel workspace.

## Remaining work

This batch closes tested callback dispatch and caller wiring, not all C3 computation. Native unary operation publication still needs shared raw-bit transport and source-stage boundaries; the existing scalar Sample representation loses signaling-NaN storage information. General affine-only Transform numerical kernels remain on their existing path, outside this separable-scale batch. Inverse declaration conversion still calls the standard class inverted constructor; SymLog constructors calculate constants, so this is explicitly not pure metadata and must be replaced with direct inverse-parameter decoding in the next unary/transform batch. Full nonfinite custom-transform/viewport error semantics and further NumPy floating-environment publication remain open; no full C3/C7 completion is claimed.
