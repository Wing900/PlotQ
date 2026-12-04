//! Which prepared lines the instanced slice accepts, and their per-artist values.
//!
//! Classification runs after the existing preflight, precision guard and
//! [`PreparedLine`] encoding, so it never re-scans the model data. It reads the
//! prepared encoding only, which keeps the decision consistent with what the
//! per-artist encoder would have drawn.

#[cfg(feature = "experimental-depth")]
use super::super::prepare::PreparedLine;
#[cfg(feature = "experimental-depth")]
use super::super::types::{LineAppearance, LineCap};
#[cfg(feature = "experimental-depth")]
use super::LineInstancing;

/// Why a prepared line left the instanced slice.
///
/// The order of the checks is fixed so the reason is stable across runs.
#[cfg(feature = "experimental-depth")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LegacyReason {
    /// The request carries a dash pattern.
    Dash,
    /// The prepared line is not exactly one two-point run.
    PointCount,
    /// A prepared point is not finite.
    NonFinite,
    /// The two points coincide.
    ZeroLength,
    /// The cap is Square or Round.
    Cap,
    /// Alpha is outside `[0, 1]`.
    Alpha,
    /// The display width is not positive.
    Width,
}

/// Per-artist values one prepared line contributes to its descriptor.
///
/// The viewport and painter rank are frame-wide, so they are stamped when the
/// plan builds its descriptor list.
#[cfg(feature = "experimental-depth")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct InstancedLine {
    /// First point index inside the shared arena point buffer.
    pub(crate) point_base: u32,
    /// f64 anchor offset from the view origin.
    pub(crate) anchor_offset: [f64; 2],
    /// Signed display pixels per data unit.
    pub(crate) scale: [f64; 2],
    /// Half the stroke width in display pixels.
    pub(crate) half_width: f32,
    /// Linear RGB and straight alpha, matching the product uniform.
    pub(crate) color_linear: [f32; 4],
}

/// Whether one prepared line qualifies for the instanced slice.
///
/// This is the yes/no form of `legacy_reason`, for callers that do not need
/// the reason. Both read the same checks in the same order.
#[cfg(feature = "experimental-depth")]
pub(crate) fn qualifies(
    prepared: &PreparedLine,
    appearance: LineAppearance,
    dash: bool,
    alpha: f32,
    width_px: f32,
) -> bool {
    legacy_reason(prepared, appearance, dash, alpha, width_px).is_none()
}

/// Classify one prepared line against the instanced slice.
///
/// Returns `None` when the line qualifies. `dash`, `alpha` and `width_px` come
/// from the request the caller already validated; the remaining checks read the
/// prepared encoding, so a line whose input points were split by a non-finite
/// value is rejected even when its compacted point count happens to be two.
#[cfg(feature = "experimental-depth")]
pub(crate) fn legacy_reason(
    prepared: &PreparedLine,
    appearance: LineAppearance,
    dash: bool,
    alpha: f32,
    width_px: f32,
) -> Option<LegacyReason> {
    if dash {
        return Some(LegacyReason::Dash);
    }
    if prepared.point_count() != 2 {
        return Some(LegacyReason::PointCount);
    }
    let runs = prepared.runs();
    if runs.len() != 1 || runs[0].start != 0 || runs[0].end != 2 {
        return Some(LegacyReason::PointCount);
    }
    let points = prepared.points();
    if !points
        .iter()
        .all(|point| point[0].is_finite() && point[1].is_finite())
    {
        return Some(LegacyReason::NonFinite);
    }
    if points[0] == points[1] {
        return Some(LegacyReason::ZeroLength);
    }
    if appearance.cap != LineCap::Butt {
        return Some(LegacyReason::Cap);
    }
    if !(0.0..=1.0).contains(&alpha) {
        return Some(LegacyReason::Alpha);
    }
    if !width_px.is_finite() || width_px <= 0.0 {
        return Some(LegacyReason::Width);
    }
    None
}

/// Convert one sRGB channel to linear light.
///
/// Shared with the uniform encoder so the instanced and per-artist paths store
/// identical color bytes.
pub(crate) fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Whether a plan's instanced slice can draw this line this frame.
///
/// This is the frame-level decision, and it is deliberately separate from
/// [`legacy_reason`]: the geometric test says a line *could* be instanced,
/// while this says the plan's switch and the depth route *will* draw it as an
/// instanced batch. Only the second one licenses skipping the per-line uniform
/// and run ids, because a line that passes the geometric test but draws through
/// the per-artist encoder still reads them.
///
/// A frame draws through the instanced slice only when the plan was prepared
/// with [`LineInstancing::On`] and carries at least one descriptor. A plan with
/// no descriptor at all encodes every slot per artist, so nothing may be
/// skipped.
#[cfg(feature = "experimental-depth")]
pub(crate) fn draws_instanced(instancing: LineInstancing, has_instances: bool) -> bool {
    instancing == LineInstancing::On && has_instances
}

/// Whether one prepared line is drawn by an instanced batch this frame.
///
/// `slot_instanced` is the plan's own slot-to-instance answer, so it already
/// accounts for the switch, the descriptor list and the painter order. This
/// function only refuses the case where the frame as a whole falls back to the
/// per-artist encoder.
///
/// The depth route calls this once per slot to record whether any slot still
/// consumed per-line preparation, so the answer is not inferred from geometry.
#[cfg(feature = "experimental-depth")]
pub(crate) fn slot_draws_instanced(
    instancing: LineInstancing,
    has_instances: bool,
    slot_instanced: bool,
) -> bool {
    draws_instanced(instancing, has_instances) && slot_instanced
}

#[cfg(all(test, feature = "experimental-depth"))]
mod tests {
    use super::{LegacyReason, draws_instanced, legacy_reason, slot_draws_instanced};
    use crate::model::{Line2D, LineData, LineId, LineStyle};
    use crate::render::primitives::stroke::{
        LineAppearance, LineCap, LineInstancing, LineJoin, LinePreparer, LineView, PrepareLimits,
    };

    #[test]
    fn off_never_draws_instanced_even_with_descriptors() {
        assert!(!draws_instanced(LineInstancing::Off, true));
        assert!(!slot_draws_instanced(LineInstancing::Off, true, true));
    }

    #[test]
    fn on_without_descriptors_falls_back_to_the_per_artist_encoder() {
        assert!(!draws_instanced(LineInstancing::On, false));
        assert!(!slot_draws_instanced(LineInstancing::On, false, true));
    }

    #[test]
    fn on_with_descriptors_draws_only_the_slots_the_plan_mapped() {
        assert!(draws_instanced(LineInstancing::On, true));
        assert!(slot_draws_instanced(LineInstancing::On, true, true));
        assert!(!slot_draws_instanced(LineInstancing::On, true, false));
    }

    fn view() -> LineView {
        LineView::from_ranges([0.0, 640.0], [0.0, 480.0], [640.0, 480.0], 100.0)
            .unwrap_or_else(|error| panic!("view: {error:?}"))
    }

    fn short_line(points: &[[f64; 2]]) -> Line2D {
        Line2D::new(
            LineId::new(1),
            LineData::from_points(points.to_vec()),
            LineStyle::default(),
        )
        .unwrap_or_else(|error| panic!("line: {error:?}"))
    }

    fn reason_for(
        points: &[[f64; 2]],
        appearance: LineAppearance,
        alpha: f32,
    ) -> Option<LegacyReason> {
        let line = short_line(points);
        let view = view();
        let mut preparer = LinePreparer::new(PrepareLimits::default())
            .unwrap_or_else(|error| panic!("preparer: {error:?}"));
        let outcome = preparer
            .prepare(&line, &view)
            .unwrap_or_else(|error| panic!("prepare: {error:?}"));
        legacy_reason(outcome.prepared, appearance, false, alpha, 2.0)
    }

    fn butt() -> LineAppearance {
        LineAppearance {
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit: 4.0,
        }
    }

    #[test]
    fn a_two_point_butt_line_qualifies() {
        let points = [[10.0, 10.0], [34.0, 13.0]];
        assert_eq!(reason_for(&points, butt(), 1.0), None);
    }

    #[test]
    fn a_round_cap_keeps_the_line_on_the_per_artist_path() {
        let points = [[10.0, 10.0], [34.0, 13.0]];
        let appearance = LineAppearance {
            cap: LineCap::Round,
            ..butt()
        };
        assert_eq!(
            reason_for(&points, appearance, 1.0),
            Some(LegacyReason::Cap)
        );
    }

    #[test]
    fn a_zero_length_line_keeps_the_line_on_the_per_artist_path() {
        // The preparer drops a coincident pair while compacting, so the reason
        // that fires first is the run shape, not the zero-length check. Either
        // way the line stays on the per-artist path, which is the contract.
        let points = [[10.0, 10.0], [10.0, 10.0]];
        assert!(reason_for(&points, butt(), 1.0).is_some());
    }

    #[test]
    fn a_three_point_line_keeps_the_line_on_the_per_artist_path() {
        let points = [[10.0, 10.0], [20.0, 20.0], [30.0, 10.0]];
        assert_eq!(
            reason_for(&points, butt(), 1.0),
            Some(LegacyReason::PointCount)
        );
    }

    #[test]
    fn an_out_of_range_alpha_keeps_the_line_on_the_per_artist_path() {
        let points = [[10.0, 10.0], [34.0, 13.0]];
        assert_eq!(reason_for(&points, butt(), 1.5), Some(LegacyReason::Alpha));
    }

    #[test]
    fn a_dash_request_never_qualifies() {
        let line = short_line(&[[10.0, 10.0], [34.0, 13.0]]);
        let view = view();
        let mut preparer = LinePreparer::new(PrepareLimits::default())
            .unwrap_or_else(|error| panic!("preparer: {error:?}"));
        let outcome = preparer
            .prepare(&line, &view)
            .unwrap_or_else(|error| panic!("prepare: {error:?}"));
        assert_eq!(
            legacy_reason(outcome.prepared, butt(), true, 1.0, 2.0),
            Some(LegacyReason::Dash)
        );
    }
}
