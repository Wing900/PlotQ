//! Shader-visible parameters and the single draw pipeline.
//!
//! The pipeline is created once per (device, sample count) and has no
//! per-image state. Every per-image fact lives in a 64-byte params block, which
//! is the only thing a view or style change rewrites. That is why a pan, a zoom
//! or a colormap swap moves zero matrix bytes.

use super::error::ImageError;
use super::request::{DataPath, ImageRequest, Origin};
use crate::render::core::diagnostics::validation::ValidationScope;

/// Shader-visible params, 64 bytes, written verbatim into the uniform.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShaderParams {
    /// NDC rect `(x0, y0, x1, y1)` the quad covers.
    pub screen_quad: [f32; 4],
    /// `(sx, sy, tx, ty)` mapping NDC onto the texel-centre coordinate.
    pub data_scale: [f32; 4],
    /// `(vmin, inv_range, clip_flag, alpha)`; `inv_range == 0` is the
    /// degenerate `vmin == vmax` case.
    pub norm: [f32; 4],
    /// `(bins, texel_mode, cols, rows)`; the last two clamp texel reads.
    pub bins_mode: [u32; 4],
    /// Painter depth written to `@builtin(position).z`, from the route's
    /// `depth_for(rank)`. The shader uses this exact value, so the reported
    /// `z_min`/`z_max` describe what the GPU actually wrote.
    pub depth: f32,
}

/// Which pick rule the shader applies this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TexelMode {
    /// Scalar texel, nearest pick, then normalize and LUT.
    Nearest,
    /// Resident texels are final premultiplied RGBA8: pick and emit, applying
    /// the scalar alpha exactly once.
    Direct,
}

impl TexelMode {
    /// Mode for a resident path.
    pub fn of(path: DataPath) -> Self {
        match path {
            DataPath::ScalarGpu => Self::Nearest,
            DataPath::Rgba8User => Self::Direct,
        }
    }

    /// Integer tag stored in the uniform.
    pub fn tag(self) -> u32 {
        match self {
            Self::Nearest => 0,
            Self::Direct => 1,
        }
    }
}

/// Compute the params for one frame of an image in one quad.
///
/// The mapping preserves matplotlib pixel-centre semantics: texel `i`'s centre
/// sits at `(i + 0.5)` in texel space, and the quad's NDC span maps onto
/// `[0, cols] x [0, rows]`. `origin = Upper` negates the y scale, so row 0
/// lands at the top of the quad without re-uploading rows.
///
/// # Errors
///
/// A non-finite or empty quad, or a non-finite extent, is rejected.
pub fn build_params(
    req: &ImageRequest,
    quad_ndc: [f32; 4],
    alpha: f32,
    depth: f32,
) -> Result<ShaderParams, ImageError> {
    if !depth.is_finite() || !(0.0..=1.0).contains(&depth) {
        return Err(ImageError::InvalidExtent("depth outside [0, 1]"));
    }
    let (rows, cols) = req.dims;
    let flip_view_x = quad_ndc[2] < quad_ndc[0];
    let flip_view_y = quad_ndc[3] < quad_ndc[1];
    let screen_quad = [
        quad_ndc[0].min(quad_ndc[2]),
        quad_ndc[1].min(quad_ndc[3]),
        quad_ndc[0].max(quad_ndc[2]),
        quad_ndc[1].max(quad_ndc[3]),
    ];
    let (q_x0, q_y0, q_x1, q_y1) = (
        screen_quad[0],
        screen_quad[1],
        screen_quad[2],
        screen_quad[3],
    );
    if !quad_ndc.iter().all(|v| v.is_finite()) {
        return Err(ImageError::InvalidExtent("non-finite quad"));
    }
    let quad_w = (q_x1 - q_x0).abs();
    let quad_h = (q_y1 - q_y0).abs();
    if quad_w <= f32::MIN_POSITIVE || quad_h <= f32::MIN_POSITIVE {
        return Err(ImageError::InvalidExtent("empty quad"));
    }
    let extent = req.ordered_extent();
    let (cf, rf) = (cols as f32, rows as f32);
    // Every mode samples at the TARGET PIXEL CENTRE, so the inset is a
    // constant half texel: `agg_span_image_filter.h` starts every filter at a
    // 0.5 pixel offset, nearest included. The quad is a sub-rectangle of NDC,
    // so the map is the inverse of that sub-rect; assuming full [-1, 1] would
    // sample the wrong slice whenever the quad is not fullscreen.
    let inset = 0.5_f32;
    let sx_u = cf / quad_w;
    let tx_u = -sx_u * q_x0 - inset;
    // WebGPU NDC puts y = +1 at the top of the viewport (D3D convention,
    // verified on device), so origin Upper pairs y = +1 with texel 0.
    let (sy_u, ty_u) = if req.origin == Origin::Upper {
        let s = -rf / quad_h;
        (s, -s * q_y1 - inset)
    } else {
        let s = rf / quad_h;
        (s, -s * q_y0 - inset)
    };
    // A reversed extent mirrors sampling inside the same interval.
    let mirror_x = cf - 2.0 * inset;
    let mirror_y = rf - 2.0 * inset;
    let (sx, tx) = if extent.flip_x ^ flip_view_x {
        (-sx_u, mirror_x - tx_u)
    } else {
        (sx_u, tx_u)
    };
    let (sy, ty) = if extent.flip_y ^ flip_view_y {
        (-sy_u, mirror_y - ty_u)
    } else {
        (sy_u, ty_u)
    };
    let data_scale = [sx, sy, tx, ty];
    if !data_scale.iter().all(|v| v.is_finite()) {
        return Err(ImageError::InvalidExtent("quad too small for f32"));
    }
    Ok(ShaderParams {
        screen_quad,
        data_scale,
        norm: [
            req.vmin as f32,
            super::colors::NormParams {
                vmin: req.vmin,
                vmax: req.vmax,
                clip: req.clip,
            }
            .inv_range(),
            f32::from(req.clip),
            alpha,
        ],
        bins_mode: [req.lut.bins(), TexelMode::of(req.path).tag(), cols, rows],
        depth,
    })
}

/// Bytes of the params block as uploaded to the uniform buffer.
///
/// The struct is 68 bytes of payload; the uniform is padded to 80 so `depth`
/// lands in its own 16-byte slot, which WGSL `vec4` alignment requires.
pub fn params_bytes(p: &ShaderParams) -> [u8; 80] {
    let mut out = [0_u8; 80];
    for (i, v) in p.screen_quad.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in p.data_scale.iter().enumerate() {
        out[16 + i * 4..16 + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in p.norm.iter().enumerate() {
        out[32 + i * 4..32 + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in p.bins_mode.iter().enumerate() {
        out[48 + i * 4..48 + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    out[64..68].copy_from_slice(&p.depth.to_le_bytes());
    out
}

/// Bind group layout: params uniform, data sampler and texture, LUT sampler
/// and texture.
pub fn create_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let texture_entries = |binding: u32| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let sampler_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ image layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(80),
                },
                count: None,
            },
            sampler_entry(1),
            texture_entries(2),
            sampler_entry(3),
            texture_entries(4),
        ],
    })
}

/// Sampler shared by the data and LUT textures: nearest, clamped.
pub fn create_sampler(device: &wgpu::Device, label: &str) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..Default::default()
    })
}

/// Create the draw pipeline for the ordered route's target.
///
/// Blend is premultiplied Source-over, the product target contract: the
/// fragment stage writes `encoded * alpha` and nothing decodes or re-encodes.
pub fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> Result<wgpu::RenderPipeline, ImageError> {
    create_pipeline_inner(
        device,
        layout,
        format,
        Some(wgpu::TextureFormat::Depth32Float),
        sample_count,
        "fs_main",
    )
}

/// Create an image pipeline matching an explicit target without changing sampling.
///
/// sRGB targets receive linear-premultiplied output; other targets retain the
/// legacy encoded-premultiplied output. `None` depth follows pass draw order.
///
/// # Errors
/// Returns [`ImageError::Pipeline`] if wgpu rejects the requested target.
pub fn create_pipeline_for_target(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    depth: Option<wgpu::TextureFormat>,
    sample_count: u32,
) -> Result<wgpu::RenderPipeline, ImageError> {
    let fragment = if format.is_srgb() {
        "fs_linear"
    } else {
        "fs_main"
    };
    create_pipeline_inner(device, layout, format, depth, sample_count, fragment)
}

fn create_pipeline_inner(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    depth: Option<wgpu::TextureFormat>,
    sample_count: u32,
    fragment: &str,
) -> Result<wgpu::RenderPipeline, ImageError> {
    let scope = ValidationScope::new(&device);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("PlotQ image shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("image.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("PlotQ image pipeline layout"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("PlotQ ordered resident image"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(fragment),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: depth.map(|format| wgpu::DepthStencilState {
            format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    });
    if let Some(error) = scope.finish() {
        return Err(ImageError::Pipeline(error.to_string()));
    }
    Ok(pipeline)
}

#[cfg(test)]
#[path = "pipeline_tests.rs"]
mod target_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::primitives::image::colors::tests::ramp_lut;
    use crate::render::primitives::image::request::{InterpMode, TexelRect};

    fn req(origin: Origin, extent: [f64; 4]) -> ImageRequest {
        ImageRequest {
            dims: (8, 16),
            extent,
            origin,
            interp: InterpMode::Nearest,
            path: DataPath::ScalarGpu,
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
            lut: ramp_lut(8),
        }
    }

    #[test]
    fn params_layout_is_64_bytes() {
        let p = ShaderParams {
            screen_quad: [-1.0, -1.0, 1.0, 1.0],
            data_scale: [8.0, 4.0, 0.0, 0.0],
            norm: [0.0, 1.0, 0.0, 1.0],
            bins_mode: [8, 0, 16, 8],
            depth: 0.5,
        };
        let b = params_bytes(&p);
        assert_eq!(b.len(), 80);
        assert_eq!(
            u32::from_le_bytes(b[48..52].try_into().unwrap_or([0; 4])),
            8
        );
        assert_eq!(
            u32::from_le_bytes(b[52..56].try_into().unwrap_or([0; 4])),
            0
        );
    }

    #[test]
    fn fullscreen_quad_maps_the_whole_image() {
        let r = req(Origin::Lower, [-0.5, 15.5, -0.5, 7.5]);
        let p = build_params(&r, [-1.0, -1.0, 1.0, 1.0], 1.0, 0.5)
            .unwrap_or_else(|e| panic!("params: {e}"));
        // NDC -1 -> texel-centre -0.5, NDC +1 -> cols - 0.5.
        assert!((-p.data_scale[0] + p.data_scale[2] + 0.5).abs() < 1e-5);
        assert!((p.data_scale[0] * 1.0 + p.data_scale[2] + 0.5 - 16.0).abs() < 1e-5);
        assert!((-p.data_scale[1] + p.data_scale[3] + 0.5).abs() < 1e-5);
        assert!((p.data_scale[1] * 1.0 + p.data_scale[3] + 0.5 - 8.0).abs() < 1e-5);
    }

    #[test]
    fn partial_quad_maps_the_whole_image_across_its_own_span() {
        let r = req(Origin::Lower, [-0.5, 15.5, -0.5, 7.5]);
        let quad = [-0.5, -0.25, 0.5, 0.75];
        let p = build_params(&r, quad, 1.0, 0.5).unwrap_or_else(|e| panic!("params: {e}"));
        for (ndc, texel) in [(quad[0], 0.0_f32), (quad[2], 16.0)] {
            let mapped = p.data_scale[0] * ndc + p.data_scale[2] + 0.5;
            assert!((mapped - texel).abs() < 1e-4, "{mapped} != {texel}");
        }
    }

    #[test]
    fn upper_origin_negates_the_y_scale() {
        let lower = build_params(
            &req(Origin::Lower, [0.0, 1.0, 0.0, 1.0]),
            [-1.0, -1.0, 1.0, 1.0],
            1.0,
            0.5,
        )
        .unwrap_or_else(|e| panic!("params: {e}"));
        let upper = build_params(
            &req(Origin::Upper, [0.0, 1.0, 0.0, 1.0]),
            [-1.0, -1.0, 1.0, 1.0],
            1.0,
            0.5,
        )
        .unwrap_or_else(|e| panic!("params: {e}"));
        assert!(lower.data_scale[1] > 0.0);
        assert!(upper.data_scale[1] < 0.0);
    }

    #[test]
    fn reversed_extent_mirrors_the_scale() {
        let forward = build_params(
            &req(Origin::Lower, [0.0, 1.0, 0.0, 1.0]),
            [-1.0, -1.0, 1.0, 1.0],
            1.0,
            0.5,
        )
        .unwrap_or_else(|e| panic!("params: {e}"));
        let reversed = build_params(
            &req(Origin::Lower, [1.0, 0.0, 0.0, 1.0]),
            [-1.0, -1.0, 1.0, 1.0],
            1.0,
            0.5,
        )
        .unwrap_or_else(|e| panic!("params: {e}"));
        assert_eq!(reversed.data_scale[0], -forward.data_scale[0]);
    }

    #[test]
    fn rgba_path_selects_the_direct_mode() {
        let mut r = req(Origin::Upper, [0.0, 1.0, 0.0, 1.0]);
        r.path = DataPath::Rgba8User;
        let p = build_params(&r, [-1.0, -1.0, 1.0, 1.0], 0.5, 0.5)
            .unwrap_or_else(|e| panic!("params: {e}"));
        assert_eq!(p.bins_mode[1], TexelMode::Direct.tag());
        assert_eq!(p.norm[3], 0.5);
    }

    #[test]
    fn empty_quad_is_rejected() {
        let r = req(Origin::Upper, [0.0, 1.0, 0.0, 1.0]);
        assert!(matches!(
            build_params(&r, [0.0, 0.0, 0.0, 1.0], 1.0, 0.5),
            Err(ImageError::InvalidExtent(_))
        ));
    }

    #[test]
    fn texel_rect_helpers_are_consistent() {
        let mut rect = TexelRect {
            x0: 0,
            y0: 0,
            x1: 4,
            y1: 4,
        };
        rect.clamp_to(2, 2);
        assert_eq!(
            rect,
            TexelRect {
                x0: 0,
                y0: 0,
                x1: 2,
                y1: 2
            }
        );
    }
}
