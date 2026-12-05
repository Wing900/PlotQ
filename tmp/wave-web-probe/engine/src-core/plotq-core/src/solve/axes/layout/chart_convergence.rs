//! Joint X/Y convergence over one shared candidate plot rectangle.
//!
//! The per-axis loop ([`super::convergence`]) solves one axis against a fixed
//! rectangle. A chart has two axes whose margins eat into the *same*
//! available rectangle: the y labels narrow the rect the x locator measures
//! density against, the x labels shorten the rect the y locator sees. Solving
//! the axes independently and merging margins afterwards leaves tick density,
//! collisions and visibility evaluated on rectangles neither axis will ever
//! draw on.
//!
//! This module owns the joint loop:
//!
//! ```text
//! available rect
//!     -> candidate_rect
//!     -> solve X(candidate_rect): locate -> format -> place
//!     -> solve Y(candidate_rect): locate -> format -> place
//!     -> margins = x.margins ⊔ y.margins      (per-side max, monotone)
//!     -> next_rect = shrink(available, margins)
//!     -> stability: rect / tick sets / labels / visibility
//!     -> repeat, at most MAX_ROUNDS rounds
//! ```
//!
//! Guarantees, in contract form:
//!
//! - Both axes of one round solve against the *same* candidate rectangle.
//! - Margins only grow inside one cycle (`Margins::max_with`).
//! - Tick density only falls (`collision::reduce_density`); the stride is a
//!   shared monotone value, applied to both axes, and never decreases.
//! - Stability covers the rectangle, both located tick sequences, both
//!   formatted label sequences and both visibility masks.
//! - At most [`super::convergence::MAX_ROUNDS`] rounds.
//! - A round that leaves no positive rectangle doubles the shared stride,
//!   and after the stride cap falls back to a per-side-capped positive
//!   rectangle ([`fallback_four_sided`]).
//! - The product consumes only the last stable round: each axis's placements
//!   of that round were produced against the rectangle the cycle converged
//!   on, so there is exactly one geometry source and no replay is needed.
//!
//! The module reuses [`super::convergence::RoundWork`] untouched: its
//! `locate`/`place` already take the rectangle as a parameter, so the joint
//! loop drives the existing per-axis work without altering trait contracts.
//! No locator or formatter algorithm is copied here; no glyphon or renderer
//! compensation exists anywhere on this path.

use super::collision::{self, VisibilityMask};
use super::convergence::{CONVERGENCE_TOLERANCE_PX, Degradation, RoundWork};
use super::margins::{self, Margins, Side};
use super::measure::{LabelMeasurer, MeasureError};
use super::state::{LayoutState, RecomputeCounts};

/// Shared density-stride ceiling of one joint cycle.
///
/// After `16` consecutive ticks the located set is sparse enough for any
/// realistic label; further halving only empties axes. The ceiling is the
/// per-axis loop's documented ceiling, kept identical on purpose.
const MAX_STRIDE: usize = 16;

/// Fraction of the available dimension one side may claim in the fallback
/// rectangle, so all four sides meet the same deterministic cap.
const FALLBACK_SIDE_CAP: f64 = 0.25;

/// One axis's stable products at the end of a joint cycle.
#[derive(Debug, Clone)]
pub struct AxisOutcome {
    /// Located tick sequence of the final stable round.
    pub located: Vec<f64>,
    /// Formatted labels of the final stable round, aligned with `located`.
    pub labels: Vec<String>,
    /// Placed label boxes of the final stable round, aligned with `located`.
    pub boxes: Vec<super::collision::LabelBox>,
    /// Combination of every round's margins: monotone across the cycle.
    pub margins: Margins,
    /// Visibility mask of the final stable round.
    pub visibility: VisibilityMask,
}

impl Default for AxisOutcome {
    fn default() -> Self {
        Self {
            located: Vec::new(),
            labels: Vec::new(),
            boxes: Vec::new(),
            margins: Margins::default(),
            visibility: VisibilityMask::new(Vec::new(), Vec::new()),
        }
    }
}

/// Result of one joint X/Y convergence cycle.
#[derive(Debug, Clone)]
pub struct ChartConvergenceOutcome {
    /// Stable plot rectangle both axes solved against in the last round.
    pub plot_rect: (f64, f64, f64, f64),
    /// X-axis products of the final stable round.
    pub x: AxisOutcome,
    /// Y-axis products of the final stable round.
    pub y: AxisOutcome,
    /// Rounds executed, at most `MAX_ROUNDS`.
    pub rounds: u32,
    /// Shared density stride of the final round.
    pub density_stride: usize,
    /// Why the cycle degraded, if it did.
    pub degradation: Option<Degradation>,
    /// Recomputations the joint cycle recorded for the x axis.
    pub x_counts: RecomputeCounts,
    /// Recomputations the joint cycle recorded for the y axis.
    pub y_counts: RecomputeCounts,
}

/// Per-axis state one joint round reads and writes.
struct AxisRoundState {
    prev_values: Option<Vec<f64>>,
    prev_labels: Option<Vec<String>>,
    prev_visibility: Option<VisibilityMask>,
    located_changed: bool,
    labels_stable: bool,
    visibility_stable: bool,
}

impl AxisRoundState {
    fn new(prev_ticks: Option<&[f64]>) -> Self {
        Self {
            prev_values: prev_ticks.map(<[f64]>::to_vec),
            prev_labels: None,
            prev_visibility: None,
            located_changed: false,
            labels_stable: false,
            visibility_stable: false,
        }
    }
}

/// Run one joint convergence cycle for the x and y axis work.
///
/// `initial` is the previous stable chart rectangle, or `None` on the first
/// solve; the cycle resumes from it. `prev_x_ticks` / `prev_y_ticks` are the
/// previous located sequences, carried so a re-locate that returns the same
/// values on a resized canvas does not count as a tick change.
///
/// # Errors
///
/// Propagates [`MeasureError`] from either axis's round work; a measurement
/// failure is never swallowed and never produces a half-converged product.
#[allow(clippy::too_many_arguments)]
pub fn converge<W: RoundWork>(
    available: (f64, f64, f64, f64),
    x_work: &mut W,
    y_work: &mut W,
    measurer: &mut dyn LabelMeasurer,
    initial: Option<(f64, f64, f64, f64)>,
    prev_x_ticks: Option<&[f64]>,
    prev_y_ticks: Option<&[f64]>,
    x_counts: &mut RecomputeCounts,
    y_counts: &mut RecomputeCounts,
) -> Result<ChartConvergenceOutcome, MeasureError> {
    let mut plot_rect = initial.unwrap_or(available);
    let mut margins = Margins::default();
    let mut stride = 1usize;
    let mut degradation = None;
    let mut rounds = 0u32;

    let mut x_state = AxisRoundState::new(prev_x_ticks);
    let mut y_state = AxisRoundState::new(prev_y_ticks);

    let mut x_out = AxisOutcome::default();
    let mut y_out = AxisOutcome::default();

    for round in 0..super::convergence::MAX_ROUNDS {
        rounds = round + 1;
        x_counts.rounds = rounds;
        y_counts.rounds = rounds;

        // ── Solve both axes against the SAME candidate rect ──
        let mut x_values = x_work.locate(round, plot_rect)?;
        let mut y_values = y_work.locate(round, plot_rect)?;
        if stride > 1 {
            x_values = collision::reduce_density(&x_values, x_work.view_center(), |v| *v, stride);
            y_values = collision::reduce_density(&y_values, y_work.view_center(), |v| *v, stride);
        }

        x_state.located_changed = x_state.prev_values.as_ref() != Some(&x_values);
        y_state.located_changed = y_state.prev_values.as_ref() != Some(&y_values);
        if x_state.located_changed {
            x_counts.record(LayoutState::TickSet);
        }
        if y_state.located_changed {
            y_counts.record(LayoutState::TickSet);
        }

        let (x_labels, _) = x_work.format(round, &x_values)?;
        let (y_labels, _) = y_work.format(round, &y_values)?;
        if x_state.located_changed {
            x_counts.record(LayoutState::FormattedLabels);
        }
        if y_state.located_changed {
            y_counts.record(LayoutState::FormattedLabels);
        }

        let (x_boxes, x_round_margins) =
            x_work.place(round, plot_rect, &x_values, &x_labels, measurer)?;
        let (y_boxes, y_round_margins) =
            y_work.place(round, plot_rect, &y_values, &y_labels, measurer)?;
        x_counts.record(LayoutState::TextMetrics);
        x_counts.record(LayoutState::Margins);
        y_counts.record(LayoutState::TextMetrics);
        y_counts.record(LayoutState::Margins);

        // Monotone margin growth, shared across both axes.
        let combined = margins.max_with(x_round_margins).max_with(y_round_margins);
        let margins_changed = combined.max_delta(margins) >= CONVERGENCE_TOLERANCE_PX;
        margins = combined;

        let x_visibility = collision::resolve(
            &x_boxes,
            &in_view_mask(&x_values),
            x_work.view_center(),
            x_work.collision_tolerance_px(),
        );
        let y_visibility = collision::resolve(
            &y_boxes,
            &in_view_mask(&y_values),
            y_work.view_center(),
            y_work.collision_tolerance_px(),
        );
        x_counts.record(LayoutState::Placements);
        x_counts.record(LayoutState::Visibility);
        y_counts.record(LayoutState::Placements);
        y_counts.record(LayoutState::Visibility);

        // ── Degrade deterministically when no positive rect remains ──
        let Some(next_rect) = margins::shrink(available, margins) else {
            degradation = Some(Degradation::NoPositivePlotRect);
            if stride < MAX_STRIDE && round + 1 < super::convergence::MAX_ROUNDS {
                stride *= 2;
                continue;
            }
            // Stride cap or round budget reached: fall back to a
            // per-side-capped positive rectangle and accept this round's
            // solve as the final state, so the outcome never carries a
            // stale (or empty) round's sequences.
            plot_rect = fallback_four_sided(available, margins);
            x_out = AxisOutcome {
                located: x_values,
                labels: x_labels,
                boxes: x_boxes,
                margins,
                visibility: x_visibility,
            };
            y_out = AxisOutcome {
                located: y_values,
                labels: y_labels,
                boxes: y_boxes,
                margins,
                visibility: y_visibility,
            };
            break;
        };

        // Relative-stability bookkeeping for both axes together.
        x_state.labels_stable = x_state.prev_labels.as_ref() == Some(&x_labels);
        y_state.labels_stable = y_state.prev_labels.as_ref() == Some(&y_labels);
        x_state.visibility_stable = x_state.prev_visibility.as_ref() == Some(&x_visibility);
        y_state.visibility_stable = y_state.prev_visibility.as_ref() == Some(&y_visibility);

        let rect_delta = rect_max_delta(plot_rect, next_rect);
        plot_rect = next_rect;

        x_state.prev_values = Some(x_values.clone());
        y_state.prev_values = Some(y_values.clone());
        x_state.prev_labels = Some(x_labels.clone());
        y_state.prev_labels = Some(y_labels.clone());
        x_state.prev_visibility = Some(x_visibility.clone());
        y_state.prev_visibility = Some(y_visibility.clone());

        x_out = AxisOutcome {
            located: x_values,
            labels: x_labels,
            boxes: x_boxes,
            margins,
            visibility: x_visibility,
        };
        y_out = AxisOutcome {
            located: y_values,
            labels: y_labels,
            boxes: y_boxes,
            margins,
            visibility: y_visibility,
        };

        // Round 0 always moves (margins start at zero, the rect at the full
        // available area); that is initialisation, not non-convergence. From
        // round 1 on, stability must cover the rect, both tick sets, both
        // label sequences and both visibility masks.
        let settled = round > 0
            && !margins_changed
            && rect_delta < CONVERGENCE_TOLERANCE_PX
            && !x_state.located_changed
            && !y_state.located_changed
            && x_state.labels_stable
            && y_state.labels_stable
            && x_state.visibility_stable
            && y_state.visibility_stable;
        if settled {
            break;
        }
        if round + 1 == super::convergence::MAX_ROUNDS {
            let hidden =
                x_out.visibility.hidden_by_collision() + y_out.visibility.hidden_by_collision();
            degradation = Some(if hidden > 0 {
                Degradation::LabelsHidden
            } else {
                Degradation::RoundBudgetExhausted
            });
        }
    }

    Ok(ChartConvergenceOutcome {
        plot_rect,
        x: x_out,
        y: y_out,
        rounds,
        density_stride: stride,
        degradation,
        x_counts: *x_counts,
        y_counts: *y_counts,
    })
}

/// Largest absolute component change between two rectangles.
fn rect_max_delta(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> f64 {
    [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)]
        .iter()
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f64::max)
}

/// Deterministic positive rectangle when the combined margins exceed the
/// available area, consuming all four sides independently.
///
/// Policy, in fixed order:
///
/// 1. The density stride has already doubled up to [`MAX_STRIDE`] inside the
///    loop; tick-density degradation comes first, before any rectangle is
///    reshaped. Furniture is never hidden implicitly, but its sides may
///    legitimately overflow the available area here because a positive plot
///    rectangle has priority over furniture placement.
/// 2. Each side consumes `min(its margin, 25% of the perpendicular
///    available dimension)`; the four caps are independent, so a wide title
///    (top) or a right-side y label set (right) is never ignored the way a
///    left/bottom-only policy would ignore them.
/// 3. The remaining width and height are clamped to at least `1.0` pixel.
///
/// The user's data range is never touched.
pub fn fallback_four_sided(
    available: (f64, f64, f64, f64),
    margins: Margins,
) -> (f64, f64, f64, f64) {
    let (left, bottom, width, height) = available;
    let inset_left = margins.get(Side::Left).min(width * FALLBACK_SIDE_CAP);
    let inset_right = margins.get(Side::Right).min(width * FALLBACK_SIDE_CAP);
    let inset_bottom = margins.get(Side::Bottom).min(height * FALLBACK_SIDE_CAP);
    let inset_top = margins.get(Side::Top).min(height * FALLBACK_SIDE_CAP);
    (
        left + inset_left,
        bottom + inset_bottom,
        (width - inset_left - inset_right).max(1.0),
        (height - inset_bottom - inset_top).max(1.0),
    )
}

/// In-view mask of a located sequence (placeholder, identical to the
/// per-axis loop's current rule: every located tick is a candidate).
fn in_view_mask(values: &[f64]) -> Vec<bool> {
    values.iter().map(|_| true).collect()
}
