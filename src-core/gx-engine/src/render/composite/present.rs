//! Encoded scene to sRGB window surface: the explicit presentation adapter.
//!
//! The scene target is `Rgba8Unorm` and stores sRGB-encoded bytes. A window
//! surface is `Rgba8UnormSrgb` or `Bgra8UnormSrgb`, and the hardware applies the
//! sRGB encode when a fragment writes. Copying the encoded byte into that
//! target would encode it twice. [`PresentAdapter`] therefore samples the scene
//! with `textureLoad`, decodes sRGB to linear in the shader, and lets the
//! hardware encode exactly once. The result is the same byte that was stored.
//!
//! # Contract limits
//!
//! - Only an opaque background can be presented. A transparent frame has a
//!   premultiplied encoded scene and needs an alpha-aware surface contract that
//!   this revision does not define; use
//!   [`super::export_straight_rgba`] for an explicit image instead.
//! - The surface format must be an sRGB format. A non-sRGB surface would store
//!   the shader's linear value unchanged and produce a visibly different byte,
//!   so it is rejected instead of silently adapted.
//! - Presentation never reads pixels back to the CPU. The fullscreen triangle
//!   covers every pixel, so the pass writes the whole surface texture in one
//!   draw.
//!
//! The adapter owns its pipeline and bind group. It never owns the window, the
//! surface, the swapchain image or the queue.

use super::layer::Background;

/// Presentation contract errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresentError {
    /// The frame background has alpha below 255.
    TransparentBackground {
        /// Background alpha byte.
        alpha: u8,
    },
    /// The surface format is not an sRGB format.
    UnsupportedSurfaceFormat {
        /// Format name.
        format: &'static str,
    },
    /// Shader or pipeline creation failed validation.
    Pipeline(String),
}

impl std::fmt::Display for PresentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TransparentBackground { alpha } => write!(
                f,
                "window presentation requires an opaque background, got alpha {alpha}; export the frame instead"
            ),
            Self::UnsupportedSurfaceFormat { format } => write!(
                f,
                "window presentation requires an sRGB surface, got {format}"
            ),
            Self::Pipeline(message) => write!(f, "present pipeline failed: {message}"),
        }
    }
}

impl std::error::Error for PresentError {}

/// Check the presentation contract without a device.
///
/// # Errors
///
/// [`PresentError::TransparentBackground`] for a background with alpha below
/// 255, [`PresentError::UnsupportedSurfaceFormat`] for a non-sRGB format.
pub fn present_supported(
    background: Background,
    format: wgpu::TextureFormat,
) -> Result<(), PresentError> {
    if background.color.a != 255 {
        return Err(PresentError::TransparentBackground {
            alpha: background.color.a,
        });
    }
    if !is_srgb_format(format) {
        return Err(PresentError::UnsupportedSurfaceFormat {
            format: format_name(format),
        });
    }
    Ok(())
}

/// Whether a surface format applies the hardware sRGB encode.
pub const fn is_srgb_format(format: wgpu::TextureFormat) -> bool {
    matches!(
        format,
        wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb
    )
}

const fn format_name(format: wgpu::TextureFormat) -> &'static str {
    match format {
        wgpu::TextureFormat::Rgba8UnormSrgb => "rgba8unorm-srgb",
        wgpu::TextureFormat::Bgra8UnormSrgb => "bgra8unorm-srgb",
        wgpu::TextureFormat::Rgba8Unorm => "rgba8unorm",
        wgpu::TextureFormat::Bgra8Unorm => "bgra8unorm",
        _ => "other",
    }
}

/// Work encoded by one presentation pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PresentReport {
    /// Presentation render passes encoded.
    pub passes: u32,
    /// Fullscreen draws encoded.
    pub draws: u32,
    /// Vertices submitted by the fullscreen triangle.
    pub vertices: u64,
    /// Scene bind groups rebuilt because the scene target was replaced.
    pub binding_rebuilds: u32,
}

/// Pipeline, layout and bind group for the encoded-to-sRGB adapter.
pub(super) struct PresentAdapter {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    scene_generation: u64,
}

impl PresentAdapter {
    /// Create the adapter for one sRGB surface format and the current scene.
    pub(super) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        scene: &wgpu::TextureView,
        scene_generation: u64,
    ) -> Result<Self, PresentError> {
        if !is_srgb_format(format) {
            return Err(PresentError::UnsupportedSurfaceFormat {
                format: format_name(format),
            });
        }
        let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("GX present WGSL"),
            source: wgpu::ShaderSource::Wgsl(include_str!("present.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("GX present bind group layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("GX present pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("GX present pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_present"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_present"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    // The fullscreen triangle covers every pixel and writes
                    // the scene value; there is nothing to blend with.
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let bind_group = create_bind_group(device, &layout, scene);
        if let Some(error) = pollster::block_on(error_scope.pop()) {
            return Err(PresentError::Pipeline(error.to_string()));
        }
        Ok(Self {
            format,
            pipeline,
            layout,
            bind_group,
            scene_generation,
        })
    }

    /// Surface format this adapter was built for.
    pub(super) const fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Generation of the scene texture the bind group references.
    pub(super) const fn scene_generation(&self) -> u64 {
        self.scene_generation
    }

    /// Rebuild the scene bind group after a resize or release/create cycle.
    pub(super) fn rebind(
        &mut self,
        device: &wgpu::Device,
        scene: &wgpu::TextureView,
        scene_generation: u64,
    ) -> Result<(), PresentError> {
        let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let bind_group = create_bind_group(device, &self.layout, scene);
        if let Some(error) = pollster::block_on(error_scope.pop()) {
            return Err(PresentError::Pipeline(error.to_string()));
        }
        self.bind_group = bind_group;
        self.scene_generation = scene_generation;
        Ok(())
    }

    /// Encode one fullscreen presentation draw into `view`.
    ///
    /// The pass clears the surface to black and then overwrites every pixel, so
    /// no stale swapchain content is visible if the draw is rejected later.
    pub(super) fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
    ) -> PresentReport {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("GX present pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..3, 0..1);
        PresentReport {
            passes: 1,
            draws: 1,
            vertices: 3,
            binding_rebuilds: 0,
        }
    }
}

fn create_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    scene: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("GX present bind group"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(scene),
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::super::layer::Background;
    use super::{PresentError, is_srgb_format, present_supported};

    #[test]
    fn opaque_srgb_surface_is_supported() {
        assert_eq!(
            present_supported(Background::WHITE, wgpu::TextureFormat::Rgba8UnormSrgb),
            Ok(())
        );
        assert_eq!(
            present_supported(Background::BLACK, wgpu::TextureFormat::Bgra8UnormSrgb),
            Ok(())
        );
        assert!(is_srgb_format(wgpu::TextureFormat::Rgba8UnormSrgb));
        assert!(!is_srgb_format(wgpu::TextureFormat::Rgba8Unorm));
    }

    #[test]
    fn transparent_background_must_export_instead_of_present() {
        assert_eq!(
            present_supported(Background::TRANSPARENT, wgpu::TextureFormat::Rgba8UnormSrgb),
            Err(PresentError::TransparentBackground { alpha: 0 })
        );
    }

    #[test]
    fn non_srgb_surface_is_rejected_instead_of_double_encoding() {
        assert_eq!(
            present_supported(Background::WHITE, wgpu::TextureFormat::Rgba8Unorm),
            Err(PresentError::UnsupportedSurfaceFormat {
                format: "rgba8unorm"
            })
        );
    }
}
