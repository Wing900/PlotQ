# Short-line instancing experiment

Standalone probe for the single-owner short-line instancing hypothesis described in
`docx/15-short-line-instancing-experiment.md`.

The question: for a frame made of thousands of two-point solid Butt lines, does collapsing
each artist to one instanced draw (and then collapsing all artists into one batch) beat the
product's current per-segment plus degenerate-join draw pair?

## Arms

| arm | what it drives | draws per 2-point line |
|---|---|---|
| `c0` | product `OffscreenRenderer::draw_frame_depth` with arena | 2 (segment + degenerate join) |
| `c0-opaque` | product `draw_frame_ordered` into an sRGB target | 2 |
| `e1` | this experiment's instanced renderer, one batch per instanced artist | 1 |
| `e2` | this experiment's instanced renderer, adjacent instanced artists merge | 1, or fewer |

`c0` is the reference the plan's go/no-go rule measures against. `c0-opaque` exists only to
separate the depth route's cost from the opaque route's cost; it rejects every transparent
scene with `RenderError::UnsupportedTransparency`.

`e1` and `e2` share input, upload path, render targets, shader math and timing framework.
The only difference is instance-range granularity, which isolates batching and binding gains
from the removal of the degenerate join draw.

## Build

```
cargo build --release --target-dir ../../output/build/short-line-instancing
```

Binary: `../../output/build/short-line-instancing/release/short-line-instancing.exe`

Debug builds are rejected at startup so a stray `cargo run` cannot pollute timings.

### Allocation counting

```
cargo build --release --features alloc-count \
  --target-dir ../../output/build/short-line-instancing-alloc
```

Installs a counting global allocator and reports `pack_allocations` / `pack_alloc_bytes` for
the pack phase. The counting allocator changes the binary, so this build is for allocation
counts only; its timings are not comparable with the default binary. The default binary is
byte-identical to the one that produced the recorded matrix.

## Run

```
short-line-instancing.exe --list

short-line-instancing.exe --scene short-n5000-transparent-static --arm e2 \
  --out ../../output/2026-11-13/<run> --warmup 3 --frames 20 --round 0

short-line-instancing.exe --scene tiny-n1-opaque-static --arm c0 \
  --out ../../output/2026-11-13/<run> --warmup 1 --frames 2 --verify
```

Flags: `--scene` or `--all` (mutually exclusive, one required), `--arm`, `--out`, `--warmup`
(default 3), `--frames` (default 20), `--verify`, `--gpu-timestamps`, `--round` (default 0),
`--capture-states`, `--lifecycle`.

`--verify` writes `<stem>.rgba` and `<stem>.png` into `<out>/images` and records
`image_sha256` in the result row. Use it on screening rounds only; readback perturbs timing.

`--capture-states` renders three frames outside the timing loop and writes
`<stem>.state-a`, `<stem>.state-b` and `<stem>.state-a2`. `state-a` and `state-a2` are the
same state rendered twice and must be byte-identical; `state-b` is the alternate state.

`--lifecycle` takes neither `--scene` nor `--all`. It runs a fixed 47-step resource script
(grow, hold, shrink, regrow, peak, resize, abandon, reject, double submit, wait, final) on
one renderer and writes `<stem>.lifecycle.json` next to the result row.

## Output

```
<out>/runs/<scene>.<arm>.r<round>.json
<out>/runs/<scene>.<arm>.r<round>.lifecycle.json   (with --lifecycle)
<out>/images/<scene>.<arm>.r<round>.{rgba,png}
<out>/images/<scene>.<arm>.r<round>.state-{a,b,a2}.{rgba,png}   (with --capture-states)
```

Each result row carries the full per-frame `FrameTiming` vector, the last frame's
`FrameCounters`, the summed `counter_totals`, the device/source/scene `identity`, and the
status (`ok` or `rejected` with a reason).

## Support range

The revised code classifies every artist into one of three classes before any GPU work:

| class | meaning | rendering |
|---|---|---|
| `Instanced` | inside the instanced slice | one instance descriptor in the batch stream |
| `Legacy(reason)` | outside the instanced slice, inside the depth route | one command per artist, drawn as 2-point segments at its painter rank |
| `FrameReject(reason)` | outside the depth route | the whole frame is rejected before any upload or encoder |

`Instanced` requires all of:

- exactly two points, both finite, distinct
- Butt cap, no dash
- style alpha in `[0, 1]`
- `width_points > 0`

`FrameReject` is currently only `dash`. `Legacy` covers `point_count`, `non_finite`,
`zero_length`, `cap`, `alpha` and `width`. A frame with any `FrameReject` artist returns
`status = "rejected"` with the reason and writes no image.

The product's `c0` accepts three-point lines, so `degenerate` and
`self-n1-transparent-static` are support-range scenes, not image equality scenes.

## Image equality

`c0`, `e1` and `e2` are expected to produce byte-identical images on every scene where the
support ranges overlap. They do: the instanced shader reproduces `depth_fs.wgsl` arithmetic
exactly, including the sRGB encode.

On support-range scenes the legacy path draws each unsupported artist as a chain of 2-point
segments at its painter rank. The stroke body matches; join and cap geometry is lost. The
measured deltas are small and edge-only: `degenerate` 118 px, `self-n1-transparent-static`
186 px.

`mixed-barrier` interleaves instanced and legacy artists in painter order and is
byte-identical across `c0`, `e1` and `e2`, which is the evidence that the command stream is
pixel-correct.

`c0-opaque` differs by construction. The depth route encodes sRGB in the fragment shader and
MSAA-resolves the encoded values into an `Rgba8Unorm` target. The opaque route writes linear
values into an `Rgba8UnormSrgb` target and lets the hardware encode after resolving. The two
resolve in different domains, so antialiased edge pixels land on different bytes. Treat any
`c0-opaque` delta as expected and confine the check to edge pixels.

## Input provenance

Scene definitions are frozen in `src/workload.rs` and hashed into every result row as
`identity.scene_hash`. The generator formulas match
`tmp/render-scheduling-experiments/validation-c/inputs/` where the scene ids overlap, so
`short-n*` and `self-n1-transparent-static` rows are directly comparable with the earlier
scheduling experiment.

## Source layout

| file | contents |
|---|---|
| `src/descriptors.rs` | 64-byte `InstanceDescriptor` and its byte layout test |
| `src/instanced.wgsl` | vertex/fragment shader, mirrors `render/line/line.wgsl` + `depth_fs.wgsl` |
| `src/pipeline.rs` | render pipeline creation |
| `src/renderer.rs` | MSAA4 targets, uploads, encode, readback, timestamps |
| `src/batch.rs` | three-way support classification and the ordered `Batch`/`Legacy` command stream |
| `src/workload.rs` | scene definitions, 35 scene ids, the mixed-barrier builder and `short_artist` |
| `src/metrics.rs` | `FrameTiming`, `FrameCounters`, `TimingSemantics`, `CounterSource` |
| `src/png.rs` | dependency-free PNG writer |
| `src/main.rs` | CLI, arm drivers, `--capture-states`, `--lifecycle`, identity hashes, result rows |
| `scripts/run_matrix.py` | main matrix and targeted-scene runner |
| `scripts/compare_images.py` | arm comparison, two-state check, lifecycle trace check |
| `scripts/identity_manifest.py` | source, Cargo and binary hashes for one output directory |
| `scripts/plot_results.py` | p50/p95, paired ratio, stage breakdown plots |
