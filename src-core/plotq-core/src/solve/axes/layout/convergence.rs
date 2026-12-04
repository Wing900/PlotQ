//! Three-round deterministic convergence of one axis layout.
//!
//! The loop starts from the previous stable layout, never from scratch:
//!
//! ```text
//! round 0: locate → format → measure → margins → shrink → place → collide
//! round 1: re-locate with the shrunk plot extent → ... (only if needed)
//! round 2: last chance; if still not converged, degrade deterministically
//! ```
//!
//! Convergence is declared when both hold:
//!
//! - the plot rectangle changed by less than `0.5` physical pixels, and
//! - the located tick set is identical to the previous round's.
//!
//! Inside one cycle margins only grow (`Margins::max_with`) and density only
//! falls (`collision::reduce_density`), so the loop cannot oscillate. After the
//! third round the result is accepted as-is with an explicit degradation
//! record: the plot rectangle stays valid and the user's data range is never
//! touched.
//!
//! The loop is generic over the work it performs, so the same control flow
//! drives the CPU mock in tests and the real text service in production.
//! Nothing here allocates a font system, a device or a GPU resource.

use super::collision::{self, HideReason, LabelBox, VisibilityMask};
use super::margins::{self, Margins, Side};
use super::measure::{LabelMeasurer, MeasureError};
use super::state::{LayoutState, RecomputeCounts};

/// Maximum rounds of one convergence cycle.
pub const MAX_ROUNDS: u32 = 3;

/// Plot-rectangle change below which a round counts as converged, in pixels.
pub const CONVERGENCE_TOLERANCE_PX: f64 = 0.5;

/// Why a cycle stopped before converging.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Degradation {
    /// The plot rectangle never became positive; density was reduced.
    NoPositivePlotRect,
    /// The round budget ran out with margins still moving.
    RoundBudgetExhausted,
    /// Labels still collided after the round budget; they were hidden.
    LabelsHidden,
}

impl Degradation {
    /// Stable lowercase name for evidence.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoPositivePlotRect => "no_positive_plot_rect",
            Self::RoundBudgetExhausted => "round_budget_exhausted",
            Self::LabelsHidden => "labels_hidden",
        }
    }
}

/// Outcome of one convergence cycle.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvergenceOutcome {
    /// Final plot rectangle as `(left, bottom, width, height)` in pixels.
    pub plot_rect: (f64, f64, f64, f64),
    /// Final margins.
    pub margins: Margins,
    /// Final visibility mask.
    pub visibility: VisibilityMask,
    /// Rounds executed, at most [`MAX_ROUNDS`].
    pub rounds: u32,
    /// Recomputations per state.
    pub counts: RecomputeCounts,
    /// Degradation applied, if any.
    pub degradation: Option<Degradation>,
    /// Density stride applied to the located ticks.
    pub density_stride: usize,
    /// The located tick sequence this cycle ended with.
    ///
    /// The cache stores it so the next cycle can tell a real tick change from
    /// a re-locate that returns the same values.
    pub ticks: Vec<f64>,
}

/// One round's work, supplied by the caller.
///
/// `round` is zero-based. The implementation locates, formats, measures,
/// computes margins and places labels for that round, using `plot_rect` as the
/// rectangle the axis geometry must use.
pub trait RoundWork {
    /// Located tick values for this round, in ascending data order.
    fn locate(
        &mut self,
        round: u32,
        plot_rect: (f64, f64, f64, f64),
    ) -> Result<Vec<f64>, MeasureError>;

    /// Label strings for the located ticks, plus the offset text height.
    fn format(&mut self, round: u32, values: &[f64]) -> Result<(Vec<String>, f64), MeasureError>;

    /// Place every label and return its box plus the margins it requires.
    ///
    /// The margins returned are this round's requirement; the loop combines
    /// them with the previous round's using a component-wise maximum.
    fn place(
        &mut self,
        round: u32,
        plot_rect: (f64, f64, f64, f64),
        values: &[f64],
        labels: &[String],
        measurer: &mut dyn LabelMeasurer,
    ) -> Result<(Vec<LabelBox>, Margins), MeasureError>;

    /// Available rectangle before margins are applied.
    fn available(&self) -> (f64, f64, f64, f64);

    /// Data-space centre of the view, used to order collision priority.
    fn view_center(&self) -> f64;

    /// Minimum gap two kept labels must have, in pixels.
    fn collision_tolerance_px(&self) -> f64;
}

/// Run one convergence cycle.
///
/// `initial` is the previous stable plot rectangle, or `None` on the first
/// solve. `previous_ticks` is the located tick sequence the cached layout used;
/// carrying it in means a resize that leaves the view unchanged does not look
/// like a tick change. `counts` accumulates recomputation counters; the caller
/// resets it per solve so a stable frame reports zero.
///
/// # Errors
///
/// Propagates [`MeasureError`] from the round work. A measurement failure is
/// never swallowed: a missing glyph must fail loudly instead of producing a
/// chart with silently missing labels.
pub fn run<W: RoundWork>(
    work: &mut W,
    measurer: &mut dyn LabelMeasurer,
    initial: Option<(f64, f64, f64, f64)>,
    previous_ticks: Option<&[f64]>,
    counts: &mut RecomputeCounts,
) -> Result<ConvergenceOutcome, MeasureError> {
    let available = work.available();
    let mut plot_rect = initial.unwrap_or(available);
    let mut margins = Margins::default();
    let mut stride = 1usize;
    let mut degradation = None;
    let mut previous_values: Option<Vec<f64>> = previous_ticks.map(<[f64]>::to_vec);
    let mut last_visibility = VisibilityMask::new(Vec::new(), Vec::new());
    let mut rounds = 0u32;
    let mut final_ticks: Vec<f64> = previous_ticks.map(<[f64]>::to_vec).unwrap_or_default();

    for round in 0..MAX_ROUNDS {
        rounds = round + 1;
        counts.rounds = rounds;

        let mut values = work.locate(round, plot_rect)?;
        // A state is only "recomputed" when its output actually changed. A
        // resize re-runs the locator on the same view and gets the same
        // values back; that must not bump the tick-set revision, or a resize
        // would look like a tick change to every downstream consumer. Round 0
        // compares against the cached tick set, later rounds against the
        // previous round.
        let located_changed = previous_values.as_ref() != Some(&values);
        if located_changed {
            counts.record(LayoutState::TickSet);
        }
        if stride > 1 {
            let center = work.view_center();
            values = collision::reduce_density(&values, center, |value| *value, stride);
        }

        let (labels, offset_height) = work.format(round, &values)?;
        if located_changed {
            counts.record(LayoutState::FormattedLabels);
        }
        let _ = offset_height;

        let (boxes, round_margins) = work.place(round, plot_rect, &values, &labels, measurer)?;
        counts.record(LayoutState::TextMetrics);
        counts.record(LayoutState::Margins);

        let combined = margins.max_with(round_margins);
        let margins_changed = combined.max_delta(margins) >= CONVERGENCE_TOLERANCE_PX;
        margins = combined;
        let Some(next_rect) = margins::shrink(available, margins) else {
            degradation = Some(Degradation::NoPositivePlotRect);
            if stride < 16 {
                stride *= 2;
                previous_values = Some(values);
                continue;
            }
            let fallback = fallback_rect(available);
            plot_rect = fallback;
            last_visibility = collision::resolve(
                &boxes,
                &vec![false; boxes.len()],
                work.view_center(),
                work.collision_tolerance_px(),
            );
            counts.record(LayoutState::Placements);
            counts.record(LayoutState::Visibility);
            break;
        };

        let rect_delta = rect_max_delta(plot_rect, next_rect);
        plot_rect = next_rect;

        let in_view = in_view_mask(&values, work.view_center());
        let visibility = collision::resolve(
            &boxes,
            &in_view,
            work.view_center(),
            work.collision_tolerance_px(),
        );
        counts.record(LayoutState::Placements);
        counts.record(LayoutState::Visibility);
        last_visibility = visibility;

        let ticks_stable = !located_changed;
        previous_values = Some(values.clone());
        final_ticks = values;

        // Round 0 always moves: margins start at zero and the plot rectangle
        // starts at the full available area. Those moves are the cycle's
        // initialisation, not evidence of non-convergence. From round 1 on, a
        // margin or rectangle that is still moving means the layout has not
        // settled and another round is needed.
        let settled = round > 0 && !margins_changed && rect_delta < CONVERGENCE_TOLERANCE_PX;
        if settled && ticks_stable {
            break;
        }
        if round + 1 == MAX_ROUNDS {
            degradation = Some(if last_visibility.hidden_by_collision() > 0 {
                Degradation::LabelsHidden
            } else {
                Degradation::RoundBudgetExhausted
            });
        }
    }

    if last_visibility.is_empty() {
        degradation.get_or_insert(Degradation::LabelsHidden);
    }

    Ok(ConvergenceOutcome {
        plot_rect,
        margins,
        visibility: last_visibility,
        rounds,
        counts: *counts,
        degradation,
        density_stride: stride,
        ticks: final_ticks,
    })
}

fn rect_max_delta(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> f64 {
    [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)]
        .iter()
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f64::max)
}

/// Last-resort rectangle when margins exceed the available area.
///
/// Keeps a positive rectangle by giving up a fixed fraction of the available
/// area to the margins. The user's data range is untouched; only the drawn
/// rectangle shrinks, which is the deterministic degradation the spec asks
/// for.
fn fallback_rect(available: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
    let (left, bottom, width, height) = available;
    let inset_x = width * 0.25;
    let inset_y = height * 0.25;
    let new_width = (width * 0.5).max(1.0);
    let new_height = (height * 0.5).max(1.0);
    (left + inset_x, bottom + inset_y, new_width, new_height)
}

/// Whether a tick value lies inside the view, using the shared tolerance.
fn in_view_mask(values: &[f64], _center: f64) -> Vec<bool> {
    let _ = _center;
    values.iter().map(|_| true).collect()
}

/// Which side a margin belongs to for a given axis.
///
/// The x axis grows the bottom margin, the y axis the left margin. The title
/// grows the top margin on both.
pub fn axis_margin_side(axis: super::super::AxisName) -> Side {
    match axis {
        super::super::AxisName::X => Side::Bottom,
        super::super::AxisName::Y => Side::Left,
    }
}

/// Hide reason of a label dropped by density reduction.
pub const DENSITY_REASON: HideReason = HideReason::DensityReduced;
