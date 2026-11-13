//! Device-independent layout plan for the per-frame coverage atlas.
//!
//! One drawable artist owns one full-frame tile. Tiles stack vertically, so a
//! tile origin is `(0, index * frame_height)` in framebuffer pixels and the
//! scene-to-atlas mapping is an exact integer translation. The plan allocates
//! nothing; it only decides whether a stack fits the device's 2D texture limit
//! and produces the [`CoverageTargetSpec`] the existing coverage pool then
//! acquires.
//!
//! Keeping the arithmetic here leaves the frame encoder with the sequence, the
//! pool with allocation and the line renderer with per-tile encoding.

use super::{CoverageError, CoverageFormat, CoverageTargetSpec};

/// Vertical stack of full-frame coverage tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasLayout {
    width: u32,
    tile_height: u32,
    tiles: u32,
}

impl AtlasLayout {
    /// Plan `tiles` full-frame cells of `width × tile_height`, stacked down.
    ///
    /// Returns `None` when there is nothing to draw, when a dimension is zero
    /// or wider than `max_dimension`, or when the stacked height overflows
    /// `u32` or exceeds `max_dimension`. No partial page is planned: a stack
    /// that does not fit keeps the product coverage paths.
    pub fn plan(width: u32, tile_height: u32, tiles: u32, max_dimension: u32) -> Option<Self> {
        if width == 0 || tile_height == 0 || tiles == 0 || width > max_dimension {
            return None;
        }
        let height = tile_height
            .checked_mul(tiles)
            .filter(|height| *height <= max_dimension)?;
        debug_assert!(height >= tile_height);
        Some(Self {
            width,
            tile_height,
            tiles,
        })
    }

    /// Atlas width in pixels, equal to the scene width.
    pub const fn width(self) -> u32 {
        self.width
    }

    /// Height of one tile in pixels, equal to the scene height.
    pub const fn tile_height(self) -> u32 {
        self.tile_height
    }

    /// Number of tiles in the stack.
    pub const fn tiles(self) -> u32 {
        self.tiles
    }

    /// Atlas height in pixels.
    pub const fn height(self) -> u32 {
        self.tile_height.saturating_mul(self.tiles)
    }

    /// Top-left atlas texel of tile `index`, or `None` past the stack.
    pub fn tile_origin(self, index: usize) -> Option<[u32; 2]> {
        let index = u32::try_from(index).ok()?;
        if index >= self.tiles {
            return None;
        }
        Some([0, index * self.tile_height])
    }

    /// Coverage target request for the whole stack.
    ///
    /// # Errors
    ///
    /// [`CoverageError::InvalidSize`] when a dimension is zero and
    /// [`CoverageError::UnsupportedSampleCount`] for a sample count outside the
    /// supported set; both should be unreachable for a plan built from a valid
    /// scene target.
    pub fn spec(self, sample_count: u32) -> Result<CoverageTargetSpec, CoverageError> {
        CoverageTargetSpec::new(
            self.width,
            self.height(),
            sample_count,
            CoverageFormat::R8Unorm,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::AtlasLayout;

    #[test]
    fn stacks_full_frame_tiles_down() {
        let layout = match AtlasLayout::plan(640, 480, 5, 16_384) {
            Some(layout) => layout,
            None => panic!("five full-frame tiles fit"),
        };
        assert_eq!(layout.width(), 640);
        assert_eq!(layout.tile_height(), 480);
        assert_eq!(layout.tiles(), 5);
        assert_eq!(layout.height(), 2400);
        assert_eq!(layout.tile_origin(0), Some([0, 0]));
        assert_eq!(layout.tile_origin(4), Some([0, 1920]));
        assert_eq!(layout.tile_origin(5), None);
    }

    #[test]
    fn rejects_empty_overflow_and_device_limit() {
        assert_eq!(AtlasLayout::plan(640, 480, 0, 16_384), None);
        assert_eq!(AtlasLayout::plan(0, 480, 5, 16_384), None);
        assert_eq!(AtlasLayout::plan(640, 0, 5, 16_384), None);
        assert_eq!(AtlasLayout::plan(640, 480, 5, 1639), None);
        assert_eq!(AtlasLayout::plan(16_385, 480, 1, 16_384), None);
        assert_eq!(AtlasLayout::plan(640, 480, u32::MAX, 16_384), None);
    }

    #[test]
    fn a_layer_count_change_changes_the_target_key() {
        // The pool reuses an allocation only for an identical key, so a stack
        // height derived from the layer count is an explicit invalidation.
        let five = match AtlasLayout::plan(640, 480, 5, 16_384) {
            Some(layout) => layout,
            None => panic!("five tiles fit"),
        };
        let six = match AtlasLayout::plan(640, 480, 6, 16_384) {
            Some(layout) => layout,
            None => panic!("six tiles fit"),
        };
        let five = match five.spec(4) {
            Ok(spec) => spec,
            Err(error) => panic!("{error}"),
        };
        let six = match six.spec(4) {
            Ok(spec) => spec,
            Err(error) => panic!("{error}"),
        };
        assert_ne!(five.key(), six.key());
        assert_eq!(six.height(), 2880);
        assert_eq!(six.total_bytes(), 640 * 2880 * 4 + 640 * 2880);
    }

    #[test]
    fn spec_carries_the_whole_stack() {
        let layout = match AtlasLayout::plan(320, 240, 3, 16_384) {
            Some(layout) => layout,
            None => panic!("three tiles fit"),
        };
        let spec = match layout.spec(4) {
            Ok(spec) => spec,
            Err(error) => panic!("{error}"),
        };
        assert_eq!(spec.width(), 320);
        assert_eq!(spec.height(), 720);
        assert_eq!(spec.sample_count(), 4);
        assert_eq!(spec.total_bytes(), 320 * 720 * 4 + 320 * 720);
    }
}
