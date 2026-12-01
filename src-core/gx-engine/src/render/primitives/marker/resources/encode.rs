//! Draw emission for prepared marker collections.
//!
//! Each draw names its collection through the first vertex: four virtual
//! vertices per collection, while `instance_index` stays the point index
//! inside that collection. A collection with no points, or one whose clip
//! resolved to empty, issues no draw at all.

use super::super::error::MarkerError;
use super::layout::CollectionSlot;
use crate::draw::clip::ScissorAction;

/// One collection ready to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PreparedCollection {
    /// Collection index inside the frame layout, selected by first_vertex / 4.
    pub(crate) index: u32,
    /// Real number of points, used as the instance count.
    pub(crate) points: u32,
    pub(crate) alternate: Option<u32>,
    /// Resolved scissor for this collection.
    pub(crate) clip: ScissorAction,
}

impl PreparedCollection {
    /// Build the draw record for one layout entry.
    pub(crate) fn new(collection: &CollectionSlot, clip: ScissorAction) -> Self {
        Self {
            index: collection.index,
            alternate: None,
            points: collection.point_count,
            clip,
        }
    }

    /// Whether this collection issues a draw.
    pub(crate) fn draws(&self) -> bool {
        self.points > 0 && matches!(self.clip, ScissorAction::Set(_))
    }
}

/// Encode one prepared collection.
///
/// The shader uses `vertex_index / 4` to select the collection descriptor and
/// `vertex_index % 4` for its quad corner. No GPU memory is changed per draw.
///
/// # Errors
///
/// [`MarkerError::StaleHandle`] when `ordinal` has no prepared entry.
pub(crate) fn encode(
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
    prepared: &[PreparedCollection],
    ordinal: usize,
) -> Result<bool, MarkerError> {
    let collection = prepared.get(ordinal).ok_or(MarkerError::StaleHandle)?;
    if !collection.draws() {
        return Ok(false);
    }
    let ScissorAction::Set(rect) = collection.clip else {
        return Ok(false);
    };
    let (x, y, w, h) = rect.as_wgpu_tuple();
    pass.set_scissor_rect(x, y, w, h);
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    let primary = vertex_range(collection.index)?;
    let alternate = collection.alternate.map(vertex_range).transpose()?;
    pass.draw(primary, 0..collection.points);
    if let Some(range) = alternate {
        pass.draw(range, 0..collection.points);
    }
    Ok(true)
}
pub(super) fn vertex_range(index: u32) -> Result<std::ops::Range<u32>, MarkerError> {
    let end =
        index
            .checked_add(1)
            .and_then(|n| n.checked_mul(4))
            .ok_or(MarkerError::LimitExceeded {
                resource: "marker draw vertex range",
                required: (u64::from(index) + 1) * 4,
                limit: u64::from(u32::MAX),
            })?;
    Ok(end - 4..end)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::PreparedCollection;
    use crate::draw::clip::{ClipRect, ClipTarget, ScissorAction, resolve_clip};

    fn scissor() -> ScissorAction {
        let target = ClipTarget::new(64, 64).expect("target");
        resolve_clip(
            target,
            &[0],
            &[crate::draw::clip::ClipRequest {
                slot: 0,
                rect: Some(ClipRect::from_display_pixels(0.0, 0.0, 32.0, 32.0).expect("rect")),
            }],
        )
        .expect("plan")
        .action(0, target)
        .expect("action")
    }

    #[test]
    fn a_zero_point_collection_draws_nothing() {
        let prepared = PreparedCollection {
            index: 0,
            alternate: None,
            points: 0,
            clip: scissor(),
        };
        assert!(!prepared.draws());
    }

    #[test]
    fn an_empty_clip_draws_nothing() {
        let prepared = PreparedCollection {
            index: 0,
            alternate: None,
            points: 3,
            clip: ScissorAction::SkipDraw,
        };
        assert!(!prepared.draws());
    }

    #[test]
    fn a_non_empty_collection_draws() {
        let prepared = PreparedCollection {
            index: 2,
            alternate: None,
            points: 3,
            clip: scissor(),
        };
        assert!(prepared.draws());
        assert_eq!(prepared.index, 2);
    }
}
