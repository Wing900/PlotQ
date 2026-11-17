//! Precision: anchor-local f32 encoding with an explicit screen-pixel budget.
//!
//! Scientific coordinates are authoritative in `f64`. The GPU consumes `f32`,
//! so every point is encoded as a small local offset from a per-mesh anchor:
//! `local = display - anchor`. The anchor itself travels as an `f32` display
//! position, and the shader adds the two. The error a caller must budget for is
//! therefore the `f32` quantisation of the largest local offset, not of the
//! absolute coordinate.
//!
//! # Budget
//!
//! A value of magnitude `m` stored in `f32` has absolute error at most
//! `m * 2^-24`. The encoded local magnitude is bounded by
//! `max(|local_x|, |local_y|)`, so the worst-case positional error in display
//! pixels is `max_local * 2^-24`. [`check_budget`] rejects a mesh whose error
//! exceeds the caller's budget instead of drawing a misplaced edge.

use super::request::FillError;

/// `f32` machine epsilon as a relative magnitude bound, `2^-24`.
pub const F32_RELATIVE_ERROR: f64 = 5.960_464_477_539_063e-8;

/// Default screen-pixel error budget.
pub const DEFAULT_BUDGET_PX: f64 = 0.05;

/// Anchor plus the largest local magnitude the mesh needs.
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
/// [`FillError::PrecisionBudget`] when the error exceeds `budget_px`.
pub fn check_budget(anchor: &Anchor, budget_px: f64) -> Result<(), FillError> {
    let error = budget_error(anchor);
    if error > budget_px {
        return Err(FillError::PrecisionBudget {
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

#[cfg(test)]
mod tests {
    use super::{Anchor, budget_error, check_budget, choose_anchor, encode_local};
    use crate::candidate::request::FillError;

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
            check_budget(&anchor, 0.05),
            Err(FillError::PrecisionBudget { .. })
        ));
    }

    #[test]
    fn screen_sized_mesh_fits_the_screen_budget() {
        let points = [[0.0, 0.0], [800.0, 600.0]];
        let anchor = choose_anchor(&points);
        assert!(check_budget(&anchor, 1.0).is_ok());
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
}
