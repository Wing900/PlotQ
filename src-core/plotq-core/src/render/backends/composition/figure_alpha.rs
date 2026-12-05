//! Lazy per-Figure stroke coverage, sharing resident line geometry/uniforms.
//!
//! Depth clears between stroke slots implement one Source-over per covered
//! sample per path. The Figure attachment blends encoded sRGB, matching Agg's
//! color arithmetic. No queue submission/readback here.
use crate::render::core::diagnostics::validation::ValidationScope;
use crate::render::primitives::stroke::{DepthStages, LineRenderer};
use crate::render::{RenderError, TARGET_FORMAT};

pub(crate) struct FigureAlpha {
    pub(super) stages: DepthStages,
    pub(super) depth: wgpu::TextureView,
}
impl FigureAlpha {
    pub(super) fn new(
        device: &wgpu::Device,
        line: &LineRenderer,
        size: [u32; 2],
        samples: u32,
    ) -> Result<Self, RenderError> {
        let stages = line.create_depth_stages(
            device,
            TARGET_FORMAT,
            wgpu::TextureFormat::Depth32Float,
            wgpu::CompareFunction::Less,
            true,
        )?;
        let scope = ValidationScope::new(&device);
        let depth = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("PlotQ Figure per-stroke coverage depth"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        if let Some(error) = scope.finish() {
            return Err(RenderError::Figure(error.to_string()));
        }
        Ok(Self { stages, depth })
    }
    pub(super) fn ensure_dash(
        &mut self,
        device: &wgpu::Device,
        line: &LineRenderer,
    ) -> Result<(), RenderError> {
        line.ensure_depth_dash_stage(
            device,
            &mut self.stages,
            TARGET_FORMAT,
            wgpu::TextureFormat::Depth32Float,
            wgpu::CompareFunction::Less,
            true,
        )?;
        Ok(())
    }
}
