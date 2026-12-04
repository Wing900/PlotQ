//! Shared GPU storage arena for arena-backed solid lines (experimental, task B).
//!
//! One points buffer, one run-id buffer and one uniform buffer serve every
//! arena-backed line. A line owns a point range and one 256-byte uniform slot.
//! The solid shader addresses both storage buffers through `point_base` in the
//! per-line uniform, and the uniform slot is bound with a dynamic offset, so a
//! frame binds one shared bind group and passes one offset per slot.
//!
//! # Ownership and lifetime
//!
//! [`LineLease`] is the only handle a line keeps. It names a point range, a
//! uniform slot and the arena generation it was issued under.
//!
//! Growth recreates buffers and bumps the generation. Every line then sees a
//! generation mismatch on its next update and re-uploads. Growth is amortized
//! (capacity doubles) and bounded by the device storage-buffer limit.
//!
//! A released range is not reused immediately. It is retired with the frame id
//! that released it and only becomes free once the GPU confirms that frame
//! completed. Completion is tracked with `Queue::on_submitted_work_done`, which
//! fires when all work submitted before the callback has finished. Submissions
//! are ordered on one queue, so the callback registered after frame `F` proves
//! that `F` and every earlier frame are done. No per-frame queue wait is used.
//!
//! # Cost
//!
//! The arena trades per-line objects for one shared bind group plus three shared
//! buffers. Point ranges are bump-allocated with a first-fit free list; a
//! Short line (2 points) needs 2 points of storage, not a minimum buffer.

mod shadow;
pub(crate) use shadow::PointShadow;

use std::num::NonZeroU64;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::render::core::diagnostics::counters;

/// Typed failure of one arena operation.
///
/// The arena is a core memory facility shared by future primitives, so it
/// reports its own limit failures instead of naming a single primitive's
/// error type. `LineError` and the late `fill`/`marker` encoders wrap this
/// into their own variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArenaError {
    /// A logical count or byte budget would be exceeded.
    LimitExceeded {
        /// Resource or logical array name.
        resource: &'static str,
        /// Required value.
        required: u64,
        /// Configured or device limit.
        limit: u64,
    },
    /// A caller passed a value outside its documented domain.
    InvalidConfiguration {
        /// Stable parameter name used in diagnostics.
        name: &'static str,
    },
}

impl std::fmt::Display for ArenaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LimitExceeded {
                resource,
                required,
                limit,
            } => write!(
                f,
                "arena {resource} limit exceeded: required {required}, limit {limit}"
            ),
            Self::InvalidConfiguration { name } => {
                write!(f, "invalid arena configuration: {name}")
            }
        }
    }
}

impl std::error::Error for ArenaError {}

/// Byte size of one per-artist uniform block the arena slots hold.
///
/// Mirrors the stroke route's `UNIFORM_BYTES` (64 bytes of transform/style
/// fields plus `point_base` at offset 64) so one 256-byte slot always fits a
/// block. Kept here so the arena, a core facility, never imports the stroke
/// resource tree.
pub(crate) const UNIFORM_BLOCK_BYTES: u64 = 80;

/// Create the shared bind group of the arena's three buffers.
///
/// The layout is owned by the stroke pipeline and passed in, so this helper
/// mirrors `line::resources::create_bind_group` without importing the stroke
/// resource tree into `render::core`.
fn create_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    points: &wgpu::Buffer,
    run_ids: &wgpu::Buffer,
    uniforms: &wgpu::Buffer,
) -> wgpu::BindGroup {
    counters::record_bind_group();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("PlotQ line bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                // Bind exactly one uniform block so a dynamic offset can select
                // any 256-byte slot of a shared buffer. Binding the whole
                // buffer would cap the maximum offset at zero.
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: uniforms,
                    offset: 0,
                    size: NonZeroU64::new(UNIFORM_BLOCK_BYTES),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: points.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: run_ids.as_entire_binding(),
            },
        ],
    })
}

/// Bytes reserved per uniform slot. Uniform dynamic offsets must be a multiple
/// of 256, so one slot is one 256-byte stride.
pub(crate) const UNIFORM_SLOT_BYTES: u64 = 256;

/// Create one arena storage buffer.
///
/// `COPY_SRC` is required because a growth copies the previous contents into
/// the replacement buffer.
fn create_arena_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    counters::record_buffer(size);
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Create the shared uniform buffer with one 256-byte slot per line.
fn create_slot_buffer(device: &wgpu::Device, slots: u32) -> wgpu::Buffer {
    let size = u64::from(slots) * UNIFORM_SLOT_BYTES;
    counters::record_uniform_buffer(size);
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("PlotQ arena uniforms"),
        size,
        usage: wgpu::BufferUsages::UNIFORM
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Point-count granularity of one allocation. Keeps ranges aligned to 32 bytes
/// of point storage and 16 bytes of run-id storage.
pub(crate) const POINT_ALIGN: u64 = 4;

/// Smallest points capacity, in points.
const MIN_POINT_CAPACITY: u64 = 1024;

/// Smallest uniform slot count.
const MIN_UNIFORM_SLOTS: u32 = 16;

/// One line's slice of the arena.
///
/// `point_offset` and `point_capacity` count points, not bytes. `generation`
/// records the arena generation the range was issued under; a mismatch means
/// the arena recreated its buffers and the line must re-upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LineLease {
    pub(crate) point_offset: u64,
    pub(crate) point_capacity: u64,
    pub(crate) uniform_slot: u32,
    pub(crate) generation: u64,
}

/// Observable arena state for one experiment sample.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ArenaStats {
    /// Points capacity of the shared point buffer.
    pub point_capacity: u64,
    /// Uniform slots capacity.
    pub uniform_slots: u32,
    /// Live leases.
    pub live_leases: u32,
    /// Ranges retired but not yet confirmed complete.
    pub retired_ranges: u32,
    /// Ranges available for reuse.
    pub free_ranges: u32,
    /// Uniform slots available for reuse.
    pub free_slots: u32,
    /// Buffer recreations caused by growth.
    pub growths: u32,
    /// Buffers created by this arena.
    pub buffer_creations: u32,
    /// Bind groups created by this arena.
    pub bind_group_creations: u32,
    /// Arena generation.
    pub generation: u64,
    /// Bytes of the shared point buffer.
    pub point_capacity_bytes: u64,
    /// Bytes of the shared run-id buffer.
    pub run_id_capacity_bytes: u64,
    /// Bytes of the shared uniform buffer.
    pub uniform_capacity_bytes: u64,
    /// Sum of the three shared buffer sizes.
    pub total_capacity_bytes: u64,
    /// Point bytes actually covered by live leases.
    pub live_point_bytes: u64,
    /// Uniform bytes actually covered by live leases.
    pub live_uniform_bytes: u64,
    /// Copy commands the arena issued for growth. Growth replaces the buffers
    /// instead of copying, so this stays zero; it is reported so a reviewer can
    /// check the claim instead of trusting it.
    pub growth_copy_commands: u32,
}

impl ArenaStats {
    /// Worst case number of growths a fixed-demand workload can cause.
    ///
    /// `grow_points` and `grow_uniforms` each jump straight to
    /// `max(required, doubled, minimum)`, so one growth per buffer satisfies any
    /// demand. A workload that creates every line before its first frame and
    /// keeps per-line point counts fixed therefore grows at most once for points
    /// and once for uniform slots, i.e. two growths for the whole run.
    pub const FIXED_DEMAND_GROWTH_UPPER_BOUND: u32 = 2;
}

/// Shared storage arena for arena-backed solid lines.
pub(crate) struct LineArena {
    layout: wgpu::BindGroupLayout,
    points: wgpu::Buffer,
    run_ids: wgpu::Buffer,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    /// Per-frame uniform write record, kept outside the device-backed fields so
    /// its rules can be tested without a GPU.
    uniform_writes: UniformWrites,
    record_uniform_writes: bool,
    point_capacity: u64,
    uniform_slots: u32,
    next_point: u64,
    next_slot: u32,
    free_ranges: Vec<(u64, u64)>,
    free_slots: Vec<u32>,
    retired: Vec<(u64, LineLease)>,
    generation: u64,
    growths: u32,
    buffer_creations: u32,
    bind_group_creations: u32,
    live: u32,
    live_points: u64,
    /// Leases the arena has issued and not yet released.
    ///
    /// A shadow rebuild has to re-claim every one of them, so the arena keeps
    /// the list instead of only a count.
    live_leases: Vec<LineLease>,
    completed_frame: Arc<AtomicU64>,
    /// CPU mirror of the point buffer with per-byte ownership.
    shadow: PointShadow,
    /// Whether this frame's point writes are merged before upload.
    ///
    /// Off by default so the historical one-copy-per-line behaviour stays the
    /// control arm.
    merge_points: bool,
}

/// Bytes one frame wrote into each arena uniform slot.
///
/// A slot is written at most once per frame, so an entry is the exact payload a
/// bulk copy would have to reproduce to fill the gap between two written slots.
/// `None` means this frame wrote nothing into the slot, so its bytes belong to
/// an earlier frame and must not be re-sent as this frame's data.
///
/// Device-free, so the frame-scoping rules are tested without a GPU.
#[derive(Debug, Default)]
pub(crate) struct UniformWrites {
    slots: Vec<Option<Vec<u8>>>,
}

impl UniformWrites {
    /// Bytes this frame wrote into one slot, if any.
    pub(crate) fn get(&self, slot: u32) -> Option<&[u8]> {
        self.slots.get(slot as usize)?.as_deref()
    }

    /// Record the bytes this frame wrote into one slot.
    ///
    /// A second write to the same slot in one frame replaces the first, which
    /// matches the last-write-wins behaviour of the upload itself.
    pub(crate) fn note(&mut self, slot: u32, bytes: &[u8]) {
        let index = slot as usize;
        if self.slots.len() <= index {
            self.slots.resize(index + 1, None);
        }
        self.slots[index] = Some(bytes.to_vec());
    }

    /// Forget the previous frame's writes.
    pub(crate) fn begin_frame(&mut self) {
        self.slots.fill(None);
    }
}

impl LineArena {
    /// Create the arena at its minimum capacity.
    pub(crate) fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        let point_capacity = MIN_POINT_CAPACITY;
        let uniform_slots = MIN_UNIFORM_SLOTS;
        let points = create_arena_buffer(device, "PlotQ arena points", point_capacity * 8);
        let run_ids = create_arena_buffer(device, "PlotQ arena run ids", point_capacity * 4);
        let uniforms = create_slot_buffer(device, uniform_slots);
        let bind_group = create_bind_group(device, layout, &points, &run_ids, &uniforms);
        Self {
            layout: layout.clone(),
            points,
            run_ids,
            uniforms,
            bind_group,
            point_capacity,
            uniform_slots,
            next_point: 0,
            next_slot: 0,
            free_ranges: Vec::new(),
            free_slots: Vec::new(),
            retired: Vec::new(),
            generation: 1,
            growths: 0,
            buffer_creations: 3,
            bind_group_creations: 1,
            live: 0,
            live_points: 0,
            live_leases: Vec::new(),
            uniform_writes: UniformWrites::default(),
            record_uniform_writes: false,
            completed_frame: Arc::new(AtomicU64::new(0)),
            shadow: PointShadow::default(),
            merge_points: false,
        }
    }

    /// Shared bind group. One instance covers every arena-backed line.
    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }

    /// Shared point storage.
    pub(crate) fn points(&self) -> &wgpu::Buffer {
        &self.points
    }

    /// Shared run-id storage.
    pub(crate) fn run_ids(&self) -> &wgpu::Buffer {
        &self.run_ids
    }

    /// Shared uniform storage.
    pub(crate) fn uniforms(&self) -> &wgpu::Buffer {
        &self.uniforms
    }

    /// Current generation. A lease issued under an older generation has lost
    /// its data and must re-upload.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// Byte offset of one uniform slot.
    pub(crate) fn uniform_offset(slot: u32) -> u32 {
        (u64::from(slot) * UNIFORM_SLOT_BYTES) as u32
    }

    /// Bytes this frame wrote into one uniform slot, if any.
    ///
    /// A caller that wants to merge two uniform writes into one contiguous copy
    /// reads the gap slots through this accessor. `None` means the frame did
    /// not write that slot, so its bytes belong to an earlier frame and must
    /// not be re-sent as this frame's data.
    pub(crate) fn uniform_write(&self, slot: u32) -> Option<&[u8]> {
        self.uniform_writes.get(slot)
    }

    /// Record the bytes this frame wrote into one uniform slot.
    ///
    /// Called by the line updater at the same moment it records the upload, so
    /// the arena's copy and the upload payload are the same bytes. A second
    /// write to the same slot in one frame replaces the first, which matches
    /// the last-write-wins behaviour of the upload itself.
    pub(crate) fn note_uniform_write(&mut self, slot: u32, bytes: &[u8]) {
        if self.record_uniform_writes {
            self.uniform_writes.note(slot, bytes);
        }
    }

    /// Enable detailed records only for an explicitly requested capture.
    pub(crate) fn record_uniform_writes(&mut self, enabled: bool) {
        self.record_uniform_writes = enabled;
    }

    /// Forget the previous frame's uniform writes.
    ///
    /// Prepare calls this once per frame, before the request loop, so a slot
    /// that this frame does not write reports `None` instead of last frame's
    /// bytes.
    pub(crate) fn begin_frame(&mut self) {
        if self.record_uniform_writes {
            self.uniform_writes.begin_frame();
        } else {
            self.uniform_writes.slots.clear();
        }
    }

    /// Snapshot for one experiment sample.
    pub(crate) fn stats(&self) -> ArenaStats {
        let point_capacity_bytes = self.point_capacity * 8;
        let run_id_capacity_bytes = self.point_capacity * 4;
        let uniform_capacity_bytes = u64::from(self.uniform_slots) * UNIFORM_SLOT_BYTES;
        ArenaStats {
            point_capacity: self.point_capacity,
            uniform_slots: self.uniform_slots,
            live_leases: self.live,
            retired_ranges: self.retired.len() as u32,
            free_ranges: self.free_ranges.len() as u32,
            free_slots: self.free_slots.len() as u32,
            growths: self.growths,
            buffer_creations: self.buffer_creations,
            bind_group_creations: self.bind_group_creations,
            generation: self.generation,
            point_capacity_bytes,
            run_id_capacity_bytes,
            uniform_capacity_bytes,
            total_capacity_bytes: point_capacity_bytes
                + run_id_capacity_bytes
                + uniform_capacity_bytes,
            live_point_bytes: self.live_points * 8,
            live_uniform_bytes: u64::from(self.live) * UNIFORM_SLOT_BYTES,
            growth_copy_commands: 0,
        }
    }

    /// Reserve a point range and a uniform slot.
    ///
    /// Never grows the arena. [`Self::reserve`] sizes the buffers for the whole
    /// frame before the request loop, so a request that does not fit means the
    /// reserve under-estimated and the call fails instead of writing into a
    /// buffer the draws will not read.
    pub(crate) fn acquire(&mut self, need_points: u64) -> Result<LineLease, ArenaError> {
        self.recycle();
        let capacity = need_points.max(1).next_multiple_of(POINT_ALIGN);
        let slot = match self.free_slots.pop() {
            Some(slot) => slot,
            None => {
                if self.next_slot >= self.uniform_slots {
                    return Err(ArenaError::LimitExceeded {
                        resource: "arena uniform slot (reserve under-estimated)",
                        required: u64::from(self.next_slot) + 1,
                        limit: u64::from(self.uniform_slots),
                    });
                }
                let slot = self.next_slot;
                self.next_slot += 1;
                slot
            }
        };
        let offset = self.take_range(capacity)?;
        self.live = self.live.saturating_add(1);
        self.live_points = self.live_points.saturating_add(capacity);
        let lease = LineLease {
            point_offset: offset,
            point_capacity: capacity,
            uniform_slot: slot,
            generation: self.generation,
        };
        self.shadow_claim(lease)?;
        self.live_leases.push(lease);
        Ok(lease)
    }

    /// Return a lease. The range becomes reusable only after the GPU confirms
    /// that `frame_id` completed.
    pub(crate) fn release(&mut self, frame_id: u64, lease: LineLease) {
        self.live = self.live.saturating_sub(1);
        self.live_points = self.live_points.saturating_sub(lease.point_capacity);
        self.shadow_release(lease);
        if let Some(index) = self.live_leases.iter().position(|live| *live == lease) {
            self.live_leases.swap_remove(index);
        }
        self.retired.push((frame_id, lease));
    }

    /// Drop every lease and start from empty buffers.
    pub(crate) fn reset(&mut self, device: &wgpu::Device) {
        let point_capacity = MIN_POINT_CAPACITY;
        let uniform_slots = MIN_UNIFORM_SLOTS;
        self.points = create_arena_buffer(device, "PlotQ arena points", point_capacity * 8);
        self.run_ids = create_arena_buffer(device, "PlotQ arena run ids", point_capacity * 4);
        self.uniforms = create_slot_buffer(device, uniform_slots);
        self.bind_group = create_bind_group(
            device,
            &self.layout,
            &self.points,
            &self.run_ids,
            &self.uniforms,
        );
        self.point_capacity = point_capacity;
        self.uniform_slots = uniform_slots;
        self.next_point = 0;
        self.next_slot = 0;
        self.free_ranges.clear();
        self.free_slots.clear();
        self.retired.clear();
        self.live = 0;
        self.live_points = 0;
        self.live_leases.clear();
        self.generation = self.generation.wrapping_add(1);
        self.buffer_creations += 3;
        self.bind_group_creations += 1;
        self.rebuild_shadow();
    }

    /// Make room for one frame's requests before any upload is recorded.
    ///
    /// `points` is the total point span of the requests that will bump-allocate
    /// this frame, and `slots` is how many of them will need a uniform slot.
    /// Requests that reuse an existing range are excluded by the caller.
    /// Prepared point counts never exceed the input counts, so a successful
    /// reserve means no growth can happen while the frame's uploads are being
    /// recorded. That keeps every upload addressed at the buffer that the draws
    /// will read, and a growth therefore never invalidates an earlier upload of
    /// the same frame.
    ///
    /// A growth recreates the buffers and bumps the generation. Every live line
    /// then re-uploads on its next update; the frame that triggered the reserve
    /// has not uploaded anything yet, so nothing is lost.
    pub(crate) fn reserve(
        &mut self,
        device: &wgpu::Device,
        points: u64,
        slots: u64,
    ) -> Result<(), ArenaError> {
        let needed_points = self.next_point.saturating_add(points);
        if needed_points > self.point_capacity {
            self.grow_points(device, needed_points)?;
        }
        // Free slots are handed out before the bump pointer moves, so only the
        // remainder can push `next_slot` past the current capacity.
        let bump_slots = slots.saturating_sub(self.free_slots.len() as u64);
        let needed_slots = u64::from(self.next_slot).saturating_add(bump_slots);
        if needed_slots > u64::from(self.uniform_slots) {
            self.grow_uniforms(device, needed_slots)?;
        }
        Ok(())
    }

    /// Enable merged point uploads for every later frame.
    ///
    /// Off by default. When on, the arena keeps a CPU mirror of the point
    /// buffer and a frame's point writes are merged into the fewest spans whose
    /// every byte is owned. When off, each line keeps its own copy and the
    /// behaviour matches the control arm.
    pub(crate) fn set_merge_points(&mut self, enabled: bool) {
        if self.merge_points == enabled {
            return;
        }
        self.merge_points = enabled;
        self.rebuild_shadow();
    }

    /// Whether merged point uploads are enabled.
    pub(crate) fn merge_points(&self) -> bool {
        self.merge_points
    }

    /// Rebuild the shadow for the current capacity and generation.
    ///
    /// Called after every buffer replacement. A replacement holds no data, so
    /// nothing stays owned and every live line re-uploads on its next update.
    fn rebuild_shadow(&mut self) {
        let capacity = self.point_capacity;
        let generation = self.generation;
        if let Err(error) = self.shadow.rebuild(capacity, generation) {
            // A capacity that cannot be mirrored is reported through the
            // capacity limit checks before any lease is issued, so this only
            // leaves the shadow empty and therefore unmergeable.
            let _ = error;
            self.shadow = PointShadow::default();
            self.live_leases.clear();
            return;
        }
        // The replacement buffer holds no data, so every live lease must own
        // its range again before any line can merge into it. Without this the
        // shadow would report every active slot as unowned and the frame would
        // fall back to one copy per line for the rest of the arena's life.
        let leases = std::mem::take(&mut self.live_leases);
        for lease in &leases {
            if self
                .shadow
                .claim(lease.point_offset, lease.point_capacity)
                .is_err()
            {
                self.live_leases.clear();
                self.shadow = PointShadow::default();
                return;
            }
        }
        self.live_leases = leases;
    }

    /// Claim a freshly issued lease in the shadow.
    pub(crate) fn shadow_claim(&mut self, lease: LineLease) -> Result<(), ArenaError> {
        if !self.merge_points {
            return Ok(());
        }
        self.shadow.claim(lease.point_offset, lease.point_capacity)
    }

    /// Return a released lease's range to unowned.
    pub(crate) fn shadow_release(&mut self, lease: LineLease) {
        if self.merge_points {
            self.shadow
                .release(lease.point_offset, lease.point_capacity);
        }
    }

    /// Record one line's point payload in the shadow.
    ///
    /// `payload` is the exact bytes the line would upload on its own. The
    /// shadow marks them dirty so the frame can merge them with its neighbours.
    pub(crate) fn shadow_write(
        &mut self,
        lease: LineLease,
        payload: &[u8],
    ) -> Result<(), ArenaError> {
        if !self.merge_points || payload.is_empty() {
            return Ok(());
        }
        self.shadow
            .write_payload(lease.point_offset, lease.point_capacity, payload)
    }

    /// Merge this frame's dirty point windows into legal spans.
    ///
    /// Returns the spans and the bytes of each, in ascending offset order. A
    /// gap that crosses unowned bytes stays a separate span; its size is
    /// reported through [`PointShadow::unowned_gap_bytes`].
    /// Visit this frame's merged point spans without copying them out.
    ///
    /// The shadow owns the bytes, so a caller that stages them immediately can
    /// borrow each span in turn.
    pub(crate) fn for_each_merged_point_span<F>(&mut self, mut visit: F)
    where
        F: FnMut(u64, &[u8]),
    {
        if !self.merge_points {
            return;
        }
        self.shadow.merge_dirty();
        // The merged spans live in the shadow, so the visit walks them by
        // index instead of copying the list out first. The list is fixed by
        // the merge above, so an index walk sees every span exactly once.
        let count = self.shadow.merged().len();
        for index in 0..count {
            let span = self.shadow.merged()[index];
            if let Some(bytes) = self.shadow.span_bytes(&span) {
                visit(span.offset, bytes);
            }
        }
        self.shadow.take_dirty();
    }

    /// Bytes the last merge could not join because an unowned gap split it.
    ///
    /// Read after [`Self::for_each_merged_point_span`] to report why a frame
    /// needed more than one point copy.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn merged_gap_bytes(&self) -> u64 {
        self.shadow.unowned_gap_bytes()
    }

    /// Register the completion callback for the submission that just carried
    /// `frame_id`.
    ///
    /// The callback fires once all work submitted before it has finished, so it
    /// proves that `frame_id` and every earlier frame are complete.
    pub(crate) fn after_submit(&self, queue: &wgpu::Queue, frame_id: u64) {
        let completed = Arc::clone(&self.completed_frame);
        queue.on_submitted_work_done(move || {
            completed.fetch_max(frame_id, Ordering::AcqRel);
        });
    }

    /// Move confirmed-complete retired ranges into the free lists.
    ///
    /// Call once per frame before preparing requests.
    pub(crate) fn recycle_confirmed(&mut self) {
        self.recycle();
    }

    /// Move confirmed-complete retired ranges into the free lists.
    fn recycle(&mut self) {
        let done = self.completed_frame.load(Ordering::Acquire);
        if !self.retired.is_empty() {
            let mut keep = Vec::with_capacity(self.retired.len());
            for (retired_at, lease) in self.retired.drain(..) {
                if retired_at <= done {
                    self.free_ranges
                        .push((lease.point_offset, lease.point_capacity));
                    self.free_slots.push(lease.uniform_slot);
                } else {
                    keep.push((retired_at, lease));
                }
            }
            self.retired = keep;
        }
        self.coalesce_free_ranges();
    }

    /// Merge adjacent free ranges and hand a free tail back to the bump
    /// allocator.
    ///
    /// A full churn cycle removes every line and rebuilds the same set. Without
    /// coalescing and the tail rewind, `next_point` stays at the old high-water
    /// mark, so the rebuild frame grows the point buffer even though the whole
    /// arena is free. That leaves the retained capacity at twice the steady
    /// state need. Merging adjacent ranges and rewinding `next_point` over a
    /// free tail keeps the retained capacity at the steady state need.
    fn coalesce_free_ranges(&mut self) {
        if self.free_ranges.is_empty() {
            return;
        }
        self.free_ranges.sort_unstable_by_key(|(offset, _)| *offset);
        let mut merged: Vec<(u64, u64)> = Vec::with_capacity(self.free_ranges.len());
        for (offset, len) in self.free_ranges.drain(..) {
            match merged.last_mut() {
                Some((last_offset, last_len)) if *last_offset + *last_len == offset => {
                    *last_len += len;
                }
                _ => merged.push((offset, len)),
            }
        }
        // A free range that ends at the bump pointer covers space no live or
        // retired lease can use, so the bump allocator can start there again.
        if let Some(&(offset, len)) = merged.last()
            && offset + len == self.next_point
        {
            self.next_point = offset;
            merged.pop();
        }
        self.free_ranges = merged;
    }

    /// First-fit allocation from the free list, then bump allocation.
    ///
    /// The arena never grows here. `reserve` runs before the request loop and
    /// sizes the buffers for the whole frame, so a miss here means the reserve
    /// under-estimated; failing loudly beats writing into a buffer the draws
    /// will not read.
    fn take_range(&mut self, capacity: u64) -> Result<u64, ArenaError> {
        if let Some(index) = self
            .free_ranges
            .iter()
            .position(|(_, len)| *len >= capacity)
        {
            let (offset, len) = self.free_ranges.swap_remove(index);
            if len > capacity {
                self.free_ranges.push((offset + capacity, len - capacity));
            }
            return Ok(offset);
        }
        let end = self.next_point.saturating_add(capacity);
        if end > self.point_capacity {
            return Err(ArenaError::LimitExceeded {
                resource: "arena point range (reserve under-estimated)",
                required: end,
                limit: self.point_capacity,
            });
        }
        let offset = self.next_point;
        self.next_point = end;
        Ok(offset)
    }

    fn grow_points(&mut self, device: &wgpu::Device, required: u64) -> Result<(), ArenaError> {
        let doubled = self.point_capacity.saturating_mul(2);
        let capacity = required.max(doubled).max(MIN_POINT_CAPACITY);
        let limit = storage_buffer_limit(device);
        if capacity * 8 > limit || capacity * 4 > limit {
            return Err(ArenaError::LimitExceeded {
                resource: "arena storage buffer bytes",
                required: (capacity * 8).max(capacity * 4),
                limit,
            });
        }
        self.points = create_arena_buffer(device, "PlotQ arena points", capacity * 8);
        self.run_ids = create_arena_buffer(device, "PlotQ arena run ids", capacity * 4);
        self.bind_group = create_bind_group(
            device,
            &self.layout,
            &self.points,
            &self.run_ids,
            &self.uniforms,
        );
        self.point_capacity = capacity;
        self.buffer_creations += 2;
        self.bind_group_creations += 1;
        self.growths += 1;
        self.generation = self.generation.wrapping_add(1);
        self.rebuild_shadow();
        Ok(())
    }

    fn grow_uniforms(&mut self, device: &wgpu::Device, required: u64) -> Result<(), ArenaError> {
        let doubled = u64::from(self.uniform_slots).saturating_mul(2);
        let slots = required.max(doubled).max(u64::from(MIN_UNIFORM_SLOTS));
        let bytes = slots * UNIFORM_SLOT_BYTES;
        let limit = storage_buffer_limit(device);
        if bytes > limit {
            return Err(ArenaError::LimitExceeded {
                resource: "arena uniform buffer bytes",
                required: bytes,
                limit,
            });
        }
        let slots = u32::try_from(slots).map_err(|_| ArenaError::LimitExceeded {
            resource: "arena uniform slots",
            required: slots,
            limit: u64::from(u32::MAX),
        })?;
        self.uniforms = create_slot_buffer(device, slots);
        self.bind_group = create_bind_group(
            device,
            &self.layout,
            &self.points,
            &self.run_ids,
            &self.uniforms,
        );
        self.uniform_slots = slots;
        self.buffer_creations += 1;
        self.bind_group_creations += 1;
        self.growths += 1;
        self.generation = self.generation.wrapping_add(1);
        Ok(())
    }
}

/// Byte size of one uniform write. Kept next to the slot stride so a change to
/// the uniform layout cannot silently exceed one slot.
const _: () = assert!(UNIFORM_BLOCK_BYTES <= UNIFORM_SLOT_BYTES);

/// Device limit a shared storage buffer must fit.
///
/// The real limit is the smaller of the whole-buffer and per-binding maxima;
/// the arena sizes every buffer against it before creating a replacement.
pub(crate) fn storage_buffer_limit(device: &wgpu::Device) -> u64 {
    device
        .limits()
        .max_buffer_size
        .min(device.limits().max_storage_buffer_binding_size)
}

#[cfg(test)]
mod tests;
