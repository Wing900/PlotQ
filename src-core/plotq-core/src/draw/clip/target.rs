//! Physical render target size used by clip resolution.
use super::ClipError;

/// Physical pixel size of the render target.
///
/// Width and height are physical pixels, never logical points. Row 0 is the
/// top row of the texture, matching the wgpu framebuffer space the scissor
/// rect lives in. A zero dimension is rejected at construction because no
/// render pass can exist for such a target and no scissor can be encodable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipTarget {
    width: u32,
    height: u32,
}

impl ClipTarget {
    /// Build a target size from physical pixels.
    ///
    /// # Errors
    ///
    /// Returns [`ClipError::InvalidTarget`] when either dimension is zero.
    pub fn new(width: u32, height: u32) -> Result<Self, ClipError> {
        if width == 0 || height == 0 {
            return Err(ClipError::InvalidTarget { width, height });
        }
        Ok(Self { width, height })
    }

    /// Target width in physical pixels.
    pub const fn width(self) -> u32 {
        self.width
    }

    /// Target height in physical pixels.
    pub const fn height(self) -> u32 {
        self.height
    }
}
