//! Axis-aligned rectangle clipping for the ordered draw pass (C04).
//!
//! Matplotlib clips every Artist against `gc.cliprect` in device pixels. Agg
//! turns that rectangle into an integer box in its own bottom-left raster
//! space and clips geometry against it
//! (`RendererAgg::set_clipbox`, `src/_backend_agg.h:1205`, and
//! `rasterizer_sl_*::clip_box`, `extern/agg24-svn/include/agg_rasterizer_sl_clip.h:129`).
//! This module reproduces that rectangle conversion for wgpu, which clips
//! fragments with `wgpu::RenderPass::set_scissor_rect` instead of clipping
//! geometry.
//!
//! The module is a pure state resolver. It owns no GPU state, never begins a
//! render pass, uploads no buffer, touches no shader and iterates no points.
//! One [`ClipOutcome`] is produced per frame slot and the outer pass applies it
//! before encoding that slot's draws. The stroke algorithm is untouched: no
//! CPU clipping, no polyline rebuild, no extra draw call.
//!
//! # Coordinate spaces and units
//!
//! | value | space | origin | unit | type |
//! |---|---|---|---|---|
//! | [`ClipRect`] | PlotQ display space | bottom-left, y up | physical pixels, already scaled by DPI | `f64` |
//! | [`ClipTarget`] | render target | top-left row 0 | physical pixels | `u32` |
//! | [`ScissorRect`] | wgpu framebuffer space | top-left, y down | pixel indices | `u32` |
//!
//! PlotQ display coordinates are the ones documented by the render module:
//! bottom-left origin, `[0, width] x [0, height]` in physical pixels, the same
//! space the line shader consumes.
//! The clip module performs the only conversion:
//!
//! ```text
//! left   = clip.min_x
//! right  = clip.max_x
//! top    = target.height - clip.max_y
//! bottom = target.height - clip.min_y
//! ```
//!
//! Both `target.height` and the display edges are exact `f64` values, so the
//! flip introduces no error. No DPI factor is accepted or applied here: the
//! rect must already be the solved physical-pixel rectangle. Supplying a
//! point-space or DPI-scaled rect is a caller error that no API in this module
//! can compensate for; a second multiplication shows up as a rect that is
//! `dpi/72` times too large in the image comparison.
//!
//! # Pixel edge rules (Agg parity)
//!
//! Agg rounds each clip edge with `floor(v + 0.5)` after the y flip and clamps
//! the result to the target (`max(..., 0)`, `min(..., width|height)`). PlotQ uses
//! the same formula on the top-left edges and clamps to `[0, width]` /
//! `[0, height]`. `f64::round` is deliberately not used: it rounds halves away
//! from zero, Agg rounds halves up.
//!
//! Intersecting with the canvas before rounding equals Agg's round-then-clamp
//! order because the canvas bounds are integers; both yield the same integer
//! box. Each edge can move by at most 0.5 px and each size by at most 1 px
//! relative to the exact rectangle. The integer box itself is identical to the
//! box Agg would clip against, so the remaining difference is coverage, not
//! geometry: Agg computes exact area coverage inside its box with its own AA,
//! while a scissor keeps or discards whole samples (1 sample without MSAA, 4
//! samples with MSAA 4x). Boundary pixels therefore may differ, interior and
//! exterior pixels cannot.
//!
//! A sub-pixel rectangle is *not* re-solved or snapped differently. Whether
//! nearest rounding is enough to match a given image baseline, or whether the
//! boundary needs outward rounding or an analytic clip, is an open design
//! question with its own evidence requirements; see
//! `tmp/c04-clip/SUBPIXEL.md`.
//!
//! # Outcomes and pass state
//!
//! Every ordered slot resolves to exactly one of three outcomes:
//!
//! - [`ClipOutcome::Unclipped`]: no clip was requested. The pass must set the
//!   full-target scissor, because a scissor rect persists across draws after
//!   the first `wgpu::RenderPass::set_scissor_rect` call.
//! - [`ClipOutcome::Empty`]: the rect has no visible area. The slot's draws
//!   must be skipped. Empty never means "restore full scissor" and never
//!   becomes a zero-sized scissor.
//! - [`ClipOutcome::Scissor`]: an integer rect inside the target.
//!
//! [`ClipOutcome::action`] encodes those rules as a plain enum so the encoder
//! cannot invert them by accident. One slot is one drawable, and its segment,
//! join, cap, dash and curve sub-passes share the single outcome: the scissor
//! is set once before the slot's first draw and is not changed inside it.
//!
//! [`ClipPlan::action_for_slot`] also takes the slot id the encoder is about to
//! draw and rejects a plan whose slot at that position differs
//! ([`ClipError::StaleSlot`]). Use it when the ordered slot list and the plan
//! travel separately: reordering a same-size frame then cannot silently pair
//! one Artist's draws with another Artist's clip. A structure that owns both,
//! such as `draw::frame::FramePlan`, uses [`ClipPlan::action`].
//!
//! # Degenerate input
//!
//! - Reversed edges (`x0 > x1` or `y0 > y1`) are normalised by swapping, the
//!   same operation as `agg::rect_base::normalize`. Inverted axes produce
//!   reversed rectangles legitimately.
//! - Zero width or height resolves to [`ClipOutcome::Empty`]. wgpu-core 30.0.1
//!   only validates `x + width <= target width` and `y + height <= target
//!   height`, so a zero-extent scissor is backend-dependent; this contract
//!   never emits one.
//! - NaN and infinities are rejected with [`ClipError::NonFiniteEdge`]. Agg
//!   has no such check: it converts through a C integer cast, where a
//!   non-representable value is undefined. Rejection is an intentional,
//!   documented divergence.
//! - A zero-sized target is rejected by [`ClipTarget::new`]; the renderer
//!   already refuses a zero-sized target before any pass exists.
//! - Coordinates outside `u32` (for example `1e300`) are clamped in `f64`
//!   before any integer conversion, so `right <= width` and `x + width` cannot
//!   overflow. Saturating float-to-int casts are never relied on.
//! - Matplotlib encodes "no clip" as the all-zero rectangle sentinel. PlotQ uses
//!   `Option::None` instead: an all-zero rect is a real, empty rectangle at the
//!   origin. Copying the sentinel would silently unclip artists.
//!
//! # Lifetime and invalidation
//!
//! [`resolve_clip`] is O(n) in drawables with no GPU work and no point
//! iteration. Resolve once per target size, ordered slot list or clip-rect
//! change; the result is stable across frames that reuse the same inputs. A
//! plan stores the target it was solved for, so applying it to a resized
//! target returns [`ClipError::TargetMismatch`] rather than silently using
//! stale pixel bounds. It also stores the ordered slot list, so
//! [`ClipPlan::action_for_slot`] reports a reordered frame at the same size as
//! [`ClipError::StaleSlot`]. New clip data for an unchanged order is not
//! detectable here; the frame owner's generation check covers it. After a
//! resize or DPI change the layout must recompute the physical rect exactly
//! once and the plan must be rebuilt.
//!
//! # Out of scope
//!
//! Arbitrary path clipping, rotated or curved clip paths, stencil masks,
//! depth/3D clipping and per-primitive clip stacks. A rectangle scissor cannot
//! represent them; they need their own contract and evidence.

mod error;
mod plan;
mod rect;
mod resolve;
mod scissor;
mod target;

pub use error::{ClipEdge, ClipError};
pub use plan::{ClipPlan, ClipRequest};
pub use rect::ClipRect;
pub use resolve::resolve_clip;
pub use scissor::{ClipOutcome, ScissorAction, ScissorRect};
pub use target::ClipTarget;
