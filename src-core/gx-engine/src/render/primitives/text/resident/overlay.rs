//! The resident text overlay: store, atlas, encoder and device in one object.
//!
//! This is the module a backend talks to. It owns the four layers below and
//! exposes one lifecycle per frame:
//!
//! ```text
//! prepare(context, service, requests) -> FrameState
//! encode(&self, pass, ...)             draw the instances
//! after_submit(&mut self)              hand the frame's keys to the GPU
//! recycle(&mut self)                   release what the GPU finished
//! ```
//!
//! # Two-phase prepare
//!
//! ```text
//! phase A  validate every label, build the resident keys, pin the frame's
//!          whole key set on the atlas — no atlas allocation happens here
//! phase B  resolve each key (raster + ensure + stage) against the pinned set
//! ```
//!
//! The order matters: an atlas that allocated while collecting could evict a
//! key it had just resolved. Pinning the complete set first means the only
//! possible outcome of phase B is success or a typed refusal, never a silently
//! missing glyph.
//!
//! # Cost shape
//!
//! A stable frame compares label identities and parameters without resolving
//! glyphs. Eligible motion keeps local instances and all four X-phase masks
//! resident; only label uniforms change. Content changes enter the resolver and
//! store diff. Rotations and unsupported local coordinates share the descriptor
//! pipeline with CPU-positioned instances.

use std::collections::HashSet;
use std::sync::Arc;

#[path = "overlay_atlas.rs"]
mod atlas_recovery;
#[path = "overlay_glyphs.rs"]
mod glyphs;
#[path = "overlay_prepare.rs"]
mod preparation;
#[path = "overlay_transaction.rs"]
mod transaction;
#[path = "overlay_updates.rs"]
mod updates;
use super::descriptor::DescriptorTable;

use crate::render::core::memory::upload::{FlushOutcome, FrameToken, FrameUploads};

use crate::render::primitives::text::identity::TextLabelId;
use crate::text::{
    CacheFlags, GlyphPlacement, RasterKey, ShapedText, StyleKey, SubpixelBucket, TextMetrics,
    TextRotation, TextService,
};

use super::atlas::{AtlasError, ResidentAtlas};
use super::encode::{
    Chunk, DirtyRange, EncodeError, GlyphInstance, InstanceArena, LabelUniformGpu, ORDER_BYTES,
    OrderTable, covered, plan_uploads, quarter_sin_cos,
};
use super::gpu::{
    GpuError, MaskUpload, OverlayBindings, ResidentGpu, create_pipeline, label_layout, mask_layout,
    mask_sampler, params_layout,
};
use super::key::{ResidentGlyph, ResidentGlyphKey, ResidentGlyphRef};
use super::rotate::{place_rotated, rotate_mask};
use super::store::{LabelRequest, LabelUniform, ResidentStore, StoreError};

/// One label handed to the overlay.
#[derive(Debug, Clone)]
pub struct OverlayLabel {
    /// Stable identity for incremental updates.
    pub id: TextLabelId,
    /// Layout shared with the CPU path.
    pub shaped: Arc<ShapedText>,
    /// Pen origin, horizontal, in target pixels.
    pub pen_x: f64,
    /// Baseline height above the target origin.
    pub baseline_y: f64,
    /// Colour as sRGB8 straight bytes.
    pub color: [u8; 4],
    /// Clip rectangle, or `None` for the full target.
    pub clip: Option<crate::render::primitives::text::identity::ClipRect>,
    /// Painter rank within the overlay.
    pub painter_rank: u32,
    /// Counter-clockwise placement; exact quarters retain their raster path.
    pub rotation: TextRotation,
}

/// Failure of one frame of the overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayError {
    /// Selection requires a currently open, successfully prepared frame.
    SelectionFrameClosed,
    /// A selected identity or its order range is absent from the prepared frame.
    InvalidSelection {
        /// Rejected full identity, including its generation.
        id: TextLabelId,
    },
    /// The store refused the request set.
    Store(StoreError),
    /// The atlas refused a glyph.
    Atlas(AtlasError),
    /// The encoder could not place the instances.
    Encode(EncodeError),
    /// The device rejected a resource or an upload.
    Gpu(GpuError),
    /// A label asked for a quarter turn outside `0..=3`.
    UnsupportedTurn {
        /// Slot of the label that asked.
        slot: u32,
        /// Turn it asked for.
        turn: u8,
    },
    /// A label requested a non-finite angle.
    InvalidRotation {
        /// Slot of the label that asked.
        slot: u32,
    },
    /// A resident glyph reference no longer matches its atlas slot.
    ///
    /// This is a typed failure rather than a skipped instance: silently
    /// omitting the glyph would draw a label with a hole in it.
    StaleReference {
        /// Slot of the label whose reference failed.
        slot: u32,
        /// Row inside the label.
        row: u32,
    },
}

impl std::fmt::Display for OverlayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SelectionFrameClosed => {
                write!(f, "text selection requires an open prepared frame")
            }
            Self::InvalidSelection { id } => write!(f, "text selection is absent or stale: {id:?}"),
            Self::Store(error) => write!(f, "{error}"),
            Self::Atlas(error) => write!(f, "{error}"),
            Self::Encode(error) => write!(f, "{error}"),
            Self::Gpu(error) => write!(f, "{error}"),
            Self::UnsupportedTurn { slot, turn } => {
                write!(
                    f,
                    "label slot {slot} asked for turn {turn}; only 0..=3 is executable"
                )
            }
            Self::InvalidRotation { slot } => {
                write!(f, "label slot {slot} requested a non-finite angle")
            }
            Self::StaleReference { slot, row } => write!(
                f,
                "label slot {slot} row {row} points at a stale atlas generation"
            ),
        }
    }
}

impl std::error::Error for OverlayError {}

impl From<StoreError> for OverlayError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<AtlasError> for OverlayError {
    fn from(error: AtlasError) -> Self {
        Self::Atlas(error)
    }
}

impl From<EncodeError> for OverlayError {
    fn from(error: EncodeError) -> Self {
        Self::Encode(error)
    }
}

impl From<GpuError> for OverlayError {
    fn from(error: GpuError) -> Self {
        Self::Gpu(error)
    }
}

/// What one prepared frame will draw and what it will upload.
#[derive(Debug, Clone)]
pub struct FrameState {
    /// Instance count the draw must cover.
    pub instance_count: usize,
    /// Instance ranges that must be staged before drawing.
    pub instance_uploads: Vec<DirtyRange>,
    /// Label uniforms that must be staged.
    pub label_uploads: Vec<DirtyRange>,
    /// Bytes of mask to upload.
    pub mask_bytes: u64,
    /// Labels in this frame.
    pub labels: usize,
    /// Glyph instance rows whose bytes changed since the previous frame.
    pub glyph_rewrites: usize,
    /// Instance bytes this frame stages (`instance_uploads` × 32).
    pub instance_upload_bytes: u64,
    /// Label-uniform bytes this frame stages (`label_uploads` × 48).
    pub label_upload_bytes: u64,
    /// Glyph-family descriptor bytes this frame stages.
    pub descriptor_upload_bytes: u64,
    /// Number of descriptor buffer copies staged.
    pub descriptor_upload_calls: u64,
    /// Draw-order index bytes this frame stages.
    pub order_upload_bytes: u64,
    /// Device upload calls this frame issues (`write_buffer` + `write_texture`).
    pub upload_calls: u64,
    /// Of [`Self::upload_calls`], how many were mask texture writes.
    pub mask_upload_calls: u64,
    /// Whether the painter order changed this frame.
    pub order_changed: bool,
}

impl FrameState {
    /// Total bytes this frame stages on the device.
    pub fn staged_bytes(&self) -> u64 {
        self.instance_upload_bytes
            + self.label_upload_bytes
            + self.order_upload_bytes
            + self.mask_bytes
            + self.descriptor_upload_bytes
    }
}

/// Counters for one overlay, cumulative unless noted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OverlayStats {
    /// Resident glyph bitmaps.
    pub resident_glyphs: usize,
    /// Instances in the arena.
    pub active_instances: usize,
    /// Highest instance index the arena has handed out.
    pub high_water: usize,
    /// Atlas edge length.
    pub atlas_size: u32,
    /// Atlas budget in bytes.
    pub atlas_budget: u64,
    /// Atlas bytes in use.
    pub atlas_resident_bytes: u64,
    /// Cumulative mask uploads.
    pub mask_uploads: u64,
    /// Cumulative mask bytes uploaded.
    pub mask_bytes: u64,
    /// Cumulative instance bytes staged.
    pub instance_bytes: u64,
    /// Cumulative label bytes staged.
    pub label_bytes: u64,
    /// Cumulative draw-order bytes staged.
    pub order_bytes: u64,
    /// Cumulative device upload calls.
    pub upload_calls: u64,
    /// Cumulative submissions.
    pub submissions: u64,
    /// Submissions still outstanding.
    pub outstanding: usize,
    /// Cumulative evictions.
    pub evictions: u64,
    /// Cumulative blocked evictions (positive control for the pin).
    pub blocked_evictions: u64,
}

/// One label's chunk and its instance count from the last frame.
#[derive(Debug, Clone, Copy)]
struct ChunkState {
    chunk: Chunk,
    previous_len: usize,
}

/// The resident text overlay.
pub struct ResidentText {
    store: ResidentStore,
    descriptors: DescriptorTable,
    mask_uploads: super::mask_upload::MaskUploads,
    axis_slots: Vec<bool>,
    atlas: ResidentAtlas,
    arena: InstanceArena,
    gpu: ResidentGpu,
    chunks: std::collections::HashMap<u32, ChunkState>,
    /// Painter-order indirect table; draw order never comes from chunk addresses.
    order: OrderTable,
    labels: Vec<LabelUniformGpu>,
    /// Scratch reused every frame so a frame allocates nothing.
    pending_scratch: HashSet<ResidentGlyphKey>,
    /// Unique bitmap dependencies of the resident batch, reused on parameter-only frames.
    frame_keys: HashSet<ResidentGlyphKey>,
    /// Per-label glyph buffers retained across full-path frames.
    glyph_scratch: Vec<Vec<ResidentGlyph>>,
    request_scratch: Vec<LabelRequest>,
    instance_scratch: Vec<GlyphInstance>,
    /// Slot lookup scratch, retained instead of allocating full-capacity tables each frame.
    request_slots: Vec<Option<usize>>,
    full_rewrite_slots: Vec<bool>,
    /// Quarter turn per live slot, as of the last `prepare`.
    ///
    /// Needed because the store keeps glyph references but not the turn, and a
    /// turn change alone must defeat the unchanged-frame shortcut.
    rotations: Vec<TextRotation>,
    /// The frame's shared upload transaction. Resident text stages through the
    /// same collector as lines, fills, images and markers instead of issuing
    /// its own `queue.write_*` calls.
    uploads: FrameUploads,
    /// Monotonic frame id that names each transaction.
    frame_id: u64,
    /// Token of the transaction this overlay currently has open.
    open_token: Option<FrameToken>,
    /// Whether the CPU mirrors of the instance, label and order buffers are
    /// known to match the device.
    ///
    /// A committed frame makes them match. An aborted frame leaves the device
    /// with the *previous* frame's bytes (or none at all, on the first frame), so
    /// every mirror must be treated as stale and fully restaged: otherwise the
    /// next frame diffs against state the GPU never received and draws nothing.
    device_state_valid: bool,
    /// Whether the current frame took the unchanged-frame shortcut.
    staged_nothing: bool,
    /// Keys whose mask bytes this frame staged but the GPU has not received.
    ///
    /// An abort discards exactly these slots, so the next frame rasterises and
    /// stages them again instead of drawing an empty glyph from a slot the atlas
    /// believes is resident.
    uncommitted_keys: Vec<ResidentGlyphKey>,
    /// Whether the encoder that carries this frame has been submitted.
    ///
    /// Nothing in the upload layer can observe a submission, and an encoder
    /// dropped instead of submitted leaves no synchronous trace: the copies
    /// would simply never run. The backend therefore *tells* the overlay that
    /// its encoder went to the queue, and [`Self::commit_uploads`] publishes
    /// only when that happened. Without the confirmation a commit is treated as
    /// a dropped frame.
    submitted: bool,
    /// What the most recent [`Self::flush_uploads`] did.
    ///
    /// [`Self::commit_uploads`] publishes only when this says the frame's bytes
    /// reached the encoder. A parked frame keeps this value across the
    /// transaction close so the backend can report why it did not publish.
    last_flush: FlushOutcome,
    /// Test hook: bytes to pad onto the next flush so it cannot be encoded.
    ///
    /// Set by [`Self::exhaust_pool_for_test`] and consumed by the next
    /// [`Self::flush_uploads`]. Never set by a product path.
    #[cfg(any(test, feature = "test-hooks"))]
    forced_oversize_for_test: Option<u64>,
    submissions: u64,
    mask_bytes: u64,
    mask_calls: u64,
    instance_bytes: u64,
    label_bytes: u64,
    order_bytes: u64,
    upload_calls: u64,
    pipeline: wgpu::RenderPipeline,
    pipeline_msaa4: Option<wgpu::RenderPipeline>,
    mask_layout: wgpu::BindGroupLayout,
    label_layout: wgpu::BindGroupLayout,
    params_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// Persistent params buffer: the target size is written only on a resize.
    params_buffer: wgpu::Buffer,
    /// Target size currently held by `params_buffer`.
    params_cache: [f32; 2],
    #[cfg(feature = "test-hooks")]
    bypass_binding_cache: bool,
    binding_cache: Option<(wgpu::TextureView, OverlayBindings)>,
    target_size: [f32; 2],
}

impl std::fmt::Debug for ResidentText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResidentText")
            .field("labels", &self.store.live_count())
            .field("instances", &self.arena.active())
            .field("glyphs", &self.atlas.resident_count())
            .field("atlas_size", &self.atlas.size())
            .finish_non_exhaustive()
    }
}

/// One pass of [`ResidentText::prepare`]'s allocation phase.
///
/// Phase B is retried when the atlas grows, so its output is collected into a
/// value instead of being written straight into `prepare`'s locals.
struct PhaseB {
    /// Resolved glyphs, one vector per requested label.
    glyphs_by_label: Vec<Vec<ResidentGlyph>>,
    /// Masks that must be uploaded, with their final placements.
    masks: Vec<(super::pack::Placement, Vec<u8>)>,
}

impl ResidentText {
    /// Build an overlay.
    ///
    /// `label_capacity` bounds the label slots, `atlas_size` starts the mask
    /// texture and `atlas_max` caps it. The instance arena is sized from the
    /// label capacity and a per-label glyph bound so a frame can never grow it.
    ///
    /// # Errors
    ///
    /// [`OverlayError::Gpu`] when the device cannot hold the requested resources.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        label_capacity: u32,
        atlas_size: u32,
        atlas_max: u32,
        instances_per_label: usize,
    ) -> Result<Self, OverlayError> {
        let instance_capacity =
            (label_capacity as usize).saturating_mul(instances_per_label.max(1));
        let gpu = ResidentGpu::new(
            device,
            atlas_size,
            instance_capacity,
            label_capacity as usize,
        )?;
        Ok(Self {
            pipeline: create_pipeline(device, format)?,
            pipeline_msaa4: None,
            mask_layout: mask_layout(device),
            label_layout: label_layout(device),
            params_layout: params_layout(device),
            sampler: mask_sampler(device),
            params_buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("GX resident text params"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            // Zero is never a valid target size, so the first `bindings` call
            // always writes the real one.
            params_cache: [0.0, 0.0],
            #[cfg(feature = "test-hooks")]
            bypass_binding_cache: false,
            binding_cache: None,
            target_size: [width as f32, height as f32],
            store: ResidentStore::new(label_capacity),
            descriptors: DescriptorTable::new(instance_capacity.max(1)),
            mask_uploads: super::mask_upload::MaskUploads::default(),
            axis_slots: vec![false; label_capacity as usize],
            atlas: ResidentAtlas::new(atlas_size, atlas_max)?,
            arena: InstanceArena::new(instance_capacity),
            gpu,
            chunks: std::collections::HashMap::new(),
            order: OrderTable::new(label_capacity as usize),
            labels: vec![LabelUniformGpu::hidden(); label_capacity as usize],
            pending_scratch: std::collections::HashSet::new(),
            frame_keys: HashSet::new(),
            glyph_scratch: Vec::new(),
            request_scratch: Vec::new(),
            instance_scratch: Vec::new(),
            request_slots: Vec::new(),
            full_rewrite_slots: Vec::new(),
            rotations: Vec::new(),
            uploads: FrameUploads::new(),
            frame_id: 0,
            open_token: None,
            submitted: false,
            last_flush: FlushOutcome::Nothing,
            device_state_valid: false,
            staged_nothing: false,
            uncommitted_keys: Vec::new(),
            submissions: 0,
            mask_bytes: 0,
            mask_calls: 0,
            #[cfg(any(test, feature = "test-hooks"))]
            forced_oversize_for_test: None,
            instance_bytes: 0,
            label_bytes: 0,
            order_bytes: 0,
            upload_calls: 0,
        })
    }

    /// Mask texture view for the bind group.
    pub fn mask_view(&self) -> &wgpu::TextureView {
        self.gpu.view()
    }

    /// Instance storage buffer.
    pub fn instance_buffer(&self) -> &wgpu::Buffer {
        self.gpu.instance_buffer()
    }

    /// Draw-order index buffer.
    pub fn order_buffer(&self) -> &wgpu::Buffer {
        self.gpu.order_buffer()
    }

    /// Label buffer.
    pub fn label_buffer(&self) -> &wgpu::Buffer {
        self.gpu.label_buffer()
    }

    /// Atlas edge length the shader divides UVs by.
    pub fn atlas_size(&self) -> u32 {
        self.atlas.size()
    }

    /// Resident atlas slots, for diagnostics.
    ///
    /// Includes every resident subpixel variant and its current atlas placement.
    /// Exposed behind `test-hooks` so the census can read it without a product
    /// caller depending on atlas internals.
    #[cfg(any(test, feature = "test-hooks"))]
    pub fn resident_slots(&self) -> Vec<(ResidentGlyphKey, super::AtlasSlot)> {
        self.atlas.resident_slots()
    }

    /// Glyph keys this frame installed as pinned, for lifecycle contracts.
    ///
    /// `Atlas::submit` takes ownership of the pending set, so a frame that
    /// stages no uploads still has to install its own pin. Reading the set back
    /// is the direct way to check that, without depending on whether eviction
    /// pressure happened to be strong enough to expose a missing pin as a
    /// dropped glyph.
    #[cfg(any(test, feature = "test-hooks"))]
    pub fn pending_keys(&self) -> usize {
        self.atlas.pending().len()
    }

    /// Counters.
    pub fn stats(&self) -> OverlayStats {
        let atlas_stats = self.atlas.stats();
        OverlayStats {
            resident_glyphs: atlas_stats.resident,
            active_instances: self.arena.active(),
            high_water: self.arena.high_water(),
            atlas_size: atlas_stats.size,
            atlas_budget: atlas_stats.budget_bytes,
            atlas_resident_bytes: atlas_stats.resident_bytes,
            mask_uploads: self.mask_calls,
            mask_bytes: self.mask_bytes,
            instance_bytes: self.instance_bytes,
            label_bytes: self.label_bytes,
            order_bytes: self.order_bytes,
            upload_calls: self.upload_calls,
            submissions: self.submissions,
            outstanding: atlas_stats.in_flight,
            evictions: atlas_stats.evictions,
            blocked_evictions: atlas_stats.blocked_evictions,
        }
    }

    /// Prepare one frame: pin the key set, resolve glyphs, stage the changes.
    ///
    /// Nothing is submitted and nothing reaches the device here: every write
    /// goes into the frame's shared [`FrameUploads`] transaction, which the
    /// backend flushes into its own encoder through
    /// [`Self::flush_uploads`]. A failure therefore leaves no device-visible
    /// bytes, and the transaction is either committed after a real submit
    /// ([`Self::commit_uploads`]) or parked as recovery work
    /// ([`Self::abort_uploads`]).
    ///
    /// The persistent caches this call updates (atlas slots, instance arena,
    /// store state, glyph keys) are *cache* facts, not draw facts: an aborted
    /// frame keeps them, and the next legal frame reuses them and stages only
    /// what actually changed.
    ///
    /// # Errors
    ///
    /// - [`OverlayError::UnsupportedTurn`] for a turn outside `0..=3`.
    /// - [`OverlayError::Store`] for a stale generation, duplicate slot or an
    ///   out-of-range slot.
    /// - [`OverlayError::Atlas`] when a glyph cannot be placed inside the pinned
    ///   set (the whole frame is refused rather than drawn with holes).
    /// - [`OverlayError::StaleReference`] when a resolved reference no longer
    ///   matches its slot.
    /// - [`OverlayError::Gpu`] when a staged upload is invalid.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        service: &mut TextService,
        labels: &[OverlayLabel],
    ) -> Result<FrameState, OverlayError> {
        // A failed prepare must not leave its transaction open. The next frame
        // would otherwise `begin_frame` over an unfinished one and inherit its
        // staged bytes as recovery work, which turns one refusal into a
        // permanent stream of restages.
        match self.prepare_inner(device, queue, service, labels) {
            Ok(state) => Ok(state),
            Err(error) => {
                self.abort_uploads();
                Err(error)
            }
        }
    }

    fn prepare_inner(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        service: &mut TextService,
        labels: &[OverlayLabel],
    ) -> Result<FrameState, OverlayError> {
        let calls_before = self.upload_calls;
        // Open this frame's transaction. Any bytes an abandoned earlier frame
        // left behind are parked as recovery work by `begin_frame`; nothing is
        // submitted here.
        self.frame_id = self.frame_id.wrapping_add(1);
        let token = FrameToken::new(self.frame_id);
        // A new frame starts with no flush result: nothing of this frame is in
        // any encoder yet, so the value that gated the previous commit must not
        // be read as if it described this one.
        self.last_flush = FlushOutcome::Nothing;
        self.submitted = false;
        self.uploads.begin_frame(token, device);
        self.open_token = Some(token);
        // ── Phase 0: an unchanged frame is a no-op ───────────────────────
        //
        // Resolving 40000 glyph keys costs milliseconds and a frame that repeats
        // the previous one resolves exactly the same keys. When every label
        // matches the store's mirror — same identity, same shaped allocation,
        // same uniform, same turn — there is nothing to resolve, nothing to
        // diff and nothing to upload, so the whole pass is skipped.
        //
        // This is measured, not assumed: `a_stable_frame_is_a_no_op` shows the
        // frame stages nothing, and `a_stable_frame_hands_back_the_same_shaped_
        // allocation` shows the `Arc` identity test is a valid stand-in for a
        // content comparison.
        if self.frame_matches(labels) && self.frame_keys_are_resident() {
            self.pin_resident_frame();
            self.staged_nothing = true;
            return Ok(self.stable_frame_state(labels.len()));
        }

        self.staged_nothing = false;
        if self.uniform_frame_matches(labels) && self.frame_keys_are_resident() {
            return self.prepare_uniform_frame(queue, labels);
        }
        self.prepare_changed(device, queue, service, labels, calls_before)
    }

    /// The placement rotation recorded for `slot` on the last frame.
    fn rotation_of(&self, slot: u32) -> TextRotation {
        self.rotations
            .get(slot as usize)
            .copied()
            .unwrap_or_default()
    }

    /// Whether `labels` repeats exactly what the store already mirrors.
    ///
    /// Every term is a cheap comparison: an integer identity, an `Arc` pointer,
    /// and bitwise uniform fields. It deliberately does not compare glyph
    /// references — those are a pure function of the shaped layout, the turn and
    /// the atlas, and all three are already pinned by this test.
    fn frame_matches(&self, labels: &[OverlayLabel]) -> bool {
        // A frame that lost its device state has to restage everything, so it
        // can never take the shortcut.
        if !self.device_state_valid {
            return false;
        }
        if labels.len() != self.store.live_count() {
            return false;
        }
        // Order matters: request order is painter order, and the store keeps
        // `live` in that order.
        let live = self.store.live_slots();
        if labels.len() != live.len() {
            return false;
        }
        for (label, slot) in labels.iter().zip(live.iter().copied()) {
            if label.id.slot != slot {
                return false;
            }
            let Some(entry) = self.store.entry(slot) else {
                return false;
            };
            if entry.id != label.id {
                return false;
            }
            if !Arc::ptr_eq(&entry.shaped, &label.shaped) {
                return false;
            }
            if self.rotation_of(slot) != label.rotation {
                return false;
            }
            if !entry.uniform.geometry_eq(&LabelUniform {
                pen_x: label.pen_x,
                baseline_y: label.baseline_y,
                color: label.color,
                clip: label.clip,
                visible: 1,
                painter_rank: label.painter_rank,
            }) {
                return false;
            }
            if !entry.uniform.color_eq(&LabelUniform {
                pen_x: label.pen_x,
                baseline_y: label.baseline_y,
                color: label.color,
                clip: label.clip,
                visible: 1,
                painter_rank: label.painter_rank,
            }) {
                return false;
            }
            if entry.uniform.painter_rank != label.painter_rank {
                return false;
            }
        }
        true
    }

    /// The frame state of a frame that staged nothing.
    fn stable_frame_state(&self, labels: usize) -> FrameState {
        FrameState {
            instance_count: self.order.len(),
            instance_uploads: Vec::new(),
            label_uploads: Vec::new(),
            mask_bytes: 0,
            labels,
            glyph_rewrites: 0,
            instance_upload_bytes: 0,
            label_upload_bytes: 0,
            order_upload_bytes: 0,
            descriptor_upload_bytes: 0,
            descriptor_upload_calls: 0,
            upload_calls: 0,
            mask_upload_calls: 0,
            order_changed: false,
        }
    }

    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn bypass_binding_cache_for_test(&mut self, bypass: bool) {
        self.bypass_binding_cache = bypass;
        self.binding_cache = None;
    }

    /// Bind groups and draw parameters for the frame `prepare` just built.
    ///
    /// The buffer handles are fixed for this overlay; atlas growth replaces
    /// the texture view and invalidates its cached bind groups.
    pub fn bindings(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> OverlayBindings {
        let count = self.order.len() as u32;
        if let Some((view, bindings)) = &self.binding_cache
            && view == self.gpu.view()
        {
            OverlayBindings::update_params(
                queue,
                &self.params_buffer,
                &mut self.params_cache,
                self.target_size,
            );
            return bindings.clone().with_instance_count(count);
        }
        let bindings = OverlayBindings::new(
            device,
            queue,
            self.gpu.view(),
            &self.sampler,
            self.gpu.label_buffer(),
            self.gpu.instance_buffer(),
            self.gpu.order_buffer(),
            self.gpu.descriptor_buffer(),
            &self.mask_layout,
            &self.label_layout,
            &self.params_layout,
            self.target_size,
            count,
            &self.params_buffer,
            &mut self.params_cache,
        );
        #[cfg(feature = "test-hooks")]
        if self.bypass_binding_cache {
            return bindings;
        }
        self.binding_cache = Some((self.gpu.view().clone(), bindings.clone()));
        bindings
    }

    /// Draw the prepared frame into `pass`.
    ///
    /// The caller owns the pass, so this method never submits anything: the
    /// backend decides when the encoder becomes a submission, and only then
    /// does [`Self::after_submit`] run.
    pub fn encode(&self, pass: &mut wgpu::RenderPass<'_>, bindings: &OverlayBindings) {
        bindings.draw(pass, &self.pipeline);
    }

    /// Validate every selected full identity before the outer frame encodes.
    ///
    /// Selection order is independent of the prepared painter order. Empty
    /// selection is legal within an open frame; duplicates intentionally draw
    /// the same label again. No uploads, submissions or glyph rebuilds occur.
    pub fn validate_selection(&self, ids: &[TextLabelId]) -> Result<(), OverlayError> {
        if self.open_token.is_none() {
            return Err(OverlayError::SelectionFrameClosed);
        }
        for &id in ids {
            if !self
                .store
                .entry(id.slot)
                .is_some_and(|entry| entry.id == id)
                || self.order.slot_range(id.slot).is_none()
            {
                return Err(OverlayError::InvalidSelection { id });
            }
        }
        Ok(())
    }

    /// Draw only selected labels, in caller order, using current-frame bindings.
    ///
    /// All identities and ranges are checked before any draw is encoded. This
    /// permits Figure composition to interleave text with strokes/backgrounds
    /// without rewriting glyph instances or their indirect order buffer.
    /// The outer coordinator still owns upload flush, submission and teardown.
    pub fn encode_selected(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bindings: &OverlayBindings,
        ids: &[TextLabelId],
    ) -> Result<(), OverlayError> {
        self.encode_selected_pipeline(pass, bindings, ids, &self.pipeline)
    }

    /// Prepare the Figure-only pipeline without changing legacy overlay draws.
    pub(crate) fn prepare_msaa4(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> Result<(), OverlayError> {
        if self.pipeline_msaa4.is_none() {
            self.pipeline_msaa4 = Some(super::gpu::create_pipeline_sampled(device, format, 4)?);
        }
        Ok(())
    }

    pub(crate) fn encode_selected_msaa4(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bindings: &OverlayBindings,
        ids: &[TextLabelId],
    ) -> Result<(), OverlayError> {
        let pipeline = self
            .pipeline_msaa4
            .as_ref()
            .ok_or_else(|| GpuError::Pipeline {
                message: "Figure MSAA text pipeline was not prepared".into(),
            })?;
        self.encode_selected_pipeline(pass, bindings, ids, pipeline)
    }

    fn encode_selected_pipeline(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bindings: &OverlayBindings,
        ids: &[TextLabelId],
        pipeline: &wgpu::RenderPipeline,
    ) -> Result<(), OverlayError> {
        self.validate_selection(ids)?;
        for &id in ids {
            self.selection_range(id, bindings.instance_count())?;
        }
        for &id in ids {
            let range = self.selection_range(id, bindings.instance_count())?;
            bindings.draw_range(pass, pipeline, range);
        }
        Ok(())
    }

    fn selection_range(
        &self,
        id: TextLabelId,
        instance_count: u32,
    ) -> Result<std::ops::Range<u32>, OverlayError> {
        let invalid = || OverlayError::InvalidSelection { id };
        let (start, count) = self.order.slot_range(id.slot).ok_or_else(invalid)?;
        let end = start.checked_add(count).ok_or_else(invalid)?;
        let start = u32::try_from(start).map_err(|_| invalid())?;
        let end = u32::try_from(end).map_err(|_| invalid())?;
        if end > instance_count {
            return Err(invalid());
        }
        Ok(start..end)
    }

    pub(crate) fn has_submission_room(&mut self) -> bool {
        self.recycle();
        self.atlas.has_submission_room()
    }

    /// Update the target size used to map GX pixels to clip space.
    pub fn set_target_size(&mut self, width: u32, height: u32) {
        if self.target_size[1] != height as f32 {
            // Device-row hinting and rotated label origins depend on height.
            // A resize must bypass the unchanged-frame fast path.
            self.device_state_valid = false;
        }
        self.target_size = [width as f32, height as f32];
    }

    fn uniform_for(
        &self,
        uniform: &LabelUniform,
        metrics: &TextMetrics,
        rotation: TextRotation,
    ) -> LabelUniformGpu {
        if rotation.is_arbitrary() {
            let (sin, cos) = rotation.sin_cos();
            return LabelUniformGpu {
                origin: [uniform.pen_x as f32, uniform.baseline_y as f32],
                sin_cos: [sin as f32, cos as f32],
                color: LabelUniformGpu::pack_color(uniform.color),
                visible: uniform.visible,
                _pad0: 2,
                _pad1: 0,
                clip: LabelUniformGpu::pack_clip(uniform.clip),
            };
        }
        let turn = rotation.raster_turn();
        let height = self.target_size[1];
        let line_top = (f64::from(height) - uniform.baseline_y - metrics.ascent_px) as f32;
        let origin_y = if turn == 0 {
            // cosmic-text truncates the area Y before glyphon separately rounds the run's line_y.
            let ascent = metrics.ascent_px as f32;
            height - line_top.trunc() - ascent.round() - ascent.ceil()
        } else {
            line_top
        };
        LabelUniformGpu {
            // Both routes use the exact origin. Flooring the horizontal case
            // was tried and measured as a no-op: `bin_origin - pen_x` is
            // already invariant under a whole-pixel pan, so the floor only
            // added a second way to say the same thing. Flooring the rotated
            // case was not a no-op and was wrong — at `pen_x=20.875` the
            // 180-degree ink box moved from 8..19 to 7..18.
            origin: [uniform.pen_x as f32, origin_y],
            // Rotated geometry is baked into the instance by `place_rotated`,
            // exactly like the T3 route bakes it into the custom glyph, so the
            // uniform stays the identity transform. `sin_cos` is kept in the ABI
            // for a shader-side rotation strategy but must not be applied twice.
            sin_cos: quarter_sin_cos(0),
            color: LabelUniformGpu::pack_color(uniform.color),
            visible: uniform.visible,
            _pad0: u32::from(turn != 0),
            _pad1: if turn == 0 {
                0
            } else {
                (2.0 * metrics.ascent_px as f32).to_bits()
            },
            clip: LabelUniformGpu::pack_clip(uniform.clip),
        }
    }

    /// Build this label's instances from the glyph references resolved above.
    fn build_instances(
        &self,
        request: &LabelRequest,
        out: &mut Vec<GlyphInstance>,
    ) -> Result<(), OverlayError> {
        out.clear();
        out.reserve(request.glyphs.len());
        for row in 0..request.glyphs.len() {
            out.push(self.instance_for(request, row)?);
        }
        Ok(())
    }

    fn instance_for(
        &self,
        request: &LabelRequest,
        row: usize,
    ) -> Result<GlyphInstance, OverlayError> {
        let glyph = &request.glyphs[row];
        let handle = self
            .descriptors
            .binding(&glyph.glyph_ref, self.axis_slots[request.id.slot as usize])
            .ok_or(OverlayError::StaleReference {
                slot: request.id.slot,
                row: row as u32,
            })?;
        Ok(GlyphInstance::new(
            [glyph.x as f32, glyph.y as f32],
            handle,
            request.id.slot,
        ))
    }

    /// Metrics of a live label, for a caller that aligns text.
    pub fn metrics(&self, slot: u32) -> Option<TextMetrics> {
        self.store.entry(slot).map(|entry| entry.metrics.clone())
    }
}

/// Integer pen origin and bucket for one horizontal glyph.
///
/// This mirrors cosmic's `LayoutGlyph::physical`, which is the authority the
/// rasterizer keys on:
///
/// ```text
/// pos = (glyph.x + x_offset).mul_add(scale, text_area.left)
/// (integer, bin) = SubpixelBin::new(pos)
/// ```
///
/// The label origin (`text_area.left`, GX `pen_x`) is **inside** the bin
/// calculation, not a translation applied afterwards. Keying on `glyph.x`
/// alone is only correct while the label sits on an integer pixel: a label at
/// `pen_x = 10.5` puts every glyph in a `.5` bucket regardless of `glyph.x`,
/// and one at `10.875` carries the integer origin into the next pixel. Both
/// cases pick a different bitmap than the reference route, so the resident
/// atlas must bin the sum.
fn pen_origin(pen_x: f64, glyph_x: f64) -> (f64, SubpixelBucket) {
    let (integer, bin) = cosmic_text::SubpixelBin::new((pen_x + glyph_x) as f32);
    (f64::from(integer), bucket_from_bin(bin))
}

/// Map cosmic's bin onto the crate's bucket type.
fn bucket_from_bin(bin: cosmic_text::SubpixelBin) -> SubpixelBucket {
    use cosmic_text::SubpixelBin;
    match bin {
        SubpixelBin::Zero => SubpixelBucket::Zero,
        SubpixelBin::One => SubpixelBucket::Quarter,
        SubpixelBin::Two => SubpixelBucket::Half,
        SubpixelBin::Three => SubpixelBucket::ThreeQuarter,
    }
}

/// Resident key of one glyph bitmap.
/// Vertical bucket this route must rasterise through to match its counterpart.
///
/// The two T3 paths do not agree with each other, so the resident path tracks the
/// one it is compared against:
///
/// - turn 0 is the horizontal path, where glyphon rasterises the glyph itself
///   through cosmic's cache, and that cache always truncates the vertical
///   position ("hinting in Y axis") — the `Zero` bucket.
/// - a quarter turn goes through `rotation::prepare_label`, which rasterises with
///   the shaped glyph's own `y_bucket`.
///
/// Rasterising both through one bucket leaves one of the two paths an edge row
/// short: measured 11 rows against 10 for `I` at 10 pt.
fn raster_bucket(glyph: &GlyphPlacement, turn: u8) -> SubpixelBucket {
    if turn & 3 == 0 {
        SubpixelBucket::Zero
    } else {
        glyph.y_bucket
    }
}

fn glyph_key(
    service: &TextService,
    glyph: &GlyphPlacement,
    style: &StyleKey,
    x_bucket: SubpixelBucket,
    turn: u8,
) -> ResidentGlyphKey {
    let y_bucket = raster_bucket(glyph, turn);
    let raster = RasterKey {
        face: service.face_id_of_glyph(glyph),
        glyph_id: glyph.glyph_id,
        font_size_bits: (f64::from_bits(style.font_size_px_bits) as f32).to_bits(),
        weight: style.weight,
        x_bucket,
        y_bucket,
        flags: 0,
    };
    // A caller that rotates by an arbitrary angle never reaches this function;
    // `prepare` rejects any turn outside 0..4 before a key is built.
    ResidentGlyphKey::new(raster, turn).unwrap_or_else(|| {
        ResidentGlyphKey::new(raster, 0).expect("quarter turn 0 is always valid")
    })
}

#[cfg(test)]
#[path = "overlay_recovery_tests.rs"]
mod recovery_tests;

/// Report whether the resident binning matches cosmic's for one glyph.
///
/// cosmic computes `SubpixelBin::new((glyph.x + x_offset).mul_add(scale,
/// text_area.left))`; at scale 1 and zero `x_offset` that is
/// `SubpixelBin::new(pen_x + glyph.x)`. This compares the product's
/// [`pen_origin`] against that expression so a regression in the binning rule
/// is caught directly instead of through a rendered image.
#[doc(hidden)]
pub fn pen_origin_matches_reference(pen_x: f64, glyph_x: f64) -> bool {
    let reference = cosmic_text::SubpixelBin::new((pen_x + glyph_x) as f32);
    let (integer, bucket) = pen_origin(pen_x, glyph_x);
    let (expected_integer, expected_bucket) =
        (f64::from(reference.0), bucket_from_bin(reference.1));
    integer == expected_integer && bucket == expected_bucket
}
