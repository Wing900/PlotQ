//! Axis-aligned clip rectangles shared by the coverage and composite passes.
//!
//! Display coordinates follow the line route: pixels with a bottom-left origin
//! and +y up. Framebuffer rows start at the top, so the scissor rectangle
//! converts `y` by `height - y`.
//!
//! The same rectangle must constrain both stages. The scissor rectangle is
//! rounded outward, so it only removes work and never removes coverage that the
//! exact per-pixel test would keep; the shader applies the exact test at the
//! pixel center. Using only the scissor would clip at whole-pixel granularity,
//! using only the shader test would rasterize work that can never be composited.

use super::CoverageError;

/// Integer scissor rectangle in framebuffer coordinates (top-left origin).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScissorRect {
    /// Left edge in pixels.
    pub x: u32,
    /// Top edge in pixels.
    pub y: u32,
    /// Width in pixels; always positive.
    pub width: u32,
    /// Height in pixels; always positive.
    pub height: u32,
}

/// Clip rectangle in display coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipRect {
    min: [f32; 2],
    max: [f32; 2],
}

impl ClipRect {
    /// Unclipped rectangle covering the whole target.
    pub const UNBOUNDED: Self = Self {
        min: [f32::NEG_INFINITY, f32::NEG_INFINITY],
        max: [f32::INFINITY, f32::INFINITY],
    };

    /// Validate an explicit rectangle. `min` must not exceed `max`.
    pub fn from_bounds(min: [f32; 2], max: [f32; 2]) -> Result<Self, CoverageError> {
        if !min[0].is_finite() || !min[1].is_finite() || !max[0].is_finite() || !max[1].is_finite()
        {
            return Err(CoverageError::InvalidClip);
        }
        Ok(Self {
            min: [min[0].min(max[0]), min[1].min(max[1])],
            max: [min[0].max(max[0]), min[1].max(max[1])],
        })
    }

    /// Lower-left corner in display pixels.
    pub const fn min(self) -> [f32; 2] {
        self.min
    }

    /// Upper-right corner in display pixels.
    pub const fn max(self) -> [f32; 2] {
        self.max
    }

    /// Intersection of two rectangles.
    ///
    /// The result can be empty; callers skip the artist instead of drawing a
    /// zero-area pass.
    pub fn intersect(self, other: Self) -> Self {
        Self {
            min: [self.min[0].max(other.min[0]), self.min[1].max(other.min[1])],
            max: [self.max[0].min(other.max[0]), self.max[1].min(other.max[1])],
        }
    }

    /// Whether the rectangle has no interior.
    pub fn is_empty(self) -> bool {
        !(self.min[0] < self.max[0] && self.min[1] < self.max[1])
    }

    /// Exact test used by the composite shader and by the CPU reference:
    /// a pixel is inside when its centre is inside the rectangle.
    pub fn contains_pixel_center(self, x: f32, y: f32) -> bool {
        let x = x + 0.5;
        let y = y + 0.5;
        x >= self.min[0] && x <= self.max[0] && y >= self.min[1] && y <= self.max[1]
    }

    /// Clip rectangle in framebuffer coordinates (top-left origin, y down).
    ///
    /// The composite shader compares `@builtin(position)` against these bounds,
    /// which equals [`Self::contains_pixel_center`] for every pixel of a target
    /// of `height` rows.
    pub fn framebuffer_bounds(self, height: u32) -> ([f32; 2], [f32; 2]) {
        let h = height as f32;
        (
            [self.min[0], h - self.max[1]],
            [self.max[0], h - self.min[1]],
        )
    }

    /// Outward-rounded scissor rectangle for a target of `width x height`.
    ///
    /// Returns `None` when the clip misses the target entirely.
    pub fn scissor(self, width: u32, height: u32) -> Option<ScissorRect> {
        if self.is_empty() || width == 0 || height == 0 {
            return None;
        }
        let w = width as f32;
        let h = height as f32;
        let x0 = self.min[0].clamp(0.0, w).floor();
        let x1 = self.max[0].clamp(0.0, w).ceil();
        let y0 = (h - self.max[1]).clamp(0.0, h).floor();
        let y1 = (h - self.min[1]).clamp(0.0, h).ceil();
        let (x, y) = (x0 as u32, y0 as u32);
        let (right, bottom) = (x1 as u32, y1 as u32);
        if right <= x || bottom <= y {
            return None;
        }
        Some(ScissorRect {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::ClipRect;

    #[test]
    fn rejects_non_finite_bounds() {
        assert!(ClipRect::from_bounds([0.0, f32::NAN], [1.0, 1.0]).is_err());
        assert!(ClipRect::from_bounds([0.0, 0.0], [f32::INFINITY, 1.0]).is_err());
    }

    #[test]
    fn normalizes_reversed_bounds() {
        let rect = ClipRect::from_bounds([10.0, 4.0], [2.0, 1.0])
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(rect.min(), [2.0, 1.0]);
        assert_eq!(rect.max(), [10.0, 4.0]);
    }

    #[test]
    fn empty_intersection_is_reported() {
        let a =
            ClipRect::from_bounds([0.0, 0.0], [4.0, 4.0]).unwrap_or_else(|error| panic!("{error}"));
        let b = ClipRect::from_bounds([8.0, 8.0], [12.0, 12.0])
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(a.intersect(b).is_empty());
    }

    #[test]
    fn scissor_rounds_outward_and_flips_y() {
        let rect = ClipRect::from_bounds([10.25, 20.5], [30.75, 40.5])
            .unwrap_or_else(|error| panic!("{error}"));
        let scissor = rect
            .scissor(64, 64)
            .unwrap_or_else(|| panic!("scissor should exist"));
        assert_eq!(scissor.x, 10);
        assert_eq!(scissor.width, 21);
        assert_eq!(scissor.y, 23);
        assert_eq!(scissor.height, 21);
    }

    #[test]
    fn scissor_outside_target_is_none() {
        let rect = ClipRect::from_bounds([100.0, 100.0], [140.0, 140.0])
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(rect.scissor(64, 64), None);
    }

    #[test]
    fn pixel_center_test_uses_pixel_centres() {
        let rect =
            ClipRect::from_bounds([1.0, 1.0], [3.0, 3.0]).unwrap_or_else(|error| panic!("{error}"));
        assert!(rect.contains_pixel_center(1.0, 1.0));
        assert!(rect.contains_pixel_center(2.0, 2.0));
        assert!(!rect.contains_pixel_center(0.0, 1.0));
        assert!(!rect.contains_pixel_center(3.0, 1.0));
    }
}
