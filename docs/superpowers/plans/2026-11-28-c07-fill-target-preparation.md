# C07 Fill Figure Target Preparation Implementation Plan

> **For agentic workers:** Execute with native tools; independent reviewer interface unavailable.

**Goal:** Make existing Fill pipeline compatible with Figure depthless sRGB sample1/4 attachments while preserving old Scene pipeline semantics.
**Architecture:** Keep Pipeline::new as the legacy encoded/depth factory. Add Pipeline::new_for_target(device,format,Option<depth>,samples), shared layout/builder and separate fs_linear entrypoint decoding straight authored sRGB then premultiplying once. No geometry/resource/upload/triangulation or Python adapter replacement.
**Tech Stack:** Existing Rust/wgpu30/WGSL; locked/offline; no dependencies/install.
**Spec:** C07 capability map and reports/c07-mixed-figure-images.md; official FillBetweenPolyCollection creates paths and set_data->set_verts, so future adapter must preserve those paths as authority.

## Global Constraints
- unsafe_code forbid; preserve legacy COLOR_FORMAT/SAMPLE_COUNT/Depth32Float Less+write.
- No additional download or Python environment changes; C09/C10 unaffected.
- Low-level target tests do not grant mixed Figure or Python fill_between support.
- Disk-conscious build: CARGO_INCREMENTAL=0, retain release artifact evidence and logs, no redundant debug variants beyond required gates.

## Review Focus
- Midgray opaque must read128 on sRGB target (transfer once).
- Half-alpha gray over white≈205 and over red≈205,93,93 (linear blend/premultiply once).
- Opposite draw order with different depths must follow caller order in None-depth pass.
- Sample4 must really use a four-sample attachment and resolve; sample3 rejected, no downgrade.
- Alpha0 saturated input leaves clear/previous pixel; geometry outside stays clear.

## Task 1: Target-compatible native Fill pipeline
**Files:** Modify primitives/fill/pipeline.rs and fill.wgsl; create pipeline_tests.rs.
**Interfaces:** Internal Pipeline::new_for_target(&Device,TextureFormat,Option<TextureFormat>,u32)->Result<Pipeline,FillError>; Pipeline::new remains unchanged caller contract.
- [x] Add two explicit ignored hardware test methods covering all five review classes at sample1/4 with actual 16B vertices/48B descriptors/16B viewport ABI.
- [x] Run missing-factory red and preserve raw log.
- [x] Implement additive shared factory and shared shade/transfer entrypoints; retain legacy fs_main/depth.
- [x] Explicitly run two GPU methods; run legacy Fill CPU/explicit GPU contracts and all-features compile. Record scoped warnings/full-core lint limits honestly.
- [x] Archive source/log hashes and bounded report, update capability map, selective commit.

## Follow-up requirements before Python exposure

Existing FillRenderer uses one global transform, fixed128MiB geometry ceiling and rank65536 depth encoding; audit budget/rank strategy and transaction commit/abort before mixed Figure. FillScene/earcut simple polygon and holes/self-intersection semantics must be compared to official FillBetween paths, including where/interpolate/step/degenerate rings. No public fill_between claims at this checkpoint.

## Executed checkpoint

2 explicit target GPU /3 legacyCPU+4 explicitGPU, Figure12/Image7/Marker5 PASS. all-features check PASS. Filtered lib Fill command0CPU/2ignored not counted as CPU acceptance. Full-core strict lint not rerun; prior open. Shared factory preserves old target/depth/transfer, new sRGB/depthless sample1/4 tested. Python/mixed Figure Fill remain unconnected. All cargo incremental disabled; source/log hashes and report archived, unrelated experiment retained. Final rebuild directory2.2GiB, D available27GiB. UTF-8 explicit plan status update corrected a Windows default-encoding archival script error; raw logs untouched.
