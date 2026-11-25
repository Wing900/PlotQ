//! Resident circle positions, colors and CPU-ordered GPU indices.
use crate::solve::{camera3d::Camera3d, scatter3d::DepthOrder};
use wgpu::util::DeviceExt;

/// One circle in data coordinates, with straight sRGB and linear alpha.
#[derive(Clone, Copy, Debug)]
pub struct Scatter3dPoint {
    /// Data position.
    pub xyz: [f64; 3],
    /// Color channels in [0, 1].
    pub rgba: [f32; 4],
}

pub(crate) struct ResidentScatter {
    anchor: [f64; 3],
    diameter: f32,
    ordering: DepthOrder,
    encoded: Vec<u8>,
    external: bool,
    seen: Vec<bool>,
    indices: wgpu::Buffer,
    frame: wgpu::Buffer,
    bindings: wgpu::BindGroup,
    len: u32,
}

impl ResidentScatter {
    pub(crate) fn pipeline(
        device: &wgpu::Device,
        samples: u32,
        format: wgpu::TextureFormat,
    ) -> Result<wgpu::RenderPipeline, String> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("GX 3D scatter"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("points.wgsl"),
                    include_str!("../marker/circle.wgsl")
                )
                .into(),
            ),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("GX 3D scatter painter pipeline"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        match pollster::block_on(scope.pop()) {
            Some(e) => Err(e.to_string()),
            None => Ok(pipeline),
        }
    }

    pub(crate) fn new(
        device: &wgpu::Device,
        pipeline: &wgpu::RenderPipeline,
        points: &[Scatter3dPoint],
        diameter: f32,
        linear_light: bool,
    ) -> Result<Self, String> {
        let limits = device.limits();
        let max =
            u64::from(limits.max_storage_buffer_binding_size).min(limits.max_buffer_size) / 32;
        if points.is_empty() || points.len() as u64 > max || !diameter.is_finite() || diameter <= 0.
        {
            return Err("invalid scatter length or diameter".into());
        }
        let anchor = points[0].xyz;
        let mut data = Vec::with_capacity(points.len() * 32);
        for p in points {
            let local: [f32; 3] = std::array::from_fn(|i| (p.xyz[i] - anchor[i]) as f32);
            if !local.iter().all(|x| x.is_finite())
                || !p.rgba.iter().all(|c| (0.0..=1.0).contains(c))
            {
                return Err("invalid local position or color".into());
            }
            let linear = |c: f32| {
                if !linear_light {
                    c
                } else if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            data.extend(
                local
                    .into_iter()
                    .chain([
                        1.,
                        linear(p.rgba[0]),
                        linear(p.rgba[1]),
                        linear(p.rgba[2]),
                        p.rgba[3],
                    ])
                    .flat_map(f32::to_le_bytes),
            );
        }
        let ordering = DepthOrder::new(points.iter().map(|p| p.xyz).collect())
            .ok_or("invalid source positions")?;
        let source = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("GX 3D circle positions and colors"),
            contents: &data,
            usage: wgpu::BufferUsages::STORAGE,
        });
        let buffer = |size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let indices = buffer(points.len() as u64 * 4, wgpu::BufferUsages::STORAGE);
        let frame = buffer(80, wgpu::BufferUsages::UNIFORM);
        let entries = [&frame, &source, &indices]
            .into_iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect::<Vec<_>>();
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("GX 3D scatter bindings"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        Ok(Self {
            anchor,
            diameter,
            ordering,
            encoded: Vec::with_capacity(points.len() * 4),
            external: false,
            seen: Vec::new(),
            indices,
            frame,
            bindings,
            len: points.len() as u32,
        })
    }

    pub(crate) fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        camera: &Camera3d,
        width: u32,
        height: u32,
        order: Option<&[u32]>,
    ) -> Result<bool, String> {
        let mut matrix = camera.local_to_clip_matrix();
        let origin = camera.data_origin();
        for row in &mut matrix {
            row[3] += (0..3)
                .map(|i| row[i] * (self.anchor[i] - origin[i]))
                .sum::<f64>();
        }
        let mut uniform = [0; 80];
        for (i, value) in (0..16)
            .map(|i| matrix[i % 4][i / 4] as f32)
            .chain([2. / width as f32, 2. / height as f32, self.diameter])
            .enumerate()
        {
            if !value.is_finite() {
                return Err("unrepresentable scatter camera".into());
            }
            uniform[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        let changed = if let Some(ids) = order {
            if ids.len() != self.len as usize {
                return Err("scatter order must cover all source points".into());
            }
            let same = self.encoded.len() == ids.len() * 4
                && self
                    .encoded
                    .chunks_exact(4)
                    .zip(ids)
                    .all(|(bytes, id)| bytes == id.to_le_bytes());
            if !same {
                self.seen.resize(ids.len(), false);
                self.seen.fill(false);
                for &id in ids {
                    let seen = self
                        .seen
                        .get_mut(id as usize)
                        .ok_or("scatter index out of range")?;
                    if std::mem::replace(seen, true) {
                        return Err("duplicate scatter index".into());
                    }
                }
                self.encoded.clear();
                self.encoded
                    .extend(ids.iter().flat_map(|id| id.to_le_bytes()));
            }
            self.external = true;
            !same
        } else {
            let rebuilt = self
                .ordering
                .update(camera)
                .ok_or("scatter requires finite depths with positive w")?;
            let changed = rebuilt || self.external;
            if changed {
                self.encoded.clear();
                self.encoded.extend(
                    self.ordering
                        .indices()
                        .iter()
                        .flat_map(|id| id.to_le_bytes()),
                );
            }
            self.external = false;
            changed
        };
        if changed {
            queue.write_buffer(&self.indices, 0, &self.encoded);
        }
        queue.write_buffer(&self.frame, 0, &uniform);
        Ok(changed)
    }

    pub(crate) fn draw(&self, pipeline: &wgpu::RenderPipeline, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.draw(0..4, 0..self.len);
    }

    pub(crate) fn len(&self) -> u32 {
        self.len
    }
}
