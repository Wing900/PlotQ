//! Chart-axis assembly: turning one joint X/Y convergence into the product
//! [`ChartLayout`] value.
//!
//! Responsibilities are split on purpose:
//!
//! - [`super::chart_convergence`] owns the joint X/Y loop over one shared
//!   candidate rectangle (P0-1).
//! - [`super::product_cache`] owns the resident final-product cache and the
//!   stable-frame zero-work path (P0-2).
//! - this module owns the request bundle, the per-axis artifact bookkeeping
//!   and the strict assembly with its length invariants (P1-2).
//!
//! ```text
//! ChartRequest
//!     -> ChartProductKey
//!     -> product cache hit?  -> Arc<ChartLayout> (measurer untouched)
//!     -> joint convergence   (shared rect, ≤3 rounds, both axes together)
//!     -> length invariants   (located/labels/boxes/segments/visibility)
//!     -> ChartLayout (Arc), stored in the product cache
//! ```
//!
//! The module owns no font system, no device and no second locator; every
//! algorithm it uses comes from the existing T2 layout and the existing
//! placement functions. Nothing here compensates positions on the glyphon or
//! renderer side.

use std::sync::Arc;

use super::super::display::DisplaySegment;
use super::super::solution::{HorizontalAlign, VerticalAlign};
use super::AxisLayoutCache;
use super::axis_work::{AxisRoundWork, AxisText, TITLE_PAD_PX};
use super::convergence::RoundWork;
use super::measure::{LabelMeasurer, MeasureError};
use super::product_cache::{ChartProductCache, ChartProductKey, ChartProductStats};
use super::state::{LayoutKey, LayoutState, RecomputeCounts, StateRevisions};
use crate::solve::axes::chart::{
    AxisNameSlot, ChartAxisLayout, ChartLayout, LaidOutTick, TickKey, TickVisibility, TitleSlot,
};
use crate::solve::axes::{AxisName, SpineSide, YLabelSide};

/// Whether each spine is drawn, in bottom/top/left/right order.
///
/// All four stay visible in this slice; the product reports the flags so a
/// later per-side toggle never changes the output type.
const ALL_SPINES_VISIBLE: [bool; 4] = [true, true, true, true];

/// Complete input of one chart-axis product solve.
///
/// The struct bundles what the per-axis round work needs beyond the validated
/// [`crate::solve::axes::AxesRequest`]: the axis furniture text, the y label
/// side and per-axis label rotation. It contains no color and no curve data
/// because neither can change a layout; a solver that never sees them cannot
/// invalidate on them.
#[derive(Debug, Clone)]
pub struct ChartRequest {
    request: crate::solve::axes::AxesRequest,
    x_text: AxisText,
    y_text: AxisText,
    y_label_side: YLabelSide,
    x_rotation: (u8, f64),
    y_rotation: (u8, f64),
}

impl ChartRequest {
    /// Bundle a validated axes request with its chart furniture.
    ///
    /// The axis-name text is carried per axis; the title lives on the x text
    /// because a two-dimensional chart has exactly one title slot.
    pub fn new(
        request: crate::solve::axes::AxesRequest,
        x_text: AxisText,
        y_text: AxisText,
        y_label_side: YLabelSide,
    ) -> Self {
        Self {
            request,
            x_text,
            y_text,
            y_label_side,
            x_rotation: (0, 0.0),
            y_rotation: (0, 0.0),
        }
    }

    /// Attach explicit label rotation per axis.
    pub fn with_rotations(mut self, x_rotation: (u8, f64), y_rotation: (u8, f64)) -> Self {
        self.x_rotation = x_rotation;
        self.y_rotation = y_rotation;
        self
    }

    /// The validated per-axis request.
    pub fn axes_request(&self) -> &crate::solve::axes::AxesRequest {
        &self.request
    }

    /// Which vertical spine the y labels hang from.
    pub fn y_label_side(&self) -> YLabelSide {
        self.y_label_side
    }
}

/// Hint carrying the locator step of each axis, for tick identity.
///
/// The step is not recovered from the located ticks alone because a trimmed
/// or density-reduced set admits several grids. `0` yields value-only
/// tick keys, which are still stable across pans: the canonical value bits
/// are the primary identity component, the grid index second.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TickStepHint {
    /// Step of the x locator, `0` when unknown.
    pub x: f64,
    /// Step of the y locator, `0` when unknown.
    pub y: f64,
}

impl TickStepHint {
    /// Both steps unknown; identities degrade to value-only.
    pub const NONE: Self = Self { x: 0.0, y: 0.0 };

    /// Derive the hint from the located ticks of a first layout.
    pub fn from_ticks(x_ticks: &[f64], y_ticks: &[f64]) -> Self {
        Self {
            x: step_of(x_ticks),
            y: step_of(y_ticks),
        }
    }
}

/// Smallest positive gap between adjacent located ticks, or `0`.
fn step_of(ticks: &[f64]) -> f64 {
    let gap = ticks
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .filter(|gap| gap.is_finite() && *gap > 0.0)
        .fold(f64::INFINITY, f64::min);
    if gap.is_finite() { gap } else { 0.0 }
}

/// Placement-style fields the product assembly needs from one axis.
///
/// Bundled so the helpers below stay within clippy's argument budget while
/// keeping every field explicit and named.
#[derive(Debug, Clone, Copy)]
struct SceneStyle {
    /// Horizontal alignment all labels of this axis use.
    horizontal_align: HorizontalAlign,
    /// Vertical alignment all labels of this axis use.
    vertical_align: VerticalAlign,
    /// Side the y labels hang from; `Left` for an x axis.
    y_label_side: YLabelSide,
}

impl SceneStyle {
    /// Placement style of one axis's round work.
    fn of(work: &AxisRoundWork) -> Self {
        Self {
            horizontal_align: work.horizontal_align(),
            vertical_align: work.vertical_align(),
            y_label_side: work.y_label_side(),
        }
    }
}

/// Owner of the joint solve and the resident chart product.
///
/// One instance serves one chart across frames. A stable frame is answered
/// entirely by the [`ChartProductCache`]: no round work is constructed, the
/// measurer is never called and the returned [`Arc`] is the resident product.
/// A miss runs one joint convergence cycle — both axes solve against the
/// same candidate rectangle — and stores the fresh product under its key.
#[derive(Debug, Default)]
pub struct ChartLayoutSolver {
    product_cache: ChartProductCache,
    x_cache: AxisLayoutCache,
    y_cache: AxisLayoutCache,
    solve_revision: u64,
    last: Option<Arc<ChartLayout>>,
    /// Text state of the last joint solve, one entry per axis.
    ///
    /// A stable frame runs no convergence, so the fresh round work arrives
    /// without labels; partial-invalidation frames reuse the unaffected
    /// axis's located sequence as the joint loop's warm start.
    artifacts: [AxisArtifacts; 2],
}

/// Text state one axis's joint solve left behind.
#[derive(Debug, Default, Clone)]
struct AxisArtifacts {
    located: Vec<f64>,
    offset_text: String,
    axis_name_height_px: f64,
    title_height_px: f64,
}

impl AxisArtifacts {
    fn harvest(work: &AxisRoundWork) -> Self {
        Self {
            located: work.located().to_vec(),
            offset_text: work.offset_text().to_owned(),
            axis_name_height_px: work.axis_name_height_px(),
            title_height_px: work.title_height_px(),
        }
    }
}

impl ChartLayoutSolver {
    /// Empty solver; the first chart request recomputes both axes.
    pub fn new() -> Self {
        Self::default()
    }

    /// Resident product layout of the previous solve, if any.
    pub fn last(&self) -> Option<&ChartLayout> {
        self.last.as_deref()
    }

    /// Cumulative product-cache counters (stable-frame hits and misses).
    pub fn product_stats(&self) -> ChartProductStats {
        self.product_cache.stats()
    }

    /// Cumulative per-axis cache statistics.
    pub fn cache_stats(
        &self,
    ) -> (
        super::cache::LayoutCacheStats,
        super::cache::LayoutCacheStats,
    ) {
        (self.x_cache.stats(), self.y_cache.stats())
    }

    /// Solve one chart request into the product [`ChartLayout`].
    ///
    /// A stable frame (an identical product key) returns the resident
    /// product as an [`Arc`] clone: the measurer is never called, no round
    /// work is constructed and no placement is replayed. A miss runs one
    /// joint convergence cycle — both axes solve against the same candidate
    /// rectangle, margins combine per side and the cycle repeats until the
    /// rectangle, both tick sets, both label sequences and both visibility
    /// masks are stable (at most three rounds). The assembled product is
    /// checked against the length invariants before it is published.
    ///
    /// # API note
    ///
    /// The return value is an `Arc<ChartLayout>` on purpose: the product
    /// holds several `Vec`s, so a by-value return would heap-allocate on
    /// every stable frame and violate the zero-work hit contract. The hit
    /// path costs one reference-count increment.
    ///
    /// # Errors
    ///
    /// Propagates [`MeasureError`] when a label cannot be measured — a
    /// missing glyph fails the whole solve instead of producing a chart with
    /// silently missing labels — and when an internal length invariant
    /// breaks, with the two lengths that disagreed.
    pub fn layout(
        &mut self,
        request: &ChartRequest,
        measurer: &mut dyn LabelMeasurer,
        tick_step_hint: TickStepHint,
    ) -> Result<Arc<ChartLayout>, MeasureError> {
        let axes_request = request.axes_request();
        let available_rect = axes_request.axes_rect();
        let available = (
            available_rect.left_px(),
            available_rect.bottom_px(),
            available_rect.width_px(),
            available_rect.height_px(),
        );

        let mut x_work = AxisRoundWork::from_request(axes_request, AxisName::X)
            .with_text(clone_text(&request.x_text))
            .with_rotation(request.x_rotation.0, request.x_rotation.1);
        let mut y_work = AxisRoundWork::from_request(axes_request, AxisName::Y)
            .with_text(clone_text(&request.y_text))
            .with_rotation(request.y_rotation.0, request.y_rotation.1)
            .with_y_label_side(request.y_label_side);

        let x_key = x_work.layout_key();
        let y_key = y_work.layout_key();
        let product_key = ChartProductKey::new(
            x_key.clone(),
            y_key.clone(),
            tick_step_hint.x,
            tick_step_hint.y,
            request.y_label_side,
        );

        // ── Stable-frame path: zero work, one Arc clone ──
        if let Some(resident) = self.product_cache.resolve(&product_key) {
            return Ok(resident);
        }

        // ── Miss: warm-start inputs from the resident products ──
        let initial = self.last.as_ref().map(|layout| layout.plot_rect());
        let prev_x: Option<&[f64]> = self.cached_axis_ticks(0);
        let prev_y: Option<&[f64]> = self.cached_axis_ticks(1);

        let mut x_counts = RecomputeCounts::default();
        let mut y_counts = RecomputeCounts::default();
        let mut outcome = super::chart_convergence::converge(
            available,
            &mut x_work,
            &mut y_work,
            measurer,
            initial,
            prev_x,
            prev_y,
            &mut x_counts,
            &mut y_counts,
        )?;

        // A convergence round computes placement on its input rectangle and
        // then derives the next rectangle from the resulting margins. Normal
        // convergence leaves only a sub-pixel delta, while a round-budget or
        // four-side fallback can move farther. Publish one geometry source:
        // all segments, baseline anchors, ink boxes and visibility are
        // finalized on the exact rectangle stored in ChartLayout.
        let final_rect = outcome.plot_rect;
        finalize_axis_placement(&mut x_work, &mut outcome.x, final_rect, measurer)?;
        finalize_axis_placement(&mut y_work, &mut outcome.y, final_rect, measurer)?;

        // Harvest the fresh text state (offset text, furniture heights)
        // for slots and the next warm start.
        let x_artifact = AxisArtifacts::harvest(&x_work);
        let y_artifact = AxisArtifacts::harvest(&y_work);
        self.artifacts[0] = x_artifact.clone();
        self.artifacts[1] = y_artifact.clone();

        // ── Strict assembly with length invariants (P1-2) ──
        let x_laid = assemble_axis(AxisAssemblyInput {
            axis: AxisName::X,
            outcome: &outcome.x,
            segments: x_work.tick_segments(),
            anchors: x_work.label_anchors(),
            style: SceneStyle::of(&x_work),
            artifact: &x_artifact,
            step_hint: tick_step_hint.x,
            rotation_degrees: request.x_rotation.1,
        })?;
        let y_laid = assemble_axis(AxisAssemblyInput {
            axis: AxisName::Y,
            outcome: &outcome.y,
            segments: y_work.tick_segments(),
            anchors: y_work.label_anchors(),
            style: SceneStyle::of(&y_work),
            artifact: &y_artifact,
            step_hint: tick_step_hint.y,
            rotation_degrees: request.y_rotation.1,
        })?;
        let x_laid = x_laid.with_axis_name_slot(AxisNameSlotOf::x(
            &request.x_text,
            &x_artifact,
            outcome.plot_rect,
        ));
        let y_laid = y_laid.with_axis_name_slot(AxisNameSlotOf::y(
            &request.y_text,
            &y_artifact,
            outcome.plot_rect,
            request.y_label_side,
        ));
        let x_laid = x_laid.with_offset_text(x_artifact.offset_text.clone());
        let y_laid = y_laid.with_offset_text(y_artifact.offset_text.clone());

        // ── Publish per-axis revisions through the per-axis caches ──
        let x_revisions = publish_axis(&mut self.x_cache, &x_key, &outcome.x_counts);
        let y_revisions = publish_axis(&mut self.y_cache, &y_key, &outcome.y_counts);

        self.solve_revision = self.solve_revision.wrapping_add(1);
        let title = title_slot_for(&request.x_text, &x_artifact, outcome.plot_rect);

        let layout = Arc::new(ChartLayout::new(
            outcome.plot_rect,
            spines_on(outcome.plot_rect),
            ALL_SPINES_VISIBLE,
            x_laid,
            y_laid,
            title,
            self.solve_revision,
            x_revisions,
            y_revisions,
        ));
        self.last = Some(Arc::clone(&layout));
        self.product_cache.store(product_key, Arc::clone(&layout));
        Ok(layout)
    }

    /// Located sequence one axis contributed to the resident product.
    fn cached_axis_ticks(&self, index: usize) -> Option<&[f64]> {
        let located = &self.artifacts[index].located;
        (!located.is_empty()).then_some(located.as_slice())
    }
}

/// Advance one per-axis cache's revisions for the states the joint cycle
/// recomputed, and record the new key.
fn publish_axis(
    cache: &mut AxisLayoutCache,
    key: &LayoutKey,
    counts: &RecomputeCounts,
) -> StateRevisions {
    let dirty = super::dependencies::invalidate(cache.key(), key);
    for state in LayoutState::ALL {
        if dirty[state.index()] || counts.get(state) > 0 {
            cache.bump(state);
        }
    }
    cache.publish_key(key.clone());
    cache.revisions()
}

/// Turn one axis's final joint-round products into placed product ticks.
///
/// # Errors
///
/// Returns [`MeasureError::internal_invariant`] when any tick-indexed
/// sequence disagrees in length with the located sequence. The misaligned
/// product is never assembled: zero-area pseudo boxes, zero-valued pseudo
/// ticks and silently missing segments do not exist on this path.
struct AxisAssemblyInput<'a> {
    axis: AxisName,
    outcome: &'a super::chart_convergence::AxisOutcome,
    segments: &'a [DisplaySegment],
    anchors: &'a [crate::solve::axes::DisplayPoint],
    style: SceneStyle,
    artifact: &'a AxisArtifacts,
    step_hint: f64,
    rotation_degrees: f64,
}

fn assemble_axis(input: AxisAssemblyInput<'_>) -> Result<ChartAxisLayout, MeasureError> {
    let AxisAssemblyInput {
        axis,
        outcome,
        segments,
        anchors,
        style,
        artifact,
        step_hint,
        rotation_degrees,
    } = input;
    let located = &outcome.located;
    let labels = &outcome.labels;
    let boxes = &outcome.boxes;
    let visibility = &outcome.visibility;

    check_lengths(axis, "labels", located.len(), labels.len())?;
    check_lengths(axis, "boxes", located.len(), boxes.len())?;
    check_lengths(axis, "segments", located.len(), segments.len())?;
    check_lengths(axis, "anchors", located.len(), anchors.len())?;
    check_lengths(axis, "visibility", located.len(), visibility.len())?;

    let offset_text = artifact.offset_text.clone();
    let mut ticks = Vec::with_capacity(located.len());
    for (index, value) in located.iter().enumerate() {
        let identity = TickKey::new(axis, *value, step_hint);
        ticks.push(LaidOutTick::new(
            identity,
            labels[index].clone(),
            Some(segments[index]),
            anchors[index],
            boxes[index],
            style.horizontal_align,
            style.vertical_align,
            rotation_degrees,
            None,
            TickVisibility::new(true, visibility.is_visible(index), visibility.reason(index)),
        ));
    }

    Ok(ChartAxisLayout::new(
        axis,
        ticks,
        offset_text,
        match axis {
            AxisName::Y => style.y_label_side,
            AxisName::X => YLabelSide::Left,
        },
        AxisNameSlot::new(axis, "".into(), 0.0, 0.0, 0.0, 0.0),
    ))
}

/// Rebuild the render-facing placement on the exact rectangle the product
/// publishes.
///
/// This closes both non-exact exits of the joint loop: round-budget
/// exhaustion and four-side fallback. The call runs only after a product
/// cache miss; stable frames return the resident `Arc<ChartLayout>` before
/// constructing round work or touching the measurer.
fn finalize_axis_placement(
    work: &mut AxisRoundWork,
    outcome: &mut super::chart_convergence::AxisOutcome,
    plot_rect: (f64, f64, f64, f64),
    measurer: &mut dyn LabelMeasurer,
) -> Result<(), MeasureError> {
    let (boxes, _) = work.place(
        u32::MAX,
        plot_rect,
        &outcome.located,
        &outcome.labels,
        measurer,
    )?;
    let in_view = vec![true; boxes.len()];
    let visibility = super::collision::resolve(
        &boxes,
        &in_view,
        work.view_center(),
        work.collision_tolerance_px(),
    );
    outcome.boxes = boxes;
    outcome.visibility = visibility;
    Ok(())
}

/// One aligned-length check of the assembly invariants.
fn check_lengths(
    axis: AxisName,
    sequence: &'static str,
    expected: usize,
    actual: usize,
) -> Result<(), MeasureError> {
    if expected == actual {
        Ok(())
    } else {
        Err(MeasureError::internal_invariant(
            axis, sequence, expected, actual,
        ))
    }
}

impl ChartAxisLayout {
    /// Replace the axis-name slot of an assembled axis.
    ///
    /// The strict assembly produces the tick vector; the furniture slot is
    /// attached here so the invariant-checked loop and the slot math stay
    /// separate.
    fn with_axis_name_slot(self, slot: AxisNameSlot) -> Self {
        ChartAxisLayout::new(
            self.axis(),
            self.ticks().to_vec(),
            self.offset_text().to_owned(),
            self.y_label_side(),
            slot,
        )
    }

    /// Attach the formatter offset text after the fact.
    fn with_offset_text(self, offset_text: String) -> Self {
        ChartAxisLayout::new(
            self.axis(),
            self.ticks().to_vec(),
            offset_text,
            self.y_label_side(),
            self.axis_name_slot().clone(),
        )
    }
}

/// Slot construction, bundled for the assembly call sites.
struct AxisNameSlotOf;

impl AxisNameSlotOf {
    fn x(
        text: &AxisText,
        artifact: &AxisArtifacts,
        plot_rect: (f64, f64, f64, f64),
    ) -> AxisNameSlot {
        let (left, bottom, width, _) = plot_rect;
        let line_height = artifact.axis_name_height_px;
        AxisNameSlot::new(
            AxisName::X,
            Arc::clone(&text.axis_name),
            left + width / 2.0,
            bottom - (line_height / 2.0 + axis_name_pad()),
            line_height,
            0.0,
        )
    }

    fn y(
        text: &AxisText,
        artifact: &AxisArtifacts,
        plot_rect: (f64, f64, f64, f64),
        side: YLabelSide,
    ) -> AxisNameSlot {
        let (left, bottom, width, height) = plot_rect;
        let line_height = artifact.axis_name_height_px;
        let anchor_x = match side {
            YLabelSide::Left => left - (line_height / 2.0 + axis_name_pad()),
            YLabelSide::Right => left + width + (line_height / 2.0 + axis_name_pad()),
        };
        AxisNameSlot::new(
            AxisName::Y,
            Arc::clone(&text.axis_name),
            anchor_x,
            bottom + height / 2.0,
            line_height,
            90.0,
        )
    }
}

/// Spine segments on the final plot rectangle.
///
/// The rectangle's four edges, in the fixed bottom/top/left/right order the
/// product reports. Endpoint order follows the existing convention of
/// ascending coordinates, which is symmetric on a rectangle and therefore
/// identical for reversed views.
fn spines_on(plot_rect: (f64, f64, f64, f64)) -> crate::solve::axes::Spines {
    let (left, bottom, width, height) = plot_rect;
    let right = left + width;
    let top = bottom + height;
    let point = |x: f64, y: f64| crate::solve::axes::DisplayPoint::new(x, y);
    crate::solve::axes::Spines::new(
        crate::solve::axes::SpineGeometry::new(
            SpineSide::Bottom,
            crate::solve::axes::DisplaySegment::new(point(left, bottom), point(right, bottom)),
        ),
        crate::solve::axes::SpineGeometry::new(
            SpineSide::Top,
            crate::solve::axes::DisplaySegment::new(point(left, top), point(right, top)),
        ),
        crate::solve::axes::SpineGeometry::new(
            SpineSide::Left,
            crate::solve::axes::DisplaySegment::new(point(left, bottom), point(left, top)),
        ),
        crate::solve::axes::SpineGeometry::new(
            SpineSide::Right,
            crate::solve::axes::DisplaySegment::new(point(right, bottom), point(right, top)),
        ),
    )
}

fn clone_text(text: &AxisText) -> AxisText {
    AxisText {
        axis_name: Arc::clone(&text.axis_name),
        title: Arc::clone(&text.title),
    }
}

/// Title slot: centred above the plot rectangle, above the top margin.
fn title_slot_for(
    x_text: &AxisText,
    x_artifact: &AxisArtifacts,
    plot_rect: (f64, f64, f64, f64),
) -> TitleSlot {
    let (left, bottom, width, height) = plot_rect;
    TitleSlot::new(
        Arc::clone(&x_text.title),
        left + width / 2.0,
        bottom + height + TITLE_PAD_PX,
        x_artifact.title_height_px,
    )
}

fn axis_name_pad() -> f64 {
    super::axis_work::AXIS_NAME_PAD_PX
}

/// Convenience one-shot solve without a resident solver.
///
/// Runs one joint convergence and assembles the product output. Without a
/// resident cache a repeated frame re-measures; interactive consumers use
/// [`ChartLayoutSolver`] instead. The return is an `Arc` for the same
/// allocation reasons as [`ChartLayoutSolver::layout`].
pub fn layout_chart_once(
    request: &ChartRequest,
    measurer: &mut dyn LabelMeasurer,
    tick_step_hint: TickStepHint,
) -> Result<Arc<ChartLayout>, MeasureError> {
    let mut solver = ChartLayoutSolver::new();
    solver.layout(request, measurer, tick_step_hint)
}
