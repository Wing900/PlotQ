//! Shared geometry/table preparation. No per-object GPU allocations or writes.
mod storage;
use super::pipeline::Pipeline;
use super::{FillError, FillHandle, FillScene, FillStats};
use crate::draw::clip::{ClipRequest, ClipTarget, ScissorAction, resolve_clip};
use crate::render::core::memory::upload::FrameUploads;
use crate::solve::LinearTransform;
use std::ops::Range;
use storage::Storage;

pub(crate) struct FillBatch {
    pub range: Range<u32>,
    pub clip: ScissorAction,
}
pub(crate) struct FillFrameInput<'a> {
    pub scene: &'a FillScene,
    pub transform: LinearTransform,
    pub size: [u32; 2],
    pub ordered: &'a [(FillHandle, u32, bool)],
}
pub(crate) struct FillRenderer {
    pipeline: Pipeline,
    vertices: Storage,
    indices: Storage,
    params: Storage,
    view: Storage,
    binding: Option<wgpu::BindGroup>,
    key: Option<(u64, u64)>,
    ranges: Vec<Range<u32>>,
    pub batches: Vec<FillBatch>,
    pub batch_of: Vec<usize>,
    order: Vec<FillHandle>,
    cached: Option<(u64, u64, u64, LinearTransform, [u32; 2])>,
    cached_order: Vec<(FillHandle, u32, bool)>,
    cached_views: Option<Vec<LinearTransform>>,
}
impl FillRenderer {
    pub fn new(device: &wgpu::Device) -> Result<Self, FillError> {
        Ok(Self::with_pipeline(Pipeline::new(device)?))
    }
    pub fn new_for_target(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
    ) -> Result<Self, FillError> {
        Ok(Self::with_pipeline(Pipeline::new_for_target(
            device, format, None, samples,
        )?))
    }
    fn with_pipeline(pipeline: Pipeline) -> Self {
        Self {
            pipeline,
            vertices: Storage::new(wgpu::BufferUsages::VERTEX),
            indices: Storage::new(wgpu::BufferUsages::INDEX),
            params: Storage::new(wgpu::BufferUsages::STORAGE),
            view: Storage::new(wgpu::BufferUsages::UNIFORM),
            binding: None,
            key: None,
            ranges: Vec::new(),
            batches: Vec::new(),
            batch_of: Vec::new(),
            order: Vec::new(),
            cached: None,
            cached_order: Vec::new(),
            cached_views: None,
        }
    }
    /// Validate and pack before staging any write. Rank is global painter order.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        input: FillFrameInput<'_>,
    ) -> Result<FillStats, FillError> {
        self.prepare_inner(device, queue, uploads, input, None)
    }
    pub fn prepare_transformed(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        input: FillFrameInput<'_>,
        views: &[LinearTransform],
    ) -> Result<FillStats, FillError> {
        self.prepare_inner(device, queue, uploads, input, Some(views))
    }
    fn prepare_inner(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        input: FillFrameInput<'_>,
        views: Option<&[LinearTransform]>,
    ) -> Result<FillStats, FillError> {
        if views.is_some_and(|v| v.len() != input.ordered.len()) {
            return Err(FillError::Invalid("fill transform count"));
        }
        let FillFrameInput {
            scene,
            transform,
            size,
            ordered,
        } = input;
        let mut stats = FillStats {
            fills: ordered.len() as u64,
            ..Default::default()
        };
        let cache = (
            scene.owner,
            scene.revision,
            scene.style_revision,
            transform,
            size,
        );
        if self.cached == Some(cache)
            && self.cached_order == ordered
            && self.cached_views.as_deref() == views
        {
            return Ok(stats);
        }
        let points = scene.entries().try_fold(0u64, |total, (_, entry)| {
            total
                .checked_add(entry.mesh.points.len() as u64)
                .ok_or(FillError::Limit("scene point count"))
        })?;
        let index_count = ordered.iter().try_fold(0u64, |total, (id, _, _)| {
            total
                .checked_add(scene.get(*id)?.mesh.indices.len() as u64)
                .ok_or(FillError::Limit("scene index count"))
        })?;
        let budget = if views.is_some() {
            device.limits().max_buffer_size
        } else {
            device.limits().max_buffer_size.min(128 * 1024 * 1024)
        };
        if points > u64::from(u32::MAX)
            || points.saturating_mul(16) > budget
            || index_count > u64::from(u32::MAX)
            || index_count.saturating_mul(4) > budget
        {
            return Err(FillError::Limit("scene geometry budget"));
        }

        let parameter_bytes = scene
            .slot_count()
            .max(1)
            .checked_mul(48)
            .ok_or(FillError::Limit("fill parameter size"))?;
        if parameter_bytes as u64 > device.limits().max_storage_buffer_binding_size {
            return Err(FillError::Limit("fill parameter binding"));
        }
        let mut seen = vec![false; scene.slot_count()];
        self.params.bytes.clear();
        self.params
            .bytes
            .try_reserve(parameter_bytes)
            .map_err(|_| FillError::Limit("fill parameter allocation"))?;
        self.params.bytes.resize(parameter_bytes, 0);
        self.params.dirty = true;
        let target =
            ClipTarget::new(size[0], size[1]).map_err(|_| FillError::Invalid("clip target"))?;
        let mut clips = Vec::with_capacity(ordered.len());
        for (ordinal, &(id, rank, _)) in ordered.iter().enumerate() {
            let transform = views.map_or(transform, |v| v[ordinal]);
            let span = transform.data_span();
            let viewport = transform.viewport();
            let scale = [viewport[0] / span[0], viewport[1] / span[1]];
            let origin = transform.data_origin();
            let entry = scene.get(id)?;
            let slot = id.slot as usize;
            if seen[slot] {
                return Err(FillError::Invalid("duplicate fill in frame"));
            }
            seen[slot] = true;
            if views.is_none() && rank >= 65536 {
                return Err(FillError::Limit("painter rank"));
            }
            let mesh = &entry.mesh;
            let mut anchor = [0.0_f32; 2];
            let mut encoded_scale = [0.0_f32; 2];
            for a in 0..2 {
                let offset = (mesh.anchor[a] - origin[a]) * scale[a];
                anchor[a] = offset as f32;
                encoded_scale[a] = scale[a] as f32;
                let error = (f64::from(anchor[a]) - offset).abs()
                    + mesh.local_error[a] * scale[a].abs()
                    + mesh.max_local[a] * (f64::from(encoded_scale[a]) - scale[a]).abs()
                    + (offset.abs() + mesh.max_local[a] * scale[a].abs())
                        * f64::from(f32::EPSILON)
                        * 2.0;
                if !anchor[a].is_finite()
                    || !encoded_scale[a].is_finite()
                    || !error.is_finite()
                    || error > 0.05
                {
                    return Err(FillError::Precision { error_px: error });
                }
            }
            let block = &mut self.params.bytes[slot * 48..slot * 48 + 48];
            for (i, value) in anchor.into_iter().chain(encoded_scale).enumerate() {
                block[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
            for (i, v) in entry.style.color.iter().enumerate() {
                block[16 + i * 4..20 + i * 4]
                    .copy_from_slice(&(f32::from(*v) / 255.0).to_le_bytes());
            }
            let depth = if views.is_some() {
                0.0_f32
            } else {
                1.0 - (rank as f32 + 1.0) / 65536.0
            };
            block[32..36].copy_from_slice(&depth.to_le_bytes());
            clips.push(ClipRequest {
                slot: slot as u32,
                rect: entry.style.clip,
            });
        }
        let slots: Vec<_> = ordered.iter().map(|(id, _, _)| id.slot).collect();
        let clip_plan =
            resolve_clip(target, &slots, &clips).map_err(|_| FillError::Invalid("fill clips"))?;
        if self.key != Some((scene.owner, scene.revision)) {
            self.vertices.bytes.clear();
            self.ranges.clear();
            self.ranges.resize(scene.slot_count(), 0..0);
            self.vertices.dirty = true;
            // Canonical index lists are cached per scene geometry; frame order is
            // materialized below only when order or geometry changes.
            for (slot, entry) in scene.entries() {
                let mesh = &entry.mesh;
                for p in &mesh.points {
                    for (a, value) in p.iter().enumerate() {
                        self.vertices
                            .bytes
                            .extend_from_slice(&((*value - mesh.anchor[a]) as f32).to_le_bytes());
                    }
                    self.vertices
                        .bytes
                        .extend_from_slice(&(slot as u32).to_le_bytes());
                    self.vertices.bytes.extend_from_slice(&0u32.to_le_bytes());
                }
            }
        }
        let geometry_changed = self.key != Some((scene.owner, scene.revision));
        if geometry_changed
            || self.order.len() != ordered.len()
            || !self.order.iter().zip(ordered).all(|(a, b)| *a == b.0)
        {
            self.indices.bytes.clear();
            self.indices.dirty = true;
            let mut bases = vec![0u32; scene.slot_count()];
            let mut base = 0u32;
            for (slot, entry) in scene.entries() {
                bases[slot] = base;
                base = base
                    .checked_add(
                        u32::try_from(entry.mesh.points.len())
                            .map_err(|_| FillError::Limit("vertices"))?,
                    )
                    .ok_or(FillError::Limit("vertices"))?;
            }
            for &(id, _, _) in ordered {
                let start = u32::try_from(self.indices.bytes.len() / 4)
                    .map_err(|_| FillError::Limit("indices"))?;
                for &index in &scene.get(id)?.mesh.indices {
                    self.indices.bytes.extend_from_slice(
                        &index
                            .checked_add(bases[id.slot as usize])
                            .ok_or(FillError::Limit("index address"))?
                            .to_le_bytes(),
                    );
                }
                let end = u32::try_from(self.indices.bytes.len() / 4)
                    .map_err(|_| FillError::Limit("indices"))?;
                self.ranges[id.slot as usize] = start..end;
            }
            self.order.clear();
            self.order.extend(ordered.iter().map(|v| v.0));
        }
        self.key = Some((scene.owner, scene.revision));
        self.batches.clear();
        self.batch_of.clear();
        for (i, &(id, _, barrier)) in ordered.iter().enumerate() {
            let clip = clip_plan
                .action_for_slot(i, id.slot, target)
                .map_err(|_| FillError::Invalid("fill clip lookup"))?;
            let range = self.ranges[id.slot as usize].clone();
            if views.is_none()
                && !barrier
                && let Some(last) = self.batches.last_mut()
                && last.clip == clip
                && last.range.end == range.start
            {
                last.range.end = range.end;
                self.batch_of.push(self.batches.len() - 1);
                continue;
            }
            self.batches.push(FillBatch { range, clip });
            self.batch_of.push(self.batches.len() - 1);
        }
        self.view.bytes.clear();
        for v in [size[0] as f32, size[1] as f32, 0.0, 0.0] {
            self.view.bytes.extend_from_slice(&v.to_le_bytes());
        }
        self.view.dirty = true;
        let mut rebind = self.binding.is_none();
        for buffer in [
            &mut self.vertices,
            &mut self.indices,
            &mut self.params,
            &mut self.view,
        ] {
            let created = buffer.reserve(device)?;
            stats.buffer_creations += u32::from(created);
            rebind |= created;
        }
        if rebind {
            let params = self
                .params
                .buffer
                .as_ref()
                .ok_or(FillError::Invalid("parameter buffer"))?;
            let view = self
                .view
                .buffer
                .as_ref()
                .ok_or(FillError::Invalid("viewport buffer"))?;
            self.binding = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("PlotQ all fill artists"),
                layout: &self.pipeline.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: view.as_entire_binding(),
                    },
                ],
            }));
            stats.bind_group_creations = 1;
        }
        for (buffer, geometry) in [
            (&self.vertices, true),
            (&self.indices, true),
            (&self.params, false),
            (&self.view, false),
        ] {
            let bytes = buffer.stage(queue, uploads);
            if bytes > 0 {
                stats.upload_spans += 1;
            }
            if geometry {
                stats.geometry_bytes += bytes;
            } else {
                stats.parameter_bytes += bytes;
            }
        }
        self.cached = Some(cache);
        self.cached_order.clear();
        self.cached_order.extend_from_slice(ordered);
        self.cached_views = views.map(<[LinearTransform]>::to_vec);
        Ok(stats)
    }
    pub fn drawable(&self, ordinal: usize) -> bool {
        !self.ranges[self.order[ordinal].slot as usize].is_empty()
            && matches!(
                self.batches[self.batch_of[ordinal]].clip,
                ScissorAction::Set(_)
            )
    }
    pub fn encode(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        batch: usize,
        size: [u32; 2],
    ) -> Result<bool, FillError> {
        self.encode_inner(pass, batch, size, None)
    }
    fn encode_inner(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        batch: usize,
        size: [u32; 2],
        clip: Option<ScissorAction>,
    ) -> Result<bool, FillError> {
        let b = self
            .batches
            .get(batch)
            .ok_or(FillError::Invalid("fill batch"))?;
        self.encode_range(pass, b.range.clone(), size, clip.unwrap_or(b.clip))
    }

    /// Draw adjacent Figure fills in painter order using per-vertex object ids.
    /// The coordinator supplies their common effective clip and cannot cross
    /// another primitive. Source index ranges must also be contiguous.
    pub fn encode_figure_run(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        ordinal: usize,
        count: usize,
        size: [u32; 2],
        clip: ScissorAction,
    ) -> Result<bool, FillError> {
        if count == 0 {
            return Ok(false);
        }
        let end = ordinal
            .checked_add(count)
            .ok_or(FillError::Invalid("fill run"))?;
        let order = self
            .order
            .get(ordinal..end)
            .ok_or(FillError::Invalid("fill run"))?;
        let mut range = self.ranges[order[0].slot as usize].clone();
        for handle in &order[1..] {
            let next = &self.ranges[handle.slot as usize];
            if range.end != next.start {
                return Err(FillError::Invalid("noncontiguous fill run"));
            }
            range.end = next.end;
        }
        self.encode_range(pass, range, size, clip)
    }

    fn encode_range(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        range: std::ops::Range<u32>,
        size: [u32; 2],
        clip: ScissorAction,
    ) -> Result<bool, FillError> {
        let ScissorAction::Set(rect) = clip else {
            return Ok(false);
        };
        if range.is_empty() {
            return Ok(false);
        }
        let (Some(binding), Some(vertices), Some(indices)) =
            (&self.binding, &self.vertices.buffer, &self.indices.buffer)
        else {
            return Err(FillError::Invalid("fill resources not prepared"));
        };
        pass.set_viewport(0.0, 0.0, size[0] as f32, size[1] as f32, 0.0, 1.0);
        let (x, y, w, h) = rect.as_wgpu_tuple();
        pass.set_scissor_rect(x, y, w, h);
        pass.set_pipeline(&self.pipeline.render);
        pass.set_bind_group(0, binding, &[]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(range, 0, 0..1);
        Ok(true)
    }
    pub fn commit(&mut self) {
        for b in [
            &mut self.vertices,
            &mut self.indices,
            &mut self.params,
            &mut self.view,
        ] {
            b.commit();
        }
    }
    pub fn abort(&mut self) {
        self.cached = None;
        for b in [
            &mut self.vertices,
            &mut self.indices,
            &mut self.params,
            &mut self.view,
        ] {
            b.abort();
        }
    }
}
