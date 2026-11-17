//! Precision: anchor-local `f32` encoding with an explicit screen-pixel budget.
//!
//! Two independent quantities reach the GPU as `f32` and both need a budget.
//!
//! # Positions
//!
//! `f64` display coordinates are authoritative. Each point is encoded as a
//! small local offset from a per-Collection anchor: `local = display - anchor`.
//! A value of magnitude `m` stored in `f32` has absolute error at most
//! `m * 2^-24`, so the positional error is `max_local * 2^-24` and the anchor
//! is the bounding-box centre to halve `max_local`.
//!
//! # Size
//!
//! The marker scale is `k = sqrt(s) * dpi / 72`, the value Matplotlib's
//! `_CollectionWithSizes.set_sizes` writes into the transform. It is carried as
//! one `f32` per instance, so its error is `k * 2^-24`. A marker whose own
//! radius is smaller than its scale error would be drawn at the wrong size, so
//! [`check_size_budget`] rejects it with [`MarkerError::SizeBudget`].
//!
//! Both budgets default to [`DEFAULT_BUDGET_PX`], the same 0.01 px the stroke
//! module uses for `width_points / 72 * dpi`.

use super::request::MarkerError;

/// `f32` machine epsilon as a relative magnitude bound, `2^-24`.
pub const F32_RELATIVE_ERROR: f64 = 5.960_464_477_539_063e-8;

/// Default screen-pixel error budget for a position or a scale.
pub const DEFAULT_BUDGET_PX: f64 = 0.01;

/// Anchor plus the largest local magnitude the point set needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    /// Display-pixel position of the anchor.
    pub anchor: [f64; 2],
    /// Largest absolute local coordinate on either axis.
    pub max_local: f64,
}

/// Choose an anchor for a display-space point set.
///
/// The anchor is the bounding-box centre, which halves the largest local
/// magnitude relative to an origin anchor. An empty set anchors at the origin
/// with a zero local magnitude.
pub fn choose_anchor(points: &[[f64; 2]]) -> Anchor {
    if points.is_empty() {
        return Anchor {
            anchor: [0.0, 0.0],
            max_local: 0.0,
        };
    }
    let mut min = [f64::INFINITY, f64::INFINITY];
    let mut max = [f64::NEG_INFINITY, f64::NEG_INFINITY];
    for point in points {
        min[0] = min[0].min(point[0]);
        min[1] = min[1].min(point[1]);
        max[0] = max[0].max(point[0]);
        max[1] = max[1].max(point[1]);
    }
    let anchor = [(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5];
    let mut max_local: f64 = 0.0;
    for point in points {
        max_local = max_local
            .max((point[0] - anchor[0]).abs())
            .max((point[1] - anchor[1]).abs());
    }
    Anchor { anchor, max_local }
}

/// Worst-case positional error in display pixels for one anchor.
pub fn budget_error(anchor: &Anchor) -> f64 {
    anchor.max_local * F32_RELATIVE_ERROR
}

/// Reject an anchor whose `f32` error exceeds the budget.
///
/// # Errors
///
/// [`MarkerError::PrecisionBudget`] when the error exceeds `budget_px`.
pub fn check_budget(anchor: &Anchor, budget_px: f64) -> Result<(), MarkerError> {
    let error = budget_error(anchor);
    if error > budget_px {
        return Err(MarkerError::PrecisionBudget {
            max_local: anchor.max_local,
            budget: budget_px,
        });
    }
    Ok(())
}

/// Encode one display point as an `f32` local offset from the anchor.
pub fn encode_local(point: [f64; 2], anchor: &Anchor) -> [f32; 2] {
    [
        (point[0] - anchor.anchor[0]) as f32,
        (point[1] - anchor.anchor[1]) as f32,
    ]
}

/// The marker scale `sqrt(s) * dpi / 72` in display pixels.
///
/// # Errors
///
/// [`MarkerError::InvalidSize`] when `s` is negative, NaN or infinite.
pub fn size_px(s: f64, dpi: f64) -> Result<f64, MarkerError> {
    if !s.is_finite() || s < 0.0 {
        return Err(MarkerError::InvalidSize { size: s });
    }
    if !dpi.is_finite() || dpi <= 0.0 {
        return Err(MarkerError::InvalidSize { size: dpi });
    }
    Ok(s.sqrt() * dpi / 72.0)
}

/// Worst-case `f32` error of one marker scale in display pixels.
pub fn size_error(size_px: f64) -> f64 {
    size_px * F32_RELATIVE_ERROR
}

/// Reject a marker scale whose `f32` error exceeds the budget.
///
/// # Errors
///
/// [`MarkerError::SizeBudget`] when the error exceeds `budget_px`.
pub fn check_size_budget(size_px: f64, budget_px: f64) -> Result<(), MarkerError> {
    let error = size_error(size_px);
    if error > budget_px {
        return Err(MarkerError::SizeBudget {
            size_px,
            budget: budget_px,
        });
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{
        Anchor, DEFAULT_BUDGET_PX, budget_error, check_budget, check_size_budget, choose_anchor,
        encode_local, size_error, size_px,
    };
    use crate::candidate::request::MarkerError;

    #[test]
    fn anchor_is_the_bounding_box_centre() {
        let points = [[10.0, 20.0], [30.0, 60.0]];
        let anchor = choose_anchor(&points);
        assert_eq!(anchor.anchor, [20.0, 40.0]);
        assert!((anchor.max_local - 20.0).abs() < 1e-12);
    }

    #[test]
    fn encoded_local_round_trips_within_the_budget() {
        let points = [[100.0, 100.0], [140.0, 180.0]];
        let anchor = choose_anchor(&points);
        for point in points {
            let local = encode_local(point, &anchor);
            let restored = [
                f64::from(local[0]) + anchor.anchor[0],
                f64::from(local[1]) + anchor.anchor[1],
            ];
            assert!((restored[0] - point[0]).abs() <= budget_error(&anchor) + 1e-9);
            assert!((restored[1] - point[1]).abs() <= budget_error(&anchor) + 1e-9);
        }
    }

    #[test]
    fn huge_offset_exceeds_a_tight_budget() {
        let points = [[0.0, 0.0], [20_000_000.0, 20_000_000.0]];
        let anchor = choose_anchor(&points);
        assert!(matches!(
            check_budget(&anchor, DEFAULT_BUDGET_PX),
            Err(MarkerError::PrecisionBudget { .. })
        ));
    }

    #[test]
    fn screen_sized_points_fit_the_screen_budget() {
        let points = [[0.0, 0.0], [800.0, 600.0]];
        let anchor = choose_anchor(&points);
        assert!(check_budget(&anchor, DEFAULT_BUDGET_PX).is_ok());
    }

    #[test]
    fn empty_set_anchors_at_origin() {
        let anchor = choose_anchor(&[]);
        assert_eq!(
            anchor,
            Anchor {
                anchor: [0.0, 0.0],
                max_local: 0.0
            }
        );
    }

    #[test]
    fn size_scale_is_sqrt_s_times_dpi_over_72() {
        let k = size_px(36.0, 100.0).expect("size");
        assert!((k - 6.0 * 100.0 / 72.0).abs() < 1e-12);
        let k200 = size_px(36.0, 200.0).expect("size");
        assert!((k200 - 2.0 * k).abs() < 1e-12);
    }

    #[test]
    fn size_zero_is_legal_and_negative_is_not() {
        assert!((size_px(0.0, 100.0).expect("zero")).abs() < 1e-12);
        assert!(matches!(
            size_px(-1.0, 100.0),
            Err(MarkerError::InvalidSize { .. })
        ));
        assert!(matches!(
            size_px(f64::NAN, 100.0),
            Err(MarkerError::InvalidSize { .. })
        ));
    }

    #[test]
    fn size_budget_rejects_an_enormous_marker() {
        let huge = size_px(1.0e20, 100.0).expect("size");
        assert!(matches!(
            check_size_budget(huge, DEFAULT_BUDGET_PX),
            Err(MarkerError::SizeBudget { .. })
        ));
        let normal = size_px(36.0, 100.0).expect("size");
        assert!(check_size_budget(normal, DEFAULT_BUDGET_PX).is_ok());
        assert!(size_error(normal) < DEFAULT_BUDGET_PX);
    }
}
