//! Incremental axis layout (GX-T2).
//!
//! This module adds layout on top of the existing locator, formatter and axis
//! geometry. It answers the question the C05 slice could not: how much room do
//! the tick labels, axis names, title and offset text actually need, and which
//! labels still fit once that room is taken.
//!
//! ```text
//! available rect + view + styles
//!         ↓  LayoutKey            (every real input, no color, no curve data)
//!   invalidate table              (which of six states is stale)
//!         ↓  convergence cycle    (at most three rounds)
//!   TickSet → FormattedLabels → TextMetrics → Margins → Placements → Visibility
//!         ↓
//!   plot rectangle + margins + visibility mask + revisions
//! ```
//!
//! # What this module owns
//!
//! - The six derived states and their independent revisions ([`state`]).
//! - The invalidation table ([`dependencies`]).
//! - Rotated ink boxes and four-side margins ([`margins`]).
//! - Label collision and deterministic degradation ([`collision`]).
//! - The three-round loop ([`convergence`]).
//! - The resident layout and its counters ([`cache`]).
//!
//! # What this module never does
//!
//! It never creates a `FontSystem`, never touches wgpu, never shapes text and
//! never modifies the caller's data range. Labels are measured through
//! [`measure::LabelMeasurer`], which the production adapter implements on top
//! of the T1 text service.
//!
//! # Invalidation guarantees
//!
//! A stable frame recomputes nothing. A curve-data update with a fixed view
//! recomputes nothing, because curve data is not part of [`state::LayoutKey`].
//! A color change recomputes nothing for the same reason. Any change that does
//! reach the key invalidates exactly the states the table names, never all six
//! by default.

pub mod assembly;
pub mod axis_work;
pub mod cache;
pub mod chart_convergence;
pub mod collision;
pub mod convergence;
pub mod dependencies;
pub mod error;
pub mod margins;
pub mod measure;
pub mod product_cache;
pub mod state;
pub mod standard;

pub use assembly::{ChartLayoutSolver, ChartRequest, TickStepHint, layout_chart_once};
pub use axis_work::{AxisRoundWork, AxisText, label_box};
pub use cache::{AxisLayoutCache, LayoutCacheStats, LayoutCost, LayoutSolution, layout_once};
pub use chart_convergence::{ChartConvergenceOutcome, converge};
pub use collision::{HideReason, LabelBox, VisibilityMask};
pub use convergence::{
    CONVERGENCE_TOLERANCE_PX, ConvergenceOutcome, Degradation, MAX_ROUNDS, RoundWork,
};
pub use dependencies::{downstream, invalidate};
pub use error::LayoutError;
pub use margins::{Box2, MarginInputs, Margins, Side, rotated_ink_box, shrink};
pub use measure::{LabelMeasurer, LabelMetrics, MeasureError, MockMeasurer, ServiceMeasurer};
pub use product_cache::{ChartProductKey, ChartProductStats};
pub use state::{FormatterKey, LayoutKey, LayoutState, RecomputeCounts, StateRevisions};
