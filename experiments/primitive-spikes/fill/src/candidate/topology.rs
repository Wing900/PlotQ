//! Topology: input normalisation, winding, self-intersection detection and the
//! band split rules.
//!
//! # Why this module exists separately
//!
//! A tessellator's preconditions are the input's properties, so the checks that
//! establish them must be readable and testable on their own. `earcut`'s own
//! documentation says its handling of complex input is not guaranteed correct
//! for every case, so a candidate cannot delegate validation to it. Every
//! rejection here is a [`FillError`] the caller sees before any GPU state
//! exists.
//!
//! # Normalisation rules
//!
//! 1. A repeated closing point is dropped: `[p0, p1, p2, p0]` becomes
//!    `[p0, p1, p2]`.
//! 2. Adjacent duplicate points are dropped, including a duplicate that only
//!    appears after dropping the closing point.
//! 3. An edge shorter than [`MERGE_TOLERANCE_PX`] is merged into its
//!    predecessor, because its normal is numerically meaningless and a
//!    tessellator may emit a sliver there.
//! 4. Winding is normalised to counter-clockwise by reversing the ring when the
//!    signed area is negative. The original winding is reported, so a caller
//!    can tell a CW input from a CCW one.
//!
//! # Band rules
//!
//! A band is two monotone-in-x sample arrays. A sample whose lower or upper
//! value is NaN breaks the run: the run before it is emitted, the NaN sample is
//! dropped, and a new run starts at the next finite sample. A sample where the
//! upper value falls below the lower value is a crossing; the first crossing is
//! reported as [`FillError::BandCrossing`] unless the caller asked for a split,
//! in which case the run is cut at the crossing sample.

use super::request::FillError;

/// Edges shorter than this many display pixels merge into their predecessor.
pub const MERGE_TOLERANCE_PX: f64 = 1e-3;

/// Absolute signed area below this many square display pixels is zero area.
pub const AREA_TOLERANCE_PX2: f64 = 1e-6;

/// Winding of a normalised ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Winding {
    /// Counter-clockwise, positive signed area.
    CounterClockwise,
    /// Clockwise, negative signed area.
    Clockwise,
}

/// One normalised outline.
#[derive(Debug, Clone, PartialEq)]
pub struct Topology {
    /// Points in data space, counter-clockwise, no duplicate neighbours.
    pub points: Vec<[f64; 2]>,
    /// Winding of the input ring before normalisation.
    pub input_winding: Winding,
    /// Signed area of the normalised ring in data units squared.
    pub area: f64,
    /// Points dropped by the closing-point, duplicate and short-edge rules.
    pub dropped: usize,
}

/// Signed area of a closed ring: positive for counter-clockwise.
pub fn signed_area(points: &[[f64; 2]]) -> f64 {
    let mut sum = 0.0;
    for index in 0..points.len() {
        let a = points[index];
        let b = points[(index + 1) % points.len()];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum * 0.5
}

/// Normalise one closed ring into a counter-clockwise outline.
///
/// # Errors
///
/// [`FillError::NonFiniteCoordinate`] for a NaN or infinite coordinate,
/// [`FillError::Degenerate`] when fewer than three distinct points survive and
/// [`FillError::ZeroArea`] when the absolute signed area is below
/// [`AREA_TOLERANCE_PX2`].
pub fn normalise(points: &[[f64; 2]]) -> Result<Topology, FillError> {
    if points
        .iter()
        .any(|p| !p[0].is_finite() || !p[1].is_finite())
    {
        return Err(FillError::NonFiniteCoordinate);
    }
    let mut dropped = 0;
    let mut ring: Vec<[f64; 2]> = Vec::with_capacity(points.len());
    for &point in points {
        if let Some(&last) = ring.last() {
            let dx = point[0] - last[0];
            let dy = point[1] - last[1];
            if dx * dx + dy * dy <= MERGE_TOLERANCE_PX * MERGE_TOLERANCE_PX {
                dropped += 1;
                continue;
            }
        }
        ring.push(point);
    }
    if ring.len() > 1 {
        let first = ring[0];
        let last = ring[ring.len() - 1];
        let dx = first[0] - last[0];
        let dy = first[1] - last[1];
        if dx * dx + dy * dy <= MERGE_TOLERANCE_PX * MERGE_TOLERANCE_PX {
            ring.pop();
            dropped += 1;
        }
    }
    if ring.len() < 3 {
        return Err(FillError::Degenerate { points: ring.len() });
    }
    let area = signed_area(&ring);
    if area.abs() <= AREA_TOLERANCE_PX2 {
        return Err(FillError::ZeroArea { area });
    }
    let input_winding = if area >= 0.0 {
        Winding::CounterClockwise
    } else {
        Winding::Clockwise
    };
    if area < 0.0 {
        ring.reverse();
    }
    Ok(Topology {
        points: ring,
        input_winding,
        area: area.abs(),
        dropped,
    })
}

/// Orientation of the triple `(a, b, c)`: positive for a left turn.
fn orient(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn on_segment(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    c[0] >= a[0].min(b[0]) - 1e-12
        && c[0] <= a[0].max(b[0]) + 1e-12
        && c[1] >= a[1].min(b[1]) - 1e-12
        && c[1] <= a[1].max(b[1]) + 1e-12
}

fn segments_cross(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let d1 = orient(c, d, a);
    let d2 = orient(c, d, b);
    let d3 = orient(a, b, c);
    let d4 = orient(a, b, d);
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    (d1 == 0.0 && on_segment(c, d, a))
        || (d2 == 0.0 && on_segment(c, d, b))
        || (d3 == 0.0 && on_segment(a, b, c))
        || (d4 == 0.0 && on_segment(a, b, d))
}

/// Find the first edge that crosses a non-adjacent edge of the same ring.
///
/// Adjacent edges share an endpoint by construction, so they are skipped. A
/// ring whose first and last edges touch at the closing vertex is skipped the
/// same way.
pub fn find_self_intersection(points: &[[f64; 2]]) -> Option<usize> {
    let count = points.len();
    if count < 4 {
        return None;
    }
    for i in 0..count {
        let a = points[i];
        let b = points[(i + 1) % count];
        for j in (i + 1)..count {
            if j == i || (j + 1) % count == i || (i + 1) % count == j {
                continue;
            }
            let c = points[j];
            let d = points[(j + 1) % count];
            if segments_cross(a, b, c, d) {
                return Some(i);
            }
        }
    }
    None
}

/// One run of a band: a contiguous sample range with finite, non-crossed
/// boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BandRun {
    /// First sample index of the run.
    pub start: usize,
    /// One past the last sample index of the run.
    pub end: usize,
}

/// Result of splitting a band into runs.
#[derive(Debug, Clone, PartialEq)]
pub struct BandSplit {
    /// Runs with at least two samples.
    pub runs: Vec<BandRun>,
    /// Samples dropped because a boundary value was NaN.
    pub nan_samples: usize,
    /// Runs cut because the boundaries crossed.
    pub crossing_cuts: usize,
}

/// Split a band into runs at NaN samples and boundary crossings.
///
/// # Errors
///
/// [`FillError::BandLengthMismatch`] when the arrays differ in length,
/// [`FillError::BandTooShort`] when fewer than two samples were supplied and
/// [`FillError::BandCrossing`] when `allow_crossing_split` is false and a
/// crossing exists.
pub fn split_band(
    lower: &[f64],
    upper: &[f64],
    allow_crossing_split: bool,
) -> Result<BandSplit, FillError> {
    if lower.len() != upper.len() {
        return Err(FillError::BandLengthMismatch {
            lower: lower.len(),
            upper: upper.len(),
        });
    }
    if lower.len() < 2 {
        return Err(FillError::BandTooShort {
            samples: lower.len(),
        });
    }
    let mut runs = Vec::new();
    let mut nan_samples = 0;
    let mut crossing_cuts = 0;
    let mut start: Option<usize> = None;
    for index in 0..lower.len() {
        let lo = lower[index];
        let hi = upper[index];
        if !lo.is_finite() || !hi.is_finite() {
            nan_samples += 1;
            if let Some(begin) = start.take() {
                push_run(&mut runs, begin, index);
            }
            continue;
        }
        if hi < lo {
            if !allow_crossing_split {
                return Err(FillError::BandCrossing { sample: index });
            }
            crossing_cuts += 1;
            if let Some(begin) = start.take() {
                push_run(&mut runs, begin, index);
            }
            continue;
        }
        if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(begin) = start.take() {
        push_run(&mut runs, begin, lower.len());
    }
    Ok(BandSplit {
        runs,
        nan_samples,
        crossing_cuts,
    })
}

fn push_run(runs: &mut Vec<BandRun>, start: usize, end: usize) {
    if end.saturating_sub(start) >= 2 {
        runs.push(BandRun { start, end });
    }
}

#[cfg(test)]
mod tests {
    use super::{BandRun, Winding, find_self_intersection, normalise, signed_area, split_band};
    use crate::candidate::request::FillError;

    fn square() -> [[f64; 2]; 4] {
        [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]
    }

    #[test]
    fn signed_area_is_positive_for_counter_clockwise() {
        assert!((signed_area(&square()) - 100.0).abs() < 1e-9);
        let mut reversed = square();
        reversed.reverse();
        assert!((signed_area(&reversed) + 100.0).abs() < 1e-9);
    }

    fn ok<T, E: std::fmt::Debug>(result: Result<T, E>) -> T {
        match result {
            Ok(value) => value,
            Err(error) => panic!("unexpected error: {error:?}"),
        }
    }

    #[test]
    fn clockwise_input_is_normalised_and_reported() {
        let mut points = square();
        points.reverse();
        let topology = ok(normalise(&points));
        assert_eq!(topology.input_winding, Winding::Clockwise);
        assert!((topology.area - 100.0).abs() < 1e-9);
        assert!(signed_area(&topology.points) > 0.0);
    }

    #[test]
    fn repeated_closing_point_is_dropped() {
        let mut points = square().to_vec();
        points.push([0.0, 0.0]);
        let topology = ok(normalise(&points));
        assert_eq!(topology.points.len(), 4);
        assert_eq!(topology.dropped, 1);
    }

    #[test]
    fn adjacent_duplicate_is_dropped() {
        let points = vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 0.0],
            [10.0, 10.0],
            [0.0, 10.0],
        ];
        let topology = ok(normalise(&points));
        assert_eq!(topology.points.len(), 4);
        assert_eq!(topology.dropped, 1);
    }

    #[test]
    fn too_few_points_are_degenerate() {
        let points = vec![[0.0, 0.0], [1.0, 1.0], [1.0, 1.0]];
        assert_eq!(normalise(&points), Err(FillError::Degenerate { points: 2 }));
    }

    #[test]
    fn collinear_ring_is_zero_area() {
        let points = vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]];
        assert!(matches!(
            normalise(&points),
            Err(FillError::ZeroArea { .. })
        ));
    }

    #[test]
    fn nan_coordinate_is_rejected() {
        let points = vec![[0.0, 0.0], [f64::NAN, 0.0], [1.0, 1.0]];
        assert_eq!(normalise(&points), Err(FillError::NonFiniteCoordinate));
    }

    #[test]
    fn bowtie_is_self_intersecting() {
        let points = [[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]];
        assert_eq!(find_self_intersection(&points), Some(0));
    }

    #[test]
    fn convex_and_concave_rings_do_not_self_intersect() {
        assert_eq!(find_self_intersection(&square()), None);
        let concave = [
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 4.0],
            [4.0, 4.0],
            [4.0, 10.0],
            [0.0, 10.0],
        ];
        assert_eq!(find_self_intersection(&concave), None);
    }

    #[test]
    fn band_nan_splits_runs() {
        let lower = [0.0, 1.0, f64::NAN, 3.0, 4.0];
        let upper = [1.0, 2.0, f64::NAN, 4.0, 5.0];
        let split = ok(split_band(&lower, &upper, false));
        assert_eq!(split.nan_samples, 1);
        assert_eq!(
            split.runs,
            vec![BandRun { start: 0, end: 2 }, BandRun { start: 3, end: 5 }]
        );
    }

    #[test]
    fn band_crossing_is_rejected_without_split() {
        let lower = [0.0, 5.0, 2.0];
        let upper = [1.0, 4.0, 3.0];
        assert_eq!(
            split_band(&lower, &upper, false),
            Err(FillError::BandCrossing { sample: 1 })
        );
    }

    #[test]
    fn band_crossing_splits_when_allowed() {
        let lower = [0.0, 5.0, 2.0, 3.0];
        let upper = [1.0, 4.0, 3.0, 4.0];
        let split = ok(split_band(&lower, &upper, true));
        assert_eq!(split.crossing_cuts, 1);
        assert_eq!(split.runs, vec![BandRun { start: 2, end: 4 }]);
    }

    #[test]
    fn band_length_mismatch_is_rejected() {
        let lower = [0.0, 1.0, 2.0];
        let upper = [1.0, 2.0];
        assert_eq!(
            split_band(&lower, &upper, false),
            Err(FillError::BandLengthMismatch { lower: 3, upper: 2 })
        );
    }
}
