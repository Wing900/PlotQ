# C04 upload batching experiment

Standalone reproduction of the product's frame upload protocol, used to isolate
the small-copy bottleneck of the C04 short-line update path and to measure two
bulk-copy strategies against it.

Product identity this package was written against:

| Item | Value |
|---|---|
| Product HEAD | `e9d2784f78d92d60a2406503692b4b8808f653bb` |
| `render/upload/mod.rs` sha256 (first 16) | `b68b9d6f03dadccc` |
| `render/upload/budget.rs` sha256 (first 16) | `f8c06422a8038100` |
| `render/upload/transaction.rs` sha256 (first 16) | `a4a697f3c9733cb0` |

## Arms

| Arm | What it does |
|---|---|
| `u0` | One `copy_buffer_to_buffer` per recorded write, in write order. Reproduces `FrameUploads::write` + `encode_slot`. |
| `u1` | Analysis only. Walks consecutive U0 spans and reports which pairs could legally merge and why the rest cannot. Issues no copies. |
| `u2` | Resolves writes per target buffer into final non-overlapping segments (last write wins), then packs neighbours into ranges. A gap is covered only when the caller declares an `OwnedRange` for it. |

## Byte layout

Mirrors `src-core/plotq-core/src/render/buffer_arena/mod.rs`:

- `LineArena::acquire` rounds **each lease** to `POINT_ALIGN = 4` points
  (`buffer_arena/mod.rs:268`), so a 2-point line reserves 4 points: 16 bytes of
  payload at `point_offset * 8`, then a 16-byte hole before the next lease;
- run_ids: `point_offset * 4`, same point range, 8-byte hole per line;
- uniforms: `slot * 256`, 80 bytes payload, 176-byte hole;
- descriptors: `index * 64`, written as one contiguous block.

Lease offsets come from a reproduction of `take_range` (first-fit free list,
then bump) and `coalesce_free_ranges` (merge plus tail rewind). Three layouts
are available: `contiguous`, `fragmented`, `regrown`.

## Byte accounting

Four separate numbers, never collapsed:

| field | meaning |
|---|---|
| `requested_bytes` | sum of the original write lengths |
| `effective_bytes` | size of the union of written destination ranges |
| `fill_bytes` | bytes a copy covers that no write asked for |
| `arena_bytes` | bytes actually staged |

`arena_bytes == effective_bytes + fill_bytes` is asserted by a unit test.

## Hole ownership

A gap is covered only when the caller declares an `OwnedRange`:

- `KnownContent` carries the exact bytes to write there;
- `AllocationPadding` means the range is reserved by this frame's own lease and
  may be zeroed.

Every arm uses `KnownContent`, because a lease tail holds the previous frame's
bytes and zeroing it changes the image. An undeclared gap splits the range.

Correctness checks start from a non-zero prior frame, so a silently zero-filled
hole fails the comparison.

## Deviations from the product

1. The staging slot is not recycled through `map_buffer_on_submit`. The
   experiment maps and unmaps synchronously and waits outside the timed
   endpoints, so the pool never holds more than one submitted slot.
2. `reissue` / `abort_frame` / `commit` token bookkeeping is reduced to an open
   flag plus a frame id, because the experiment drives one frame at a time.
3. The `Queue::write_buffer` fallback is issued exactly as the product does, but
   driver-side staging is not modelled.

The reproduction explains the *shape* of the cost (copies per frame, staged
bytes, extra coverage). End-to-end timing authority stays with the product A/B
table in `reports/2026-11-14-c04-upload-batching.md`.

## Timing semantics

- `encode` covers staging fill and copy encoding.
- `submit` covers the `queue.submit` call only.
- `wait` covers the blocking completion poll. It is a host-side block and is
  never reported as GPU execution time.
- `total` covers the whole arm.
- Device and buffer creation happen once per run and are reported as `setup_us`
  outside the timed endpoints.

## Build and check

```bash
CARGO_TARGET_DIR=<repo>/output/build/c04-update-b \
  cargo build --release --manifest-path experiments/2026-11-14-c04-upload-batching/Cargo.toml
cargo fmt --manifest-path experiments/2026-11-14-c04-upload-batching/Cargo.toml -- --check
CARGO_TARGET_DIR=<repo>/output/build/c04-update-b \
  cargo clippy --manifest-path experiments/2026-11-14-c04-upload-batching/Cargo.toml --all-targets -- -D warnings
CARGO_TARGET_DIR=<repo>/output/build/c04-update-b \
  cargo test --manifest-path experiments/2026-11-14-c04-upload-batching/Cargo.toml
```

## Run

Host-only planning, no device:

```bash
c04-upload-batching --matrix
```

Device sampling (requires explicit execution authorization):

```bash
c04-upload-batching --scene 5000:dense:sequential:contiguous \
  --scene 5000:sparse10:sequential:contiguous --arms compare \
  --warmup 3 --frames 20 --device-check
```

Trace-driven planning, no device:

```bash
c04-upload-batching --scene 5000:dense:sequential:contiguous \
  --emit-trace frame.json
c04-upload-batching --trace frame.json --arms compare
```

## Trace input

`--trace <path>` plans from a recorded frame instead of the lease model. Two
formats are accepted and detected by document shape:

| Format | Producer | Shape |
|---|---|---|
| experiment | `--emit-trace <path>` | `frames[]` with payload seeds or hex |
| product | `short-line-instancing --trace` | one frame, `entries[]` with `source` and `payload_hex` |

The experiment format carries the lease each write belongs to, the payload
(exact bytes, deterministic filler, or digest only), and any range the frame may
overwrite outside its writes with the byte source spelled out.

The product format carries no lease ranges, so the converter rebuilds them from
the recorded geometry: a lease is the `POINT_ALIGN`-aligned span that starts at
a point write and covers the run-id write of the same line. Lease tails are then
declared as `prior_frame` ownership, which is what lets U2 cover the 16-byte
point hole and the 8-byte run-id hole per line.

Uniform slot interiors (176 bytes of every 256-byte slot) stay unowned: the
product trace carries only the 80-byte payload, and the remaining bytes belong
to whichever frame wrote them last. A merged uniform range therefore splits at
every slot boundary, which is why the product trace does not reduce uniform
copies.

Byte comparison runs only when every payload is reproducible. A digest-only
payload or a prior-frame ownership declaration disables it, and the report says
why rather than substituting guessed bytes. A converted product trace always
declares prior-frame ownership, so its run reports copy and byte counts and
leaves the byte comparison to the device check.

## Timing endpoints

| endpoint | covers |
|---|---|
| `plan` | segment resolution and range packing (planner CPU) |
| `encode` | staging fill, encoder creation, copy encoding |
| `finish` | `encoder.finish()` |
| `submit` | `queue.submit` call |
| `wait` | blocking completion poll: a host block, not GPU time |
| `total` | whole arm |

## Run status

Device sampling is **NOT_RUN**. Only the host planning matrix, the unit tests and
the product-trace conversion on a recorded-shape fixture have been executed.

The product's own `--trace` recording has not been produced yet: the driver
command is ready-to-run and needs execution authorization.

The round-1 host matrix used a compact point layout and is kept as known
deviation evidence at
`tmp/c04-update-batching/b/archive/host-plan-matrix-round1-compact-layout.json`.
