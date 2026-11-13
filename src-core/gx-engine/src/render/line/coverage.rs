//! Borrowing coverage adapter for one prepared line frame slot (C04,
//! experimental).
//!
//! [`LineCoverageSource`] connects the frozen per-slot coverage entry to the
//! transparent frame executor's [`CoverageGeometry`] trait. It owns no resource
//! and performs no preparation: the same [`LineRenderer`], [`LineFramePlan`]
//! and frame-local [`CoverageStages`] the opaque route would use are borrowed,
//! so every draw comes from the resident points, runs, dash results and curve
//! results already on the GPU.
//!
//! The returned count is what the encoder actually issued, not the prepare-time
//! estimate. The executor records that figure in its frame report.

use crate::render::composite::CoverageGeometry;
use crate::render::coverage::{CoverageError, CoveragePipelines};

use super::renderer::CoverageStages;
use super::{LineFramePlan, LineRenderer};

/// Coverage encoder for exactly one frame-order position of one line plan.
///
/// Build this after `prepare_frame_experimental` and `encode_compute_tracked`,
/// one per composite plan entry, and keep it alive for the `encode_frame` call.
/// It never clears, resolves, submits or presents.
pub(crate) struct LineCoverageSource<'a> {
    renderer: &'a LineRenderer,
    plan: &'a LineFramePlan,
    stages: &'a CoverageStages,
    draw_index: usize,
}

impl<'a> LineCoverageSource<'a> {
    /// Pair one frame-order position with the renderer that prepared it.
    pub(crate) fn new(
        renderer: &'a LineRenderer,
        plan: &'a LineFramePlan,
        stages: &'a CoverageStages,
        draw_index: usize,
    ) -> Self {
        Self {
            renderer,
            plan,
            stages,
            draw_index,
        }
    }
}

impl CoverageGeometry for LineCoverageSource<'_> {
    fn supports_atlas(&self) -> bool {
        true
    }

    fn encode_coverage(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        _pipelines: &CoveragePipelines,
    ) -> Result<u32, CoverageError> {
        let slot = self
            .plan
            .slot_at(self.draw_index)
            .ok_or(CoverageError::Geometry {
                slot: u32::try_from(self.draw_index).unwrap_or(u32::MAX),
                message: "frame order position has no slot".into(),
            })?;
        let encoded = self
            .renderer
            .encode_slot_covered(pass, self.plan, self.draw_index, self.stages)
            .map_err(|error| CoverageError::Geometry {
                slot,
                message: error.to_string(),
            })?;
        Ok(encoded.draws().min(u64::from(u32::MAX)) as u32)
    }

    fn encode_coverage_at(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        _pipelines: &CoveragePipelines,
        tile_y: u32,
    ) -> Result<u32, CoverageError> {
        let slot = self
            .plan
            .slot_at(self.draw_index)
            .ok_or(CoverageError::Geometry {
                slot: u32::try_from(self.draw_index).unwrap_or(u32::MAX),
                message: "frame order position has no slot".into(),
            })?;
        let encoded = self
            .renderer
            .encode_slot_covered_at(pass, self.plan, self.draw_index, self.stages, tile_y)
            .map_err(|error| CoverageError::Geometry {
                slot,
                message: error.to_string(),
            })?;
        Ok(encoded.draws().min(u64::from(u32::MAX)) as u32)
    }
}
