# C04 order + clip cross-module preparation

Status: **UNRUN**. This directory contains compile-checked sources and neutral
scene inputs. No test, GPU pass, official render, benchmark or acceptance run was
executed for C04.

## Layout

| Path | Role |
| --- | --- |
| `Cargo.toml` | Standalone package name `matplotlib-gx-core` so the spec's `use matplotlib_gx_core::...` resolves. Not a workspace member. |
| `src/lib.rs` | Includes `src-core/gx-engine/src/draw/mod.rs` by `#[path]`, so the spec compiles against the real `draw::{order,frame,clip}` declarations. |
| `scenes/order-clip-scenes.json` | Neutral inputs: frame size, artist slot/kind/zorder/insertion/style/points/clip, expected order, expected action per slot, ROI and blank invariants, typed-error paths. |
| `reference/agg_clip_reference.py` | Official Agg entry. Records the exact `gc.cliprect` Matplotlib hands to `RendererAgg::set_clipbox` and derives the integer box. Writes no image. |

The spec file itself lives at `tests/unit/c04_order_clip.rs` because it must ship
with the product tests once the owner registers a `[[test]]` target.

## Commands

```bash
# compile and lint the spec against the real draw modules
cd experiments/2026-11-12-c04-order-clip
cargo check --tests --offline
cargo clippy --tests --offline -- -D warnings
rustfmt --edition 2024 --check src/lib.rs

# official reference, only after the owner allows execution
cd ../..
MPLCONFIGDIR=output/c04-order-clip/mpl .venv-baseline/Scripts/python.exe \
  experiments/2026-11-12-c04-order-clip/reference/agg_clip_reference.py \
  experiments/2026-11-12-c04-order-clip/scenes/order-clip-scenes.json \
  --out output/c04-order-clip/reference.json
```

`cargo test` is deliberately absent: this round prepares entry points and
scenes, it does not run them.

## Why the scenes are neutral

Every scene fixes physical pixels before either implementation runs. Artist
points and clip rectangles are display pixels (origin bottom-left, `+y` up),
matching `Artist.get_transform()` output; the frame is physical pixels (origin
top-left, `+y` down); every expected scissor is `[x, y, width, height]` with
half-open bounds `[x, x+width) x [y, y+height)`. The official entry maps the same
display pixels through `figure.transFigure`, so neither side rescales or
re-derives a rectangle from DPI.

## Coverage map

| Scene | Requirement |
| --- | --- |
| `interleaved-line-path-line` | 1: kind interleave, equal and negative zorder, wrong group-by-kind is visible |
| `clip-requests-misaligned` | 2: misplaced, short and duplicated request lists produce typed errors |
| `small-unclipped-empty-rect` | 3: small, unclipped, empty, other rect; no inherited scissor |
| `filtered-requests` | 4: filtered items do not shift clip rows |
| `all-empty-frame-clears` | 5: all-empty frame still clears; no residue from the previous frame |
| `half-pixel-reversed-outside-thin` | 6: `.49/.5/.51`, reversed, outside, sub-pixel thin, DPI change |
| `stale-plan-across-frames` | 7: `TargetMismatch` on resize, `StaleSlot` on same-size reorder, generation pending |
| `wide-round-one-clip-per-artist` | 8: body, join and cap share one action for a wide Round stroke |

## Known gaps

- No image comparison exists. `blank_invariants` are prose contracts for the
  future acceptance task, not assertions.
- The official entry's integer box is derived from the published C++ body
  (`src/_backend_agg.h:1205`) because PyPI Matplotlib exposes no `set_clipbox`
  binding. `gc.cliprect` is observed from the real `Artist.draw` path.
- Scene 2, 4 and 7 report `NOT_COVERED` on the official side: they exercise
  typed errors, filtering and plan reuse, which Agg has no equivalent input for.
- MSAA is fixed at 4 samples. Sample-count dependence of the scissor edge is
  untested.
