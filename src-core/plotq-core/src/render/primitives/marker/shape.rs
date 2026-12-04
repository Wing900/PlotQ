//! Per-shape geometry: the quad template and the frozen circle segment count.
//!
//! # Two arms, one shape description
//!
//! The product draws every marker as one quad and evaluates a signed distance
//! in the fragment stage, so the CPU only needs the quad half-extent and the
//! shape code. The distance functions live in `marker.wgsl`, next to the
//! coverage profile that consumes them.
//!
//! # Distance functions
//!
//! The shader follows Rougier, JCGT 2014, Listings 6-8, with Matplotlib's
//! geometry substituted where the two differ:
//!
//! - circle: `length(P) - size/2`, verbatim.
//! - square: `max(|P.x|, |P.y|) - size/2`, which is Rougier's Listing 7
//!   rewritten without the `sqrt(2)` factor because Matplotlib's square is
//!   axis-aligned with side `size`, not diagonal `size`.
//! - triangle: Matplotlib's `^` is `(0, 0.5), (-0.5, -0.5), (0.5, -0.5)` in
//!   units of `size`, so its half-width and half-height are both `size/2` and
//!   its area is `size * size / 2`. The distance is the max of two half-planes.
//!
//! Negative is inside, positive is outside, and the unit is display pixels.

/// Sagitta bound in display pixels for the frozen circle.
///
/// The same 0.2 px bound the stroke module uses for its round caps, so a
/// marker circle and a line cap of the same radius deviate from a true circle
/// by the same amount.
pub const CIRCLE_SAGITTA_PX: f64 = 0.2;

/// The four corners of the marker quad, in units of the quad half-extent.
///
/// `[-1,-1], [1,-1], [-1,1], [1,1]` as a triangle strip. The vertex stage
/// multiplies by the half-extent, which is
/// `size_px * sqrt(2) / 2 + edge_px / 2 + aa_px`, the smallest square that
/// contains the shape plus its centred stroke plus the AA feather.
pub const QUAD_CORNERS: [[f32; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]];

/// The quad a marker draws, in display pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuadTemplate {
    /// Half-extent in display pixels.
    pub half_extent_px: f32,
    /// Corners in units of the half-extent.
    pub corners: [[f32; 2]; 4],
}

/// Build the quad for one marker.
///
/// `size_px` is `sqrt(s) * dpi / 72`, `edge_px` the stroke width in display
/// pixels and `aa_px` the AA feather. The half-extent covers the shape's
/// circumradius (`size_px * sqrt(2) / 2`), half the centred stroke and the
/// feather, which is Rougier's `v_size / 2` with the AA term folded in.
pub fn quad_template(size_px: f32, edge_px: f32, aa_px: f32) -> QuadTemplate {
    let circumradius = size_px * std::f32::consts::SQRT_2 * 0.5;
    QuadTemplate {
        half_extent_px: circumradius + edge_px * 0.5 + aa_px,
        corners: QUAD_CORNERS,
    }
}

/// Sagitta of an `n`-segment circle of radius `radius_px`.
pub fn circle_sagitta_px(radius_px: f64, segments: usize) -> f64 {
    if segments == 0 {
        return radius_px;
    }
    radius_px * (1.0 - (std::f64::consts::PI / segments as f64).cos())
}

#[cfg(test)]
mod tests {
    use super::{QUAD_CORNERS, circle_sagitta_px, quad_template};

    #[test]
    fn quad_covers_the_shape_the_stroke_and_the_feather() {
        let quad = quad_template(10.0, 2.0, 1.0);
        let expected = 10.0 * std::f32::consts::SQRT_2 * 0.5 + 1.0 + 1.0;
        assert!((quad.half_extent_px - expected).abs() < 1e-6);
        assert_eq!(quad.corners, QUAD_CORNERS);
    }

    #[test]
    fn zero_size_still_has_the_feather() {
        let quad = quad_template(0.0, 0.0, 1.0);
        assert!((quad.half_extent_px - 1.0).abs() < 1e-6);
    }

    #[test]
    fn sagitta_shrinks_with_more_segments() {
        let coarse = circle_sagitta_px(10.0, 8);
        let fine = circle_sagitta_px(10.0, 64);
        assert!(fine < coarse);
        assert!(fine < 0.2);
    }
}
