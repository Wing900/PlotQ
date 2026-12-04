//! Final visible-label bounds to axis-name, title and offset slots.
use super::{
    Arc, AxisArtifacts, AxisName, AxisNameSlot, AxisText, HorizontalAlign, OFFSET_TEXT_PAD_PX,
    OffsetTextSlot, TITLE_PAD_PX, TitleSlot, VerticalAlign, YLabelSide,
};

/// Slot construction, bundled for the assembly call sites.
pub(super) struct AxisNameSlotOf;

impl AxisNameSlotOf {
    pub(super) fn x(
        text: &AxisText,
        artifact: &AxisArtifacts,
        outcome: &crate::solve::axes::layout::chart_convergence::AxisOutcome,
        plot_rect: (f64, f64, f64, f64),
    ) -> AxisNameSlot {
        let (left, bottom, width, _) = plot_rect;
        let line_height = artifact.axis_name_height_px;
        AxisNameSlot::new(
            AxisName::X,
            Arc::clone(&text.axis_name),
            left + width / 2.0,
            label_union_min_y(outcome).unwrap_or(bottom) - (line_height / 2.0 + axis_name_pad()),
            line_height,
            0.0,
        )
    }

    pub(super) fn y(
        text: &AxisText,
        artifact: &AxisArtifacts,
        outcome: &crate::solve::axes::layout::chart_convergence::AxisOutcome,
        plot_rect: (f64, f64, f64, f64),
        side: YLabelSide,
    ) -> AxisNameSlot {
        let (left, bottom, width, height) = plot_rect;
        let line_height = artifact.axis_name_height_px;
        let anchor_x = match side {
            YLabelSide::Left => {
                visible_boxes(outcome)
                    .map(|b| b.min_x)
                    .reduce(f64::min)
                    .unwrap_or(left)
                    - (line_height / 2.0 + axis_name_pad())
            }
            YLabelSide::Right => {
                visible_boxes(outcome)
                    .map(|b| b.max_x)
                    .reduce(f64::max)
                    .unwrap_or(left + width)
                    + (line_height / 2.0 + axis_name_pad())
            }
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

/// Offset-text slot construction, mirroring [`AxisNameSlotOf`].
///
/// The anchor formulas follow Matplotlib 3.11.2
/// `Axis._update_offset_text_position` (`lib/matplotlib/axis.py:2631-2653`
/// for x, `:2858-2872` for y; Matplotlib/PSF license; behaviours and formulas
/// only, no Python source reproduced):
///
/// - x offset: anchored at the right end of the plot rectangle, one pad below
///   the union of the visible tick-label boxes (the plot bottom when there
///   are none), text hanging below the anchor (`va=top`) and right-aligned
///   (`ha=right`).
/// - y offset: anchored at the top of the plot rectangle plus one pad, on the
///   side the y tick labels hang from, baseline sitting on the anchor
///   (`va=baseline`), aligned outward from the label side (`ha=left` on the
///   left side, `ha=right` on the right side).
///
/// Matplotlib positions the anchor through the union of tick-label drawing
/// boxes; here the ink boxes of the final placement serve the same role, and
/// the pad is the layout's existing [`OFFSET_TEXT_PAD_PX`].
pub(super) struct OffsetTextSlotOf;

impl OffsetTextSlotOf {
    pub(super) fn x(
        artifact: &AxisArtifacts,
        outcome: &crate::solve::axes::layout::chart_convergence::AxisOutcome,
        plot_rect: (f64, f64, f64, f64),
    ) -> Option<OffsetTextSlot> {
        if artifact.offset_text.is_empty() {
            return None;
        }
        let (left, bottom, width, _) = plot_rect;
        let label_bottom = label_union_min_y(outcome);
        let anchor_y = match label_bottom {
            Some(min_y) => min_y - offset_text_pad(),
            None => bottom - offset_text_pad(),
        };
        Some(OffsetTextSlot::new(
            AxisName::X,
            Arc::from(artifact.offset_text.as_str()),
            (left + width, anchor_y),
            HorizontalAlign::Right,
            VerticalAlign::Top,
            0.0,
            true,
        ))
    }

    pub(super) fn y(
        artifact: &AxisArtifacts,
        _outcome: &crate::solve::axes::layout::chart_convergence::AxisOutcome,
        plot_rect: (f64, f64, f64, f64),
        side: YLabelSide,
    ) -> Option<OffsetTextSlot> {
        if artifact.offset_text.is_empty() {
            return None;
        }
        let (left, bottom, width, height) = plot_rect;
        let (anchor_x, horizontal) = match side {
            YLabelSide::Left => (left, HorizontalAlign::Left),
            YLabelSide::Right => (left + width, HorizontalAlign::Right),
        };
        Some(OffsetTextSlot::new(
            AxisName::Y,
            Arc::from(artifact.offset_text.as_str()),
            (anchor_x, bottom + height + offset_text_pad()),
            horizontal,
            VerticalAlign::Baseline,
            0.0,
            true,
        ))
    }
}

/// Bottom edge of the union of one axis's placed label boxes, if any.
fn label_union_min_y(
    outcome: &crate::solve::axes::layout::chart_convergence::AxisOutcome,
) -> Option<f64> {
    visible_boxes(outcome)
        .map(|bounds| bounds.min_y)
        .reduce(f64::min)
}

fn visible_boxes(
    outcome: &crate::solve::axes::layout::chart_convergence::AxisOutcome,
) -> impl Iterator<Item = crate::solve::axes::layout::margins::Box2> + '_ {
    outcome
        .boxes
        .iter()
        .enumerate()
        .filter(|(i, _)| outcome.visibility.is_visible(*i))
        .map(|(_, label)| label.bounds)
}

/// Title slot: centred above the plot rectangle, above the top margin.
pub(super) fn title_slot_for(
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
    crate::solve::axes::layout::axis_work::AXIS_NAME_PAD_PX
}

fn offset_text_pad() -> f64 {
    OFFSET_TEXT_PAD_PX
}
