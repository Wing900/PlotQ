//! The single conversion from a PlotQ clip rectangle to glyphon clip bounds.
//!
//! PlotQ display space is bottom-left with `+Y` up; glyphon's `TextBounds` is
//! top-left with `+Y` down. Every per-label clip that reaches glyphon must
//! pass through [`clip_to_bounds`] — backends never write a second flip.
//!
//! A clip with non-positive width or height is empty: the owning label is
//! skipped ([`is_empty`]) instead of being handed a degenerate rectangle.

use super::identity::ClipRect;

/// Device-independent physical clip edges in top-left coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextBounds {
    /// Left edge.
    pub left: i32,
    /// Top edge.
    pub top: i32,
    /// Right edge.
    pub right: i32,
    /// Bottom edge.
    pub bottom: i32,
}

impl Default for TextBounds {
    fn default() -> Self {
        Self {
            left: i32::MIN,
            top: i32::MIN,
            right: i32::MAX,
            bottom: i32::MAX,
        }
    }
}

/// Whether a clip rectangle clips everything away.
///
/// A width or height of zero (or less) can never intersect a glyph, so the
/// label is dropped from the batch instead of encoded.
pub fn is_empty(clip: ClipRect) -> bool {
    clip.width_px <= 0.0 || clip.height_px <= 0.0
}

/// Convert one PlotQ clip rectangle into glyphon top-left pixel bounds.
///
/// `target_height_px` is the full target height, the same value
/// [`GlyphonPlacement::from_gx_baseline`](super::adapt::GlyphonPlacement::from_gx_baseline)
/// uses for its vertical flip, so the label body and its clip share one
/// coordinate convention.
///
/// The edges map as:
///
/// ```text
/// left   = clip.left_px
/// top    = target_height_px - clip.top_px
/// right  = left + clip.width_px
/// bottom = target_height_px - clip.top_px + clip.height_px
/// ```
///
/// The caller checks [`is_empty`] first; an empty clip converts to a zero-area
/// bounds value here rather than an error, because the decision to skip a
/// label belongs to the batch, not to the conversion.
pub fn clip_to_bounds(clip: ClipRect, target_height_px: u32) -> TextBounds {
    let left = clip.left_px;
    let top = f64::from(target_height_px) - clip.top_px;
    let right = left + clip.width_px;
    let bottom = top + clip.height_px;
    TextBounds {
        left: left as i32,
        top: top as i32,
        right: right as i32,
        bottom: bottom as i32,
    }
}

/// Full-target bounds for a label with no clip rectangle.
pub fn full_target(width_px: u32, height_px: u32) -> TextBounds {
    TextBounds {
        left: 0,
        top: 0,
        right: width_px as i32,
        bottom: height_px as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::{clip_to_bounds, full_target, is_empty};

    fn clip(left: f64, top: f64, width: f64, height: f64) -> super::ClipRect {
        super::ClipRect {
            left_px: left,
            top_px: top,
            width_px: width,
            height_px: height,
        }
    }

    #[test]
    fn zero_extent_clips_are_empty() {
        assert!(is_empty(clip(0.0, 0.0, 0.0, 10.0)));
        assert!(is_empty(clip(0.0, 0.0, 10.0, 0.0)));
        assert!(is_empty(clip(0.0, 0.0, -1.0, 10.0)));
    }

    #[test]
    fn positive_clip_is_not_empty() {
        assert!(!is_empty(clip(0.0, 0.0, 1.0, 1.0)));
    }

    #[test]
    fn gx_clip_flips_exactly_once() {
        let bounds = clip_to_bounds(clip(10.0, 100.0, 20.0, 30.0), 480);
        assert_eq!(bounds.left, 10);
        // PlotQ top edge 100 from the bottom is depth 380 from the top.
        assert_eq!(bounds.top, 480 - 100);
        assert_eq!(bounds.right, 30);
        assert_eq!(bounds.bottom, 480 - 100 + 30);
    }

    #[test]
    fn a_clip_touching_the_bottom_starts_at_the_target_bottom() {
        let bounds = clip_to_bounds(clip(0.0, 0.0, 640.0, 200.0), 480);
        assert_eq!(bounds.top, 480);
        assert_eq!(bounds.bottom, 680);
    }

    #[test]
    fn full_target_covers_every_pixel() {
        let bounds = full_target(640, 480);
        assert_eq!(bounds.left, 0);
        assert_eq!(bounds.top, 0);
        assert_eq!(bounds.right, 640);
        assert_eq!(bounds.bottom, 480);
    }
}
