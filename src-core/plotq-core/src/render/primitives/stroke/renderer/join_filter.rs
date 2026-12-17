//! Reuse one selection buffer across frames. The CPU chooses which blocks to
//! draw directly. The GPU alone decides whether a triangle can be skipped.
use super::super::{LineRenderRequest, indexed::BLOCK, resources::UNIFORM_BYTES};
use super::*;
use wgpu::{BindGroupEntry, BufferUsages};

// Four DrawIndirect commands followed by one bit per segment block.
const COMMAND_BYTES: u64 = 4 * 16;
const MAX_POINTS: u32 = 1_000_000;
const _: () = assert!(BLOCK == 8192 && MAX_POINTS <= 128 * BLOCK);

#[derive(Clone, Copy, PartialEq, Eq)]
struct DirectBlocks([u32; 4]);

impl DirectBlocks {
    const ALL: Self = Self([u32::MAX; 4]);

    fn contains(self, block: u32) -> bool {
        self.0[(block / 32) as usize] & (1 << (block % 32)) != 0
    }

    fn choose(request: &LineRenderRequest<'_>) -> Self {
        let data = request.line.data();
        let scale = request.view.scale();
        let Ok(width) = request.view.width_px(request.line.style().width_points) else {
            return Self::ALL;
        };
        let samples = data.packed_samples();
        let mut direct = Self([0; 4]);
        let mut savings = 0.;
        let mut seed = 0xa7326e5bu32;
        // Four stratified samples estimate projected area, never visibility.
        // The cost model is calibrated for the M3 4x MSAA path only.
        for (block, start) in (0..data.len() - 1).step_by(BLOCK as usize).enumerate() {
            let count = (data.len() - 1 - start).min(BLOCK as usize);
            let mut area = 0.;
            for stratum in 0..4 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let fraction = (stratum << 16) + (seed >> 16) as usize;
                let i = start + ((fraction * count) >> 18);
                let [dx, dy] = if let Some((axis, ys)) = samples {
                    [axis.step, ys[i + 1] - ys[i]]
                } else {
                    let p = data.points();
                    [p[i + 1][0] - p[i][0], p[i + 1][1] - p[i][1]]
                };
                let length = ((dx * scale[0]).powi(2) + (dy * scale[1]).powi(2)).sqrt();
                area += (length * f64::from(width)).min(0.5);
            }
            let gain = 1. - area / (4. * 0.16);
            if gain <= 0. {
                direct.0[block / 32] |= 1 << (block % 32);
            } else {
                savings += gain * count as f64;
            }
        }
        if savings < 100_000. {
            Self::ALL
        } else {
            direct
        }
    }
}

pub(super) struct JoinFilter {
    pipeline: wgpu::ComputePipeline,
    coverage: Option<wgpu::ComputePipeline>,
    draw: [wgpu::RenderPipeline; 2],
    records: wgpu::Buffer,
    binding: wgpu::BindGroup,
    direct: DirectBlocks,
    args: wgpu::Buffer,
}

impl JoinFilter {
    fn new(device: &wgpu::Device, line: &LinePipelines, bytes: u64) -> Self {
        let base = concat!(
            include_str!("../../../core/target/encoded.wgsl"),
            include_str!("../line.wgsl"),
            include_str!("join_filter.wgsl")
        );
        let subgroups = device.features().contains(wgpu::Features::SUBGROUP);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PlotQ join coverage"),
            source: wgpu::ShaderSource::Wgsl(if subgroups {
                [base, include_str!("coverage.wgsl")].concat().into()
            } else {
                base.into()
            }),
        });
        let compute = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let pipeline = compute("select_joins");
        let coverage = subgroups.then(|| compute("select_coverage"));
        let args = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ join indirect arguments"),
            size: COMMAND_BYTES + 16,
            usage: BufferUsages::STORAGE | BufferUsages::INDIRECT | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let draw = line.filtered_triangles(device, &shader);
        let (records, binding) = Self::allocate(device, &draw[0], bytes);
        Self {
            pipeline,
            coverage,
            draw,
            records,
            binding,
            args,
            direct: DirectBlocks::ALL,
        }
    }

    fn allocate(
        device: &wgpu::Device,
        pipeline: &wgpu::RenderPipeline,
        size: u64,
    ) -> (wgpu::Buffer, wgpu::BindGroup) {
        let records = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ selected triangles"),
            size,
            usage: BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("PlotQ triangle records"),
            layout: &pipeline.get_bind_group_layout(1),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: records.as_entire_binding(),
            }],
        });
        (records, binding)
    }

    fn issue(&self, pass: &mut wgpu::RenderPass<'_>, stream: usize) {
        pass.set_pipeline(&self.draw[stream]);
        pass.set_bind_group(1, &self.binding, &[]);
        let offset = stream as u64 * 32;
        pass.draw_indirect(&self.args, offset);
        pass.draw_indirect(&self.args, offset + 16);
    }
}

impl LineRenderer {
    pub(crate) fn filter_joins(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        plan: &LineFramePlan,
        request: &LineRenderRequest<'_>,
    ) -> bool {
        let [item] = plan.items() else { return false };
        let [run] = item.runs.as_slice() else {
            return false;
        };
        if run.start != 0
            || !(262_144..=MAX_POINTS).contains(&run.end)
            || item.batch.is_some()
            || item.dash
            || item.cap != LineCap::Butt
            || item.join != LineJoin::Miter
        {
            return false;
        }
        let Some(arena) = self.arena.as_ref() else {
            return false;
        };
        let Some(LineBinding::Arena { uniform_offset }) = self
            .lines
            .get_by_id(item.id)
            .and_then(|line| line.binding())
        else {
            return false;
        };
        let direct = DirectBlocks::choose(request);
        let dedup =
            device.features().contains(wgpu::Features::SUBGROUP) && use_prefix(request, direct);
        let streams = if !dedup && direct == DirectBlocks::ALL {
            1
        } else {
            2
        };
        let bytes = 4 * u64::from(run.end) * streams;
        let limits = device.limits();
        if bytes > u64::from(limits.max_storage_buffer_binding_size)
            || limits.max_storage_buffers_per_shader_stage < 4
        {
            return false;
        }
        let filter = self
            .join_filter
            .get_or_insert_with(|| JoinFilter::new(device, &self.pipelines, bytes));
        // Keep the input block mask for compute. The prefix pass emits all
        // surviving segments indirectly, including those from direct blocks.
        let pipeline = if dedup {
            let Some(pipeline) = &filter.coverage else {
                return false;
            };
            pipeline
        } else {
            &filter.pipeline
        };
        filter.direct = if dedup { DirectBlocks([0; 4]) } else { direct };
        if filter.records.size() < bytes {
            (filter.records, filter.binding) = JoinFilter::allocate(device, &filter.draw[0], bytes);
        }
        // Arena growth may replace any of the three input buffers.
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("PlotQ join inputs"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: arena.uniforms(),
                        offset: u64::from(uniform_offset),
                        size: wgpu::BufferSize::new(UNIFORM_BYTES),
                    }),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: arena.points().as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: arena.run_ids().as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: filter.records.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: filter.args.as_entire_binding(),
                },
            ],
        });
        queue.write_buffer(&filter.args, COMMAND_BYTES, bytemuck::cast_slice(&direct.0));
        encoder.clear_buffer(&filter.args, 0, Some(COMMAND_BYTES));
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("PlotQ select joins"),
            timestamp_writes: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups((run.end - 1).div_ceil(256), 1, 1);
        true
    }

    pub(crate) fn draw_filtered(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
    ) -> Result<LineEncodeStats, LineError> {
        let invalid = LineError::InvalidConfiguration {
            name: "join selection",
        };
        let (Some(filter), Some(arena), [item]) = (&self.join_filter, &self.arena, plan.items())
        else {
            return Err(invalid);
        };
        let Some(LineBinding::Arena { uniform_offset }) = self
            .lines
            .get_by_id(item.id)
            .and_then(|line| line.binding())
        else {
            return Err(invalid);
        };
        pass.set_bind_group(0, arena.bind_group(), &[uniform_offset]);
        let indices = self.indices.as_ref().ok_or(invalid)?;
        pass.set_pipeline(&self.pipelines.triangles[0]);
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint16);
        let draws =
            Part::Segment.draw_blocks(pass, &item.runs[0], |block| filter.direct.contains(block));
        let mut indirect = 2;
        if filter.direct != DirectBlocks::ALL {
            filter.issue(pass, 1);
            indirect += 2;
        }
        filter.issue(pass, 0);
        Ok(LineEncodeStats {
            slots_total: 1,
            slots_prepared: 1,
            slots_drawn: 1,
            line_draws: draws + indirect,
            indirect_draws: indirect,
            draws_emitted: draws + indirect,
            ..Default::default()
        })
    }
}

// Cost predictor, not a visibility decision. Estimate the redundant traversal
// of vertical intervals from one aligned 32-segment sample per direct block.
fn use_prefix(request: &LineRenderRequest<'_>, direct: DirectBlocks) -> bool {
    let Some((axis, y)) = request.line.data().packed_samples() else {
        return false;
    };
    let scale = request.view.scale();
    let Ok(width) = request.view.width_px(request.line.style().width_points) else {
        return false;
    };
    let width = f64::from(width);
    let dx = (axis.step * scale[0]).abs() * 32.0;
    let mut score = 0.;
    let mut count = 0;
    for (block, start) in (0..y.len() - 1).step_by(BLOCK as usize).enumerate() {
        if !direct.contains(block as u32) {
            continue;
        }
        let len = (y.len() - 1 - start).min(BLOCK as usize);
        if len < 32 {
            continue;
        }
        let i = start + 32 * ((len / 32) / 2);
        let mut lo = y[i];
        let mut hi = lo;
        let mut travel = 0.;
        for j in i..i + 32 {
            lo = lo.min(y[j + 1]);
            hi = hi.max(y[j + 1]);
            travel += (y[j + 1] - y[j]).abs();
        }
        // Total variation minus range measures repeated vertical travel.
        // Estimate four samples per pixel only if a 2x4 window might fit.
        let span = hi - lo;
        let x = dx + width + 2. / 256.;
        let ypixels = span * scale[1].abs() + 2. / 256.;
        if x.min(ypixels) < 2. && x.max(ypixels) < 4. {
            score += 4. * width * scale[1].abs() * (travel - span) / 32.;
        }
        count += 1;
    }
    score > count as f64
}
