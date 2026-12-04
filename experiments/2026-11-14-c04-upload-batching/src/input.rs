//! Scene construction and the per-frame upload request list.
//!
//! The experiment never touches the product renderer. It reproduces the
//! *writes* that `LineResources::update` issues for a frame
//! (`src-core/plotq-core/src/render/line/resources/mod.rs:305/311/349`) plus the
//! single descriptor write from `LineRenderer::upload_instances`
//! (`src-core/plotq-core/src/render/line/renderer.rs:715-751`).
//!
//! Byte layout follows `render/buffer_arena/mod.rs`:
//! - points: `point_offset * 8` bytes, 8 bytes per point.
//! - run_ids: `point_offset * 4` bytes, 4 bytes per point.
//! - uniforms: `slot * 256` bytes, 80 bytes of payload, 176 bytes hole.
//! - descriptors: `index * 64` bytes, written as one contiguous block.
//!
//! `LineArena::acquire` rounds **each lease** up to `POINT_ALIGN = 4` points
//! (`buffer_arena/mod.rs:268`). A 2-point line therefore occupies 4 points: 16
//! bytes of payload at `point_offset * 8`, then a 16-byte hole before the next
//! lease. `take_range` hands out free-list ranges first and bump-allocates
//! otherwise, so leases can be contiguous, fragmented, or reused. The lease
//! model below reproduces that allocation and is the only source of target
//! offsets.

use serde::{Deserialize, Serialize};

/// Points per line in the short-line workload.
pub const POINTS_PER_LINE: u64 = 2;
/// Bytes per point in the point buffer.
pub const POINT_STRIDE_BYTES: u64 = 8;
/// Bytes per point in the run-id buffer.
pub const RUN_ID_STRIDE_BYTES: u64 = 4;
/// Allocation granularity in points. Matches `POINT_ALIGN`.
pub const POINT_ALIGN: u64 = 4;
/// Uniform slot stride. Matches `UNIFORM_SLOT_BYTES`.
pub const UNIFORM_SLOT_BYTES: u64 = 256;
/// Payload bytes inside one uniform slot.
pub const UNIFORM_PAYLOAD_BYTES: u64 = 80;
/// Instance descriptor stride. Matches `INSTANCE_STRIDE_BYTES`.
pub const INSTANCE_STRIDE_BYTES: u64 = 64;
/// Smallest points capacity, in points. Matches `MIN_POINT_CAPACITY`.
pub const MIN_POINT_CAPACITY: u64 = 1024;

/// Which shared buffer a write targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Target {
    Points,
    RunIds,
    Uniforms,
    Descriptors,
}

impl Target {
    pub const ALL: [Target; 4] = [
        Target::Points,
        Target::RunIds,
        Target::Uniforms,
        Target::Descriptors,
    ];

    pub fn index(self) -> usize {
        match self {
            Target::Points => 0,
            Target::RunIds => 1,
            Target::Uniforms => 2,
            Target::Descriptors => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Target::Points => "points",
            Target::RunIds => "run_ids",
            Target::Uniforms => "uniforms",
            Target::Descriptors => "descriptors",
        }
    }
}

/// One recorded upload, in the order the product would issue it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write {
    pub target: Target,
    pub offset: u64,
    pub len: u64,
    /// Deterministic payload seed, so U0 and U2 can be compared byte for byte.
    pub seed: u64,
    /// Exact recorded bytes; synthetic scenes use the seed instead.
    pub bytes: Option<Vec<u8>>,
}

impl Write {
    pub fn new(target: Target, offset: u64, len: u64, seed: u64) -> Self {
        Self {
            target,
            offset,
            len,
            seed,
            bytes: None,
        }
    }

    /// Payload bytes for this write. Filled from `seed` so the same request
    /// always produces the same bytes.
    pub fn payload(&self) -> Vec<u8> {
        self.bytes
            .clone()
            .unwrap_or_else(|| seeded_bytes(self.seed, self.len))
    }

    /// Preserve an actual product upload instead of replacing it with filler.
    pub fn from_bytes(target: Target, offset: u64, bytes: Vec<u8>) -> Self {
        Self {
            target,
            offset,
            len: bytes.len() as u64,
            seed: 0,
            bytes: Some(bytes),
        }
    }
}

/// Deterministic payload bytes. Never all zero by construction, so a hole that
/// is silently zero-filled shows up in the byte comparison.
pub fn seeded_bytes(seed: u64, len: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(len as usize);
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    for _ in 0..len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.push((state >> 24) as u8);
    }
    out
}

/// How many lines change this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateMode {
    /// Every line is re-uploaded.
    Dense,
    /// Only line 0 is re-uploaded.
    Single,
    /// Every tenth line is re-uploaded.
    Sparse10,
    /// Nothing is re-uploaded; the frame still opens and flushes a transaction.
    Static,
}

impl UpdateMode {
    pub fn label(self) -> &'static str {
        match self {
            UpdateMode::Dense => "dense",
            UpdateMode::Single => "single",
            UpdateMode::Sparse10 => "sparse10",
            UpdateMode::Static => "static",
        }
    }

    fn touches(self, index: usize) -> bool {
        match self {
            UpdateMode::Dense => true,
            UpdateMode::Single => index == 0,
            UpdateMode::Sparse10 => index.is_multiple_of(10),
            UpdateMode::Static => false,
        }
    }
}

/// How the arena hands out lease ranges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeaseLayout {
    /// Every line acquires once, in order, so leases are contiguous and every
    /// lease is 4 points wide for a 2-point line.
    Contiguous,
    /// Every fourth line releases its range and re-acquires it, so the free
    /// list serves those leases and offsets stop tracking line order.
    Fragmented,
    /// Same as `Contiguous`, plus one line that grows to 4 points and acquires
    /// a fresh range, leaving its old 4-point range on the free list.
    Regrown,
}

impl LeaseLayout {
    pub fn label(self) -> &'static str {
        match self {
            LeaseLayout::Contiguous => "contiguous",
            LeaseLayout::Fragmented => "fragmented",
            LeaseLayout::Regrown => "regrown",
        }
    }
}

/// Target ordering of the recorded writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    /// Per line: points, run_ids, uniform. Then one descriptor block.
    Sequential,
    /// All points, then all run_ids, then all uniforms, then descriptors.
    ByTarget,
    /// Writes are emitted in a deterministic shuffled order.
    Shuffled,
    /// Sequential plus zero-length writes, which record no span and no copy.
    WithEmptyWrites,
}

impl Layout {
    pub fn label(self) -> &'static str {
        match self {
            Layout::Sequential => "sequential",
            Layout::ByTarget => "by-target",
            Layout::Shuffled => "shuffled",
            Layout::WithEmptyWrites => "empty-writes",
        }
    }
}

/// One point in the scene matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneSpec {
    pub lines: usize,
    pub mode: UpdateMode,
    pub layout: Layout,
    pub leases: LeaseLayout,
}

impl SceneSpec {
    pub fn name(&self) -> String {
        format!(
            "n{}-{}-{}-{}",
            self.lines,
            self.mode.label(),
            self.layout.label(),
            self.leases.label()
        )
    }
}

/// One line's slice of the arena, as `LineLease` records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lease {
    /// First point index of the range.
    pub point_offset: u64,
    /// Reserved points, always a multiple of `POINT_ALIGN`.
    pub point_capacity: u64,
    /// Uniform slot index.
    pub uniform_slot: u32,
}

/// Reproduces `LineArena` allocation: first-fit free list, then bump.
#[derive(Debug, Default)]
pub struct LeaseAllocator {
    free_ranges: Vec<(u64, u64)>,
    next_point: u64,
    next_slot: u32,
}

impl LeaseAllocator {
    pub fn new() -> Self {
        Self::default()
    }

    /// `acquire(need_points)` from `buffer_arena/mod.rs:266`.
    pub fn acquire(&mut self, need_points: u64) -> Lease {
        let capacity = need_points.max(1).next_multiple_of(POINT_ALIGN);
        let point_offset = self.take_range(capacity);
        let uniform_slot = self.next_slot;
        self.next_slot += 1;
        Lease {
            point_offset,
            point_capacity: capacity,
            uniform_slot,
        }
    }

    /// `release` + `recycle` for one lease, applied immediately. The experiment
    /// models a frame boundary, so a released range is reusable at once.
    pub fn release(&mut self, lease: Lease) {
        self.free_ranges
            .push((lease.point_offset, lease.point_capacity));
        self.coalesce();
    }

    fn take_range(&mut self, capacity: u64) -> u64 {
        if let Some(index) = self
            .free_ranges
            .iter()
            .position(|(_, len)| *len >= capacity)
        {
            let (offset, len) = self.free_ranges.swap_remove(index);
            if len > capacity {
                self.free_ranges.push((offset + capacity, len - capacity));
            }
            return offset;
        }
        let offset = self.next_point;
        self.next_point += capacity;
        offset
    }

    /// `coalesce_free_ranges` from `buffer_arena/mod.rs:412`, including the
    /// tail rewind.
    fn coalesce(&mut self) {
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
        if let Some(&(offset, len)) = merged.last()
            && offset + len == self.next_point
        {
            self.next_point = offset;
            merged.pop();
        }
        self.free_ranges = merged;
    }
}

/// Assign one lease per line under the requested layout.
pub fn leases_for(spec: &SceneSpec) -> Vec<Lease> {
    let mut allocator = LeaseAllocator::new();
    let mut leases: Vec<Lease> = Vec::with_capacity(spec.lines);
    match spec.leases {
        LeaseLayout::Contiguous => {
            for _ in 0..spec.lines {
                leases.push(allocator.acquire(POINTS_PER_LINE));
            }
        }
        LeaseLayout::Fragmented => {
            for _ in 0..spec.lines {
                leases.push(allocator.acquire(POINTS_PER_LINE));
            }
            // Release every fourth line, then let the free list serve the next
            // acquire. The tail rewind means the last released ranges come back
            // at their old offsets while the middle ones move.
            let released: Vec<usize> = (0..spec.lines).step_by(4).collect();
            for index in &released {
                allocator.release(leases[*index]);
            }
            for index in &released {
                leases[*index] = allocator.acquire(POINTS_PER_LINE);
            }
        }
        LeaseLayout::Regrown => {
            for _ in 0..spec.lines {
                leases.push(allocator.acquire(POINTS_PER_LINE));
            }
            if spec.lines > 1 {
                // Line 1 grows from 2 points to 4 points, which needs 8
                // reserved points. It releases its 4-point range and acquires a
                // fresh 8-point one.
                allocator.release(leases[1]);
                leases[1] = allocator.acquire(POINTS_PER_LINE * 2);
            }
        }
    }
    leases
}

/// Highest point index any lease reaches.
pub fn point_high_water(spec: &SceneSpec) -> u64 {
    leases_for(spec)
        .iter()
        .map(|lease| lease.point_offset + lease.point_capacity)
        .max()
        .unwrap_or(0)
        .max(MIN_POINT_CAPACITY)
}

/// Byte size of one shared buffer for `spec`.
pub fn buffer_size(target: Target, spec: &SceneSpec) -> u64 {
    match target {
        Target::Points => point_high_water(spec) * POINT_STRIDE_BYTES,
        Target::RunIds => point_high_water(spec) * RUN_ID_STRIDE_BYTES,
        Target::Uniforms => spec.lines as u64 * UNIFORM_SLOT_BYTES,
        Target::Descriptors => spec.lines as u64 * INSTANCE_STRIDE_BYTES,
    }
}

/// Build the ordered write list for one frame.
///
/// Per updated line the product issues points at `point_offset * 8`, run_ids at
/// `point_offset * 4`, and uniform at `slot * 256` with 80 payload bytes. After
/// all lines it issues one descriptor block covering `lines * 64` bytes.
pub fn frame_writes(spec: &SceneSpec, frame: u64) -> Vec<Write> {
    let leases = leases_for(spec);
    let updated: Vec<usize> = (0..spec.lines).filter(|i| spec.mode.touches(*i)).collect();
    let seed_of = |target: Target, index: usize, frame: u64| -> u64 {
        (target.index() as u64)
            .wrapping_mul(0x1000_0000)
            .wrapping_add(index as u64)
            .wrapping_mul(0x9E37)
            .wrapping_add(frame)
    };

    let line_writes = |index: usize| -> [Write; 3] {
        let lease = leases[index];
        [
            Write::new(
                Target::Points,
                lease.point_offset * POINT_STRIDE_BYTES,
                POINTS_PER_LINE * POINT_STRIDE_BYTES,
                seed_of(Target::Points, index, frame),
            ),
            Write::new(
                Target::RunIds,
                lease.point_offset * RUN_ID_STRIDE_BYTES,
                POINTS_PER_LINE * RUN_ID_STRIDE_BYTES,
                seed_of(Target::RunIds, index, frame),
            ),
            Write::new(
                Target::Uniforms,
                u64::from(lease.uniform_slot) * UNIFORM_SLOT_BYTES,
                UNIFORM_PAYLOAD_BYTES,
                seed_of(Target::Uniforms, index, frame),
            ),
        ]
    };

    let mut writes = Vec::new();
    match spec.layout {
        Layout::Sequential | Layout::WithEmptyWrites => {
            for index in &updated {
                writes.extend_from_slice(&line_writes(*index));
                if spec.layout == Layout::WithEmptyWrites && index.is_multiple_of(3) {
                    writes.push(Write::new(
                        Target::Points,
                        leases[*index].point_offset * POINT_STRIDE_BYTES,
                        0,
                        seed_of(Target::Points, *index, frame),
                    ));
                }
            }
        }
        Layout::ByTarget => {
            for slot in 0..3 {
                for index in &updated {
                    let line = line_writes(*index);
                    writes.push(line[slot].clone());
                }
            }
        }
        Layout::Shuffled => {
            for index in &updated {
                writes.extend_from_slice(&line_writes(*index));
            }
            let mut i = 0;
            while i + 1 < writes.len() {
                writes.swap(i, i + 1);
                i += 2;
            }
        }
    }
    if !updated.is_empty() {
        writes.push(Write::new(
            Target::Descriptors,
            0,
            spec.lines as u64 * INSTANCE_STRIDE_BYTES,
            seed_of(Target::Descriptors, 0, frame),
        ));
    }
    writes
}

/// The full scene matrix: 3 sizes x 4 modes x 4 layouts x 3 lease layouts.
pub fn matrix(sizes: &[usize]) -> Vec<SceneSpec> {
    let mut out = Vec::new();
    for lines in sizes {
        for mode in [
            UpdateMode::Dense,
            UpdateMode::Single,
            UpdateMode::Sparse10,
            UpdateMode::Static,
        ] {
            for layout in [
                Layout::Sequential,
                Layout::ByTarget,
                Layout::Shuffled,
                Layout::WithEmptyWrites,
            ] {
                for leases in [
                    LeaseLayout::Contiguous,
                    LeaseLayout::Fragmented,
                    LeaseLayout::Regrown,
                ] {
                    out.push(SceneSpec {
                        lines: *lines,
                        mode,
                        layout,
                        leases,
                    });
                }
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
