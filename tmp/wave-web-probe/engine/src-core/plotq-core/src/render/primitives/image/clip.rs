//! Per-frame clip resolution for images.
//!
//! An image's clip comes from its own [`ImageDraw::clip`], resolved through the
//! shared [`resolve_clip`] machinery against the image's own slot/order list.
//! It never borrows the stroke plan's slot identities: an Image-only frame has
//! no strokes, and a mixed frame's global painter cursor is not a stroke draw
//! index. Resolving here keeps one clip implementation while giving images
//! their own inputs.

use super::error::ImageError;
use super::scene::ImageDraw;
use crate::draw::clip::{ClipPlan, ClipRequest, ClipTarget, ScissorAction, resolve_clip};

/// Clip plan for one frame's images, aligned with the image draw order.
pub struct ImageClips {
    plan: ClipPlan,
}

impl ImageClips {
    /// Resolve every image's clip for `target`.
    ///
    /// `slots` is the image slot list in draw order, one entry per prepared
    /// image. `draws` carries the clip rectangles in the same order. A repeated
    /// slot is a duplicate image and is rejected by `resolve_clip`; a length
    /// mismatch means the caller built the frame inconsistently.
    pub fn resolve(
        target: ClipTarget,
        slots: &[u32],
        draws: &[ImageDraw],
    ) -> Result<Self, ImageError> {
        if slots.len() != draws.len() {
            return Err(ImageError::InvalidExtent("image clip slot/draw count"));
        }
        let requests: Vec<ClipRequest> = slots
            .iter()
            .zip(draws)
            .map(|(slot, draw)| ClipRequest {
                slot: *slot,
                rect: draw.clip,
            })
            .collect();
        let plan = resolve_clip(target, slots, &requests)
            .map_err(|_| ImageError::InvalidExtent("image clip resolution"))?;
        Ok(Self { plan })
    }

    /// Pass action for image `index` in draw order.
    ///
    /// The slot is checked against the resolved plan, so a plan built for a
    /// different order fails instead of applying another image's scissor.
    pub fn action(&self, index: usize, slot: u32) -> Result<ScissorAction, ImageError> {
        let target = self.plan.target();
        self.plan
            .action_for_slot(index, slot, target)
            .map_err(|_| ImageError::InvalidExtent("image clip lookup"))
    }

    /// Resolved outcome for image `index`, for diagnostics and tests.
    #[cfg(test)]
    pub fn outcome(&self, index: usize) -> Option<crate::draw::clip::ClipOutcome> {
        self.plan.outcome(index)
    }
}

/// Resolve image clips for one frame from the images' own slots and draws.
///
/// This is the public entry the depth encoder calls: one plan per frame, built
/// from the prepared image order, never from the stroke plan.
pub fn resolve_image_clips(
    target: ClipTarget,
    slots: &[u32],
    draws: &[ImageDraw],
) -> Result<ImageClips, ImageError> {
    ImageClips::resolve(target, slots, draws)
}
