//! wgpu textures, views, pipelines and pass encoding for the coverage stage.
//!
//! The vertex stages come from the existing `render/line/line.wgsl` file, read
//! only. The fragment stage is `render/coverage/coverage.wgsl`. Pipelines are
//! created per target format and sample count, never per frame.

use super::{
    AcquireOutcome, CoverageError, CoverageFormat, CoveragePassDesc, CoveragePool,
    CoveragePoolStats, CoverageTargetSpec,
};

/// Views of the resident coverage allocation.
#[derive(Debug, Clone, Copy)]
pub struct CoverageViews<'a> {
    /// Multisampled attachment, or the single-sample attachment when
    /// `sample_count == 1`.
    pub msaa: &'a wgpu::TextureView,
    /// Single-sample resolve target consumed by the composite pass. When
    /// `sample_count == 1` this is the attachment itself.
    pub resolved: &'a wgpu::TextureView,
    /// Samples per pixel of both views.
    pub sample_count: u32,
}

/// Resident coverage allocation plus its reuse bookkeeping.
///
/// One instance per scene target. `ensure` reuses the textures while the key is
/// unchanged, creates them on first use and replaces them once on resize.
pub struct CoverageTargets {
    pool: CoveragePool,
    msaa: Option<wgpu::Texture>,
    msaa_view: Option<wgpu::TextureView>,
    resolved: Option<wgpu::Texture>,
    resolved_view: Option<wgpu::TextureView>,
    key: Option<super::CoverageTargetKey>,
}

impl std::fmt::Debug for CoverageTargets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CoverageTargets")
            .field("key", &self.key)
            .field("pool", &self.pool)
            .finish()
    }
}

impl CoverageTargets {
    /// Empty target set with an explicit byte budget.
    pub fn new(max_bytes: u64) -> Self {
        Self {
            pool: CoveragePool::new(max_bytes),
            msaa: None,
            msaa_view: None,
            resolved: None,
            resolved_view: None,
            key: None,
        }
    }

    /// Empty target set with the default budget.
    pub fn with_default_budget() -> Self {
        Self::new(super::pool::DEFAULT_COVERAGE_BUDGET_BYTES)
    }

    /// Make the allocation match `spec` and report the reuse outcome.
    ///
    /// A reused key creates no texture. A key change drops the previous pair
    /// before creating the new one, so peak residency is one target pair.
    pub fn ensure(
        &mut self,
        device: &wgpu::Device,
        spec: CoverageTargetSpec,
    ) -> Result<super::CoverageLease, CoverageError> {
        let lease = self.pool.acquire(spec)?;
        if lease.outcome == AcquireOutcome::Reused && self.key == Some(spec.key()) {
            return Ok(lease);
        }
        let format = wgpu_format(spec.format());
        let extent = wgpu::Extent3d {
            width: spec.width(),
            height: spec.height(),
            depth_or_array_layers: 1,
        };
        let msaa = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("GX coverage MSAA"),
            size: extent,
            mip_level_count: 1,
            sample_count: spec.sample_count(),
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let msaa_view = msaa.create_view(&wgpu::TextureViewDescriptor::default());
        let resolved = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("GX coverage resolve"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let resolved_view = resolved.create_view(&wgpu::TextureViewDescriptor::default());
        self.msaa = Some(msaa);
        self.msaa_view = Some(msaa_view);
        self.resolved = Some(resolved);
        self.resolved_view = Some(resolved_view);
        self.key = Some(spec.key());
        Ok(lease)
    }

    /// Current views, if an allocation is resident.
    pub fn views(&self) -> Option<CoverageViews<'_>> {
        let sample_count = self.key?.sample_count;
        Some(CoverageViews {
            msaa: self.msaa_view.as_ref()?,
            resolved: self.resolved_view.as_ref()?,
            sample_count,
        })
    }

    /// Drop both textures. The next `ensure` creates them again.
    pub fn release(&mut self) {
        self.msaa = None;
        self.msaa_view = None;
        self.resolved = None;
        self.resolved_view = None;
        self.key = None;
        self.pool.release();
    }

    /// Reuse/lifetime counters.
    pub fn stats(&self) -> CoveragePoolStats {
        self.pool.stats()
    }

    /// Byte budget of the pool.
    pub fn max_bytes(&self) -> u64 {
        self.pool.max_bytes()
    }
}

/// Map the coverage format to a wgpu format.
pub fn wgpu_format(format: CoverageFormat) -> wgpu::TextureFormat {
    match format {
        CoverageFormat::R8Unorm => wgpu::TextureFormat::R8Unorm,
    }
}

/// Begin one coverage pass with a zero clear, the shared clip scissor and the
/// artist's resolve.
///
/// Returns `None` when the clip removes the artist entirely, so the caller
/// encodes no pass and performs no resolve.
pub fn begin_coverage_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    views: CoverageViews<'a>,
    desc: CoveragePassDesc,
    width: u32,
    height: u32,
) -> Option<wgpu::RenderPass<'a>> {
    let scissor = desc.scissor(width, height)?;
    let multisampled = views.sample_count > 1;
    let (view, resolve_target) = if multisampled {
        (views.msaa, Some(views.resolved))
    } else {
        (views.resolved, None)
    };
    let store = if multisampled && !desc.store_msaa {
        wgpu::StoreOp::Discard
    } else {
        wgpu::StoreOp::Store
    };
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("GX coverage pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                }),
                store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
    Some(pass)
}

/// Coverage pipelines: the four existing stroke vertex stages paired with the
/// constant coverage fragment stage.
///
/// `layout` must be the bind group layout of the stroke pipelines (uniform,
/// points, run ids), so the artist's existing bind groups bind unchanged.
pub struct CoveragePipelines {
    /// Segment strip in coverage space.
    pub segment: wgpu::RenderPipeline,
    /// Join strip in coverage space.
    pub join: wgpu::RenderPipeline,
    /// Round cap disc in coverage space.
    pub disc_cap: wgpu::RenderPipeline,
    /// Round join sector in coverage space.
    pub disc_join: wgpu::RenderPipeline,
}

impl CoveragePipelines {
    /// Create the four coverage pipelines.
    ///
    /// The vertex stages are the existing stroke entries; only the fragment
    /// stage and the blend state differ from the color pipelines.
    pub fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Result<Self, CoverageError> {
        let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("GX coverage vertex WGSL (existing stroke stages)"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../line/line.wgsl").into()),
        });
        let fragment = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("GX coverage fragment WGSL"),
            source: wgpu::ShaderSource::Wgsl(include_str!("coverage.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("GX coverage pipeline layout"),
            bind_group_layouts: &[Some(layout)],
            immediate_size: 0,
        });
        let segment = create_pipeline(
            device,
            &vertex,
            &fragment,
            &pipeline_layout,
            format,
            sample_count,
            wgpu::PrimitiveTopology::TriangleStrip,
            "vs_segment",
            "GX coverage segment pipeline",
        );
        let join = create_pipeline(
            device,
            &vertex,
            &fragment,
            &pipeline_layout,
            format,
            sample_count,
            wgpu::PrimitiveTopology::TriangleStrip,
            "vs_join",
            "GX coverage join pipeline",
        );
        let disc_cap = create_pipeline(
            device,
            &vertex,
            &fragment,
            &pipeline_layout,
            format,
            sample_count,
            wgpu::PrimitiveTopology::TriangleList,
            "vs_disc_cap",
            "GX coverage round cap pipeline",
        );
        let disc_join = create_pipeline(
            device,
            &vertex,
            &fragment,
            &pipeline_layout,
            format,
            sample_count,
            wgpu::PrimitiveTopology::TriangleList,
            "vs_disc_join",
            "GX coverage round join pipeline",
        );
        if let Some(error) = pollster::block_on(error_scope.pop()) {
            return Err(CoverageError::Pipeline(error.to_string()));
        }
        Ok(Self {
            segment,
            join,
            disc_cap,
            disc_join,
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn create_pipeline(
    device: &wgpu::Device,
    vertex: &wgpu::ShaderModule,
    fragment: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    sample_count: u32,
    topology: wgpu::PrimitiveTopology,
    vertex_entry: &str,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: vertex,
            entry_point: Some(vertex_entry),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: fragment,
            entry_point: Some("fs_coverage"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                // Constant 1.0 plus REPLACE is idempotent, so overlapping
                // primitives cannot accumulate coverage and no destination
                // read is needed. Max would give the same value but reads the
                // target.
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
