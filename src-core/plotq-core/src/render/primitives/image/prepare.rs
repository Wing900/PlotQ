//! Per-frame preparation: source data to resident texture operations.
//!
//! The renderer owns the resident textures, the per-image params uniforms and
//! the shadow of what the GPU has actually received. It records uploads into
//! the frame's shared [`FrameUploads`] transaction; it never submits, never
//! creates a queue and never reads pixels back.
//!
//! # Publish rule
//!
//! `prepare` records intent and remembers the revision it prepared. The
//! resident revision only advances in [`ImageRenderer::commit`], which the
//! backend calls after `Queue::submit`. An aborted frame therefore leaves the
//! resident marked stale, and the next prepare re-uploads everything instead of
//! letting a later frame read bytes the GPU never received.
//!
//! Data, LUT and params keep separate validity: a LUT swap invalidates only the
//! LUT, so a colormap change uploads zero matrix bytes.

use std::collections::HashMap;

use super::dirty_rect::padded_row_bytes;
use super::error::ImageError;
use super::geometry::{pack_region, pending_rects, quad_ndc};
use super::pipeline::{
    build_params, create_bind_layout, create_pipeline, create_sampler, params_bytes,
};
use super::request::TexelRect;
use super::resident::{ImageKey, Resident};
use super::scene::{ImageDraw, ImageHandle, ImageScene, request_of};
use crate::render::core::memory::upload::{FrameUploads, UploadRejected};
use crate::render::core::target::{COLOR_FORMAT, SAMPLE_COUNT};
use crate::solve::LinearTransform;

/// Per-image work observed while preparing one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImageStats {
    /// Packed texel bytes staged through the shared collector.
    pub matrix_bytes: u64,
    /// LUT bytes staged through the shared collector.
    pub lut_bytes: u64,
    /// Params uniform bytes staged through the shared collector.
    pub params_bytes: u64,
    /// Texture copy commands the flush will encode for this frame.
    pub texture_copies: u64,
    /// Packed texture bytes the frame has staged so far.
    pub staged_texture_bytes: u64,
    /// Row-padded staging bytes the flush will lay out.
    pub staging_bytes: u64,
    /// Texture operations recorded.
    pub texture_ops: u64,
    /// Resident textures created this frame.
    pub textures_created: u32,
    /// Bind groups created this frame.
    pub bind_groups_created: u32,
    /// Draw calls encoded this frame.
    pub draws: u64,
    /// Images in painter order.
    pub images: u64,
    /// Largest staging slot the pool hands out. A frame whose staged bytes
    /// exceed this is flushed through recovery instead of one slot, so this is
    /// the real threshold, not a guess.
    pub staging_slot_limit: u64,
}

impl ImageStats {
    /// Sum every upload byte this frame staged.
    pub fn upload_bytes(&self) -> u64 {
        self.matrix_bytes + self.lut_bytes + self.params_bytes
    }

    /// Accumulate another image's counters.
    ///
    /// The collector's own frame-wide totals (`texture_copies`,
    /// `staged_texture_bytes`, `texture_ops`) are deliberately not summed here:
    /// they are read once from the collector after the whole frame is prepared.
    pub fn add(&mut self, other: &Self) {
        self.matrix_bytes = self.matrix_bytes.saturating_add(other.matrix_bytes);
        self.lut_bytes = self.lut_bytes.saturating_add(other.lut_bytes);
        self.params_bytes = self.params_bytes.saturating_add(other.params_bytes);
        self.staging_bytes = self.staging_bytes.saturating_add(other.staging_bytes);
        self.textures_created = self.textures_created.saturating_add(other.textures_created);
        self.bind_groups_created = self
            .bind_groups_created
            .saturating_add(other.bind_groups_created);
        self.draws = self.draws.saturating_add(other.draws);
        self.images = self.images.saturating_add(other.images);
        self.staging_slot_limit = self.staging_slot_limit.max(other.staging_slot_limit);
    }
}

/// One image prepared for this frame: its bind group, in painter order.
pub(super) struct PreparedImage {
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) slot: u32,
}

/// How many resident images one renderer keeps before it evicts the least
/// recently drawn ones.
///
/// The cache is keyed by scene owner and slot, so a long-lived renderer that
/// sees many short-lived scenes would otherwise keep every texture it ever
/// created. A bound with an LRU eviction keeps memory proportional to what is
/// actually being drawn. Eviction only drops the renderer's own resident copy;
/// a command already recorded for an in-flight frame holds its own reference
/// to the bind group and texture, so eviction can never invalidate work that
/// the GPU is still executing.
pub const RESIDENT_CACHE_LIMIT: usize = 256;

/// Resident image primitive for one scene.
pub struct ImageRenderer {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    lut_sampler: wgpu::Sampler,
    entries: HashMap<ImageKey, Resident>,
    /// Frame counter used as the LRU stamp.
    frame: u64,
    prepared: Vec<PreparedImage>,
    seen: Vec<bool>,
    scratch: Vec<u8>,
}

impl ImageRenderer {
    /// Create the shared pipeline once per device.
    pub fn new(device: &wgpu::Device) -> Result<Self, ImageError> {
        let layout = create_bind_layout(device);
        let pipeline = create_pipeline(device, &layout, COLOR_FORMAT, SAMPLE_COUNT)?;
        Ok(Self::with_pipeline(device, layout, pipeline))
    }

    /// Create an image renderer matching an explicit target, leaving legacy `new` intact.
    ///
    /// # Errors
    /// Returns a pipeline error if wgpu rejects the target configuration.
    pub fn new_for_target(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth: Option<wgpu::TextureFormat>,
        sample_count: u32,
    ) -> Result<Self, ImageError> {
        let layout = create_bind_layout(device);
        let pipeline = super::pipeline::create_pipeline_for_target(
            device,
            &layout,
            format,
            depth,
            sample_count,
        )?;
        Ok(Self::with_pipeline(device, layout, pipeline))
    }

    fn with_pipeline(
        device: &wgpu::Device,
        layout: wgpu::BindGroupLayout,
        pipeline: wgpu::RenderPipeline,
    ) -> Self {
        Self {
            layout,
            pipeline,
            sampler: create_sampler(device, "PlotQ image sampler"),
            lut_sampler: create_sampler(device, "PlotQ image lut sampler"),
            entries: HashMap::new(),
            frame: 0,
            prepared: Vec::new(),
            seen: Vec::new(),
            scratch: Vec::new(),
        }
    }

    /// Prepare one image for this frame and return its counters.
    ///
    /// `transform` maps data coordinates to display pixels, exactly like the
    /// fill primitive's transform, so image and fill extents share one solve.
    /// `depth` is the route's painter depth for this image's global rank; the
    /// shader writes it verbatim, so the frame report describes the real value.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_one(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        scene: &ImageScene,
        handle: ImageHandle,
        draw: &ImageDraw,
        transform: LinearTransform,
        size: [u32; 2],
        depth: f32,
    ) -> Result<ImageStats, ImageError> {
        let entry = scene.get(handle)?;
        let dims = entry.dims();
        let style = entry.style().clone();
        let request = request_of(dims, entry.data(), &style, draw.extent);
        request.validate_layout()?;
        if !(0.0..=1.0).contains(&draw.alpha) || !draw.alpha.is_finite() {
            return Err(ImageError::AlphaOutOfRange { alpha: draw.alpha });
        }
        let mut stats = ImageStats {
            images: 1,
            staging_slot_limit: crate::render::core::memory::upload::max_staging_slot_bytes(),
            ..Default::default()
        };
        let path = entry.data().path();
        let (rows, cols) = dims;
        let key = ImageKey {
            owner: scene.owner_id(),
            slot: handle.slot,
        };

        // Rebuild decisions. A slot generation change means the slot was
        // recycled, so nothing resident can be trusted. The data texture
        // follows dims and format only; the LUT texture follows its row count
        // only.
        let slot_generation = handle.generation_key();
        let stale = self
            .entries
            .get(&key)
            .is_some_and(|r| r.slot_generation != slot_generation);
        if stale {
            self.entries.remove(&key);
        }
        let needs_rebuild = self
            .entries
            .get(&key)
            .is_none_or(|r| !r.resident.matches(path, rows, cols));
        let needs_lut_rebuild = self
            .entries
            .get(&key)
            .is_none_or(|r| !r.resident.lut_rows_match(&style.lut));
        if needs_rebuild {
            let (mut resident, created) = Resident::create(device, path, rows, cols, &style)?;
            resident.slot_generation = slot_generation;
            self.entries.insert(key, resident);
            stats.textures_created = created;
        } else if needs_lut_rebuild {
            let resident = self.entries.get_mut(&key).ok_or(ImageError::StaleHandle)?;
            resident.rebuild_lut(device, &style)?;
            stats.textures_created = 1;
        }
        let frame = self.frame;
        let resident = self.entries.get_mut(&key).ok_or(ImageError::StaleHandle)?;
        resident.last_used = frame;

        // Matrix upload. A fresh resident uploads the whole image; otherwise
        // only the dirty regions since the resident revision move. A LUT swap
        // leaves `resident_data` alone, so it never triggers a matrix upload.
        let data_revision = entry.data_revision();
        let style_revision = entry.style_revision();
        let rects: Vec<TexelRect> = if !resident.data_valid {
            vec![TexelRect::full(rows, cols)]
        } else if resident.resident_data != data_revision {
            let pending = pending_rects(scene, handle, resident.resident_data, rows, cols);
            if pending.is_empty() {
                // The journal lost the change (e.g. dims changed); fall back to
                // a full upload rather than silently skipping pixels.
                vec![TexelRect::full(rows, cols)]
            } else {
                pending
            }
        } else {
            Vec::new()
        };
        let texel_bytes = path.texel_bytes();
        for rect in &rects {
            self.scratch.clear();
            pack_region(entry.data(), dims, rect, &mut self.scratch);
            uploads
                .write_texture_region(
                    queue,
                    &resident.resident.texture,
                    wgpu::Origin3d {
                        x: rect.x0,
                        y: rect.y0,
                        z: 0,
                    },
                    wgpu::Extent3d {
                        width: rect.width(),
                        height: rect.height(),
                        depth_or_array_layers: 1,
                    },
                    &self.scratch,
                    texel_bytes,
                )
                .map_err(upload_error)?;
            stats.matrix_bytes +=
                u64::from(rect.width()) * u64::from(rect.height()) * u64::from(texel_bytes);
            stats.staging_bytes +=
                padded_row_bytes(rect.width(), texel_bytes) * u64::from(rect.height());
        }

        // LUT upload: a rebuild, a style change with different colour stops, or
        // a frame that never published its LUT. A norm-only change keeps the
        // same packed rows, so it rewrites params and leaves the LUT alone.
        let lut_changed = resident.resident_lut != style_revision
            && !resident.resident_lut_bytes.same_bytes(&style.lut);
        if !resident.lut_valid || needs_lut_rebuild || lut_changed {
            uploads
                .write_texture_region(
                    queue,
                    &resident.resident.lut_texture,
                    wgpu::Origin3d::ZERO,
                    wgpu::Extent3d {
                        width: 1,
                        height: style.lut.rows(),
                        depth_or_array_layers: 1,
                    },
                    style.lut.packed(),
                    4,
                )
                .map_err(upload_error)?;
            stats.lut_bytes += style.lut.packed().len() as u64;
            stats.staging_bytes += padded_row_bytes(1, 4) * u64::from(style.lut.rows());
        }

        // Params uniform: the only thing a view, zoom, depth or restyle rewrites.
        let quad = quad_ndc(&request, transform, size)?;
        let params = build_params(&request, quad, draw.alpha, depth)?;
        if resident.last_params != Some(params) {
            let bytes = params_bytes(&params);
            uploads.write(queue, &resident.params, 0, &bytes);
            stats.params_bytes += bytes.len() as u64;
            resident.last_params = Some(params);
        }
        // The prepared revisions are what `commit` publishes. Recording them
        // here, and the resident revisions only on commit, is what makes an
        // aborted frame re-upload instead of reading stale bytes.
        resident.prepared_data = data_revision;
        resident.prepared_lut = style_revision;

        // Bind group: rebuilt only when a texture identity changed.
        if resident.bind_group.is_none() {
            resident.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("PlotQ image bind group"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: resident.params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&resident.resident.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.lut_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&resident.resident.lut_view),
                    },
                ],
            }));
            stats.bind_groups_created = 1;
        }
        let bind_group = resident
            .bind_group
            .as_ref()
            .ok_or(ImageError::Pipeline("image bind group".into()))?
            .clone();
        self.prepared.push(PreparedImage {
            bind_group,
            slot: handle.slot,
        });
        Ok(stats)
    }

    /// Clear the per-frame prepared list and duplicate tracking.
    ///
    /// This also advances the LRU clock and evicts the least recently drawn
    /// residents once the cache is over its bound. Eviction drops only this
    /// renderer's resident copy: a recorded command holds its own reference to
    /// the bind group and textures, so an in-flight frame is unaffected.
    pub(crate) fn begin_frame(&mut self, slot_count: usize) {
        self.prepared.clear();
        self.seen.clear();
        self.seen.resize(slot_count.max(1), false);
        self.frame = self.frame.wrapping_add(1);
        if self.entries.len() > RESIDENT_CACHE_LIMIT {
            self.evict_least_recently_used();
        }
    }

    /// Release textures for objects explicitly deleted from the current CPU scene.
    /// Hidden live images and entries belonging to other scenes remain cached.
    pub(crate) fn retain_scene(&mut self, scene: &ImageScene) {
        self.entries.retain(|key, _| {
            key.owner != scene.owner_id() || scene.style_of(key.owner, key.slot).is_some()
        });
    }

    /// Drop residents until the cache is back under its bound.
    fn evict_least_recently_used(&mut self) {
        while self.entries.len() > RESIDENT_CACHE_LIMIT {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, resident)| resident.last_used)
                .map(|(key, _)| *key);
            let Some(key) = oldest else {
                break;
            };
            self.entries.remove(&key);
        }
    }

    /// Mark one slot as drawn this frame, rejecting a duplicate handle.
    pub(crate) fn note_slot(&mut self, slot: u32) -> Result<(), ImageError> {
        let index = slot as usize;
        if index >= self.seen.len() {
            self.seen.resize(index + 1, false);
        }
        if self.seen[index] {
            return Err(ImageError::DuplicateHandle);
        }
        self.seen[index] = true;
        Ok(())
    }

    /// Encode image `ordinal` into the caller's pass.
    ///
    /// Exactly one `draw(0..6)` is added, and only when `clip` resolves to a
    /// set scissor. The pass belongs to the depth route; this primitive never
    /// begins one.
    pub(crate) fn encode(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        ordinal: usize,
        size: [u32; 2],
        clip: crate::draw::clip::ScissorAction,
    ) -> Result<bool, ImageError> {
        let Some(image) = self.prepared.get(ordinal) else {
            return Err(ImageError::Pipeline("image ordinal".into()));
        };
        let crate::draw::clip::ScissorAction::Set(rect) = clip else {
            return Ok(false);
        };
        pass.set_viewport(0.0, 0.0, size[0] as f32, size[1] as f32, 0.0, 1.0);
        let (x, y, w, h) = rect.as_wgpu_tuple();
        if w == 0 || h == 0 {
            return Ok(false);
        }
        pass.set_scissor_rect(x, y, w, h);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &image.bind_group, &[]);
        pass.draw(0..6, 0..1);
        Ok(true)
    }

    /// Slot of image `ordinal`, for the image clip plan.
    pub(crate) fn slot_of(&self, ordinal: usize) -> Option<u32> {
        self.prepared.get(ordinal).map(|image| image.slot)
    }

    /// Publish the prepared revisions: the GPU received them.
    pub(crate) fn commit(&mut self, scene: &ImageScene) {
        for (key, resident) in self.entries.iter_mut() {
            // Only the current scene entries actually prepared in this frame
            // reached the shared upload transaction. Omitted images must not
            // publish a new LUT shadow without uploading those bytes.
            if key.owner != scene.owner_id() || resident.last_used != self.frame {
                continue;
            }
            let lut = scene
                .style_of(key.owner, key.slot)
                .map(|style| style.lut.clone())
                .unwrap_or_else(|| resident.resident_lut_bytes.clone());
            resident.commit(&lut);
        }
    }

    /// Drop the prepared revisions: the frame was abandoned.
    pub(crate) fn abort(&mut self) {
        for resident in self.entries.values_mut() {
            resident.abort();
        }
    }
}

/// Map a collector rejection onto the primitive's typed error.
fn upload_error(rejected: UploadRejected) -> ImageError {
    match rejected {
        UploadRejected::RegionTooLarge { bytes, limit }
        | UploadRejected::FrameBudget { bytes, limit } => ImageError::UploadBudget { bytes, limit },
        UploadRejected::TooManyOperations { limit } => ImageError::UploadBudget {
            bytes: limit as u64,
            limit: limit as u64,
        },
        UploadRejected::RowTooWide { .. } => {
            ImageError::InvalidExtent("row wider than the aligned pitch")
        }
    }
}
