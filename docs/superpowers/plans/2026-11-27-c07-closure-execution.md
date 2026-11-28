# C07 Offscreen Python closure execution

**Goal:** Execute approved main plan Tasks2–6 continuously through a standard Python line/update/draw/readback/close program. No GUI, Agg fallback, dependency installs or environment mutation.

**Spec:** `2026-11-27-c07-python-drawing-integration.md`, `reports/c07-python-drawing-design.md`.

## Execution order / files

- [ ] Native target resize: add `offscreen/resize.rs`, size validation in constructor, test in mandatory Figure target. Preserve device, recreate attachments atomically, invalidate prior target pixels; readback after resize before successful submission refuses. Reinitialize resident text explicitly after resize. Test zero/oversize refusal preserves old target, resized draw dimensions and recovery.
- [ ] Native `FigureRenderer` ABI (`gx-python/src/rendering.rs`, feature `render`): owns session owner token and GPU/TextService, explicit configure target, metrics and strict typed descriptor parsing, one Figure submission, explicit detached ndarray RGBA, stats/close. CPU-only artifact still imports without GPU init. Require same LineSession by Rust owner token, no Python references/callbacks retained. Test foreign/closed session, metrics, readback/resize/close.
- [ ] Python semantic adapter / backend (`frontend/{backend,semantics,metrics}.py`): official Figure/Axes/Artists retained. Prepare official axis semantics under RendererBase._draw_disabled, extract physical line/rectangle/text descriptors. Rust metrics and shaping, no per-point Python algorithms. Reject out-of-profile features explicitly. Standard pyplot backend, FigureCanvas draw/readback/close, lazy GPU initialization, automatic _LineAdapter sync, no Figure.draw or user Line2D.draw. Opaque solid lines first, explicit unsupported options. Standard spine/tick/text transforms use official getters/transforms.
- [ ] Product tests (`tests/python/test_product_c07_*.py`): actual isolated wheel process, plot/update/draw/buffer_rgba/close; coordinates/ticks/title/xlabel/ylabel; dimensions/DPI/resize, multi-frame lifecycle; line.draw throws proves bypass; no RendererAgg import. Error profile/foreign owner tests. Run existing35 binding and20 reference tests separately.
- [ ] Build offline isolated wheel with `--features render`; archive red/green, adapter evidence, baseline freeze equality, independent small commits. Report every pending regression honestly. Existing resident/ordinary-upload failures stay open; closure success cannot turn all library regressions green.

## Review focus

Unsupported log/polar/math/font/markers/dashes must refuse rather than silently approximate. Setter changes update on next draw with no explicit sync. Draw failure preserves previous healthy-target pixels; resize invalidates them. No implicit readback/wait in draw. Numerical mappings and text baselines verified by actual GPU pixels; finite metrics alone do not prove glyph equivalence. Native core retains no Python object, ndarray view, callback, or winit dependency. No independent reviewer available: self-review only.
