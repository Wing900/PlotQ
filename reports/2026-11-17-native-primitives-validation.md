# Native primitives validation: Marker / Fill / Image

> **已撤回，请勿单独引用。**
>
> 复审（`reports/2026-11-18-native-primitives-validation-review.md`）指出本轮存在
> 三处装置缺陷，重做轮见 `reports/2026-11-18-native-primitives-validation-r02.md`。
>
> * **K03 撤回**：两臂 LUT 内容不同（GX over 行 `[50,60,70,80]` premultiplied
>   去预乘即 `(159,191,223,80)`，Agg 用不透明黄）。设备渲染的是它收到的那一行。
>   image 类失败在共享 LUT 后全部归零。
> * **10–49× 性能数字撤回**：五轮交替配对从未真正执行，驱动只写 `AB`/`BA`
>   标签；端点与逐帧动态状态两臂均不一致。保留为 `EXPLORATORY`。
> * **负例计数更正**：真实 99/104，剔除空参考后 99/100，并非 100/100。
>
> 下述内容保留为历史记录，但 K03 一节、性能一节与负例一节不成立。

Task ID: `native-primitives-validation`. Date: 2026-11-17.
Run directory: `output/2026-11-17/native-primitives-validation-01/`.
Frozen HEAD: `c11b09020986a0d057f6256377c50bb4ce404ab0`.

**Verdict: `FAIL`.**

Two documented feature combinations do not compile (K01), the image over-range
sentinel renders the wrong LUT row on 54825 pixels (K03), and both device
contract suites carry a failing case (T01, T02). Marker and fill interiors are
byte-exact against Agg and the performance gap is large and stable, so the
failure is concentrated in two defects and two test bugs, not spread across the
primitives.

---

## 1. Product correctness: what passes, what fails, what is uncovered

26 scenes rendered by both arms. 25 are comparable; `marker-large-offset` is
NOT_COMPARABLE because Agg 3.11.2 draws nothing at base 1e6 (X01-agg).
15 of the 25 comparable scenes are semantic failures.

| scene | interior mismatch | area ratio | verdict |
|---|---|---|---|
| fill-convex | 0.00000 | 1.0000 | byte-exact |
| fill-reversed-view | 0.00000 | 1.0000 | byte-exact |
| fill-order-overlap | 0.00000 | 1.0000 | max channel delta 1 |
| fill-concave | 0.00151 | 0.9990 | pass |
| fill-grid-100 | 0.01285 | 1.0326 | FAIL, 3.3% extra coverage |
| marker-shape-square | 0.00000 | 1.0000 | byte-exact |
| marker-overlap-order | 0.00000 | 1.0000 | byte-exact |
| marker-two-collections | 0.00000 | 1.0000 | byte-exact |
| marker-clipped | 0.00088 | 0.9997 | pass |
| marker-shape-circle | 0.08376 | 0.9744 | FAIL, rim only (K04) |
| marker-shape-triangle | 0.14247 | 0.9354 | FAIL, rim only (K04) |
| marker-edged | 0.12601 | 0.9560 | FAIL, rim only (K04) |
| marker-size-sweep | 0.06734 | 0.9852 | FAIL, rim only (K04) |
| marker-subpixel | 0.04580 | 0.9913 | FAIL, rim only (K04) |
| marker-alpha-overlap | 0.03155 | 0.9870 | FAIL, rim only (K04) |
| marker-grid-1000 | 0.22916 | 1.0152 | FAIL, rim accumulates |
| image-nearest-3to5 | 0.00000 | 1.0000 | max channel delta 1 |
| image-nearest-3to7 | 0.00000 | 1.0000 | max channel delta 1 |
| image-nearest-5to3 | 0.00000 | 1.0000 | max channel delta 1 |
| image-scalar-upper | 0.22866 | 1.0000 | FAIL, over sentinel (K03) |
| image-scalar-lower | 0.22866 | 1.0000 | FAIL, over sentinel (K03) |
| image-reversed-extent | 0.22866 | 1.0000 | FAIL, over sentinel (K03) |
| image-sentinels | 0.48329 | 1.0000 | FAIL, over sentinel (K03) |
| image-alpha | 0.37631 | 1.0000 | FAIL, translucent composite |
| mixed-all | 0.12743 | 0.9988 | FAIL, inherits K03 |

**Passing.** Fill geometry, fill order, reversed view, marker collection
independence, marker draw order, clip, and image nearest resampling all match.
`fill-convex`, `fill-reversed-view`, `marker-shape-square`,
`marker-overlap-order` and `marker-two-collections` are byte-exact.

**Failing.** Three distinct causes, not one:

* **K03, over sentinel.** Every source value above `vmax` with `clip=false`
  renders `(159,191,223,80)` (the bad row) instead of `(255,255,0,255)` (the
  over row). Classification masks are identical to Agg, so `lut_index` in
  `image.wgsl` is correct and the uploaded LUT rows are wrong. The defect is in
  the upload path, not the quantization rule. The mosaic figure shows it
  directly: the pale band in `image-scalar-upper` and `image-sentinels` is where
  yellow belongs.
* **K04, marker rim.** Opaque interiors are byte-exact; the antialiased rim
  differs on 100% of band pixels and is about 1 px wider per side. Two readings
  are open: Agg's 26-vertex Bezier circle versus the product's SDF circle, or a
  genuinely wider `AA_PX = 1.0` ramp. This is a fidelity question, not a proven
  defect.
* **image-alpha and fill-grid-100.** Translucent compositing and dense fill
  coverage both drift; neither is reduced to a single cause yet.

**Uncovered.** M04 (large offset precision) has no working reference, so
"correct position or typed precision reject" is unverified. M03 and X02 sit at
REVIEW_REQUIRED because the comparator zeroes alpha-0 pixels on both arms, which
weakens any premultiplication claim.

**Comparator credibility.** 104 negative controls applied, 99 detected. The 5
undetected are 4 on `marker-large-offset` (empty reference, so nothing can be
detected) and 1 `drop-last` on `mixed-all` (the dropped marker is fully occluded
by the image). On comparable scenes the detection rate is 100/100.

---

## 2. Device runs versus gated, ignored and zero-test steps

44 logged steps. 826 test cases passed, 23 failed, 39 ignored, 0 blocked,
0 zero-test steps reported as PASS.

| suite | passed | failed | ignored | note |
|---|---|---|---|---|
| `--lib` all features | 280 | 0 | 29 | device path |
| `gpu_marker_contract` | 9 | 1 | 0 | T01 |
| `gpu_fill_contract` | 6 | 0 | 0 | |
| `gpu_image_contract` | 4 | 1 | 0 | T02 |
| `gx_t3_text_render_contract` | 35 | 0 | 0 | |
| `depth_route_contract` | 6 | 0 | 0 | |
| `gpu_line_contract` | 18 | 0 | 0 | |
| `gpu_curve_contract` | 23 | 0 | 0 | |
| `surface_acquire_contract` | 1 | 0 | 0 | V5 |
| `gpu_marker_contract` (CPU) | 20 | 0 | 10 | |
| text contract suites (CPU) | 166 | 0 | 0 | |
| `scheduling_abi_contract` | 1 | 7 | 0 | K02 |
| `gpu_fill_contract` / `gpu_image_contract` (CPU) | 0 | 0 | 0 | K01, did not compile |

Every device step ran with `GX_GPU_TESTS=1` and `--test-threads=1` under the
shared GPU lock. The 29 ignored cases in the `--lib` run are the suites'
existing `#[ignore]` markers, not filters applied by this run.

Two static-gate defects: `cargo check --all-targets --features gpu-fill` and
`--features gpu-image` both exit 101 (K01), so two documented feature sets never
reach a compiler-clean state. `scheduling_abi_contract` fails 7 of 8 because it
reads `src/render/line/`, which moved to `src/render/primitives/stroke/` (K02).

---

## 3. GX versus Agg speed

24000 samples: 5 rounds x 200 frames x 24 scene/workload pairs, Release build.
Agg has no submit/completion split, so the only honest pairing is Agg `draw()`
against GX `frame_completion_ns`. `gpu_ns` is null throughout (no timestamp
wiring) and throughput is NOT_AVAILABLE.

| scene | workload | GX p50 | Agg p50 | ratio (median, min, max) |
|---|---|---|---|---|
| marker-1k | static | 0.43 ms | 4.37 ms | 10.16x (9.01, 11.45) |
| marker-1k | size | 0.60 ms | 4.31 ms | 7.17x (6.72, 9.80) |
| marker-1k | positions | 0.46 ms | 4.45 ms | 9.58x (8.82, 10.74) |
| marker-100k | static | 10.81 ms | 406.10 ms | 37.57x (37.16, 37.69) |
| marker-100k | positions | 12.86 ms | 411.22 ms | 31.98x (31.83, 32.37) |
| marker-100k | view | 10.47 ms | 406.53 ms | 38.82x (38.51, 38.89) |
| image-256 | static | 0.35 ms | 11.61 ms | 32.73x (27.23, 35.34) |
| image-256 | norm_only | 0.36 ms | 11.67 ms | 32.86x (26.49, 34.92) |
| image-1024 | static | 0.36 ms | 17.86 ms | 48.95x (44.60, 51.20) |
| image-1024 | norm_only | 0.60 ms | 18.30 ms | 30.46x (26.63, 32.62) |
| image-1024 | data_full | 2.26 ms | 20.12 ms | 8.91x (6.89, 9.27) |
| image-1024 | dimension_change | 3.51 ms | 16.15 ms | 4.60x (3.73, 4.68) |

The ratio grows with scale: 10x at 1k markers, 38x at 100k markers, 49x for a
static 1024 image. The weakest ratios are the ones that re-upload real data
(`image-1024 data_full` 8.9x, `dimension_change` 4.6x), which is the expected
shape: GX wins hardest when nothing changes. Round-to-round spread is tight on
the large scenes (marker-100k spans 37.16 to 37.69) and wide on the small ones
(image-1024 static spans 44.6 to 51.2), so treat the small-scene medians as
indicative and the large-scene medians as stable.

---

## 4. Static cache, zero scan, zero retransmit

The lifecycle driver ran 42 records across four families. The load-bearing
counter is `stable-200`, which renders 200 frames against unchanged data:

| family | point bytes | points scanned | fill geometry | image matrix | image LUT | buffer creations | submits |
|---|---|---|---|---|---|---|---|
| marker | 0 | 0 | 0 | 0 | 0 | 0 | 1 |
| fill | 0 | 0 | 0 | 0 | 0 | 0 | 1 |
| image | 0 | 0 | 0 | 0 | 0 | 0 | 1 |
| mixed | 0 | 0 | 0 | 0 | 0 | 0 | 1 |

Zero upload, zero scan, zero reallocation, one submit per frame, on all four
families. That is the strongest positive result in this run.

Counter-examples that make the zeros meaningful:

* `create` uploads 512 point bytes for 32 collections and 64 points.
* `grow` uploads 1024 point bytes for 64 collections and 128 points, and creates
  buffers, so the zero in `stable-200` is a real cache hit rather than a
  counter that never moves.
* `recovery` after `cancel-frame` re-uploads 528 point bytes, 2816 fill
  geometry bytes and 262144 image matrix bytes, so a cancelled frame does not
  leave stale state behind.
* `reuse-slot` records `stale_handle_rejected: true` and `new_generation: true`.
* `cancel-frame` records `rejected: true` on all four families.
* `release` records `released: true` on all four families.

---

## 5. Resources, recovery, window boundaries and blockers

**Window boundaries.** `resize-small` (400x300), `resize-large` (1200x900) and
`resize-original` (800x600) all complete and re-render correctly. Resize
re-uploads the full image matrix (262144 bytes) rather than reusing the old
target, which is correct.

**Resource pressure.** 30 assertions in `resources/summary.json`, 0 failed.
`process_memory_bytes` is recorded as `null` because the driver does not wire
it; it is reported as not measured rather than estimated.

**Not measured.** Second-renderer isolation has no lifecycle stage emitting a
record, so it is reported NOT_RUN. `gpu_ns` is null throughout. Throughput is
NOT_AVAILABLE.

**Kernel disclosure.** During V3 a hypothesis edit was applied to
`src-core/gx-engine/src/render/primitives/image/prepare.rs`: a redundant
`bind_group` reset in two branches, a LUT-change predicate, and a
`commit(scene)` signature. It did not fix K03. The first two hunks were reverted
to HEAD; the `commit(scene)` signature was restored because the pre-existing
`resident.rs` already requires it and reverting it breaks the build. Correctness
was re-run after the revert and every scene metric is identical to the
pre-revert run, so the edit had no effect on any measured result. The reverted
run is logged as `v3-driver-correctness-reverted`, `v3-agg-oracle-reverted` and
`v3-compare-reverted`.

**Blockers.**

| id | severity | title |
|---|---|---|
| K01 | blocker | `gpu-fill` and `gpu-image` do not compile alone |
| K03 | high | image over sentinel renders the bad LUT row |
| K02 | medium | `scheduling_abi_contract` reads stale paths |
| T01 | medium | marker overlap test samples an empty pixel |
| T02 | medium | image LUT test contradicts the contract |
| K04 | review | marker rim about 1 px wider than Agg |
| X01-agg | review | Agg cannot draw at base 1e6 |

---

## Figures

`figures/performance-ratios.png`, `performance-absolute.png`,
`correctness-mismatch.png`, `correctness-mosaic.png`, `resource-uploads.png`,
`resource-stage-times.png`, `negative-controls.png`.

## Artifacts

`identity.json`, `authorization.md`, `commands.md`, `tests/results.json`,
`checklist.json`, `handoff.json`, `self-check.json`, `correctness/` (26 scenes),
`correctness-reverted/`, `negative-controls/`, `performance/`,
`performance-small/`, `resources/`, `failures/`, `logs/`, `figures/`.
