//! Cross-route regression sources; execution requires explicit GPU authorization.

use crate::draw::clip::ClipOutcome;
use crate::render::composite::{
    ArtistLayer, Background, CompositePlan, CoverageGeometry, ExecutorConfig, GeometryKind, Paint,
    SlotGeometry, Srgba8, TransparentFrameExecutor,
};
use crate::render::coverage::{CoverageError, CoveragePipelines};
use crate::render::depth::{DepthPresent, DepthRoute};
use crate::render::{OffscreenRenderer, RendererConfig};

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct LegacyGeometry;

impl CoverageGeometry for LegacyGeometry {
    fn encode_coverage(
        &self,
        _pass: &mut wgpu::RenderPass<'_>,
        _pipelines: &CoveragePipelines,
    ) -> Result<u32, CoverageError> {
        Ok(0)
    }
}

#[test]
#[ignore = "requires DX12 hardware; run only when explicitly authorized"]
fn legacy_coverage_sources_use_separate_targets() -> TestResult {
    let renderer = OffscreenRenderer::new(RendererConfig::default())?;
    let mut executor = TransparentFrameExecutor::new(
        &renderer.device,
        ExecutorConfig {
            width: 32,
            height: 32,
            sample_count: 4,
            background: Background::WHITE,
            coverage_budget_bytes: 1024 * 1024,
        },
        renderer.line.stroke_bind_group_layout(),
        None,
    )?;
    let mut plan = CompositePlan::new(Background::WHITE);
    for slot in 0..2 {
        plan.push(
            ArtistLayer {
                slot,
                paint: Paint::Color(Srgba8::WHITE),
                alpha: Some(0.5),
                geometry: GeometryKind::Line,
            },
            ClipOutcome::Unclipped,
        )?;
    }
    let source = LegacyGeometry;
    let geometry = [0, 1].map(|slot| {
        Some(SlotGeometry {
            slot,
            kind: GeometryKind::Line,
            planned_draws: 0,
            encoder: &source,
        })
    });
    let mut encoder = renderer.device.create_command_encoder(&Default::default());
    let report = executor.encode_frame(
        &renderer.device,
        &renderer.queue,
        &mut encoder,
        &[0, 1],
        &plan,
        &geometry,
    )?;
    assert_eq!(report.coverage_targets, 2);
    assert_eq!(report.composite.coverage.passes, 2);
    renderer.queue.submit([encoder.finish()]);
    Ok(())
}

#[test]
#[ignore = "requires DX12 hardware; run only when explicitly authorized"]
fn depth_present_bridge_can_bind_resized_resolve_targets() -> TestResult {
    let mut renderer = OffscreenRenderer::new(RendererConfig::default())?;
    let mut route = DepthRoute::new(&renderer.device, &mut renderer.line, 32, 24)?;
    for format in [
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ] {
        let mut bridge = DepthPresent::new(&renderer.device, format)?;
        for (width, height) in [(32, 24), (48, 32)] {
            route.resize(&renderer.device, width, height)?;
            let scope = renderer
                .device
                .push_error_scope(wgpu::ErrorFilter::Validation);
            bridge.rebind(&renderer.device, route.resolved_view());
            let target = renderer.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("GX depth bridge regression target"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = target.create_view(&Default::default());
            let mut encoder = renderer.device.create_command_encoder(&Default::default());
            bridge.encode(&mut encoder, &view)?;
            renderer.queue.submit([encoder.finish()]);
            assert!(pollster::block_on(scope.pop()).is_none());
        }
    }
    Ok(())
}
