//! One immutable pipeline bundle per Figure device/format/sample contract.
//! View instances keep all mutable uniforms, projection and sorting storage.
use super::{ProjectionPipeline, ResidentMesh, ResidentScatter, Stroke3dPipeline, error};
use crate::render::{OffscreenRenderer, RenderError, TARGET_FORMAT};

pub(crate) struct ScenePipelines {
    pub(super) projection: ProjectionPipeline,
    pub(super) stroke: Stroke3dPipeline,
    pub(super) scatter: wgpu::RenderPipeline,
    pub(super) transparency: std::cell::OnceCell<super::transparency::Transparency>,
    pub(super) mesh: wgpu::RenderPipeline,
}

impl ScenePipelines {
    pub(super) fn get(renderer: &OffscreenRenderer) -> Result<&Self, RenderError> {
        // A renderer's device, TARGET_FORMAT and sample count are immutable.
        // Resize changes attachments and per-view adapters, leaving this key valid.
        if renderer.scene3d_pipelines.get().is_none() {
            let pipelines = Self {
                projection: ProjectionPipeline::new(&renderer.device)
                    .map_err(|e| error(format!("{e:?}")))?,
                stroke: Stroke3dPipeline::new(
                    &renderer.device,
                    TARGET_FORMAT,
                    renderer.info.sample_count,
                )?,
                scatter: ResidentScatter::pipeline(
                    &renderer.device,
                    renderer.info.sample_count,
                    TARGET_FORMAT,
                )
                .map_err(error)?,
                transparency: std::cell::OnceCell::new(),
                mesh: ResidentMesh::pipeline(
                    &renderer.device,
                    renderer.info.sample_count,
                    TARGET_FORMAT,
                )
                .map_err(error)?,
            };
            let _ = renderer.scene3d_pipelines.set(pipelines);
        }
        renderer
            .scene3d_pipelines
            .get()
            .ok_or_else(|| error("scene pipeline initialization failed"))
    }
}

impl OffscreenRenderer {
    /// Diagnostic bundle count (zero or one); no view-private buffers are shared.
    pub fn scene3d_pipeline_bundle_count(&self) -> u32 {
        u32::from(self.scene3d_pipelines.get().is_some())
    }
}
