//! Image comparison: semantic metrics, region masks and the negative-control
//! detector.
//!
//! # Metrics
//!
//! Every comparison reports:
//!
//! - `area_ratio`: covered-pixel count of the candidate over the reference.
//!   Coverage is straight alpha above 128, which is the half-covered rule Agg's
//!   own coverage threshold uses.
//! - `interior_mismatch`: fraction of pixels inside the reference's eroded
//!   coverage whose colour differs by more than [`INTERIOR_TOLERANCE`]. Interior
//!   pixels carry no antialiasing, so this is the semantic check.
//! - `boundary_mismatch`: fraction of pixels in the one-pixel boundary band
//!   whose coverage differs. Agg computes exact area coverage while MSAA4 keeps
//!   four samples, so this number is reported separately and never fails a
//!   scene on its own.
//! - `max_channel_delta`: largest per-channel difference anywhere.
//!
//! # Negative controls
//!
//! [`detect_negative_control`] answers the other question: would this
//! comparison notice a broken frame? It is fed a deliberately corrupted
//! candidate and must report a failure. The marker harness uses two defects,
//! one geometric and one in transparency:
//!
//! - geometric: the marker scale is doubled, so every marker is twice as wide
//!   as the reference;
//! - transparency: the two translucent markers of the overlap scene are drawn
//!   in the opposite order, so the composited colour at the overlap differs
//!   while the covered area does not.
//!
//! A comparison that passes a corrupted frame is worthless evidence, so the
//! harness counts detected controls and reports which class each one covered.

/// Interior pixels must match within this per-channel difference.
pub const INTERIOR_TOLERANCE: u8 = 2;

/// Alpha above this counts as covered.
pub const COVERAGE_THRESHOLD: u8 = 128;

/// One image comparison result.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    /// Candidate covered pixels over reference covered pixels.
    pub area_ratio: f64,
    /// Fraction of reference interior pixels whose colour differs.
    pub interior_mismatch: f64,
    /// Fraction of boundary-band pixels whose coverage differs.
    pub boundary_mismatch: f64,
    /// Largest per-channel absolute difference.
    pub max_channel_delta: u8,
    /// Reference covered pixels.
    pub reference_covered: u64,
    /// Candidate covered pixels.
    pub candidate_covered: u64,
    /// Whether the comparison found a semantic failure.
    pub semantic_failure: bool,
}

/// Compare a candidate against a reference at the same size.
///
/// # Errors
///
/// Returns a message when the sizes differ or a buffer is not one tightly
/// packed RGBA8 image.
pub fn compare_images(
    reference: &[u8],
    candidate: &[u8],
    width: u32,
    height: u32,
) -> Result<Comparison, String> {
    let expected = width as usize * height as usize * 4;
    if reference.len() != expected || candidate.len() != expected {
        return Err(format!(
            "size mismatch: reference {}, candidate {}, expected {expected}",
            reference.len(),
            candidate.len()
        ));
    }
    let covered = |rgba: &[u8], index: usize| rgba[index * 4 + 3] > COVERAGE_THRESHOLD;
    let differs = |a: &[u8], b: &[u8], index: usize| {
        let a_on = a[index * 4 + 3] > COVERAGE_THRESHOLD;
        let b_on = b[index * 4 + 3] > COVERAGE_THRESHOLD;
        if !a_on && !b_on {
            return false;
        }
        if a_on != b_on {
            return true;
        }
        (0..4).any(|channel| {
            a[index * 4 + channel].abs_diff(b[index * 4 + channel]) > INTERIOR_TOLERANCE
        })
    };
    let mut reference_covered = 0_u64;
    let mut candidate_covered = 0_u64;
    let mut interior_total = 0_u64;
    let mut interior_bad = 0_u64;
    let mut boundary_total = 0_u64;
    let mut boundary_bad = 0_u64;
    let mut max_channel_delta = 0_u8;
    let pixel_count = width as usize * height as usize;
    for index in 0..pixel_count {
        let ref_on = covered(reference, index);
        let cand_on = covered(candidate, index);
        if ref_on {
            reference_covered += 1;
        }
        if cand_on {
            candidate_covered += 1;
        }
        for channel in 0..4 {
            let delta = reference[index * 4 + channel].abs_diff(candidate[index * 4 + channel]);
            max_channel_delta = max_channel_delta.max(delta);
        }
        let x = index % width as usize;
        let y = index / width as usize;
        let is_boundary = x == 0
            || y == 0
            || x + 1 == width as usize
            || y + 1 == height as usize
            || [(0isize, 0isize), (1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|(dx, dy)| {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx < 0 || ny < 0 || nx >= width as isize || ny >= height as isize {
                        return false;
                    }
                    let neighbour = (ny as usize) * width as usize + nx as usize;
                    covered(reference, neighbour) != ref_on
                });
        if is_boundary {
            boundary_total += 1;
            if ref_on != cand_on || differs(reference, candidate, index) {
                boundary_bad += 1;
            }
            continue;
        }
        interior_total += 1;
        if differs(reference, candidate, index) {
            interior_bad += 1;
        }
    }
    let area_ratio = if reference_covered == 0 {
        if candidate_covered == 0 {
            1.0
        } else {
            f64::INFINITY
        }
    } else {
        candidate_covered as f64 / reference_covered as f64
    };
    let interior_mismatch = if interior_total == 0 {
        0.0
    } else {
        interior_bad as f64 / interior_total as f64
    };
    let boundary_mismatch = if boundary_total == 0 {
        0.0
    } else {
        boundary_bad as f64 / boundary_total as f64
    };
    let semantic_failure = (area_ratio - 1.0).abs() > 0.02 || interior_mismatch > 0.002;
    Ok(Comparison {
        area_ratio,
        interior_mismatch,
        boundary_mismatch,
        max_channel_delta,
        reference_covered,
        candidate_covered,
        semantic_failure,
    })
}

/// Whether a corrupted candidate is detected by [`compare_images`].
///
/// The harness calls this with a deliberately broken mesh; a `false` result
/// means the comparison is blind to that class of error and the evidence must
/// be reported as such.
pub fn detect_negative_control(
    reference: &[u8],
    corrupted: &[u8],
    width: u32,
    height: u32,
) -> Result<bool, String> {
    let comparison = compare_images(reference, corrupted, width, height)?;
    Ok(comparison.semantic_failure)
}

#[cfg(test)]
mod tests {
    use super::{COVERAGE_THRESHOLD, compare_images, detect_negative_control};

    fn solid(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
        let mut out = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            out.extend_from_slice(&rgba);
        }
        out
    }

    fn ok<T, E: std::fmt::Debug>(result: Result<T, E>) -> T {
        match result {
            Ok(value) => value,
            Err(error) => panic!("unexpected error: {error:?}"),
        }
    }

    #[test]
    fn identical_images_have_no_failure() {
        let image = solid(8, 8, [10, 20, 30, 255]);
        let comparison = ok(compare_images(&image, &image, 8, 8));
        assert!(!comparison.semantic_failure);
        assert!((comparison.area_ratio - 1.0).abs() < 1e-12);
        assert_eq!(comparison.max_channel_delta, 0);
    }

    #[test]
    fn a_missing_region_is_a_semantic_failure() {
        let reference = solid(16, 16, [10, 20, 30, 255]);
        let mut candidate = reference.clone();
        for index in 0..(16 * 8) {
            candidate[index * 4 + 3] = 0;
        }
        let comparison = ok(compare_images(&reference, &candidate, 16, 16));
        assert!(comparison.semantic_failure);
        assert!(comparison.area_ratio < 0.6);
    }

    #[test]
    fn a_colour_shift_inside_a_uniform_image_is_detected() {
        let reference = solid(16, 16, [10, 20, 30, 255]);
        let mut candidate = reference.clone();
        let centre = (8 * 16 + 8) * 4;
        candidate[centre] = 200;
        let comparison = ok(compare_images(&reference, &candidate, 16, 16));
        assert!(comparison.semantic_failure);
        assert!(comparison.max_channel_delta > 100);
    }

    #[test]
    fn coverage_threshold_is_the_half_rule() {
        assert_eq!(COVERAGE_THRESHOLD, 128);
        let reference = solid(4, 4, [0, 0, 0, 255]);
        let candidate = solid(4, 4, [0, 0, 0, 129]);
        let comparison = ok(compare_images(&reference, &candidate, 4, 4));
        assert!((comparison.area_ratio - 1.0).abs() < 1e-12);
    }

    #[test]
    fn negative_control_detects_a_shifted_region() {
        let reference = solid(16, 16, [10, 20, 30, 255]);
        let mut corrupted = reference.clone();
        for index in 0..(16 * 4) {
            corrupted[index * 4 + 3] = 0;
        }
        assert!(ok(detect_negative_control(&reference, &corrupted, 16, 16)));
    }

    #[test]
    fn size_mismatch_is_an_error() {
        assert!(compare_images(&[0; 16], &[0; 32], 2, 2).is_err());
    }
}
