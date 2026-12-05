//! Resident circle positions, colors and CPU-ordered GPU indices.
use crate::render::core::diagnostics::validation::ValidationScope;
use crate::{
    render::Transfer3dStats,
    solve::{camera3d::Camera3d, scatter3d::DepthOrder},
};
use wgpu::util::DeviceExt;

/// One circle in data coordinates, with straight sRGB and linear alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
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
    source: wgpu::Buffer,
    source_data: Vec<u8>,
    linear_light: bool,
    stats: Transfer3dStats,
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
        let scope = ValidationScope::new(&device);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PlotQ 3D scatter"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("../../core/target/encoded.wgsl"),
                    include_str!("points.wgsl"),
                    include_str!("../marker/circle.wgsl")
                )
                .into(),
            ),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("PlotQ 3D scatter painter pipeline"),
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
                entry_point: Some(if format.is_srgb() { "fs" } else { "fs_encoded" }),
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
        match scope.finish() {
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
        let max = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size)
            / 32;
        if points.is_empty() || points.len() as u64 > max || !diameter.is_finite() || diameter <= 0.
        {
            return Err("invalid scatter length or diameter".into());
        }
        let anchor = points[0].xyz;
        let mut data = Vec::with_capacity(points.len() * 32);
        for p in points {
            data.extend_from_slice(&encode_point(p, anchor, linear_light)?);
        }
        let ordering = DepthOrder::new(points.iter().map(|p| p.xyz).collect())
            .ok_or("invalid source positions")?;
        let source = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("PlotQ 3D circle positions and colors"),
            contents: &data,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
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
            label: Some("PlotQ 3D scatter bindings"),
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
            source,
            stats: Transfer3dStats {
                source_bytes: data.len() as u64,
                source_writes: 1,
                buffer_creations: 3,
                bind_group_creations: 1,
                ..Default::default()
            },
            source_data: data,
            linear_light,
            indices,
            frame,
            bindings,
            len: points.len() as u32,
        })
    }

    pub(crate) fn stats(&self) -> Transfer3dStats {
        self.stats
    }

    pub(crate) fn update_points(
        &mut self,
        queue: &wgpu::Queue,
        patches: &[(usize, Scatter3dPoint)],
    ) -> Result<(), String> {
        let mut encoded = Vec::with_capacity(patches.len());
        for (index, point) in patches {
            if *index >= self.len as usize || encoded.iter().any(|(i, _)| i == index) {
                return Err("invalid or duplicate scatter patch index".into());
            }
            encoded.push((*index, encode_point(point, self.anchor, self.linear_light)?));
        }
        // Every patch is valid before any GPU write or CPU sort mutation.
        for ((index, bytes), (_, point)) in encoded.into_iter().zip(patches) {
            let changed = self.ordering.set_point(index, point.xyz);
            debug_assert!(changed.is_some(), "prevalidated position");
            let record = &mut self.source_data[index * 32..(index + 1) * 32];
            if record != bytes {
                queue.write_buffer(&self.source, (index * 32) as u64, &bytes);
                record.copy_from_slice(&bytes);
                self.stats.source_bytes += 32;
                self.stats.source_writes += 1;
            }
        }
        Ok(())
    }

    pub(crate) fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        camera: &Camera3d,
        width: u32,
        height: u32,
        order: Option<&[u32]>,
    ) -> Result<bool, String> {
        self.prepare_with(camera, width, height, order, |target, bytes| {
            queue.write_buffer(target, 0, bytes);
            Ok(())
        })
    }

    #[cfg(all(feature = "experimental-depth", feature = "text"))]
    pub(crate) fn stage_frame(
        &mut self,
        uploads: &mut crate::render::core::memory::upload::FrameUploads,
        token: crate::render::core::memory::upload::FrameToken,
        camera: &Camera3d,
        size: [u32; 2],
    ) -> Result<bool, String> {
        self.prepare_with(camera, size[0], size[1], None, |target, bytes| {
            uploads
                .write_frame(token, target, 0, bytes)
                .map_err(|e| format!("scatter frame upload: {e:?}"))
        })
    }

    #[cfg(all(feature = "experimental-depth", feature = "text"))]
    pub(crate) fn abort_frame(&mut self) {
        // CPU ordering may have advanced, while its encoder was discarded.
        // Force an index upload on the next attempt, including same-camera retry.
        self.external = true;
    }

    fn prepare_with(
        &mut self,
        camera: &Camera3d,
        width: u32,
        height: u32,
        order: Option<&[u32]>,
        mut write: impl FnMut(&wgpu::Buffer, &[u8]) -> Result<(), String>,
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
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(ids)
                    .all(|(bytes, id)| *bytes == id.to_le_bytes());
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
            if rebuilt {
                self.stats.sort_rebuilds += 1;
            }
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
            write(&self.indices, &self.encoded)?;
            self.stats.index_bytes += self.encoded.len() as u64;
            self.stats.index_writes += 1;
        }
        write(&self.frame, &uniform)?;
        self.stats.uniform_bytes += uniform.len() as u64;
        self.stats.uniform_writes += 1;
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

fn encode_point(
    p: &Scatter3dPoint,
    anchor: [f64; 3],
    linear_light: bool,
) -> Result<[u8; 32], String> {
    let local: [f32; 3] = std::array::from_fn(|i| (p.xyz[i] - anchor[i]) as f32);
    if !p.xyz.iter().all(|v| v.is_finite())
        || !local.iter().all(|v| v.is_finite())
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
    let values = [
        local[0],
        local[1],
        local[2],
        1.,
        linear(p.rgba[0]),
        linear(p.rgba[1]),
        linear(p.rgba[2]),
        p.rgba[3],
    ];
    let mut bytes = [0; 32];
    for (out, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(values) {
        out.copy_from_slice(&value.to_le_bytes());
    }
    Ok(bytes)
}
