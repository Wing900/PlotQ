//! Resident marker collections: one instanced draw per collection.
//!
//! This module is the façade the scene coordinator talks to. It owns the
//! pipeline and the per-frame bookkeeping, and delegates to four peers that
//! each own one concern:
//!
//! | module | owns |
//! |---|---|
//! | [`layout`] | the frame's ranges, offsets and byte counts |
//! | [`resident`] | committed and pending facts, token-checked |
//! | [`upload`] | the device buffers, their bind group and staging |
//! | [`encode`] | the draw each collection issues |
//!
//! # One frame, one layout
//!
//! [`MarkerRenderer::prepare`] validates every input, plans the layout once
//! from the frame's real point counts, reserves the buffers, decides what the
//! **committed** facts still cover, stages the rest, and returns the prepared
//! collections. There is no per-collection preparation that re-sorts or
//! re-encodes global state.
//!
//! # Static data stays resident
//!
//! A collection stores `f64` data coordinates and a stable data-space anchor.
//! The point buffer holds `point - anchor` as `f32`; the uniform holds the
//! anchor's display position and the scale. A pan, a zoom or a resize rewrites
//! the uniform and nothing else, and the CPU never walks the points again.
//!
//! # One plane per collection
//!
//! Every marker of one collection shares the painter depth the route assigned
//! to that collection, and the pass compares `LessEqual` with depth writes on.
//! A later collection therefore composites over an earlier one, and the markers
//! inside one collection composite in point order, which is the order Agg's
//! `draw_markers` blits them.

mod encode;
mod layout;
mod resident;
mod upload;

use super::descriptor::{CollectionUniform, InstanceDescriptor};
use super::error::MarkerError;
use super::pipeline::create_bind_group_layout;
use super::precision::{DEFAULT_BUDGET_PX, check_size_budget, check_transform_budget, size_px};
use super::scene::{MarkerDraw, MarkerHandle, MarkerScene};
use super::shape::quad_template;
use crate::draw::clip::{ClipRequest, ClipTarget, ScissorAction, resolve_clip};
use crate::render::core::memory::upload::{FrameToken, FrameUploads};
use crate::solve::LinearTransform;

pub(crate) use encode::PreparedCollection;
pub(crate) use layout::FrameLayout;
pub use upload::MIN_BUFFER_BYTES;

use resident::{CommittedFacts, Ledger};
use upload::Uploads;

/// Anti-aliasing feather in display pixels, matching the stroke and fill paths.
pub const AA_PX: f32 = 1.0;

/// How many resident collections one renderer keeps before it evicts the least
/// recently drawn ones.
pub const RESIDENT_CACHE_LIMIT: usize = 4096;

/// Counters for one prepared frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MarkerStats {
    /// Collections prepared this frame.
    pub collections: u64,
    /// Markers (points) prepared this frame.
    pub markers: u64,
    /// Points the CPU walked this frame.
    ///
    /// A frame whose only change is the view reports zero: the anchor and the
    /// bounds are cached on the data revision, so nothing is re-mapped.
    pub points_scanned: u64,
    /// Point bytes staged this frame.
    pub point_bytes: u64,
    /// Descriptor bytes staged this frame.
    pub descriptor_bytes: u64,
    /// Uniform bytes staged this frame.
    pub uniform_bytes: u64,
    /// Buffers created this frame.
    pub buffer_creations: u64,
    /// Bind groups created this frame.
    pub bind_group_creations: u64,
    /// Instanced draws encoded this frame.
    pub draws: u64,
    /// Layouts computed this frame; one in every frame that has a collection.
    pub layout_rebuilds: u64,
    /// Staging slot limit the collector enforces, reported so a caller sees
    /// the real threshold rather than a guess.
    pub staging_slot_limit: u64,
}

impl MarkerStats {
    /// Sum every byte this frame staged.
    pub fn upload_bytes(&self) -> u64 {
        self.point_bytes + self.descriptor_bytes + self.uniform_bytes
    }

    /// Accumulate another collection's counters.
    pub fn add(&mut self, other: &Self) {
        self.collections = self.collections.saturating_add(other.collections);
        self.markers = self.markers.saturating_add(other.markers);
        self.points_scanned = self.points_scanned.saturating_add(other.points_scanned);
        self.point_bytes = self.point_bytes.saturating_add(other.point_bytes);
        self.descriptor_bytes = self.descriptor_bytes.saturating_add(other.descriptor_bytes);
        self.uniform_bytes = self.uniform_bytes.saturating_add(other.uniform_bytes);
        self.buffer_creations = self.buffer_creations.saturating_add(other.buffer_creations);
        self.bind_group_creations = self
            .bind_group_creations
            .saturating_add(other.bind_group_creations);
        self.draws = self.draws.saturating_add(other.draws);
        self.layout_rebuilds = self.layout_rebuilds.saturating_add(other.layout_rebuilds);
        self.staging_slot_limit = self.staging_slot_limit.max(other.staging_slot_limit);
    }
}

/// One collection the frame will draw, in painter order.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MarkerFrameRequest {
    pub handle: MarkerHandle,
    pub draw: MarkerDraw,
    pub depth: f32,
    pub transform: LinearTransform,
}

pub(crate) struct MarkerPrepareContext<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub uploads: &'a mut FrameUploads,
    pub token: FrameToken,
    pub scene: &'a MarkerScene,
    pub size: [u32; 2],
}

/// Resident marker primitive for one scene.
pub struct MarkerRenderer {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    uploads: Uploads,
    ledger: Ledger,
    prepared: Vec<PreparedCollection>,
    /// Reused point-packing scratch, so a steady frame allocates nothing.
    point_scratch: Vec<u8>,
    /// Collections the frame will draw, in painter order.
    entries: Vec<MarkerFrameRequest>,
    /// Slot indices seen this frame, for duplicate detection.
    seen: Vec<bool>,
    pending_token: Option<FrameToken>,
}

impl MarkerRenderer {
    /// Create the shared pipeline once per device.
    ///
    /// # Errors
    ///
    /// [`MarkerError::Pipeline`] when WGSL validation fails.
    pub fn new(device: &wgpu::Device) -> Result<Self, MarkerError> {
        let layout = create_bind_group_layout(device);
        let pipeline = super::pipeline::create_pipeline(
            device,
            &layout,
            crate::render::core::target::COLOR_FORMAT,
            wgpu::TextureFormat::Depth32Float,
            crate::render::core::target::SAMPLE_COUNT,
        )?;
        Self::with_pipeline(layout, pipeline)
    }

    /// Create a pipeline matching an explicit color/sample/depth target.
    ///
    /// # Errors
    /// [`MarkerError::Pipeline`] when the target is incompatible with the GPU.
    pub fn new_for_target(
        device: &wgpu::Device,
        color: wgpu::TextureFormat,
        depth: Option<wgpu::TextureFormat>,
        samples: u32,
    ) -> Result<Self, MarkerError> {
        let layout = create_bind_group_layout(device);
        let pipeline =
            super::pipeline::create_pipeline_for_target(device, &layout, color, depth, samples)?;
        Self::with_pipeline(layout, pipeline)
    }

    fn with_pipeline(
        layout: wgpu::BindGroupLayout,
        pipeline: wgpu::RenderPipeline,
    ) -> Result<Self, MarkerError> {
        Ok(Self {
            layout,
            pipeline,
            uploads: Uploads::new(),
            ledger: Ledger::default(),
            prepared: Vec::new(),
            point_scratch: Vec::new(),
            entries: Vec::new(),
            seen: Vec::new(),
            pending_token: None,
        })
    }

    /// Prepare every collection the frame draws.
    ///
    /// `items` are the `(handle, draw)` pairs the painter order selected, in
    /// painter order, each with the depth the route assigned to its rank. The
    /// caller has already checked that every handle names a live collection
    /// and that no handle repeats.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`], [`MarkerError::PrecisionBudget`],
    /// [`MarkerError::SizeBudget`] or [`MarkerError::LimitExceeded`].
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        token: FrameToken,
        scene: &MarkerScene,
        items: &[(MarkerHandle, MarkerDraw, f32)],
        transform: LinearTransform,
        size: [u32; 2],
    ) -> Result<MarkerStats, MarkerError> {
        self.prepare_entries(
            MarkerPrepareContext {
                device,
                queue,
                uploads,
                token,
                scene,
                size,
            },
            items
                .iter()
                .map(|&(handle, draw, depth)| MarkerFrameRequest {
                    handle,
                    draw,
                    depth,
                    transform,
                }),
        )
    }

    pub(crate) fn prepare_transformed(
        &mut self,
        context: MarkerPrepareContext<'_>,
        items: &[MarkerFrameRequest],
    ) -> Result<MarkerStats, MarkerError> {
        self.prepare_entries(context, items.iter().copied())
    }

    fn prepare_entries(
        &mut self,
        context: MarkerPrepareContext<'_>,
        items: impl ExactSizeIterator<Item = MarkerFrameRequest>,
    ) -> Result<MarkerStats, MarkerError> {
        let MarkerPrepareContext {
            device,
            queue,
            uploads,
            token,
            scene,
            size,
        } = context;
        if self.pending_token.is_some() {
            return Err(MarkerError::Pipeline("marker frame already pending".into()));
        }
        self.pending_token = Some(token);
        self.prepared.clear();
        self.entries.clear();
        self.entries.reserve(items.len());
        self.seen.clear();
        self.seen.resize(scene.slot_count(), false);

        for entry in items {
            let index = entry.handle.slot() as usize;
            match self.seen.get_mut(index) {
                Some(seen) if !*seen => *seen = true,
                Some(_) => return Err(MarkerError::DuplicateHandle),
                None => return Err(MarkerError::StaleHandle),
            }
            self.entries.push(entry);
        }
        self.ledger.retain_visible(scene.owner_id(), &self.seen);

        let mut stats = MarkerStats {
            collections: self.entries.len() as u64,
            staging_slot_limit: crate::render::core::memory::upload::max_staging_slot_bytes(),
            ..Default::default()
        };
        if self.entries.is_empty() {
            return Ok(stats);
        }

        let target = ClipTarget::new(size[0], size[1]).map_err(|_| MarkerError::Empty)?;

        // One layout for the whole frame, from the real point counts.
        let mut counts = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            let count = scene.get(entry.handle)?.points().len();
            counts.push(
                u32::try_from(count).map_err(|_| MarkerError::LimitExceeded {
                    resource: "marker collection points",
                    required: count as u64,
                    limit: u64::from(u32::MAX),
                })?,
            );
        }
        let styled = self
            .entries
            .iter()
            .map(|entry| scene.get(entry.handle).map(|r| r.point_styles().is_some()))
            .collect::<Result<Vec<_>, _>>()?;
        let mut layout = FrameLayout::plan(&counts)?.with_attributes(&styled)?;
        let glyph_bases = self
            .entries
            .iter()
            .map(|e| {
                let r = scene.get(e.handle)?;
                match &r.glyph {
                    Some((_, edges)) => {
                        let base = layout.append_glyph(edges.bytes.len())?;
                        let alt = if r.alternate_face.is_some() {
                            let i = layout.append_glyph(64)?;
                            encode::vertex_range(i)?;
                            Some(i)
                        } else {
                            None
                        };
                        Ok((base, alt))
                    }
                    None => Ok((0, None)),
                }
            })
            .collect::<Result<Vec<_>, MarkerError>>()?;
        stats.layout_rebuilds = 1;
        stats.markers = layout.total_points();
        if stats.markers == 0 {
            self.prepared.extend(
                layout
                    .collections()
                    .iter()
                    .map(|collection| PreparedCollection::new(collection, ScissorAction::SkipDraw)),
            );
            return Ok(stats);
        }

        let points_before = self.uploads.points.generation();
        let descriptors_before = self.uploads.descriptors.generation();
        let uniforms_before = self.uploads.uniforms.generation();
        let created = self.uploads.reserve(device, &layout)?;
        stats.buffer_creations = created;
        // A replacement buffer holds no record of the previous one, so every
        // collection whose bytes lived in it has to be written again.
        let points_replaced = self.uploads.points.generation() != points_before;
        let descriptors_replaced = self.uploads.descriptors.generation() != descriptors_before;
        let uniforms_replaced = self.uploads.uniforms.generation() != uniforms_before;
        self.point_scratch.clear();
        self.point_scratch.reserve(layout.point_bytes() as usize);

        for (entry, collection) in self.entries.iter().zip(layout.collections()) {
            let transform = entry.transform;
            let viewport = transform.viewport();
            let span = transform.data_span();
            if !(span[0].is_finite() && span[1].is_finite() && span[0] != 0.0 && span[1] != 0.0) {
                return Err(MarkerError::InvalidStyle {
                    reason: "transform span is zero or not finite",
                });
            }
            let scale = [viewport[0] / span[0], viewport[1] / span[1]];
            let record = scene.get(entry.handle)?;
            let geometry = record.geometry();
            let style = *record.style();
            let anchor = record.anchor();
            let max_local = record.max_local();

            let scale_px = size_px(geometry.size, geometry.dpi)?;
            check_size_budget(scale_px, DEFAULT_BUDGET_PX)?;
            let edge_px = (style.linewidth_points * geometry.dpi / 72.0) as f32;
            if !edge_px.is_finite() || edge_px < 0.0 {
                return Err(MarkerError::InvalidStyle {
                    reason: "edge width is negative or not finite",
                });
            }
            let quad = quad_template(scale_px as f32, edge_px, AA_PX);

            // The anchor is a data-space point, so its display position needs
            // one f64 map per collection per frame, never one per point.
            let display_anchor =
                transform
                    .map(anchor)
                    .map_err(|_| MarkerError::PrecisionBudget {
                        max_local,
                        budget: DEFAULT_BUDGET_PX,
                    })?;
            check_transform_budget(display_anchor, max_local, scale, DEFAULT_BUDGET_PX)?;

            let (glyph_base, alt_descriptor) = glyph_bases[collection.index as usize];
            let glyph = record.glyph.as_ref().map(|(_, e)| e);
            let uniform = CollectionUniform {
                display_anchor: [display_anchor[0] as f32, display_anchor[1] as f32],
                scale: [scale[0] as f32, scale[1] as f32],
                viewport: [size[0] as f32, size[1] as f32],
                depth: entry.depth,
                aa_px: AA_PX,
                half_extent_px: quad.half_extent_px,
                pad0: 0.0,
                pad_align: [0.0; 2],
                pad1: glyph.map_or([0.; 4], |g| {
                    [
                        f32::from_bits(glyph_base),
                        f32::from_bits((g.primary_bytes / 64) as u32),
                        g.extent,
                        f32::from_bits(((g.bytes.len() - g.primary_bytes) / 64) as u32),
                    ]
                }),
            };
            let mut descriptor = InstanceDescriptor {
                point_base: collection.point_base,
                point_count: collection.point_count,
                uniform_index: collection.index,
                shape: if glyph.is_some() {
                    5
                } else {
                    geometry.shape.code()
                },
                flags: 0,
                size_px: scale_px as f32,
                edge_px,
                pad0: 0,
                fill: [0.0; 4],
                stroke: [0.0; 4],
            };
            if let Some(face) = style.resolved_face() {
                descriptor.fill = face;
                descriptor.flags |= 1;
            }
            if let Some(edge) = style.resolved_edge() {
                descriptor.stroke = edge;
                descriptor.flags |= 2;
            }

            if record.point_styles().is_some() {
                descriptor.flags |= 4;
                descriptor.pad0 = collection.attribute_base;
            }
            let key = (scene.owner_id(), entry.handle.slot());
            let generation = entry.handle.generation_key();
            if self.ledger.get(&key).is_some_and(|facts| {
                facts
                    .committed()
                    .is_some_and(|committed| committed.generation != generation)
            }) {
                self.ledger.forget(&key);
            }
            let committed = self.ledger.entry(key).committed().copied();

            let data_revision = record.data_revision();
            let style_revision = record.style_revision();
            let shape_revision = record.shape_revision();

            if let Some(g) = glyph
                && (descriptors_replaced
                    || committed.is_none_or(|f| {
                        f.glyph_base != glyph_base || f.glyph_revision != record.glyph_revision
                    }))
            {
                stats.descriptor_bytes += self
                    .uploads
                    .stage_attributes(queue, uploads, glyph_base, &g.bytes);
            }
            let points_changed = points_replaced
                || committed.is_none_or(|facts| {
                    facts.data_revision != data_revision
                        || facts.point_base != collection.point_base
                        || facts.point_count != collection.point_count
                });
            if points_changed {
                self.point_scratch.clear();
                for point in record.points() {
                    let local = [(point[0] - anchor[0]) as f32, (point[1] - anchor[1]) as f32];
                    self.point_scratch
                        .extend_from_slice(&local[0].to_le_bytes());
                    self.point_scratch
                        .extend_from_slice(&local[1].to_le_bytes());
                }
                stats.points_scanned += collection.point_count as u64;
                stats.point_bytes += self.uploads.stage_points(
                    queue,
                    uploads,
                    &layout,
                    collection,
                    &self.point_scratch,
                );
            }

            let descriptor_changed = descriptors_replaced
                || points_changed
                || committed.is_none_or(|facts| {
                    facts.style_revision != style_revision
                        || facts.shape_revision != shape_revision
                        || facts.descriptor != descriptor
                });
            if let (Some(i), Some(face)) = (alt_descriptor, record.alternate_face)
                && (descriptor_changed || committed.is_none_or(|f| f.glyph_base != glyph_base))
            {
                let mut alt = descriptor;
                alt.flags = (alt.flags & !1) | 8;
                alt.fill = [0.; 4];
                if let Some(color) = (super::MarkerStyle { face, ..style }).resolved_face() {
                    alt.fill = color;
                    alt.flags |= 1;
                }
                stats.descriptor_bytes +=
                    self.uploads
                        .stage_attributes(queue, uploads, i, &alt.to_bytes());
            }
            if descriptor_changed {
                stats.descriptor_bytes +=
                    self.uploads
                        .stage_descriptor(queue, uploads, &layout, collection, &descriptor);
                if let Some(attributes) = record.point_styles() {
                    self.point_scratch.clear();
                    let required = attributes
                        .len()
                        .checked_mul(super::descriptor::INSTANCE_STRIDE_BYTES as usize)
                        .ok_or(MarkerError::LimitExceeded {
                            resource: "marker attribute packing",
                            required: u64::MAX,
                            limit: usize::MAX as u64,
                        })?;
                    self.point_scratch.try_reserve(required).map_err(|_| {
                        MarkerError::LimitExceeded {
                            resource: "marker attribute allocation",
                            required: required as u64,
                            limit: usize::MAX as u64,
                        }
                    })?;
                    for attribute in attributes {
                        let size = size_px(attribute.size, geometry.dpi)?;
                        check_size_budget(size, DEFAULT_BUDGET_PX)?;
                        let edge = (attribute.style.linewidth_points * geometry.dpi / 72.0) as f32;
                        if !edge.is_finite() {
                            return Err(MarkerError::InvalidStyle {
                                reason: "per-point edge width overflow",
                            });
                        }
                        let mut point = InstanceDescriptor {
                            size_px: size as f32,
                            edge_px: edge,
                            shape: geometry.shape.code(),
                            ..InstanceDescriptor::default()
                        };
                        if let Some(face) = attribute.style.resolved_face() {
                            point.fill = face;
                            point.flags |= 1;
                        }
                        if let Some(edge) = attribute.style.resolved_edge() {
                            point.stroke = edge;
                            point.flags |= 2;
                        }
                        self.point_scratch.extend_from_slice(&point.to_bytes());
                    }
                    stats.descriptor_bytes += self.uploads.stage_attributes(
                        queue,
                        uploads,
                        collection.attribute_base,
                        &self.point_scratch,
                    );
                }
            }

            let uniform_changed = uniforms_replaced
                || committed.is_none_or(|facts| facts.uniform != uniform)
                || descriptor_changed;
            if uniform_changed {
                stats.uniform_bytes += self
                    .uploads
                    .stage_uniform(queue, uploads, &layout, collection, &uniform);
            }

            self.ledger.entry(key).stage(
                token,
                CommittedFacts {
                    generation,
                    data_revision,
                    style_revision,
                    shape_revision,
                    glyph_base,
                    glyph_revision: record.glyph_revision,
                    point_base: collection.point_base,
                    point_count: collection.point_count,
                    descriptor,
                    uniform,
                },
            );

            let clip = resolve_clip(
                target,
                &[entry.handle.slot()],
                &[ClipRequest {
                    slot: entry.handle.slot(),
                    rect: entry.draw.clip,
                }],
            )
            .map_err(|_| MarkerError::Empty)?
            .action(0, target)
            .map_err(|_| MarkerError::Empty)?;
            let mut prepared = PreparedCollection::new(collection, clip);
            prepared.alternate = alt_descriptor;
            self.prepared.push(prepared);
        }

        let generations = self.uploads.generations();
        let rebuilt = !self.uploads.binding_is_current(generations);
        self.uploads.binding(device, &self.layout)?;
        if rebuilt {
            stats.bind_group_creations = 1;
        }
        Ok(stats)
    }

    /// Encode one prepared collection.
    ///
    /// The collection index travels in draw arguments, independently of the
    /// point instance index. Encoding never writes or stages GPU resources.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`] when `ordinal` has no prepared entry.
    pub(crate) fn encode(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        ordinal: usize,
    ) -> Result<bool, MarkerError> {
        let collection = self.prepared.get(ordinal).ok_or(MarkerError::StaleHandle)?;
        if !collection.draws() {
            return Ok(false);
        }
        let bind_group = self
            .uploads
            .binding_group()
            .cloned()
            .ok_or(MarkerError::Pipeline(
                "marker resources not prepared".into(),
            ))?;
        encode::encode(pass, &self.pipeline, &bind_group, &self.prepared, ordinal)
    }

    /// Actual draws for this slot (the two Line2D halves share its points).
    pub(crate) fn encode_count(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        ordinal: usize,
    ) -> Result<u64, MarkerError> {
        if self.encode(pass, ordinal)? {
            Ok(1 + u64::from(self.prepared[ordinal].alternate.is_some()))
        } else {
            Ok(0)
        }
    }
    /// Publish the staged facts: the GPU received them.
    pub(crate) fn commit(&mut self, token: FrameToken) {
        if self.pending_token == Some(token) {
            self.ledger.commit(token);
            self.pending_token = None;
        }
    }

    /// Drop the staged facts: the frame was abandoned.
    ///
    /// Nothing is trusted afterwards, so the next prepare re-uploads every
    /// buffer. This is the only recovery that cannot read bytes the GPU never
    /// received.
    pub(crate) fn abort(&mut self, token: FrameToken) {
        if self.pending_token == Some(token) {
            self.ledger.abort(token);
            self.ledger.invalidate();
            self.pending_token = None;
        }
    }
}
