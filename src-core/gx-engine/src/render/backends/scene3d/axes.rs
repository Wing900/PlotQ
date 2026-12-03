//! Fixed-corner axes reuse the scene's transactional line residency.
use super::*;

/// Native decoration output whose dependency key is retained with its GPU line.
#[derive(Clone, Copy)]
pub struct Axes3dInput {
    /// Three independent directed data-space segments.
    pub segments: [[[f64; 3]; 2]; 3],
    /// Physical width after the shared points-to-pixels conversion.
    pub width_px: f32,
}

impl Axes3dInput {
    pub(super) fn same_input(self, other: Self) -> bool {
        self.width_px.to_bits() == other.width_px.to_bits()
            && self
                .segments
                .iter()
                .flatten()
                .flatten()
                .zip(other.segments.iter().flatten().flatten())
                .all(|(a, b)| a.to_bits() == b.to_bits())
    }

    pub(super) fn points(self) -> Vec<[f64; 3]> {
        let mut points = Vec::with_capacity(8);
        for (axis, segment) in self.segments.into_iter().enumerate() {
            if axis > 0 {
                points.push([f64::NAN; 3]);
            }
            points.extend_from_slice(&segment);
        }
        points
    }

    pub(super) fn style(self) -> Stroke3dStyle {
        Stroke3dStyle {
            width_px: self.width_px,
            rgb_srgb: [0.25; 3],
            appearance: crate::render::primitives::stroke::LineAppearance::default(),
            projected_bounds: [[-0.125, 0.125]; 2],
        }
    }
}
