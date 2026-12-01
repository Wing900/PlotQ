# Transparent Figure Strokes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans where available. This harness uses the already approved native execution method; no independent reviewer interface is available. Continue under explicit development authorization.

**Goal:** Standard Line2D solid/dashed alpha and existing Path/LineCollection/fill-between outlines render correctly in the ordered GX Figure, including self-overlap and style updates.
**Architecture:** Retain opaque prepare/one-pass fast path. Alpha-containing Figures opt into experimental prepare and existing depth-deduplicated stroke stages, with linear-premultiplied fragment entrypoints for the sRGB Figure attachment. Each Stroke gets its own depth clear; contiguous non-stroke items share depthless passes. Intermediate color loads/stores preserve MSAA samples, final pass alone resolves, one encoder/submit and shared upload transaction. This deliberately does not claim optimal pass count for alpha-containing Figures.
**Tech Stack:** Existing Rust/wgpu30/PyO3/Matplotlib3.11.2, no new dependencies or downloads.
**Spec:** reports/c07-python-drawing-design.md; reports/c07-2d-capability-map.md remaining transparent stroke profile; existing stroke/depth.rs encoded-target contract remains unchanged.

## Global Constraints
- Official Artists/Setter/geometry remain authoritative; no monkeypatch, public plotting API, Python user-point loop, Agg fallback or implicit readback/wait.
- CARGO_INCREMENTAL=0; locked/offline; existing build venv and baseline interpreter; fresh isolated wheels, no installation/upgrade.
- Preserve experimental encoded-byte depth outputs and ordinary native opaque encoder refusal of experimental plans. No arbitrary artist/pass/point limits.
- Figure alpha state is renderer-owned and lazy, sample1/4; resize/close discard target-dependent depth. GPU initialization remains draw-time.
- Preserve unrelated experiments/2026-11-20-gx-text-core-route and reports/interactive-math-review. Raw logs unchanged; archived text only trims trailing whitespace/terminal blank lines. Build HEAD+dirty disclosed.

## Review Focus
- Same-Artist retracing/caps/joins blend once per sample, distinct Artists blend separately (Tasks1/2).
- Self overlap and dashed crossings obey uniform alpha; alpha0/1/override/RGBA transitions retain source (Tasks1/3).
- Interleaved Fill/Image/Marker/Text retain order/clip across pass boundaries; final resolve only once (Tasks1/2).
- Stable/style/DPI/reverse/remove/close and late prepare failure preserve source residency/old pixels/retry=cold (Tasks1/3).
- Existing encoded depth and opaque native entrypoints preserve their contracts (Tasks2/3).

### Task1: Real-wheel alpha RED
**Files:** tests/python/test_alpha_c07_product.py; tools/c07_alpha_check.py; later examples/c07_alpha.py.
**Interfaces:** Existing standard frontend backend only; explicit buffer_rgba and receipts for verification.
- [x] Add mandatory tests for linear-light blend, one Artist vs two/self-retrace, solid joins/caps and dash alpha, interleaved primitives/clip, official set_alpha vs RGBA override, marker alpha mix, stable/style/view/lifecycle and failure recovery. Expected colors computed independently using sRGB transfer, tolerances explicit.
- [x] Run prior sealed grid wheel; preserve genuine unsupported-alpha red.

### Task2: Native ordered alpha transaction
**Files:** new core render/backends/offscreen/figure_alpha.rs; modify offscreen/{figure,renderer,mod,resize}.rs; stroke/{depth.rs,depth_fs.wgsl,dash/pipeline.rs,dash/depth_render.wgsl}; tests/unit/c07_figure_frame.rs.
**Interfaces:** Renderer-owned FigureAlpha::new(device,line,size,samples)->Result with DepthStages and depth view; ensure dash stage after prepare. Existing prepare_frame_experimental and encode_slot_depth remain authoritative. SRGB targets choose fs_linear/fs_dash_linear; Unorm targets retain encoded entries.
- [x] Add native sample1/4 overlap/order/rollback tests and run RED before the bridge accepts alpha.
- [x] Implement conditional experimental prepare, lazy depth resources, chunked ordered passes and actual render_passes receipt. Alpha frames use depth per Stroke; opaque frames keep existing one pass. Do not switch targets or upload collectors.
- [x] Run native Figure regression and legacy experimental-depth tests; verify final-only resolve and one submit/no readback.

### Task3: Standard Artist delivery
**Files:** frontend/semantics.py, artists/paths.py; gx-python/src/fills/render_paths.rs and rendering.rs; exact alpha checker/gallery/report/capability map.
**Interfaces:** Existing LineSession/RenderPath owned styles accept finite alpha0..1; remove only matching frontend/native outline opaque gates. Native ordinary draw APIs keep their existing rejection profile. Python receipt adds render_passes.
- [x] Remove Figure-user alpha refusals, retaining other unsupported styles. Replace obsolete rejection fixtures with genuine unsupported effects/hatches and keep old pixel/retry assertions and method identities.
- [x] Fresh scatter wheel: alpha catalog, curves9/grid9/old2D16/drawing36/scatter9/bar9/fill8/imshow12+ABI7/collections15/binding36. Independent render wheel alpha+old2D. Native29+new alpha cases, CPU10, all-features/scoped strict bridge lint; inherited core lint separately.
- [x] Generate explicit RGBA gallery, source/artifact/inventory hashes and raw logs, real Edge open; disclose no model visual inspection and no independent reviewer. Self-review and selective commit.

## Self-review
All scope items map to Tasks1-3. Curve GPU alpha is not newly exposed through Figure path requests: existing coded paths generate retained native linear outlines. Dashes use the existing <=16 expanded-interval ABI. Opaque fast path and experimental encoded color output are explicit regression gates. Arbitrary marker/half fill and pass-count optimization remain separate work.

## Execution record
Completed with alpha6 on both wheels, all prior catalogs, native31, explicit legacy depth6+capability1 and corrected PathCPU10. Extended scope only to official empty facecolors for edge-only fill_between, exposed by a genuine product red. Both wheels match all16 packaged Python sources. Full core lint FAIL34 matches same-feature clean HEAD diagnostic message/path multiset. Gallery75417 changed channel bytes, source deltas0, all sessions closed; alpha gallery186passes is an explicit performance debt. Wrong CPU filter0 and missing collection artifact environment failures remain raw, excluded from final PASS. Report: reports/c07-transparent-strokes.md; final hashes/evidence: reports/c07-data/alpha-*. Native execution/self-review only; Edge opened, no model visual acceptance. Selective commit is the final action after staged whitespace review.
