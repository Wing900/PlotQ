//! wgpu textures, views, pipelines and pass encoding for the coverage stage.
//!
//! The vertex stages come from the existing `render/line/line.wgsl` file, read
//! only, plus the dash render stage from `render/line/dash/dash_render.wgsl`.
//! The fragment stage is `render/coverage/coverage.wgsl`. Pipelines are created
//! per target format and sample count, never per frame.
//!
//! Clip state is not interpreted here. The pass consumes a
//! [`crate::draw::clip::ClipOutcome`] resolved for the same ordered slot as the
//! composite pass, and applies it with `set_scissor_rect`.

use crate::draw::clip::{ClipTarget, ScissorAction};

use super::{
    CoverageError, CoverageFormat, CoveragePassDesc, CoveragePool, CoveragePoolStats,
    CoverageTargetSpec,
};

/// Views of the resident coverage allocation.
#[derive(Debug, Clone, Copy)]
pub struct CoverageViews<'a> {
    /// Attachment the coverage pass renders into: the multisampled texture when
    /// `sample_count > 1`, otherwise the single-sample texture itself.
    pub attachment: &'a wgpu::TextureView,
    /// Single-sample texture the composite pass samples. With
    /// `sample_count == 1` this is the same object as `attachment`.
    pub resolved: &'a wgpu::TextureView,
    /// Samples per pixel of the attachment.
    pub sample_count: u32,
}

/// Resident coverage allocation plus its reuse bookkeeping.
///
/// One instance per scene target. `ensure` reuses the textures while the key is
/// unchanged, creates them on first use and replaces them once on resize.
pub struct CoverageTargets {
    pool: CoveragePool,
    attachment: Option<wgpu::Texture>,
    attachment_view: Option<wgpu::TextureView>,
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
            attachment: None,
            attachment_view: None,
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
    /// A reused key creates no texture. A key change validates the replacement
    /// before publishing it. Dropping the previous handles does not prove the
    /// GPU memory is free: a bind group or an in-flight submission can still
    /// reference it, and wgpu releases the texture when the last reference goes
    /// away. The pool's byte counter is a budget, not a VRAM measurement.
    ///
    /// The new key is recorded only after every texture exists, so a failed
    /// create cannot leave the target advertising a resident allocation it does
    /// not have.
    pub fn ensure(
        &mut self,
        device: &wgpu::Device,
        spec: CoverageTargetSpec,
    ) -> Result<super::CoverageLease, CoverageError> {
        if self.key == Some(spec.key()) {
            return self.pool.acquire(spec);
        }
        if spec.total_bytes() > self.pool.max_bytes() {
            return Err(CoverageError::BudgetExceeded {
                required: spec.total_bytes(),
                budget: self.pool.max_bytes(),
            });
        }
        // Keep the previous allocation and bookkeeping intact on validation or
        // allocation failure. Both generations can temporarily coexist; the
        // pool accounts logical residency, not physical peak VRAM.
        let validation_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let allocation_scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);

        let format = wgpu_format(spec.format());
        let extent = wgpu::Extent3d {
            width: spec.width(),
            height: spec.height(),
            depth_or_array_layers: 1,
        };
        let multisampled = spec.is_multisampled();

        let (attachment, attachment_view) = if multisampled {
            let attachment = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("GX coverage MSAA"),
                size: extent,
                mip_level_count: 1,
                sample_count: spec.sample_count(),
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = attachment.create_view(&wgpu::TextureViewDescriptor::default());
            (Some(attachment), Some(view))
        } else {
            (None, None)
        };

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
        let allocation_error = pollster::block_on(allocation_scope.pop());
        let validation_error = pollster::block_on(validation_scope.pop());
        if let Some(error) = allocation_error.or(validation_error) {
            return Err(CoverageError::Allocation(error.to_string()));
        }
        let lease = self.pool.acquire(spec)?;
        self.attachment = attachment;
        self.attachment_view = attachment_view;
        self.resolved = Some(resolved);
        self.resolved_view = Some(resolved_view);
        self.key = Some(spec.key());
        Ok(lease)
    }

    /// Current views, if an allocation is resident.
    pub fn views(&self) -> Option<CoverageViews<'_>> {
        let sample_count = self.key?.sample_count;
        let resolved = self.resolved_view.as_ref()?;
        Some(CoverageViews {
            attachment: if sample_count > 1 {
                self.attachment_view.as_ref()?
            } else {
                resolved
            },
            resolved,
            sample_count,
        })
    }

    /// Drop every texture handle. The next `ensure` creates them again.
    pub fn release(&mut self) {
        self.attachment = None;
        self.attachment_view = None;
        self.resolved = None;
        self.resolved_view = None;
        self.key = None;
        self.pool.release();
    }

    /// Reuse/lifetime counters. See [`CoveragePool`] for what these do not
    /// measure.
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

/// Begin one coverage pass with a zero clear, the slot's scissor and, when
/// multisampled, the resolve into the sampled texture.
///
/// Returns `None` when the clip outcome is [`crate::draw::clip::ClipOutcome::Empty`],
/// so the caller encodes no pass and performs no resolve.
pub fn begin_coverage_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    views: CoverageViews<'a>,
    desc: CoveragePassDesc,
    target: ClipTarget,
) -> Option<wgpu::RenderPass<'a>> {
    let ScissorAction::Set(scissor) = desc.clip.action(target) else {
        return None;
    };
    let multisampled = views.sample_count > 1;
    let (view, resolve_target) = if multisampled {
        (views.attachment, Some(views.resolved))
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
    let (x, y, width, height) = scissor.as_wgpu_tuple();
    pass.set_scissor_rect(x, y, width, height);
    Some(pass)
}

/// Coverage pipelines: the existing stroke vertex stages paired with the
/// constant coverage fragment stage.
///
/// `stroke_layout` must be the bind group layout of the solid stroke pipelines
/// (uniform, points, run ids), so the artist's existing bind groups bind
/// unchanged. The dash stage needs its own layout and is optional because the
/// product creates dash pipelines lazily; when it is absent, dash artists must
/// not be drawn through this set. A solid pipeline cannot cover dash geometry.
pub struct CoveragePipelines {
    /// Segment strip in coverage space.
    pub segment: wgpu::RenderPipeline,
    /// Join strip in coverage space.
    pub join: wgpu::RenderPipeline,
    /// Round cap disc in coverage space.
    pub disc_cap: wgpu::RenderPipeline,
    /// Round join sector in coverage space.
    pub disc_join: wgpu::RenderPipeline,
    /// Dash stage in coverage space, when the dash layout was supplied.
    pub dash: Option<wgpu::RenderPipeline>,
}

impl CoveragePipelines {
    /// Create the four solid-stage coverage pipelines.
    ///
    /// The vertex stages are the existing stroke entries; only the fragment
    /// stage and the blend state differ from the color pipelines.
    pub fn new(
        device: &wgpu::Device,
        stroke_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Result<Self, CoverageError> {
        Self::build(device, stroke_layout, None, format, sample_count)
    }

    /// Create the four solid-stage pipelines plus the dash coverage stage.
    ///
    /// `dash_layout` is `DashLayouts::render` from
    /// `render/line/dash/pipeline.rs`; the dash bind group was created against
    /// that layout, so it binds to this pipeline unchanged. The dash vertex
    /// stage is `vs_dash`, whose only output is `@builtin(position)`, so the
    /// coverage fragment stage composes with it.
    pub fn with_dash(
        device: &wgpu::Device,
        stroke_layout: &wgpu::BindGroupLayout,
        dash_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Result<Self, CoverageError> {
        Self::build(
            device,
            stroke_layout,
            Some(dash_layout),
            format,
            sample_count,
        )
    }

    fn build(
        device: &wgpu::Device,
        stroke_layout: &wgpu::BindGroupLayout,
        dash_layout: Option<&wgpu::BindGroupLayout>,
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
            bind_group_layouts: &[Some(stroke_layout)],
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
        let dash = dash_layout.map(|layout| {
            let dash_vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("GX coverage dash vertex WGSL"),
                source: wgpu::ShaderSource::Wgsl(
                    include_str!("../line/dash/dash_render.wgsl").into(),
                ),
            });
            let dash_pipeline_layout =
                device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("GX coverage dash pipeline layout"),
                    bind_group_layouts: &[Some(layout)],
                    immediate_size: 0,
                });
            create_pipeline(
                device,
                &dash_vertex,
                &fragment,
                &dash_pipeline_layout,
                format,
                sample_count,
                wgpu::PrimitiveTopology::TriangleList,
                "vs_dash",
                "GX coverage dash pipeline",
            )
        });
        if let Some(error) = pollster::block_on(error_scope.pop()) {
            return Err(CoverageError::Pipeline(error.to_string()));
        }
        Ok(Self {
            segment,
            join,
            disc_cap,
            disc_join,
            dash,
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
                // Constant 1.0 plus REPLACE: every rasterized sample of this
                // artist stores 1.0, however many primitives cover it, so the
                // attachment holds a union mask and never a sum.
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
