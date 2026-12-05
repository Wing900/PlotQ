//! Depthless display-space rectangles for ordinary sRGB attachments.
//! No target, encoder, queue, submission, user identity or point algorithm.
use crate::render::core::diagnostics::validation::ValidationScope;
use std::fmt;
use wgpu::util::DeviceExt;

/// Axis-aligned rectangle, independent of line/text identity and transforms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// x0,y0,x1,y1 in physical bottom-left display pixels; ordered and finite.
    pub bounds: [f64; 4],
    /// Straight authored sRGB RGBA, every channel finite and in [0,1].
    pub color: [f32; 4],
}
#[derive(Debug)]
pub(crate) enum RectError {
    Invalid(&'static str),
    Pipeline(String),
}
impl fmt::Display for RectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(s) => write!(f, "rectangle: {s}"),
            Self::Pipeline(s) => write!(f, "rectangle pipeline: {s}"),
        }
    }
}
impl Rect {
    /// Clip an axis-aligned box before float conversion; this avoids overflow
    /// for huge finite bounds without changing its on-target geometry.
    pub(crate) fn pack(self, size: [u32; 2]) -> Result<([u8; 32], bool), RectError> {
        let [x0, y0, x1, y1] = self.bounds;
        if self.bounds.iter().any(|v| !v.is_finite()) || x0 > x1 || y0 > y1 {
            return Err(RectError::Invalid("bounds must be finite and ordered"));
        }
        if self
            .color
            .iter()
            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        {
            return Err(RectError::Invalid("RGBA must be finite and in [0,1]"));
        }
        if size.contains(&0) {
            return Err(RectError::Invalid("zero target size"));
        }
        let width = f64::from(size[0]);
        let height = f64::from(size[1]);
        let clipped = [
            x0.clamp(0., width),
            y0.clamp(0., height),
            x1.clamp(0., width),
            y1.clamp(0., height),
        ];
        let visible = clipped[0] < clipped[2] && clipped[1] < clipped[3] && self.color[3] > 0.;
        let ndc = [
            (2. * clipped[0] / width - 1.) as f32,
            (2. * clipped[1] / height - 1.) as f32,
            (2. * clipped[2] / width - 1.) as f32,
            (2. * clipped[3] / height - 1.) as f32,
        ];
        let linear = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let color = [
            linear(self.color[0]),
            linear(self.color[1]),
            linear(self.color[2]),
            self.color[3],
        ];
        let mut bytes = [0; 32];
        for (out, value) in bytes
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(ndc.into_iter().chain(color))
        {
            out.copy_from_slice(&value.to_le_bytes());
        }
        Ok((bytes, visible))
    }
}

pub(crate) struct RectRenderer {
    pipeline: wgpu::RenderPipeline,
    buffer: Option<wgpu::Buffer>,
    packed: Vec<u8>,
}
impl RectRenderer {
    pub(crate) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Result<Self, RectError> {
        let scope = ValidationScope::new(&device);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PlotQ depthless rectangle"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("../../core/target/encoded.wgsl"),
                    include_str!("rect.wgsl")
                )
                .into(),
            ),
        });
        let attrs = wgpu::vertex_attr_array![0=>Float32x4,1=>Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("PlotQ depthless rectangle pipeline"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 32,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attrs,
                })],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: sample_count,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(if format.is_srgb() {
                    "fs_main"
                } else {
                    "fs_encoded"
                }),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        if let Some(error) = scope.finish() {
            return Err(RectError::Pipeline(error.to_string()));
        }
        Ok(Self {
            pipeline,
            buffer: None,
            packed: Vec::new(),
        })
    }
    /// A changed payload gets a new mapped-at-creation buffer. Never overwrite
    /// storage an outstanding frame may consume; wgpu retains submitted handles.
    /// The returned count is newly initialized bytes, not queue-upload traffic.
    pub(crate) fn prepare(
        &mut self,
        device: &wgpu::Device,
        packed: &[u8],
    ) -> Result<u64, RectError> {
        if !packed.len().is_multiple_of(32) {
            return Err(RectError::Invalid("invalid packed stride"));
        }
        let size =
            u64::try_from(packed.len()).map_err(|_| RectError::Invalid("buffer size overflow"))?;
        if size > device.limits().max_buffer_size || u32::try_from(packed.len() / 32).is_err() {
            return Err(RectError::Invalid(
                "actual device buffer or instance limit exceeded",
            ));
        }
        if self.packed == packed {
            return Ok(0);
        }
        if packed.is_empty() {
            self.buffer = None;
            self.packed.clear();
            return Ok(0);
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("PlotQ rectangle instances"),
            contents: packed,
            usage: wgpu::BufferUsages::VERTEX,
        });
        self.packed.clear();
        self.packed.extend_from_slice(packed);
        self.buffer = Some(buffer);
        Ok(size)
    }
    /// Caller validates index against prepared instances; no clear or submit.
    pub(crate) fn encode(&self, pass: &mut wgpu::RenderPass<'_>, index: u32) {
        if let Some(buffer) = &self.buffer {
            pass.set_pipeline(&self.pipeline);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..6, index..index + 1);
        }
    }
}
