# C09 native mesh and mixed frame

The product target is native GX rendering. Agg comparisons remain historical references, not release gates.

`OffscreenRenderer::{set_mesh3d, remove_mesh3d, draw_scene3d}` installs opaque indexed triangles and draws mesh, then existing 3D Stroke and scatter overlays. Triangles depth-test against each other. Lines and points are overlays and do not test against mesh depth. Mesh vertices and indices stay resident across camera changes. Orthographic limits should enclose the mesh. Perspective mesh depth uses an infinite far plane.

DX12 contract passed with 1× and 4× MSAA, both triangle submission orders, front/back orthographic cameras, perspective, invalid replacement preservation, simultaneous mesh/line/point pixels, and zero geometry uploads on camera draws. The five scatter/scene contracts passed together.

The release ripple demo drew 32,768 triangles, 129 line vertices and 17 circles at 960×720 MSAA4: **682.8 completed FPS, p95 2.31 ms**, 120 measured frames after 12 warmups, one frame in flight and a queue wait per frame. No readback, presentation, axes or text in the timed section. This is not a product FPS or leaderboard result.

```bash
cargo test -p matplotlib-gx-core --offline --features gpu --test gpu_scatter3d_contract -- --ignored
mkdir -p output/c09-native
cargo run -p matplotlib-gx-core --offline --release --features gpu --example native3d_ripple -- output/c09-native/ripple.ppm
```

Next: axes/ticks/labels, then shared scene presentation in the interactive host, then public data update API and full-chart FPS.

## Native axes and titles

`set_axes3d` installs a fixed-corner XYZ triad with equally spaced tick marks using the resident Stroke pipeline. `draw_scene3d_with_labels` (feature `gpu-text`) projects the three title anchors and encodes GX text after resolve in the same GPU submission. Reinstall axes when limits change, not on camera rotation. Grid planes, numeric tick labels, window presentation, and Python integration are not covered by this milestone.

DX12 tests verify that rotating changes the axis pixels and projected anchors without geometry uploads, and that title pixels are added without discarding the underlying axes. The labeled ripple demo measured 547.7 offscreen completed FPS (p95 2.79 ms) at 960×720 MSAA4 including axis/title work, using the same sample protocol above. Window presentation and image export are excluded.

```bash
cargo test -p matplotlib-gx-core --offline --features gpu-text --test gpu_scatter3d_contract -- --ignored
cargo run -p matplotlib-gx-core --offline --release --features gpu-text --example native3d_ripple -- output/c09-native/ripple-axes.ppm
```

## Native window scene

`SurfaceRenderer::draw_scene3d` now submits the resident mesh, axes/ticks, line and scatter directly to the DX12 window. Resizing rebuilds the depth attachment and the stroke's size-dependent draw resources, while keeping mesh, stroke source and scatter geometry resident. Window axis titles are available with the `gpu-text` feature, using the same GX text renderer as offscreen.

The release `native3d_window --smoke` exercised rotating frames, explicit zero-size suspension, restore, resize from 960×720 to 800×600, and a zoom change. It measured **58.7 submitted frames/s** in a two-second sample after resize with FIFO and MSAA4. This counts successful presentation requests, not screen scanout. The demo handles left drag, wheel zoom, Space (toggle spin), and Esc; the smoke test drives the camera programmatically, not through mouse injection.

```bash
cargo run -p matplotlib-gx-core --offline --release --features gpu --example native3d_window -- --smoke
```

Run without `--smoke` for the interactive window.

With `gpu-text`, XYZ titles are projected each frame and encoded after MSAA resolve in the same submission. The labeled DX12 smoke test passed rotation, suspension, restore, resize and zoom; it recorded **59.6 submitted frames/s** over two seconds at 800×600, FIFO, MSAA4. This is a separate sample, not a controlled performance comparison.

```bash
cargo run -p matplotlib-gx-core --offline --release --features gpu-text --example native3d_window -- --smoke
```

## C09 scatter data ingress

The native window accepts UTF-8 CSV with no header, one finite `x,y,z` row per point (up to 100,000 points or 16 MiB). The current host uses the ripple demo's camera limits and keeps its mesh and line; only the scatter collection is replaced. Export into the current plot range. Press **R** to reload the same path after writing it; parse failures retain the previous collection. This is a file-based example path, with no new public Python API.

```python
import numpy as np
np.savetxt("points.csv", np.column_stack((x, y, z)), delimiter=",")
```

```bash
cargo run -p matplotlib-gx-core --offline --release --features gpu-text --example native3d_window -- --data points.csv
```

Parser tests passed. On DX12 the `--smoke --data points-a.csv --smoke-update points-b.csv` run loaded 128 NumPy-generated points, replaced them with 256 points, and successfully requested presentation in the same window. The smoke update calls the same loader as the R key; it does not inject keyboard input or compare updated framebuffer pixels. Resizing and zooming still passed. The post-resize sample measured 59.4 submitted frames/s at 800×600 FIFO MSAA4. Grid lines and numeric tick labels were added in the following milestone.

## Window floor grid and numeric ticks

The window draws resident XY floor grid lines before the mesh, then axes and data overlays. With `gpu-text`, labels at interior ticks show their numeric values; nearby labels are suppressed to reduce overlap. The floor is fixed at the first Z limit. These additions are exercised in the window path; the offscreen path is unchanged.

DX12 release smoke passed with the grid and labels enabled: 128 NumPy points loaded, replaced by 256 in the same window, followed by suspension, restore, resize and zoom. The post-resize sample was **59.5 submitted frames/s** at 800×600 FIFO MSAA4. The smoke test confirms frame submission, not pixel-level label legibility or scanout. The three native offscreen regression tests also passed.

```bash
cargo run -p matplotlib-gx-core --offline --release --features gpu-text --example native3d_window -- --smoke --data output/c09-native/points-a.csv --smoke-update output/c09-native/points-b.csv
```

## C09 DX12 endurance and visual evidence

At 800×600, FIFO, MSAA4, a 60-second rotating window run completed with **3,609 frame submissions and 30 repeated replacements** between 128- and 256-point CSVs, after the initial replacement. The process exited with code 0. Windows process samples from 10.1s to 60.3s showed private memory 146.45 → 146.71 MiB and working set 156.84 → 157.12 MiB; both held steady across the last three samples. The 5.1s sample was higher (167.56 MiB private, 177.86 MiB working set). These are process counters, not GPU allocation telemetry or proof of leak freedom.

```bash
cargo run -p matplotlib-gx-core --offline --release --features gpu-text --example native3d_window -- --smoke --data output/c09-native/points-a.csv --smoke-update output/c09-native/points-b.csv --soak-seconds 60
```

Local evidence: `output/c09-native/soak.log`, `output/c09-native/soak-memory.csv`, and `orbit-1.png` through `orbit-3.png` in the same directory. The three GX-window captures are nonblank; human assessment of tick legibility remains open. No GPU residency counters were collected.
