# Native text rotation and scientific composition

2026-12-03. `TextRotation` is placement metadata shared by resident text and Figure composition. Exact quarter turns retain the existing rotated-mask path. Other finite angles share unrotated glyph atlas entries and rotate geometry in the existing resident shader. Bilinear mask reads stay inside each glyph rectangle. There is no per-angle bitmap cache or second text resource owner.

Angle-to-angle changes retain local glyph instances and descriptors; only the label uniform changes. Changes between exact quarters and arbitrary angles explicitly dirty the label uniform as well as the necessary geometry. Existing upload commit/abort controls device validity.

Scientific line descriptors now pass raw native glyph products to Rust. Native composition places glyph origins and uses the same TextService and resident primitives as plain text. Python exposes a lazy compatibility glyph view, while draw extraction consumes raw records directly.

Validation:

- `GX_GPU_TESTS=1`, existing eight `gx_resident_rotation_contract` tests passed, including exact horizontal and quarter-turn T3 comparisons and changing-turn frames.
- Four arbitrary-angle images were visible and distinct.
- Angle-to-angle updates uploaded zero mask, instance and descriptor bytes. Aborted updates followed by retry matched uninterrupted frames pixel-for-pixel; reused transforms matched fresh renders.
- A real render/window wheel passed both native line-layout tests and eight full Figure frames at 0, 17.3, 45, 90, 123, 180, 270 and 315 degrees. Native scientific origin composition matched independently computed Python trigonometric origins pixel-for-pixel. Python MathText and compatibility glyph iteration were explicitly blocked. Binary and image hashes are in `native-scientific-rotation.json`.
- Render/window `cargo check` passed. Strict render clippy reports existing GPU-path warnings outside this increment; this is not recorded as a passing strict-clippy gate.

Remaining: expanded Logit/Eng MathText grammar (fractions, overlines, units and related operators), complete static ticker cutover, and remaining C7 invalidation/hot-path work. These results do not claim general MathText support or Agg pixel equivalence for arbitrary-angle rasterization.

Post-wheel edge hardening: the shared `TextRotation::sin_cos` normalizes degrees before conversion to radians. Two standalone core tests, compiled directly from `src-core/gx-engine/src/text/rotation.rs`, passed for positive/negative `f64::MAX`, ±1e308, negative angles, -450, -0 and NaN/±Inf rejection. The resident uniform now calls that same tested transform. This change occurred after the recorded wheel; the wheel evidence above covers normal angles and is not presented as a rebuilt final-head binary.
