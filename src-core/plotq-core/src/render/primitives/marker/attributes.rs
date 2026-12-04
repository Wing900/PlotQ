//! Optional per-point authored attributes, independent of point residency.
use super::{MarkerError, MarkerStyle};

/// One marker's size and appearance in a vector-styled collection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkerPointStyle {
    /// Area in points squared, converted using the collection DPI at prepare.
    pub size: f64,
    /// Authored straight sRGB8 face/edge and edge width in points.
    pub style: MarkerStyle,
}

pub(super) fn validate(styles: &[MarkerPointStyle], count: usize) -> Result<(), MarkerError> {
    if styles.len() != count {
        return Err(MarkerError::InvalidStyle {
            reason: "point attribute count differs from positions",
        });
    }
    for point in styles {
        if !point.size.is_finite() || point.size < 0.0 {
            return Err(MarkerError::InvalidSize { size: point.size });
        }
        point.style.validate()?;
    }
    Ok(())
}
