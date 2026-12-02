//! Label rotation is placement state, independent of shaping and raster keys.

/// Quarter turns retain the existing exact bitmap path; other finite angles
/// transform the same unrotated resident glyph mask in the vertex shader.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextRotation {
    /// Existing 0..=3 counter-clockwise quarter-turn contract.
    Quarter(u8),
    /// Counter-clockwise angle in degrees; normally built by `from_degrees`.
    Angle(f64),
}
impl Default for TextRotation {
    fn default() -> Self {
        Self::Quarter(0)
    }
}
impl TextRotation {
    /// Canonicalize a finite angle, selecting the exact path at quarter turns.
    pub fn from_degrees(degrees: f64) -> Option<Self> {
        if !degrees.is_finite() {
            return None;
        }
        let angle = degrees.rem_euclid(360.);
        Some(if [0., 90., 180., 270.].contains(&angle) {
            Self::Quarter((angle / 90.) as u8)
        } else {
            Self::Angle(angle)
        })
    }
    /// Validate a directly constructed request before any atlas transaction.
    pub fn is_valid(self) -> bool {
        match self {
            Self::Quarter(turn) => turn <= 3,
            Self::Angle(angle) => angle.is_finite(),
        }
    }
    /// Exact quarter-turn mask identity; arbitrary angles share the zero mask.
    pub fn raster_turn(self) -> u8 {
        match self {
            Self::Quarter(turn) => turn,
            Self::Angle(_) => 0,
        }
    }
    /// Whether the horizontal pixel-bucket optimization applies.
    pub fn is_horizontal(self) -> bool {
        self == Self::Quarter(0)
    }
    /// Whether placement rotates an unrotated mask in the shader.
    pub fn is_arbitrary(self) -> bool {
        matches!(self, Self::Angle(_))
    }
    /// Whether a change needs only a label uniform, retaining local instances.
    pub fn same_local_geometry(self, other: Self) -> bool {
        (self.is_arbitrary() && other.is_arbitrary()) || self == other
    }
    /// Normalized counter-clockwise angle in degrees.
    pub fn degrees(self) -> f64 {
        match self {
            Self::Quarter(turn) => f64::from(turn) * 90.,
            Self::Angle(angle) => angle.rem_euclid(360.),
        }
    }
    /// Finite normalized trigonometric transform, also used by the GPU uniform.
    pub fn sin_cos(self) -> (f64, f64) {
        self.degrees().to_radians().sin_cos()
    }
    /// Standard trigonometric placement, including upstream quarter rounding.
    pub fn rotate_point(self, point: [f64; 2]) -> [f64; 2] {
        let angle = self.degrees();
        if angle == 0. {
            return point;
        }
        let (sin, cos) = self.sin_cos();
        [
            cos * point[0] - sin * point[1],
            sin * point[0] + cos * point[1],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::TextRotation;

    #[test]
    fn finite_extremes_normalize_before_trigonometry() {
        for angle in [f64::MAX, -f64::MAX, 1e308, -1e308, -17.3, -450.] {
            let rotation = TextRotation::from_degrees(angle).expect("finite angle");
            assert!(rotation.is_valid());
            let (sin, cos) = rotation.sin_cos();
            assert!(sin.is_finite() && cos.is_finite());
            assert!((sin * sin + cos * cos - 1.).abs() < 1e-14);
            assert_eq!(rotation.sin_cos(), TextRotation::Angle(angle).sin_cos());
            assert!(
                rotation
                    .rotate_point([1., 2.])
                    .iter()
                    .all(|v| v.is_finite())
            );
        }
        assert_eq!(
            TextRotation::from_degrees(-450.),
            Some(TextRotation::Quarter(3))
        );
        assert_eq!(
            TextRotation::from_degrees(-0.),
            Some(TextRotation::Quarter(0))
        );
    }

    #[test]
    fn nonfinite_angles_and_invalid_quarters_are_rejected() {
        for angle in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(TextRotation::from_degrees(angle).is_none());
            assert!(!TextRotation::Angle(angle).is_valid());
        }
        assert!(!TextRotation::Quarter(4).is_valid());
    }
}
