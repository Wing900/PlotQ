> Current review: [2026-11-14 checkpoint](2026-11-14-c04-update-checkpoint-review.md) supersedes depth mapping, draw accounting and validation status below. Recorded timings remain historical.

# Short-line instancing: product integration design

Date: 2026-11-14
Status: integrated in src-core/gx-engine behind LineInstancing (Off by default); depth route only
Root review: descriptor offsets, rank formula, submission wording and strategy
invalidation corrected on 2026-11-14; see the root follow-up review.
Evidence base: `reports/2026-11-13-short-line-instancing.md`,
`output/2026-11-14/capture/`, `output/2026-11-14/barrier/`
Review addressed: `reports/2026-11-14-short-line-instancing-root-review.md`

## Scope

The experiment proved three things that transfer to the product:

1. A 64-byte instance descriptor plus a 2-point vertex shader replaces one draw per
   short line with one draw per batch.
2. An ordered `Batch` / `Legacy` command stream can interleave instanced ranges with
   artists that stay on the existing path, and the result is pixel-identical.
3. The instanced route needs no new device, queue, encoder or submission model.

This document specifies how to move those three into `src-core/gx-engine` without
copying the experiment's scaffolding. It is a design, not an implementation plan with
dates. The public interface and the lifecycle belong to the kernel owner.

## What does not transfer

The experiment driver is a spike. These parts stay in `experiments/`:

- `main.rs` frame loops, argument parsing, JSON output, Windows memory probing.
- The experiment's private `ExperimentRenderer` and its own `wgpu::Device`.
- The hand-written SHA-256 and PNG writer.
- `workload.rs` scene builders. The product has its own scene inputs.

The product keeps its existing `LineRenderer`, `FrameUploads`, `LineFramePlan`,
`commit_submission` and `abort_compute`. The instanced route is one more encoding
choice inside the existing depth-route frame, not a parallel renderer.

## Descriptor ABI

One instance per short line, 64 bytes, `#[repr(C)]`, all fields `f32` or `u32` so the
in-memory layout is the GPU layout. No padding is implicit; the three trailing `u32`
fields are explicit padding to the 64-byte stride.

| offset | field | type | meaning |
|---|---|---|---|
| 0 | `anchor_offset` | `[f32; 2]` | anchor minus view origin, in data units; f64 subtraction before f32 conversion |
| 8 | `scale` | `[f32; 2]` | signed display pixels per data unit |
| 16 | `viewport` | `[f32; 2]` | target width and height in pixels |
| 24 | `half_width` | `f32` | half the stroke width in pixels |
| 28 | `point_base` | `u32` | first point index in the shared point buffer |
| 32 | `color` | `[f32; 4]` | linear RGB and straight alpha |
| 48 | `painter_rank` | `u32` | zero-based painter order across the whole frame |
| 52 | `pad0` | `u32` | reserved, zero |
| 56 | `pad1` | `u32` | reserved, zero |
| 60 | `pad2` | `u32` | reserved, zero |

`painter_rank` drives depth in the instanced shader. With `w = 1` and
viewport depth `[0, 1]`, WebGPU uses clip/NDC depth directly in `[0, 1]`:
`z = 1 - (rank + 1) / RANK_CAP`, `RANK_CAP = 65536.0`.
The earlier factor-two formula in this document incorrectly applied OpenGL's
`(z + 1) / 2` mapping. Root corrected the product shader during the 2026-11-14
checkpoint review. Ranks 32768 and above would otherwise have negative clip depth.
This source correction has NOT_RUN device validation; historical mixed-frame SHA
results do not certify the corrected shader. See
[checkpoint review](2026-11-14-c04-update-checkpoint-review.md).
The depth route rejects frames above 65 536 artists.

Rank zero must be below the cleared depth of 1.0 under `Less`; omitting `+1`
would discard the first artist. All primitives of each legacy artist and its
instanced neighbours use the same global rank convention.

The shader reads `points[point_base]` and `points[point_base + 1]` and expands the
segment into a quad. Points are anchor-local `f32` in data units, which is exactly what
`PreparedLine::points()` already produces. No repacking is needed.

**Stability commitment.** The descriptor is a GPU ABI. Once a product build ships it,
field order and offsets are frozen. Adding a field means a new stride and a new
pipeline, not a silent reinterpretation.

## Command stream

The experiment's `batch.rs` is the reference. The product equivalent is a small enum
plus a planner, and it belongs next to the existing draw encoding, not in a new module
tree.

```rust
pub enum LineCommand {
    /// Contiguous instance range sharing one clip.
    Batch { start: u32, end: u32, clip: Option<ClipRect> },
    /// One artist rendered by the existing path, at its painter position.
    Legacy { start: u32, end: u32, clip: Option<ClipRect>, rank: u32, reason: LegacyReason },
}
```

The planner walks the plan's `ordered_slots()` and emits commands in painter order. An
instanced slot extends the open batch when the clip matches and the ranges are
adjacent; otherwise it closes the open batch and opens a new one. A legacy slot closes
the open batch, emits one `Legacy` command, and continues. No batch ever spans a
legacy artist.

**Why this shape.** The review's point 4 is the requirement: an unsupported artist
between two supported ones must break the batch at that position and resume after it.
A filtered instance list cannot express that. The command stream can, and the
`mixed-barrier` evidence shows it renders identically to the control.

`LegacyReason` is a closed enum, not a string: `PointCount`, `NonFinite`,
`ZeroLength`, `Cap`, `Alpha`, `Width`, `Dash`. A closed enum keeps the product's
fallback accounting stable and prevents a reason string from becoming an accidental
API.

## Where the support predicate lives

The predicate runs **before** `prepare_frame` builds the plan, on the same artist
metadata the plan will use. It answers one question per artist: `Instanced`, `Legacy`,
or `FrameReject`.

Placement matters. The experiment classifies after `set_frame` and before any GPU
work, which is the right ordering. In the product the natural home is the frame
preparation step that already resolves clip, zorder and style, because that step
already has every field the predicate needs.

The predicate must not live in the shader, in the descriptor packing loop, or in the
draw encoder. Those are downstream of the decision and cannot reject a frame.

**The experiment's predicate is not the product's predicate.** It checks only what a
short line needs. The product also has to consider hidden artists, rank boundaries,
precision limits and clip resolution. The product predicate is a superset and must be
specified by the kernel owner. The experiment's list is a starting point:

- exactly two points, both finite, distinct
- Butt cap, no dash
- style alpha in `[0, 1]`
- `width_points > 0`

## Frame rejection

`FrameReject` means the frame cannot be rendered by the depth route at all. Today that
is only `dash`, and the review is explicit: dash must not be silently dropped.

Two acceptable behaviours, chosen by the caller:

- **Composite fallback.** If the composite route is available and the frame's other
  requirements allow it, route the whole frame through composite. This is a
  whole-frame decision made before any upload, not a per-artist one.
- **Explicit error.** If composite is unavailable, return a typed error naming the
  artist slot and the reason. No image is produced.

What must not happen: dropping the artist, rendering the rest, and returning success.
The experiment's `dash-reject` and `mixed-barrier-dash` results both show the correct
shape — every arm rejects, no image is written.

## Resource reuse

The instanced route needs two buffers: the point buffer and the descriptor buffer.
Both must go through the existing `FrameUploads`, not through direct
`Queue::write_buffer` calls.

`FrameUploads::write(queue, target, offset, bytes)` already collects the frame's
writes into one staging slot and encodes one `copy_buffer_to_buffer` per write. The
descriptor upload is one more write in that list. The point upload is already there.

Two constraints from the existing module:

- Offsets and sizes must be a multiple of `COPY_ALIGN` (4). The 64-byte descriptor
  stride and the 8-byte point stride both satisfy it.
- A write larger than `MAX_SLOT_BYTES` (8 MiB) falls back to a native
  `Queue::write_buffer`. At 5000 artists the descriptor write is 320 000 B, well under
  the limit. The fallback path stays correct if a frame ever exceeds it.

Buffer growth policy: the experiment's `grow_bytes` (next power of two, floor 4096,
capped by the device's storage binding limit) is the right shape. It produces 6 growth
events across the whole 47-step lifecycle and zero after the peak, which is the
behaviour a steady-state product wants. The product should reuse its own buffer
growth helper rather than copy this one, but the policy — power of two, floor, device
cap — is worth keeping.

**Empty upload resets the resident count.** The experiment found this the hard way: an
empty descriptor upload must set the resident descriptor count to zero, otherwise a
later encode validates against descriptors that no longer exist. The product's
equivalent must do the same.

### CPU containers, not just GPU buffers

The GPU side is the easy half. A counting allocator measured the experiment's pack phase
on `short-n5000-transparent-static` at **9 allocations and 1 200 288 bytes per frame**,
with zero upload bytes. The frame is static; the containers are rebuilt anyway.

Seven vectors are allocated fresh every frame and then assigned over the cached copies:
the painter order, the style snapshot, the z-order snapshot, the clip snapshot, the data
revision snapshot, the descriptor vector, and the slot vector, plus the command vector.
Each assignment drops the previous frame's allocation. On update frames there is a
further per-artist allocation: `point_runs` builds one `Vec<(u32, u32)>` per artist.

The product slice must clear and reuse these containers instead of rebuilding them:

```rust
// once, at renderer construction
struct PackScratch {
    order: Vec<usize>,
    styles: Vec<LineStyle>,
    zorders: Vec<f64>,
    clips: Vec<Option<ClipRect>>,
    revisions: Vec<Revision>,
    descriptors: Vec<InstanceDescriptor>,
    slots: Vec<Slot>,
    commands: Vec<LineCommand>,
    run_ranges: Vec<(u32, u32)>,  // one flat range list, not one Vec per artist
}
```

`clear()` keeps capacity, so a steady-state frame allocates nothing. The per-artist
`Vec` in `point_runs` becomes a flat `run_ranges` plus a `(start, end)` index per artist,
which removes the 5000-allocation spike on update frames. This is a product-side change;
the experiment keeps its current shape because the recorded numbers depend on it.

## Submission protocol

The instanced route uses the existing protocol unchanged:

1. `LineRenderer::encode_compute_tracked(&mut encoder, &plan)` — unchanged.
2. The depth route encodes compute, then the instanced draw pass, then the present
   bridge, all into the same `encoder`.
3. `queue.submit([encoder.finish()])`.
4. `line.commit_submission_validated(&queue, &plan)`.
5. On any error before submit: `line.abort_compute_validated(&plan)`.

`commit_submission` confirms compute state, commits the `FrameUploads` transaction,
and registers the line storage arena's queue-completion boundary. Upload staging
slots and line storage leases have different owners and recycling mechanisms;
reuse them through their existing APIs instead of treating them as one pool.

**No per-frame wait.** The experiment waits after every frame because it measures each
frame in isolation. The product must not. `commit_submission` registers a completion
callback for line arena completion; `FrameUploads` handles staging returns and
reissues abandoned writes using its own protocol. New descriptor residency must
participate in the submission/abort protocol without confirming unsubmitted data.

## A/B switch

The review's last request: a product-native switch so the same build can render both
ways and compare.

Two levels, both useful:

- **Route switch.** `LineInstancing::Off | On`. Off means the depth route uses the
  existing per-artist draw encoding. On means it builds the command stream and the
  instanced pass. Same plan, same inputs, same target.
- **Per-frame override.** A debug-only override that forces one frame through one
  route, so a test can render both and diff the images without rebuilding.

The switch is renderer configuration; each prepared plan must also snapshot the
selected encoding strategy or its policy generation. Renderer identity alone
cannot detect an Off/On change within the same renderer. Either encode using the
immutable plan snapshot or reject a mismatching strategy generation before any
GPU work. Descriptor cache keys must include the relevant strategy/buffer
generation. Do not add a toggle that silently reinterprets an existing plan.

## What the evidence supports

| claim | evidence |
|---|---|
| instanced route is pixel-identical to the control | 27 of 27 overlapping images byte-identical; `mixed-barrier` byte-identical |
| mixed batch/legacy stream is pixel-identical | `mixed-barrier`: e2 emits 4 batches + 3 legacy, c0/e1/e2 identical |
| frame rejection is honest | `dash-reject`, `mixed-barrier-dash`: every arm rejects, no image |
| two-state determinism | 27 of 27 valid runs have `state-a == state-a2` |
| buffer reuse converges | lifecycle: 6 growths, 0 shrinks, 512-artist frame identical before and after the shrink |
| rejected encode recovers | lifecycle step 42 rejects, step 43 succeeds and reports `recovered: true` |
| two in-flight submissions are safe | lifecycle steps 43/44 submit without waiting, step 45 waits once, both complete |

## What the evidence does not support

- **Opaque route replacement.** `c0-opaque` uses a different colour and resolve domain.
  The image deltas are explained, but they are not a licence to swap the opaque
  pipeline. The first product slice targets the depth route.
- **GPU time attribution.** GPU timestamps were not resolved. `wait` is a CPU block.
  No claim about the GPU share of the frame is supported.
- **Frames above 5000 artists.** The rank cap and the storage binding both have large
  headroom, but neither was exercised at the limit.
- **Asynchronous lifecycle under load.** The lifecycle trace proves the protocol
  survives add/remove/resize/abandon/reject/double-submit at 1024 artists. It does not
  prove behaviour under sustained concurrent submission pressure.
- **Allocation-free steady state.** The measured pack phase allocates 9 times and
  1 200 288 bytes per frame, and 5 009 times on update frames. The experiment proves the
  GPU upload is zero on a static frame; it does not prove the CPU pack is. The
  `PackScratch` design above is unmeasured.

## Open questions for the kernel owner

1. Where exactly does the support predicate live in the product's preparation order,
   and does it see hidden artists and clip resolution?
2. Is the composite route available for a whole-frame dash fallback, or is an explicit
   error the only option?
3. Does the product want one descriptor buffer per renderer or one per target size?
   The experiment used one per renderer and resized it, which worked, but the product
   may have multiple targets.
4. Should `Legacy` commands reuse the existing per-artist draw encoding verbatim, or
   should they also go through the instance buffer as 2-point segments? The experiment
   chose segments to prove the command-stream protocol; the product may prefer the
   existing path for fidelity.
5. What is the product's buffer growth policy today, and does it match the power-of-two
   floor-4096 shape the lifecycle trace assumes?

## Integration status (2026-11-14)

The depth short-line fast path is wired into `src-core/gx-engine`. Complex
polylines, dashes, Square/Round caps and curves keep calling the existing
per-artist encoder.

| item | location |
|---|---|
| descriptor ABI, support classification, pipeline | `render/line/instanced.rs` |
| vertex/fragment stage | `render/line/instanced.wgsl` |
| product Off/On switch | `LineInstancing`, `RendererConfig.instancing` |
| descriptor build and upload | `LineFramePlan::build_instances`, `LineRenderer::upload_instances` |
| ordered batch encode | `DepthRoute::encode_ordered_instanced`, `flush_batch` |
| surface passthrough | `SurfaceRenderer::set_instancing` |

Deviations from the experiment, all deliberate:

1. The vertex shader multiplies the rank term by 2 (see the depth note above).
2. `legacy_reason` rejects a prepared line whose compacted points form more than one
   run, so an input split by a non-finite value cannot be drawn as one segment.
3. `flush_batch` resets the viewport depth range to `[0, 1]` before every batch,
   because the per-artist path leaves it at a constant depth.

Build: `cargo build -p matplotlib-gx-core --features experimental-depth` passes with no
warnings, as do the default, `gpu`, `experimental-composite` and `--all-features`
builds. Library unit tests pass (96 passed, 16 hardware-gated). The timing matrix was
not rerun.

### Product A/B measurement (2026-11-14)

The experiment driver gained a `c0-instanced` arm: the same product depth route built
from a `RendererConfig` whose `instancing` field is `LineInstancing::On`.
`c0` and `c0-instanced` therefore differ only in the switch. Release build, 20 measured
frames after 3 warmup frames, median of the per-frame total.

| scene | image SHA-256 | Off p50 | On p50 | draws Off -> On |
|---|---|---|---|---|
| `short-n2000-transparent-static` | match | 9.09 ms | 2.29 ms | 80 000 -> 0 |
| `short-n5000-transparent-update` | match | 125.45 ms | 110.36 ms | 60 000 -> 0 |
| `mixed-barrier-sample` | match | 0.350 ms | 0.308 ms | 160 -> 40 |
| `overlap` | match | 0.316 ms | 0.266 ms | 96 -> 0 |
| `subpixel` | match | 0.314 ms | 0.261 ms | 96 -> 0 |
| `clip-change` | match | 0.457 ms | 0.498 ms | 96 -> 0 |
| `reorder` | match | 0.513 ms | 0.579 ms | 96 -> 0 |

Every scene is byte-identical between the two arms, including the mixed frame where a
legacy polyline and an instanced short line overlap. Encode time on
`short-n2000-transparent-static` drops from 0.735 ms to 0.057 ms; the remaining 2.29 ms
is descriptor packing plus the GPU wait, both unchanged by the switch.

The two small scenes that measure slower with the switch on (`clip-change`, `reorder`)
carry 96 draws total and sit inside run-to-run noise: their minimums are 0.381 ms vs
0.398 ms and 0.429 ms vs 0.407 ms, and the spread within one arm reaches 6.8 ms.

`mixed-barrier-sample` was added to the driver for this measurement. The frozen
`mixed-barrier` scene draws three adjacent bands, so its short line and its polyline
never overlap and the frame cannot detect a painter-order inversion. The sample scene
puts a 2-point short line over a 3-point polyline in the same band, which is the case
that would expose a wrong depth mapping.

The driver now hashes the product shader for product arms, so a `c0` and a
`c0-instanced` result report the same `identity.shader_hash` and the comparison is
checkable from the JSON alone.

### Constructor unification (2026-11-14)

Both renderers now take one config value, and the old arena argument is gone:

```rust
OffscreenRenderer::new(RendererConfig)
SurfaceRenderer::new(target, RendererConfig)
```

`RendererConfig` carries the canvas (`width`, `height`, `background_srgb8`),
`antialiasing`, `storage` (`StorageStrategy::PerLine` / `SharedArena`),
`transparent` (`TransparentStrategy`) and `instancing` (`LineInstancing`). `Default`
selects MSAA4, the shared arena, the composite transparent route and instancing off,
which is the behaviour the previous `new(options)` plus `new_with_arena(options, true)`
pair produced. `RendererConfig::new(width, height, background_srgb8)` keeps the common
case short.

`OffscreenRenderer::new_with_arena` and `SurfaceRenderer::new_with_arena` are deleted,
as is `RenderOptions`. `LineRenderer::new_with_arena` became `enable_arena(&device)`,
because the renderer now owns the choice through its config. The `set_instancing` and
`set_transparent_strategy` setters stay for mid-run diagnostics; the config is the
construction-time path.

Migrated call sites: every experiment binary and driver, `tests/unit/depth_route.rs`,
`tests/unit/gpu_curve.rs`, and the in-crate tests in `offscreen/` and `buffer_arena/`.
All five feature builds plus release compile with zero warnings, and the library suite
reports 167 passed / 19 hardware-gated under `--all-features`.

The A/B was rerun through the config switch and reproduces the earlier result:
`short-n2000-transparent-static` is byte-identical with 80 000 draws dropping to 0 and
a 6.17 ms to 2.16 ms median, and `mixed-barrier-sample` is byte-identical with 80 draws
dropping to 20.
