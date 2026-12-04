//! Device-independent assembly of one linear Axes (C05 first slice).
//!
//! The module turns a validated physical-pixel Axes rectangle, two finite
//! nonzero linear view intervals, explicit tick configurations and a DPI into
//! display primitives:
//!
//! ```text
//! Canvas + AxesRect + AxisRange (x, y) + AxisConfig (x, y)
//!                       ↓  AxesRequest::new  (validation, pt -> px once)
//!                  validated request
//!                       ↓  solve_axes
//!   MaxNLocator (shared) → ScalarFormatter (shared)
//!                       ↓
//!   four spines, bottom/left major tick segments,
//!   label strings, label anchors + ha/va, offset text
//! ```
//!
//! # Scope of this slice
//!
//! Implemented: the four spines on the rectangle edges, bottom and left major
//! tick marks, tick label strings from the shared scalar formatter, label
//! anchors with horizontal/vertical alignment, the formatter offset string,
//! and resolved pixel styles.
//!
//! Explicitly absent: top/right tick marks, minor ticks, grid lines, glyph
//! rasterization, font-driven tick spacing, automatic layout, offset-text
//! placement, log/3D scales and any GPU or renderer integration. Text is
//! reported as strings plus anchors; glyph metrics belong to the text stage.
//!
//! # Coordinate spaces and units
//!
//! | value | space | origin | unit |
//! |---|---|---|---|
//! | [`Canvas`] | render target | top-left, `u32` | physical pixels |
//! | [`AxesRequest`] limits | data | caller order, may be reversed | data units |
//! | [`AxesRect`], [`DisplayPoint`], [`DisplaySegment`] | PlotQ display | bottom-left, `+y` up | `f64` physical pixels |
//!
//! The DPR is folded into [`Canvas::dpi`] and applied exactly once, when the
//! request converts point-space lengths with `pt * dpi / 72`. No solver or
//! placement function scales by DPI again, and no axis anchor is computed in
//! `f32`. The data-to-display mapping reuses [`crate::solve::LinearTransform`].
//!
//! # Parity notes (Matplotlib 3.11.2)
//!
//! - Spines stay on the rectangle edges: `Spine.linear_spine` plus
//!   `Spine.get_spine_transform` with `position=('outward', 0)`. Endpoint order
//!   follows `Spine._adjust_location`, which walks the view interval in caller
//!   order; the first endpoint always lands on the low display edge of the
//!   rectangle, so the four corners are covered for reversed views too.
//! - Tick marks are the tick-line markers scaled by the tick length in pixels
//!   (`lines.py` marker size, `Tick._apply_tickdir`): `out` spans the full
//!   length outward, `in` the full length inward, `inout` half either way.
//!   A zero tick length is a supported degenerate tick: the mark collapses to
//!   the spine point and the label pad still applies. Negative and non-finite
//!   lengths are rejected; zero is never replaced by a default length.
//! - The label pad is `pad_pt + tick_length * outward_fraction`, matching
//!   `Tick._pad` and `Tick.get_tick_padding`. The alignment pairs come from
//!   `Axes.get_xaxis_text1_transform` and `get_yaxis_text1_transform`:
//!   x labels are `(center, top)`, y labels are `(right, center_baseline)`.
//! - Every located tick is kept. `drawn` applies `Axis._update_ticks` with the
//!   linear scale's identity transform and `_interval_contains_close`'s
//!   `rtol = 1e-10`, so a location just outside the view is marked undrawn
//!   rather than deleted or clamped.
//! - Locator and formatter are the existing `MaxNLocator::new(nbins)` and
//!   `ScalarFormatter` implementations; this module never re-implements them.
//!   Locator defaults are the module defaults (`integer = false`,
//!   `symmetric = false`, `prune = None`, `min_n_ticks = 2`). Every formatter
//!   switch in [`LabelStyle`] is explicit and forwarded unchanged: offset
//!   mode, scientific, power limits, offset threshold and Unicode minus.
//!
//! The identity and license of the reference source are recorded in
//! `tmp/c05-parallel/a/interface.md`; the implementation does not copy
//! Matplotlib Python code.
//!
//! # Cost
//!
//! One request validation, one locator pass, one formatter pass and O(tick)
//! mapping and assembly per axis, on view/limits/config changes. Tick labels
//! are formatter output cloned once into the solution. This work stays off the
//! per-point curve path; it does not cancel any existing CPU cost.
//!
//! # Validation boundary
//!
//! [`AxesRequest::new`] rejects an empty canvas, a non-finite or non-positive
//! DPI, an invalid or out-of-canvas rectangle, a zero view span, invalid style
//! lengths/font size, formatter settings outside the shared formatter's range
//! and an out-of-range bin count. See [`AxesError`] for the typed reasons.
pub use super::axis::{AxisRange, OffsetMode};

#[cfg(feature = "text")]
mod chart;
mod display;
mod error;
#[cfg(feature = "text")]
pub mod layout;
mod placement;
mod request;
mod solution;
mod solve;

#[cfg(feature = "text")]
pub use chart::{
    AxisNameSlot, ChartAxisLayout, ChartLayout, LaidOutTick, OffsetTextSlot, TickKey,
    TickVisibility, TitleSlot,
};
pub use display::{DisplayPoint, DisplaySegment};
pub use error::AxesError;
pub use request::{
    AxesRect, AxesRequest, AxisConfig, AxisName, Canvas, LabelStyle, TickDirection, TickStyle,
    YLabelSide,
};
pub use solution::{
    AxesSolution, AxisSolution, HorizontalAlign, OffsetText, ResolvedLabelStyle, ResolvedTickStyle,
    SpineGeometry, SpineSide, Spines, TickGeometry, TickSolution, VerticalAlign,
};
pub use solve::solve_axes;
