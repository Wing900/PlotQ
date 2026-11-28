# C07 Figure MSAA Integration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Reuse the existing 4x MSAA stroke engine in standard Python Figure drawing and verify actual edge coverage at unchanged DPI.

**Architecture:** The offscreen owner already allocates multisample attachments and resolves them. Figure uses those attachments in its existing single ordered pass. Rect receives the target sample count; resident text retains its original single-sample pipeline and lazily creates a separate 4x pipeline for Figure selections, leaving ordinary overlay entry points unchanged.

**Tech Stack:** existing Rust/wgpu30/PyO3 Windows DX12; offline build and baseline Python, no new dependencies.

**Spec:** `reports/c07-python-drawing-closure.md` and the user's requirement to connect existing native AA now.

## Global Constraints
- Preserve one Figure clear/pass/submit, typed order, native recovery prefix, explicit-only readback, and unsafe_code=forbid.
- Preserve all existing uncommitted closure work and unrelated experiments. Do not bundle those changes into an AA-only commit.
- No Agg fallback; Agg may be run in a separate reference process only. No GUI rendering or environment installation.
- Native resident/publication and ordinary upload failures remain open; no all-library green claim.

## Review Focus
- Rect/Stroke/Text interleave on the same multisample target, including text above/below opaque line.
- Size changes rebuild compatible attachments and text pipelines; first frame must precede readback.
- Legacy resident text on resolved targets still selects its sample1 pipeline.
- Blank/rect-only/stroke-only Figures must not require resident text.
- Same DPI edges must actually include partial coverage; merely accepting MSAA config is insufficient.

### Task 1: Native Figure multisampling
**Files:** modify `offscreen/figure.rs`, `primitives/rect/mod.rs`, `primitives/text/resident/{gpu,overlay}.rs`; create `tests/unit/c07_figure_msaa.rs`, register under `c07_figure_frame.rs`.
**Interfaces:** existing draw_figure signature unchanged; internal rect pipeline constructor takes sample_count; new crate-private resident prepare/encode selection methods use sample1/4 without replacing the legacy pipeline.
- [x] Write a mandatory GPU red test: sample4 Figure mixes Rect/Stroke/Text, checks one pass/submit, partial edge colors, painter order, resize and refused-frame pixel preservation.
- [x] Run focused test and capture current sample_count1 refusal.
- [x] Implement compatible pipeline counts, attachment selection and resolve.
- [x] Run Figure/selection and explicit recovery regressions; compile feature boundaries.

### Task 2: Python product and visual gate
**Files:** `src-core/gx-python/src/rendering.rs`, product Python tests, comparison artifacts/reports.
**Interfaces:** FigureRenderer standard API unchanged; stats exposes actual sample_count/antialiasing.
- [x] Add red product assertion that native sample_count is4.
- [x] Set default product configuration to Msaa4, expose actual renderer facts.
- [x] Build a fresh real wheel and run full product and binding checker catalogs.
- [x] Rerender identical heart at120/240 DPI, preserve pre-AA images and compare with official Agg and previous GX at equal pixel dimensions.
- [x] Record exact test outcomes and inspect image previews; update plan and report. Commit only the native AA slice when independently green; do not silently commit the uncommitted Python closure.

Self-review: core has no Python dependency; original resident encode stays sample1; actual edge pixels and image previews required. Native execution already authorized; no delegation interface available.

## Execution results

Native red2 FAIL at the old explicit sample1 refusal; native green12 Figure+3 selection PASS. Explicit ignored recovery run4 PASS, including sample4 PerLine/SharedArena. New real wheel10 product+35 binding PASS, zero skips, baseline inventory unchanged. Core all-features/gpu-only compile and bridge no-deps strict Clippy PASS; core strict Clippy remains the same ordered33 diagnostics as implementation-004. Same-DPI before/after/Agg heart images generated and inspected; Edge launch succeeded. The clipped rect-only case has no dedicated sample4 test in this slice; sample1 clip tests and sample4 mixed/empty/stroke-only tests passed. Detailed evidence: reports/c07-figure-msaa.md. Native-only changes committed separately; Python closure work remains uncommitted.
