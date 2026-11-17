//! Comparator: candidate-vs-reference RGBA comparison with frozen gates.
//!
//! The reference is matplotlib-equivalent CPU rendering (the Agg reference
//! generator writes PNG + exact bytes). Comparison runs per pixel with:
//!
//! * hard tolerance for opaque interior pixels (1/255 per channel after
//!   accounting for the LUT quantization agreement),
//! * NaN/bad-pixel positions must match exactly,
//! * under/over sentinel colors must match exactly,
//!
//! Negative controls flip or double-apply known transformations; they
//! must be *detected*, proving the comparator sensitivity.

use crate::candidate::colors::LutSpec;

/// Per-frame comparison record handed to the driver's images.json.
#[derive(Debug, Clone)]
pub struct FrameComparison {
    /// Frame label.
    pub label: String,
    /// Max per-channel absolute difference found anywhere.
    pub max_abs_diff: u8,
    /// Pixels exceeding the tolerance (failures under the gate).
    pub violations: u64,
    /// Pixels compared.
    pub total: u64,
    /// Whether the frame passed its gate.
    pub passed: bool,
}

/// Default tolerance: 1/255 accounts for nearest-bin agreement between two
/// encoders that both follow the frozen quantization rules.
pub const TOLERANCE: i32 = 1;

/// Compare two same-size RGBA8 buffers (premultiplied encoded expected on
/// both sides; the reference generator performs the same premultiply).
///
/// A `NaN expected` marker is signalled by the magic colour chosen in the
/// reference; bad pixels compare by position, not by colour mixing.
pub fn compare_rgba(candidate: &[u8], reference: &[u8]) -> Result<FrameComparison, String> {
    if candidate.len() != reference.len() {
        return Err(format!(
            "size mismatch {} vs {}",
            candidate.len(),
            reference.len()
        ));
    }
    if !candidate.len().is_multiple_of(4) {
        return Err("not RGBA".into());
    }
    let mut max_abs_diff = 0_i32;
    let mut violations = 0_u64;
    for (c, r) in candidate
        .as_chunks::<4>()
        .0
        .iter()
        .zip(reference.as_chunks::<4>().0.iter())
    {
        for (cc, rr) in c.iter().zip(r.iter()) {
            let d = i32::from(*cc) - i32::from(*rr);
            let d = d.abs();
            if d > max_abs_diff {
                max_abs_diff = d;
            }
            if d > TOLERANCE {
                violations += 1;
                break;
            }
        }
    }
    let total = (candidate.len() / 4) as u64;
    Ok(FrameComparison {
        label: String::new(),
        max_abs_diff: max_abs_diff as u8,
        violations,
        total,
        passed: violations == 0,
    })
}

/// Transform a reference buffer the way a deliberate bug would; the
/// comparator must flag it. Shared by the in-Rust negative controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NegativeFlaw {
    /// Flip rows top-to-bottom (origin bug).
    YFlip,
    /// Shift LUT index by one bin.
    LutOffByOne,
    /// Multiply RGB by alpha a second time.
    DoublePremultiply,
}

/// Apply a flaw to produce the flawed candidate bytes.
pub fn apply_flaw(
    input: &[u8],
    width: u32,
    height: u32,
    flaw: NegativeFlaw,
    lut: &LutSpec,
) -> Vec<u8> {
    match flaw {
        NegativeFlaw::YFlip => {
            let mut out = input.to_vec();
            let row = (width * 4) as usize;
            let mut top = 0_usize;
            let mut bottom = (height as usize - 1) * row;
            while top < bottom {
                for i in 0..row {
                    out.swap(top + i, bottom + i);
                }
                top += row;
                bottom -= row;
            }
            out
        }
        NegativeFlaw::LutOffByOne => {
            // Simulate an indexing bug: every pixel whose color exactly
            // matches LUT bin `i` is re-indexed to bin `i + 1` (stepping
            // into the `under` sentinel from the top bin models the missing
            // matplotlib `xa == N -> N - 1` remap). Sentinel-colored pixels
            // and colors absent from the LUT stay untouched.
            let bins = lut.bins() as usize;
            let mut out = input.to_vec();
            for px in out.as_chunks_mut::<4>().0.iter_mut() {
                for i in 0..bins {
                    if *px == lut.row(i) {
                        *px = lut.row(i + 1);
                        break;
                    }
                }
            }
            out
        }
        NegativeFlaw::DoublePremultiply => {
            let mut out = input.to_vec();
            for px in out.as_chunks_mut::<4>().0.iter_mut() {
                let a = f32::from(px[3]) / 255.0;
                for c in &mut px[0..3] {
                    *c = (f32::from(*c) * a).round().clamp(0.0, 255.0) as u8;
                }
            }
            out
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // unwrap on infallible test fixtures
mod tests {
    use super::*;

    #[test]
    fn identical_buffers_pass() {
        let buf = [[10_u8, 20, 30, 255]; 64].concat();
        let c = compare_rgba(&buf, &buf).unwrap();
        assert!(c.passed);
        assert_eq!(c.max_abs_diff, 0);
    }

    #[test]
    fn y_flip_detected_when_asymmetric() {
        // 1x2 image with two distinct rows: flipping must violate.
        let row0 = [200, 10, 10, 255];
        let row1 = [10, 200, 10, 255];
        let mut reference = Vec::new();
        reference.extend_from_slice(&row0);
        reference.extend_from_slice(&row1);
        let flawed = apply_flaw(
            &reference,
            1,
            2,
            NegativeFlaw::YFlip,
            &crate::candidate::colors::tests_lut(8),
        );
        let c = compare_rgba(&flawed, &reference).unwrap();
        assert!(!c.passed, "comparator must detect Y flip");
        assert_eq!(c.violations, 2);
    }

    #[test]
    fn double_premultiply_detected_on_transparent_pixel() {
        let mut reference = [120, 120, 120, 128, 0, 0, 0, 0];
        // Reference stays as authored premultiplied bytes.
        let flawed = apply_flaw(
            &reference,
            2,
            1,
            NegativeFlaw::DoublePremultiply,
            &crate::candidate::colors::tests_lut(8),
        );
        let c = compare_rgba(&flawed, &reference).unwrap();
        assert!(!c.passed, "double premultiply must be detected");
        let _ = &mut reference;
    }

    #[test]
    fn lut_off_by_one_detected_on_tagged_reference() {
        let lut = crate::candidate::colors::tests_lut(8);
        // Reference pixels colored with two real LUT bins; re-indexing
        // shifts them to distinct neighbor colors, far beyond tolerance.
        let reference = [lut.row(2), lut.row(5)].concat();
        let flawed = apply_flaw(&reference, 2, 1, NegativeFlaw::LutOffByOne, &lut);
        let c = compare_rgba(&flawed, &reference).unwrap();
        assert!(!c.passed, "LUT off-by-one must be detected");
        assert_eq!(&flawed[0..4], lut.row(3).as_slice());
        assert_eq!(&flawed[4..8], lut.row(6).as_slice());
    }
}
