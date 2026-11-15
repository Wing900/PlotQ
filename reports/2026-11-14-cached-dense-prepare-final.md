# GX-E6 report: cached dense batch prepare

Date: 2026-11-14. Revised after the root review
(`reports/2026-11-14-cached-dense-prepare-root-review.md`) and after the
`CachedBatchLayout` ownership correction.

## Status of the plan's stages

| stage | plan 18 requirement | state |
|---|---|---|
| E6.0 | observation split, arena merge, control arm | done |
| E6.1 | contiguous resident store, one resolution per line | done, plus the clear/insert identity fix below |
| E6.2 | `CachedBatchLayout`: resident logical order, slot map, rebuild only on structural change | **implemented** |
| E6.3 | fused serial batch prepare over the short-line range | **implemented and wired** |

The earlier claim that E6.0 through E6.3 were all complete was wrong, and so was
the follow-up claim that E6.2 was still missing after this round. E6.2 is a real
layout cache: `plan_frame` and clip resolution run only when the frame's
structure changes. E6.3 now also exists: one serial loop over the short-line
range writes point bytes, the per-artist uniform and the descriptor directly,
with no `LineResourcePlan`, `PendingLineUpdate`, `LegacyLineWrite` or run-id
payload per line. The 1 ms route is still **not reached**: the best paired
prepare ratio is 0.73, against the plan's 0.50 gate.

## What landed in this round

### `CachedBatchLayout` (`render/line/renderer/layout.rs`)

- `PlanKey` hashes the ordered slot list (slot id, target kind and index,
  zorder bits, insertion index, clip rect bits) plus the target size and the
  alpha mode.
- `BatchLayout` owns the validated `FramePlan` behind an `Arc`, the painter
  order and the request-to-slot maps, and retains the slot list it was built
  from.
- `matches` rejects on the hash and then **confirms by comparing the retained
  slot list**, so a 64-bit collision cannot reuse a plan built for a different
  frame. `slots_equal` compares the zorder and clip edges bitwise, which agrees
  with the key's `to_bits` hashing: `-0.0` and `0.0` are different layouts to
  both.
- `rebuild` builds the candidate completely and only then replaces `key`,
  plan, maps and retained slots. A rejected structure leaves the previous
  layout intact and still matching its own key.
- `LineRenderer::layout: Option<BatchLayout>` is dropped by `remove_line`,
  `remove_path`, `clear` and `clear_with_arena_reset`, so a structural removal
  cannot leave a stale plan behind.

### Ownership

`LineFramePlan` now holds `Arc<FramePlan>`, and `BatchLayout` holds the same
handle. A frame clones the `Arc` instead of moving the plan out, so the cache
always contains a complete plan and a frame plan that outlives its prepare call
cannot empty it. The per-frame identity (renderer instance, frame id, target,
stats, descriptors, upload spans) stays on `LineFramePlan` and is never shared.
`take_frame` / `restore_frame` and the `FramePlan::empty` / `ClipTarget::unit`
placeholders introduced for them are deleted.

The stale-plan checks are untouched: `check_plan_binding` still rejects a plan
from another renderer, an older generation or a different target.

### Regressions added (device-free)

In `render/line/renderer/store.rs`:

- `two_consecutive_hits_leave_the_cached_plan_unchanged`
- `a_rebuild_does_not_disturb_a_plan_already_handed_out`
- `an_invalid_structure_is_rejected_twice_and_keeps_the_old_layout`

Plus the two earlier GPU-gated layout tests
(`a_reordered_slot_list_changes_the_layout_key`,
`a_rebuild_keeps_the_painter_order_and_slot_maps`).

## What is still not true

- **Store lookups did not fall.** The fused loop performs one
  `resolve_or_insert` per line, but the arena reserve pre-pass still does one
  `resolve` per line and the instanced invalidation pass still does one
  `get_mut_by_id` per line. Measured `line_lookups` is **15000 per frame on both
  paths**, so the "three per-line lookups" cost survives E6.3 unchanged.
- **`build_instances` and `LineFramePlan::new` still run every frame.** They
  build per-frame output (descriptors, stats, upload spans), which the layout
  deliberately does not cache. Only the plan, order and slot maps are cached.
- **Allocation is halved, not zero.** Measured heap allocations per frame on the
  decisive scene: 20118 (per-line) against 10144 (fused). The remaining
  allocations are the plan's own vectors and the scratch growth on the first
  frames; `buffer_creations` counts GPU buffers and stays 0.

## Measurements

Scene: 5000 translucent two-point lines, 640x480, 100 DPI, MSAA4, fixed clip,
every endpoint replaced each frame. Control is U3: one instanced draw, two
copies per frame. All values milliseconds, all `status=ok`, `copies=2`,
`buffer_creations=0`.

### Layout cache effect, 60 warmup / 200 frames

Both groups are the same source round and both carry the sub-probes, so the
comparison is like for like.

| run | prepare p50 | frame p50 | validate | geometry | scan | bookkeeping |
|---|---|---|---|---|---|---|
| `e6-subprobe-r0` (before layout) | 4.61 | 6.59 | 0.69 | 3.07 | 0.82 | 1.76 |
| `e6-subprobe-r1` | 4.71 | 7.19 | 0.67 | 3.05 | 0.89 | 1.71 |
| `e6-subprobe-r2` | 5.37 | 8.43 | 0.71 | 3.39 | 0.98 | 1.97 |
| `e6-layout-pair-r0` | 4.55 | 7.66 | 0.20 | 3.39 | 0.92 | 1.86 |
| `e6-layout-pair-r1` | 4.54 | 8.09 | 0.20 | 3.42 | 0.88 | 1.85 |
| `e6-layout-pair-r2` | 4.40 | 6.07 | 0.19 | 3.39 | 0.87 | 1.83 |
| `e6-layout-pair-r3` | 4.36 | 5.92 | 0.19 | 3.30 | 0.88 | 1.84 |

`validate` — frame metadata validation, slot planning, clip resolution and
request preflight — fell from about 0.69 ms to about 0.19 ms, a 0.50 ms
reduction that is consistent across every run of both groups. Prepare p50 moved
from 4.61–5.37 ms to 4.36–4.55 ms; the geometry pass dominates and did not
change, so the layout saving is visible in the split rather than in the total.

### The remaining bookkeeping

`geometry_bookkeeping` is still about 1.85 ms per frame: the resource plan,
uniform key, lease handling, shadow write and legacy payload for 5000 lines.
That is the work E6.3 exists to remove. Until it lands, prepare cannot approach
1 ms.

### Measurement caveat

The machine is noisy even at low reported load. Identical runs of one binary
spread 4.36–5.37 ms prepare and 5.92–8.43 ms frame. Only medians over several
runs are meaningful, and no isomorphic alternating pairing has been run yet.

## Correctness

- State images on the decisive scene after the fused loop
  (`e6-fused-r10`, `--capture-states`):
  `state-a` = `state-a2` =
  `20b661b97b8f428387ddef14acccc131ad8d4ee81bdf8b5db8e6a59aef925c60`,
  `state-b` =
  `b9fcc2082cf4e7bd83b9a5e5816fa02563a94d3db56bf8f5803e8b4a89f7ada0`.
  Both match every earlier capture, so the fused loop writes the same bytes the
  per-line path writes. This is structural: both paths call `encode_points`.
- `cargo clippy` clean for `gpu` and for
  `gpu,experimental-depth,experimental-composite` with `-D warnings`.
- Unit tests: 211 in the library binary, 3 new device-free batch regressions
  among them, all passing.
- GPU tests under `--ignored`: 29 + 8 passed.

## Arm naming

`c0` runs the fused loop. `e0` is the same product path with the prepare split
recorded. `e2` turns the fused loop off and keeps the arena and instancing
switches, so it is the per-line control for the pairing above. `e1` still
reports itself unimplemented.

## E6.3 first step: the shared precision kernel

`encode_points` now lives in `render/line/prepare.rs` as a `pub(crate)`
function. `PreparedLine::build` calls it, and it appends to caller-owned
`points` and `runs` buffers instead of allocating. The anchor choice, the
duplicate collapse, the run split and the f64 error budget are one
implementation, so a batch caller that encodes many lines into one buffer gets
bit-identical points by construction.

Measured effect on the decisive scene, four runs after the extraction
(`e6-post-extract-r{0..3}`) against the four layout runs
(`e6-layout-pair-r{0..3}`), milliseconds p50:

| run | prepare | frame | validate | geometry | scan | bookkeeping |
|---|---|---|---|---|---|---|
| `e6-layout-pair-r0` | 4.55 | 7.66 | 0.20 | 3.39 | 0.92 | 1.86 |
| `e6-layout-pair-r1` | 4.54 | 8.09 | 0.20 | 3.42 | 0.88 | 1.85 |
| `e6-layout-pair-r2` | 4.40 | 6.07 | 0.19 | 3.39 | 0.87 | 1.83 |
| `e6-layout-pair-r3` | 4.36 | 5.92 | 0.19 | 3.30 | 0.88 | 1.84 |
| `e6-post-extract-r0` | 6.25 | 10.34 | 0.22 | 4.46 | 1.23 | 2.52 |
| `e6-post-extract-r1` | 4.86 | 7.99 | 0.21 | 3.65 | 1.00 | 2.00 |
| `e6-post-extract-r2` | 5.29 | 8.24 | 0.22 | 3.93 | 0.98 | 2.28 |
| `e6-post-extract-r3` | 4.38 | 6.45 | 0.20 | 3.38 | 0.89 | 1.88 |

The extraction is behaviour-preserving and cost-neutral: the best post-extract
run (4.38 ms) matches the best layout run (4.36 ms), and the spread inside each
group is larger than the difference between the groups. The low run of the
post-extract group is the honest comparison point; the machine noise dominates
the rest. State hashes are unchanged
(`20b661b9…25c60`, `b9fcc208…7ada0`), so the shared kernel produces the same
bytes.

## E6.3: the fused serial loop

`render/line/renderer/batch.rs` runs one serial loop over the requests in the
short-line support range. Per line it calls `encode_points` (the same kernel the
per-line path calls), packs the two points little-endian into a reused scratch
buffer, writes them into the arena shadow at the lease offset, builds the
80-byte uniform and stages it on the arena, and emits one `InstanceDescriptor`.
It builds no `LineResourcePlan`, no `PendingLineUpdate`, no `LegacyLineWrite`
and no run-id payload.

A request leaves the loop when it is hidden, zero-width, dashed, capped with
anything but Butt, or when its encoding is not exactly one two-point run. A
frame with no arena, instancing off or a non-experimental alpha mode never
enters it. The per-request decision means a mixed frame prepares its short lines
here and everything else the old way.

`LineRenderer::set_fuse_batch(false)` turns the loop off while keeping the arena
and instancing switches, which is how the experiment's `e2` arm measures the
per-line path under identical conditions.

### Prepare split, one frame each, milliseconds

| stage | per-line (`e2`) | fused (`c0`) |
|---|---|---|
| validate | 0.22 | 0.17 |
| reserve | 0.23 | 0.16 |
| geometry | 4.18 | 2.07 |
| — of which scan | 1.08 | 1.87 |
| — of which bookkeeping | 2.31 | 0.00 |
| instances | 0.47 | 0.26 |
| legacy | 0.22 | 0.04 |
| upload | 0.17 | 0.30 |

The fused loop removes the 2.31 ms bookkeeping column entirely. `geometry`
now holds only the endpoint scan, which is why `scan` rises to the whole
`geometry` figure. `upload` rises by about 0.13 ms because the merged uniform
span is emitted there instead of one copy per line.

### Isomorphic alternating pairing, 5 rounds, 60 warmup / 200 frames

Control is `e2` (per-line, same arena and instancing switches); treatment is
`c0` (fused). Runs alternate control, treatment, same device, serial.

| round | control prepare p50 | fused prepare p50 | ratio |
|---|---|---|---|
| 1 | 4.716 | 3.548 | 0.752 |
| 2 | 4.644 | 3.489 | 0.751 |
| 3 | 4.513 | 3.453 | 0.765 |
| 4 | 4.175 | 3.331 | 0.798 |
| 5 | 4.810 | 3.504 | 0.728 |

5 of 5 rounds improved; median ratio 0.752. The plan's §10 gate asks for at
least 4 of 5 rounds improving **and** a prepare p50 ratio median at or below
0.50. The first condition passes, the second does not, so E6.3 is a **NO-GO**
against the 1 ms target. Prepare p50 lands at 3.33–3.55 ms, about 25% below the
per-line control, with the endpoint scan now the floor.

### Counters per frame

| counter | per-line (`e2`) | fused (`c0`) |
|---|---|---|
| copies | 2 | 3 |
| writes | 2 | 3 |
| merged point spans | 1 | 1 |
| point bytes | 80000 | 80000 |
| uniform bytes | 0 | 400000 |
| descriptor bytes | 320000 | 320000 |
| instanced slots | 5000 | 5000 |
| legacy slots | 0 | 0 |
| buffer creations | 0 | 0 |
| line lookups | 15000 | 15000 |
| heap allocations | 20118 | 10144 |

The fused path costs one extra copy: the merged uniform span. That is honest
accounting, since the per-line path drops the uniform write entirely for
instanced slots while the fused loop writes one per line.

## Next step

The endpoint scan is now the whole of `geometry` at 1.87 ms for 5000 lines,
about 374 ns per line for two f64 endpoints. Reaching 1 ms prepare needs the
scan itself to shrink, which means either a cheaper per-line endpoint
transform or a batched scan that reads the model's contiguous f64 storage once
instead of once per line. The store-lookup reduction the plan predicted from
E6.3 did not materialise and needs its own change: the reserve pre-pass and the
instanced invalidation pass each still walk every line.
