//! Per-shape geometry: distance functions, the quad template and the frozen
//! segment circle.
//!
//! # Two arms, one shape description
//!
//! M1 draws every marker as one quad and evaluates a signed distance in the
//! fragment stage. M0 draws a mesh per shape and relies on rasterisation
//! coverage. Both must produce the same visible extent, so both read the same
//! `size_px` and the same shape code; only the geometry differs.
//!
//! # Distance functions
//!
//! The functions follow Rougier, JCGT 2014, Listings 6-8, with Matplotlib's
//! geometry substituted where the two differ:
//!
//! - circle: `length(P) - size/2`, verbatim.
//! - square: `max(|P.x|, |P.y|) - size/2`, which is Rougier's Listing 7
//!   rewritten without the `sqrt(2)` factor because Matplotlib's square is
//!   axis-aligned with side `size`, not diagonal `size`.
//! - triangle: Matplotlib's `^` is `(0, 0.5), (-0.5, -0.5), (0.5, -0.5)` in
//!   units of `size`, so its half-width and half-height are both `size/2` and
//!   its area is `size * size / 2`. The distance is the max of three
//!   half-planes, evaluated in units of `size`.
//!
//! Negative is inside, positive is outside, and the unit is display pixels.

use super::request::{MarkerError, MarkerShape};

/// Smallest number of segments the frozen circle uses.
pub const MIN_CIRCLE_SEGMENTS: usize = 8;

/// Largest number of segments the frozen circle uses.
///
/// 256 keeps the sagitta bound at a 2000 px radius, which is far beyond any
/// marker a plot draws. A larger circle clamps here and reports the sagitta it
/// actually achieves, so the error is measured rather than assumed.
pub const MAX_CIRCLE_SEGMENTS: usize = 256;

/// Sagitta bound in display pixels for the frozen circle.
///
/// The same 0.2 px bound the stroke module uses for its round caps
/// (`render/primitives/stroke/round_geometry.rs::ARC_SAGITTA_PX`), so a marker
/// circle and a line cap of the same radius deviate from a true circle by the
/// same amount.
pub const CIRCLE_SAGITTA_PX: f64 = 0.2;

/// Segments a circle of radius `radius_px` needs to stay inside the sagitta
/// bound.
///
/// `sagitta = r * (1 - cos(pi / n))`, so `n = ceil(pi / acos(1 - sagitta / r))`.
/// A radius at or below the sagitta bound is a single-pixel shape; it clamps to
/// [`MIN_CIRCLE_SEGMENTS`].
pub fn circle_segments_for(radius_px: f64) -> usize {
    if !radius_px.is_finite() || radius_px <= CIRCLE_SAGITTA_PX {
        return MIN_CIRCLE_SEGMENTS;
    }
    let ratio = 1.0 - CIRCLE_SAGITTA_PX / radius_px;
    let ratio = ratio.clamp(-1.0, 1.0);
    let segments = (std::f64::consts::PI / ratio.acos()).ceil();
    if segments.is_finite() {
        (segments as usize).clamp(MIN_CIRCLE_SEGMENTS, MAX_CIRCLE_SEGMENTS)
    } else {
        MAX_CIRCLE_SEGMENTS
    }
}

/// Sagitta of an `n`-segment circle of radius `radius_px`.
pub fn circle_sagitta_px(radius_px: f64, segments: usize) -> f64 {
    if segments == 0 {
        return radius_px;
    }
    radius_px * (1.0 - (std::f64::consts::PI / segments as f64).cos())
}

/// The four corners of the marker quad, in units of the quad half-extent.
///
/// `[-1,-1], [1,-1], [-1,1], [1,1]` as a triangle strip. The vertex stage
/// multiplies by the half-extent, which is
/// `size_px * sqrt(2) / 2 + edge_px / 2 + aa_px`, the smallest square that
/// contains the shape plus its centred stroke plus the AA feather.
pub fn quad_corners() -> [[f32; 2]; 4] {
    [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]]
}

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
    let half_extent_px = circumradius + edge_px * 0.5 + aa_px;
    QuadTemplate {
        half_extent_px,
        corners: quad_corners(),
    }
}

/// Signed distance from a point to one shape, in display pixels.
///
/// `p` is the offset from the marker centre in display pixels. Negative is
/// inside. `size_px` is the full extent, so the circle's diameter and the
/// square's side are both `size_px`.
pub fn signed_distance(shape: MarkerShape, p: [f64; 2], size_px: f64) -> f64 {
    match shape {
        MarkerShape::Circle => (p[0] * p[0] + p[1] * p[1]).sqrt() - size_px * 0.5,
        MarkerShape::Square => p[0].abs().max(p[1].abs()) - size_px * 0.5,
        MarkerShape::Triangle => triangle_distance(p, size_px),
    }
}

/// Matplotlib `^`: the path is `(0, 0.5), (-0.5, -0.5), (0.5, -0.5)` in units
/// of `size`, so the apex is at `y = +size/2`, the base at `y = -size/2`, and
/// the half-width is `size/2`. The triangle is equilateral in height only: its
/// area is `size * size / 2`.
///
/// Three half-planes bound it, each written so a positive value is outside:
///
/// - base: `y >= -size/2`, so the distance is `-size/2 - y`;
/// - right edge: through `(size/2, -size/2)` and `(0, size/2)`, whose outward
///   normal is `(1, 1) / sqrt(2)`;
/// - left edge: the mirror, outward normal `(-1, 1) / sqrt(2)`.
///
/// The shape's distance is the maximum of the three, which is exact outside the
/// shape and a conservative bound inside it.
fn triangle_distance(p: [f64; 2], size_px: f64) -> f64 {
    let half = size_px * 0.5;
    // The slanted edges are `2*|x| + y = half`, whose outward normal is
    // `(2, 1) / sqrt(5)`.
    let normal = 5.0_f64.sqrt();
    let base = -half - p[1];
    let slant = (2.0 * p[0].abs() + p[1] - half) / normal;
    base.max(slant)
}

/// One vertex of the M0 mesh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshVertex {
    /// Offset from the marker centre in units of `size_px`.
    pub local: [f32; 2],
}

/// The M0 mesh for one shape: a triangle list in units of `size_px`.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshTemplate {
    /// Which shape this template draws.
    pub shape: MarkerShape,
    /// Vertices, each an offset from the marker centre in units of `size_px`.
    pub vertices: Vec<[f32; 2]>,
    /// Triangle indices into `vertices`.
    pub indices: Vec<u32>,
    /// Segments used for a circle, `0` for the polygons.
    pub segments: usize,
}

impl MeshTemplate {
    /// Triangle count.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Vertex count.
    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    /// Bounding-box area of the mesh in units of `size_px^2`.
    pub fn bounding_area(&self) -> f64 {
        let mut min = [f64::INFINITY, f64::INFINITY];
        let mut max = [f64::NEG_INFINITY, f64::NEG_INFINITY];
        for vertex in &self.vertices {
            min[0] = min[0].min(f64::from(vertex[0]));
            min[1] = min[1].min(f64::from(vertex[1]));
            max[0] = max[0].max(f64::from(vertex[0]));
            max[1] = max[1].max(f64::from(vertex[1]));
        }
        (max[0] - min[0]) * (max[1] - min[1])
    }

    /// Area covered by the triangles in units of `size_px^2`.
    pub fn covered_area(&self) -> f64 {
        let mut sum = 0.0;
        for triangle in self.indices.as_chunks::<3>().0 {
            let a = self.vertices[triangle[0] as usize];
            let b = self.vertices[triangle[1] as usize];
            let c = self.vertices[triangle[2] as usize];
            let ab = [f64::from(b[0] - a[0]), f64::from(b[1] - a[1])];
            let ac = [f64::from(c[0] - a[0]), f64::from(c[1] - a[1])];
            sum += (ab[0] * ac[1] - ab[1] * ac[0]).abs() * 0.5;
        }
        sum
    }
}

/// Build the M0 mesh template for one shape.
///
/// The square and triangle are exact polygons. The circle is a frozen-segment
/// fan whose segment count comes from [`circle_segments_for`], so its area is
/// `n/2 * r^2 * sin(2*pi/n)` rather than `pi * r^2`; the difference is the
/// sagitta error and is reported by the caller.
pub fn mesh_template(shape: MarkerShape, size_px: f64) -> MeshTemplate {
    match shape {
        MarkerShape::Square => MeshTemplate {
            shape,
            vertices: vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]],
            indices: vec![0, 1, 2, 0, 2, 3],
            segments: 0,
        },
        MarkerShape::Triangle => {
            // Matplotlib `^`: apex `(0, 0.5)`, base `y = -0.5`, half-width
            // `0.5`, all in units of `size`.
            let top = [0.0_f32, 0.5];
            let left = [-0.5, -0.5];
            let right = [0.5, -0.5];
            MeshTemplate {
                shape,
                vertices: vec![top, left, right],
                indices: vec![0, 1, 2],
                segments: 0,
            }
        }
        MarkerShape::Circle => {
            let segments = circle_segments_for(size_px * 0.5);
            let mut vertices = Vec::with_capacity(segments + 1);
            vertices.push([0.0, 0.0]);
            for index in 0..segments {
                let angle = std::f64::consts::TAU * index as f64 / segments as f64;
                vertices.push([(angle.cos() * 0.5) as f32, (angle.sin() * 0.5) as f32]);
            }
            let mut indices = Vec::with_capacity(segments * 3);
            for index in 1..=segments {
                let next = if index == segments { 1 } else { index + 1 };
                indices.push(0);
                indices.push(index as u32);
                indices.push(next as u32);
            }
            MeshTemplate {
                shape,
                vertices,
                indices,
                segments,
            }
        }
    }
}

/// Build the frozen-segment circle as a polygon ring, for the CPU reference.
///
/// Returns the ring in units of `size_px`, counter-clockwise, plus the segment
/// count. The ring's area is the polygon area the M0 arm draws.
///
/// # Errors
///
/// [`MarkerError::InvalidSize`] when `size_px` is not positive and finite.
pub fn segment_circle(size_px: f64) -> Result<(Vec<[f64; 2]>, usize), MarkerError> {
    if !size_px.is_finite() || size_px <= 0.0 {
        return Err(MarkerError::InvalidSize { size: size_px });
    }
    let segments = circle_segments_for(size_px * 0.5);
    let mut ring = Vec::with_capacity(segments);
    for index in 0..segments {
        let angle = std::f64::consts::TAU * index as f64 / segments as f64;
        ring.push([angle.cos() * 0.5, angle.sin() * 0.5]);
    }
    Ok((ring, segments))
}

/// Relative area error of the frozen-segment circle against a true circle.
pub fn circle_area_error(segments: usize) -> f64 {
    if segments == 0 {
        return 1.0;
    }
    let exact = std::f64::consts::PI * 0.25;
    let polygon = 0.5 * segments as f64 * 0.25 * (std::f64::consts::TAU / segments as f64).sin();
    ((polygon - exact) / exact).abs()
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{
        CIRCLE_SAGITTA_PX, MAX_CIRCLE_SEGMENTS, MIN_CIRCLE_SEGMENTS, MeshTemplate,
        circle_area_error, circle_sagitta_px, circle_segments_for, mesh_template, quad_template,
        segment_circle, signed_distance,
    };
    use crate::candidate::request::MarkerShape;

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance
    }

    #[test]
    fn circle_distance_is_negative_inside() {
        assert!(signed_distance(MarkerShape::Circle, [0.0, 0.0], 10.0) < 0.0);
        assert!(close(
            signed_distance(MarkerShape::Circle, [5.0, 0.0], 10.0),
            0.0,
            1e-12
        ));
        assert!(signed_distance(MarkerShape::Circle, [9.0, 0.0], 10.0) > 0.0);
    }

    #[test]
    fn square_distance_matches_the_side_length() {
        assert!(close(
            signed_distance(MarkerShape::Square, [5.0, 3.0], 10.0),
            0.0,
            1e-12
        ));
        assert!(close(
            signed_distance(MarkerShape::Square, [0.0, 0.0], 10.0),
            -5.0,
            1e-12
        ));
        assert!(signed_distance(MarkerShape::Square, [6.0, 0.0], 10.0) > 0.0);
    }

    #[test]
    fn triangle_is_inside_at_its_centroid_and_outside_above_the_apex() {
        // Matplotlib `^` spans y in [-size/2, +size/2] with its base at
        // y = -size/2, so for size = 10 the interior at x = 0 runs from -5 to
        // +5.
        assert!(signed_distance(MarkerShape::Triangle, [0.0, 0.0], 10.0) < 0.0);
        assert!(signed_distance(MarkerShape::Triangle, [0.0, 2.0], 10.0) < 0.0);
        assert!(signed_distance(MarkerShape::Triangle, [0.0, 6.0], 10.0) > 0.0);
        assert!(signed_distance(MarkerShape::Triangle, [0.0, -6.0], 10.0) > 0.0);
        assert!(signed_distance(MarkerShape::Triangle, [4.0, 4.0], 10.0) > 0.0);
        // The base midpoint is on the base line.
        assert!(signed_distance(MarkerShape::Triangle, [0.0, -5.0], 10.0) > -1e-9);
    }

    #[test]
    fn triangle_half_width_shrinks_towards_the_apex() {
        let size = 10.0;
        // The half-width is `(size/2 - y) / 2`: 4.5 at y = -4 and 0.5 at
        // y = 4, so x = 2 is inside at the lower point and outside at the
        // upper one.
        let wide = signed_distance(MarkerShape::Triangle, [2.0, -4.0], size);
        let narrow = signed_distance(MarkerShape::Triangle, [0.25, 4.0], size);
        let outside = signed_distance(MarkerShape::Triangle, [2.0, 4.0], size);
        assert!(wide < 0.0, "wide {wide}");
        assert!(narrow < 0.0, "narrow {narrow}");
        assert!(outside > 0.0, "outside {outside}");
    }

    #[test]
    fn quad_half_extent_covers_the_circumradius_plus_stroke_and_feather() {
        let quad = quad_template(10.0, 2.0, 0.5);
        let expected = 10.0 * std::f32::consts::SQRT_2 * 0.5 + 1.0 + 0.5;
        assert!((quad.half_extent_px - expected).abs() < 1e-5);
        assert_eq!(quad.corners.len(), 4);
    }

    #[test]
    fn segment_count_respects_the_sagitta_bound() {
        for radius in [1.0, 2.0, 5.0, 20.0, 100.0, 400.0] {
            let segments = circle_segments_for(radius);
            assert!(segments >= MIN_CIRCLE_SEGMENTS);
            assert!(segments <= MAX_CIRCLE_SEGMENTS);
            let sagitta = circle_sagitta_px(radius, segments);
            assert!(
                sagitta <= CIRCLE_SAGITTA_PX + 1e-9,
                "radius {radius} segments {segments} sagitta {sagitta}"
            );
        }
    }

    #[test]
    fn segment_count_grows_with_radius_and_clamps() {
        assert_eq!(circle_segments_for(0.1), MIN_CIRCLE_SEGMENTS);
        let small = circle_segments_for(4.0);
        let large = circle_segments_for(200.0);
        assert!(large >= small);
        assert_eq!(circle_segments_for(1.0e6), MAX_CIRCLE_SEGMENTS);
    }

    #[test]
    fn mesh_templates_match_the_shape_extents() {
        let square = mesh_template(MarkerShape::Square, 10.0);
        assert!((square.covered_area() - 1.0).abs() < 1e-9);
        let triangle = mesh_template(MarkerShape::Triangle, 10.0);
        assert!((triangle.covered_area() - 0.5).abs() < 1e-9);
        let circle = mesh_template(MarkerShape::Circle, 10.0);
        assert_eq!(circle.segments, circle_segments_for(5.0));
        assert!(circle.triangle_count() == circle.segments);
        assert_eq!(circle.vertex_count(), circle.segments + 1);
    }

    #[test]
    fn circle_mesh_area_is_below_the_true_circle() {
        // A 100 px marker has a 50 px radius, which needs 36 segments, and a
        // 36-gon under a circle of that radius loses 0.5 % of its area.
        let circle = mesh_template(MarkerShape::Circle, 100.0);
        let error = circle_area_error(circle.segments);
        assert!(error > 0.0);
        assert!(error < 1e-2, "error {error}");
        assert!(circle.covered_area() < std::f64::consts::PI * 0.25);
    }

    #[test]
    fn segment_ring_is_counter_clockwise_and_closed() {
        let (ring, segments) = segment_circle(20.0).expect("ring");
        assert_eq!(ring.len(), segments);
        let mut area = 0.0;
        for index in 0..ring.len() {
            let a = ring[index];
            let b = ring[(index + 1) % ring.len()];
            area += a[0] * b[1] - b[0] * a[1];
        }
        assert!(area > 0.0, "ring must be counter-clockwise");
    }

    #[test]
    fn mesh_bounding_area_reports_waste() {
        let circle: MeshTemplate = mesh_template(MarkerShape::Circle, 100.0);
        assert!(circle.bounding_area() >= circle.covered_area());
        // A fan's bounding box is the unit square: the ring reaches +-0.5 on
        // both axes at the multiples of a quarter turn, so the box is 1.0 for
        // any segment count that is a multiple of four.
        assert!((circle.bounding_area() - 1.0).abs() < 1e-6);
        let square: MeshTemplate = mesh_template(MarkerShape::Square, 100.0);
        assert!((square.bounding_area() - square.covered_area()).abs() < 1e-9);
    }
}
