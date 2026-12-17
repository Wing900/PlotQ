# GPU line algorithm source and modification notice

Integration modification: interior Round joins use the exterior signed-turn sector plus the interior join triangle. The interior triangle is hidden under normal-length segments and becomes visible when adjacent screen segments are shorter than half_width, matching Agg's stroke outline. Caps use full discs. Join arcs use ceil(N/2) sectors because a join sweep is at most pi; the angular step and chord-sagitta target match the full-disc N. Cap and join strides are defined separately: cap `3*N`, join `3*ceil(N/2)+3`; CPU draw ranges, WGSL node decode and resource statistics share one source of truth. The 24-frame Round v2 image set and six paired workloads were executed on 2026-11-11; final correctness run `185313` remains REVIEW_REQUIRED for image/performance and NOT_RUN for resources.

`line.wgsl` and the Rust join/cap layout are an independent 2D subset derived
from ideas and equations in pygfx's line shader.

- Source: https://github.com/pygfx/pygfx
- Reference commit: `ef3907c3c7e8767b9028318b0be8cde63358ea9e`
- Reference files: `pygfx/renderers/wgpu/wgsl/line.wgsl`, `pygfx/renderers/wgpu/wgsl/mesh_slice.wgsl`
- License: BSD-2-Clause, copyright (c) 2019-2023 Almar Klein & Korijn van Golen.
  The full license text is in `LICENSE-pygfx.txt`.

PlotQ modifications:

- Static WGSL, no Python template or generated Varyings/FragmentOutput.
- 2D linear view only; no 3D camera, perspective, picking, clipping, colormap,
  loops or instance buffers. Dash is implemented independently in `dash/`.
- Two triangle strips per finite run for segment and Miter/Bevel joins.
- Butt and Round caps; Miter/Bevel/Round joins. Round joins replace the join strip with an exterior arc fan plus an interior join triangle at each selected node; caps use a full-disc fan.
- The Round fan is generated geometry, not pygfx-style fragment distance discard or alpha antialiasing. MSAA4 antialiases the fan edge.
- Opaque output; no fragment shape discard and no alpha antialiasing.
- Anchor/local f32 encoding and f64 CPU precision guard are GX-specific.

## Square cap source and modification

The Square cap rule follows the locked official Matplotlib/Agg behavior, not a
new stroke architecture:

- Matplotlib 3.11.2 source identity: commit
  `d3ca9172e392048ec242b90e8423e88d1a3000b2`.
- Mapping: `matplotlib/src/_backend_agg_basic_types.h` maps
  `solid_capstyle="projecting"` to `agg::square_cap`.
- Geometry: `matplotlib/extern/agg24-svn/include/agg_math_stroke.h`,
  `math_stroke::calc_cap`, `square_cap` branch. `math_stroke::width` stores
  half of the requested stroke width (`m_width = w * 0.5`), so each endpoint
  extension is half the stroke width.
- Endpoint direction convention: `matplotlib/extern/agg24-svn/src/agg_vcgen_stroke.cpp`
  calls `calc_cap(first, second, ...)` for the start and
  `calc_cap(last, previous, ...)` for the end. Agg defines
  `d_in = normalize(v1 - v0)`, which points from the cap endpoint back into
  the line at both calls, with `w = width / 2` and `n_in = (-d_in.y, d_in.x)`.
  Its square section is `v0 - w*d_in ± w*n_in` at both ends; at the end,
  `-d_in` points outward because `d_in` points backward.
- PlotQ uses a forward run direction instead: `d_fwd = normalize(second - first)`
  at the start and `d_fwd = normalize(last - previous)` at the end, with
  `n = (-d_fwd.y, d_fwd.x)`. It therefore writes `v0 - w*d_fwd ± w*n` at the
  start and `v0 + w*d_fwd ± w*n` at the end. The geometry matches Agg; the
  sign difference comes from the direction convention.
- License: Agg 2.4 permissive notice, copyright (C) 2002-2005 Maxim Shemanarev.
  The notice permits use, modification and distribution provided the copyright
  notice appears in all copies. PlotQ uses the geometric rule only; no Agg
  rasterizer, vertex generator or CPU tessellation code is copied.

PlotQ adaptation:

- `line.wgsl::vs_segment` applies the extension in transformed screen space.
  The first run node's start cross-section moves backward and the last run
  node's end cross-section moves forward by `half_width`; reverse axes and DPI
  therefore use the actual screen direction and physical width.
- The extension reuses the existing six-vertex-per-node segment strip. It adds
  no vertices, draw calls, uploads or buffer creations.
- A zero screen-space direction does not extend, preserving the project's
  existing degenerate/duplicate-point behavior.
- GPU endpoint expansion was cross-checked against the local
  `webgpu-instanced-lines` commit `460bc447228d994dd7d919014ccade8db4fab3ae`
  (MIT) and `regl-gpu-lines` commit `ec1cfb11ff3330461e0083215dbb5cb139129b5a`
  (MIT), which implement caps as terminal join geometry. PlotQ does not adopt
  their instancing, SDF, alpha or cap-scaling approaches.

## Dash source and modification

Dash semantics are locked to Matplotlib 3.11.2/Agg:

- Matplotlib commit `d3ca9172e392048ec242b90e8423e88d1a3000b2`,
  `lib/matplotlib/lines.py::_get_dash_pattern`, `_scale_dashes`, and
  `Line2D.draw`.
- `src/_backend_agg_basic_types.h::Dashes::dash_to_stroke` for point-to-pixel
  scaling and `extern/agg24-svn/src/agg_vcgen_dash.cpp` for interval phase.
- `extern/agg24-svn/include/agg_math_stroke.h` for cap/join geometry.
- License: Matplotlib PSF-based and Agg 2.4 permissive; PlotQ uses the geometric
  and phase rules only, not the Agg rasterizer or CPU tessellator.

PlotQ dash shaders (`dash/dash.wgsl`, `dash/dash_render.wgsl`) are independent
implementations. The phase scan, modulo-period storage, per-point tessellation
and resident-buffer cache are GX-specific; pygfx's CPU dash bake is not used.

## Curve flattening source and modification

`curve/flatten.wgsl` derives from Agg 2.4 `curve4_div` as vendored by the locked
official Matplotlib 3.11.2 tree:

- Matplotlib source identity: commit
  `d3ca9172e392048ec242b90e8423e88d1a3000b2`, which vendors Agg 2.4 at
  `extern/agg24-svn/`.
- Reference symbols: `curve4_div::init` (line 375), `curve4_div::bezier`
  (line 602) and `curve4_div::recursive_bezier` (line 390) in
  `extern/agg24-svn/src/agg_curves.cpp`.
- Quad-to-cubic conversion follows `src/_path.h`:
  `c1 = p0 + 2/3 (p1 - p0)`, `c2 = p2 + 2/3 (p1 - p2)`.
- License: Agg 2.4 permissive notice, copyright (C) 2002-2005 Maxim Shemanarev;
  the notice text is `extern/agg24-svn/src/copying`.

PlotQ modifications:

- The recursion is replaced by an explicit depth-bounded stack so the same
  decision tree is legal WGSL. The flatness criterion (`d2`/`d3` cross products
  against `tolerance^2 * chord^2`, including Agg's collinear projection case)
  is kept verbatim.
- Agg's angle-tolerance and cusp-limit blocks are dead code for Matplotlib,
  which never sets those parameters, and are omitted.
- An accepted leaf emits the exact on-curve midpoint `B(0.5)` instead of Agg's
  control-point midpoint `x23`, and a leaf identical to the previous accepted
  point is dropped.
- The count/emit split, the exclusive scan, the run-id buffer and the indirect
  argument publication are GX-specific. No Agg rasterizer, vertex generator or
  CPU tessellator is copied.

## Closed-subpath (CLOSEPOLY) source and modification

Closed-path stroking follows the locked official Matplotlib 3.11.2 / Agg 2.4
behavior. No new stroker is written: PlotQ encodes the closing seam as ordinary
generated-point adjacency and reuses the existing segment/join/cap shaders.

- Matplotlib source identity: commit
  `d3ca9172e392048ec242b90e8423e88d1a3000b2` (REL v3.11.2), which vendors Agg
  2.4 at `extern/agg24-svn/`.
- `CLOSEPOLY` is a close flag, not a vertex: `path_cmd_end_poly (0x0F) |
  path_flags_close (0x40)` in `src/mplutils.h` and
  `extern/agg24-svn/include/agg_basics.h` (lines 378, 388). The attached vertex
  is ignored (`lib/matplotlib/path.py` line 58, `src/path_converters.h` line
  216); `extern/agg24-svn/src/agg_vcgen_stroke.cpp` line 58 reads only
  `m_closed = get_close_flag(cmd)`.
- No caps on a closed subpath: `agg_vcgen_stroke.cpp` lines 70-77 (`rewind`
  calls `m_src_vertices.close(m_closed != 0)` and then clears `m_closed` when
  fewer than three source vertices remain) and lines 95-100
  (`m_status = m_closed ? outline1 : cap1`). `cap1`/`cap2` are unreachable while
  `m_closed` is set.
- Seam join: at source vertex 0, `agg_vcgen_stroke.cpp` lines 146-151 call
  `calc_join` with `prev = last`, `curr = first`, `next = second`; `prev` and
  `next` wrap modularly (`extern/agg24-svn/include/agg_array.h` lines 416-431).
  The mirrored `outline2` pass joins the same seam vertex on the other side. The
  stroke emits two closed end-of-poly commands (lines 197-205), which the
  rasterizer closes with an explicit `line_to(start)`
  (`extern/agg24-svn/include/agg_rasterizer_scanline_aa.h` lines 329-334).
- Duplicate endpoint removal: `extern/agg24-svn/include/agg_vertex_sequence.h`
  lines 116-123 (`close(true)` drops trailing vertices coincident with vertex 0)
  using the device-space predicate `dist > vertex_dist_epsilon` (line 145,
  `extern/agg24-svn/include/agg_math.h` line 30, `1e-14`).
- Per-subpath independence: `extern/agg24-svn/include/agg_conv_adaptor_vcgen.h`
  lines 105, 115-119 and 131-138 rebuild the generator per subpath;
  `remove_all()` clears `m_closed` (`agg_vcgen_stroke.cpp` lines 40-45). The
  current point after `CLOSEPOLY` restarts at the previous `MOVETO` point.
- The closing line after a curve is exactly one straight segment, never
  converted: `extern/agg24-svn/include/agg_conv_curve.h` lines 162, 191.
- Miter limit: `extern/agg24-svn/include/agg_math_stroke.h` lines 134, 144-147,
  220, 235 (`di <= m_width_abs * mlimit`, `m_width_abs = width / 2`); overflow
  falls back to a two-point bevel (lines 274-281). Matplotlib passes
  `stroke.miter_limit(points_to_pixels(gc.linewidth))` in
  `src/_backend_agg.h` line 390 and maps `"miter"` to `miter_join_revert` in
  `src/_backend_agg_basic_types.h` line 148.
- Degenerate forms: one point strokes nothing; two distinct points plus
  `CLOSEPOLY` stroke as an open segment with caps; consecutive `CLOSEPOLY` emit
  nothing. These were measured with the official renderer, not inferred.
- License: Agg 2.4 permissive notice, copyright (C) 2002-2005 Maxim
  Shemanarev, text at `extern/agg24-svn/src/copying`; Matplotlib license at
  `LICENSE/LICENSE`. PlotQ uses the geometric and topological rules only.

PlotQ modifications:

- `model/path.rs` owns the command model: `ClosePath` carries no vertex,
  contributes no endpoint and validates as a legal command after a `MoveTo`.
- `curve/prepare.rs` owns topology: each closed subpath is committed as one run
  whose generated points repeat the last distinct vertex at the head and the
  subpath start at the tail, so the seam is an ordinary interior join and the
  closing chord an ordinary segment. A `CLOSED_RUN` flag bit marks the run and
  the run id is uploaded with the high bit set.
- `line.wgsl::join_neighbours` closes the remaining case: a subpath whose last
  curve returns exactly to its start has no chord to repeat, so its run ends on
  a duplicate of its first node. That last node has a live predecessor and no
  successor, so the join passes wrap its successor to the node after the run's
  first node and emit the seam join once, there. Runs whose seam chord was
  inserted explicitly wrap onto a vertex with the same position and stay
  degenerate, so no seam is joined twice. The wrap locates the run start with a
  binary search bounded by the current node, which keeps it clear of the
  unwritten tail of the capacity-sized point buffer. Open caps are taken from the
  deduplicated topology, so dropping the trailing edge back to the start moves
  the end cap onto the vertex the strip actually ends at.
- `curve/flatten.wgsl` writes the tagged run id per generated point and
  `line.wgsl` reads it to suppress the Square-cap end extension; Round caps are
  a separate direct pass that is only recorded when the path has cap points,
  which a fully closed path never produces.
- Agg's `< 3` demotion counts generated device vertices, so a subpath whose leaf
  set collapses to a chord is stroked open with caps. PlotQ reproduces this with a
  per-subpath generated-point bound (`generated_bound`) rather than a
  "contains a curve" flag.
- Divergence: trailing duplicate removal uses exact `f32` equality of the
  anchor-local encoding, where Agg uses a `1e-14` device-space distance. Two
  vertices that differ by less than a device unit at the chosen anchor may
  therefore keep a short closing edge in PlotQ where Agg would drop it; that seam
  is still a join, never a cap.


## PlotQ indexed solid strokes

Long open Line2D runs reuse the existing vertex stages. The CPU index patterns
in indexed.rs select the two live strip triangles per edge or interior join,
preserving their original winding and omitting the strip connectors.
