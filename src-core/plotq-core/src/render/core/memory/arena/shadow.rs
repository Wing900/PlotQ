//! CPU shadow of the arena point bytes, with per-byte ownership.
//!
//! The point buffer is shared by every arena-backed line, so a bulk upload can
//! only merge two writes when every byte in between is also known. This module
//! is the single owner of that knowledge: it mirrors the point buffer on the
//! CPU and labels every byte as owned by a live lease, owned padding of a live
//! lease, or unowned.
//!
//! # Why ownership, not just a copy
//!
//! A copy alone proves what the CPU last wrote, not who is allowed to resend
//! it. A retired lease's bytes may already belong to a newer line by the time
//! the copy is read, so merging across them would upload one artist's geometry
//! into another's range. Ownership is what makes a merged span legal.
//!
//! # Invariants
//!
//! - `bytes.len()` equals the point capacity in points times
//!   [`POINT_STRIDE_BYTES`].
//! - A lease owns `[point_offset, point_offset + point_capacity)`; the first
//!   `point_count` points are payload and the rest is padding the arena
//!   initialized when it issued the lease.
//! - Releasing a lease returns its range to `Unowned` immediately. The arena
//!   may not hand the range to another line until the GPU confirms the release,
//!   and this module must not assume the bytes still mean anything.
//! - Growing or resetting the arena drops the whole shadow. The replacement
//!   buffer holds no data, so nothing is owned until leases are re-issued.
//!
//! # Cost
//!
//! One memcpy-sized buffer per arena, reused across frames. A dirty window
//! records the byte range a frame wrote, so a dense update of every line is one
//! window and a single-line update is one window of 16 bytes.

use super::ArenaError;

/// Byte stride of one point, matching the arena point buffer.
pub(crate) const SHADOW_POINT_STRIDE: u64 = 8;

/// What the shadow knows about one byte range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ByteOwner {
    /// Payload of a live lease. Safe to merge and resend.
    Payload,
    /// Padding of a live lease, initialized by the arena when it issued the
    /// lease. Safe to merge and resend.
    Padding,
    /// Live lease whose payload has not been restored into this shadow.
    Pending,
    /// No live lease covers this byte, so its content is unknown.
    Unowned,
}

/// One contiguous dirty byte range inside the point buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DirtyWindow {
    /// Byte offset of the first dirty byte.
    pub(crate) offset: u64,
    /// Number of dirty bytes.
    pub(crate) len: u64,
}

impl DirtyWindow {
    /// Byte offset one past the last dirty byte.
    pub(crate) fn end(&self) -> u64 {
        self.offset.saturating_add(self.len)
    }
}

/// CPU mirror of the arena point buffer plus its ownership map.
#[derive(Debug, Default)]
pub(crate) struct PointShadow {
    /// Point capacity the shadow was built for, in points.
    capacity_points: u64,
    /// Mirrored bytes, `capacity_points * SHADOW_POINT_STRIDE` long.
    bytes: Vec<u8>,
    /// One owner per point, so a range query is a slice scan.
    owners: Vec<ByteOwner>,
    /// Frame generation the shadow was last rebuilt for.
    generation: u64,
    /// Dirty windows recorded since the last take.
    dirty: Vec<DirtyWindow>,
    /// Bytes the shadow could not merge because of an unowned gap, for
    /// reporting only.
    unowned_gap_bytes: u64,
    /// Spans the last merge produced.
    merged_spans: u64,
}

impl PointShadow {
    /// Rebuild the shadow for a new point capacity and arena generation.
    ///
    /// The replacement buffer holds no data, so every byte starts unowned and
    /// every live lease must re-upload on its next update.
    pub(crate) fn rebuild(
        &mut self,
        capacity_points: u64,
        generation: u64,
    ) -> Result<(), ArenaError> {
        let bytes =
            capacity_points
                .checked_mul(SHADOW_POINT_STRIDE)
                .ok_or(ArenaError::LimitExceeded {
                    resource: "point shadow bytes",
                    required: u64::MAX,
                    limit: usize::MAX as u64,
                })?;
        let bytes = usize::try_from(bytes).map_err(|_| ArenaError::LimitExceeded {
            resource: "point shadow bytes",
            required: bytes,
            limit: usize::MAX as u64,
        })?;
        let points = usize::try_from(capacity_points).map_err(|_| ArenaError::LimitExceeded {
            resource: "point shadow points",
            required: capacity_points,
            limit: usize::MAX as u64,
        })?;
        self.bytes.clear();
        self.bytes.resize(bytes, 0);
        self.owners.clear();
        self.owners.resize(points, ByteOwner::Unowned);
        self.capacity_points = capacity_points;
        self.generation = generation;
        self.dirty.clear();
        self.unowned_gap_bytes = 0;
        self.merged_spans = 0;
        Ok(())
    }

    /// Point capacity the shadow mirrors.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn capacity_points(&self) -> u64 {
        self.capacity_points
    }

    /// Arena generation the shadow was rebuilt for.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether the shadow mirrors `capacity_points` at `generation`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn matches(&self, capacity_points: u64, generation: u64) -> bool {
        self.capacity_points == capacity_points && self.generation == generation
    }

    /// Claim a live lease with payload pending restoration.
    ///
    /// The arena issues a fresh lease with zeroed padding, so the shadow writes
    /// the same zeroes and marks the payload pending. Merges cannot cross it
    /// until the caller restores the known payload. The caller overwrites
    /// the payload with [`Self::write_payload`].
    pub(crate) fn claim(
        &mut self,
        point_offset: u64,
        point_capacity: u64,
    ) -> Result<(), ArenaError> {
        let range = self.point_range(point_offset, point_capacity)?;
        let byte_start = range.start * SHADOW_POINT_STRIDE as usize;
        let byte_end = range.end * SHADOW_POINT_STRIDE as usize;
        self.bytes[byte_start..byte_end].fill(0);
        self.owners[range].fill(ByteOwner::Pending);
        Ok(())
    }

    /// Return a released lease range to unowned.
    ///
    /// The GPU may still read the old bytes until the release is confirmed, so
    /// this only changes what a later merge is allowed to assume.
    pub(crate) fn release(&mut self, point_offset: u64, point_capacity: u64) {
        let Ok(range) = self.point_range(point_offset, point_capacity) else {
            return;
        };
        self.owners[range].fill(ByteOwner::Unowned);
    }

    /// Write one lease's payload and mark the written bytes dirty.
    ///
    /// `payload` must be exactly `point_count * SHADOW_POINT_STRIDE` bytes. The
    /// lease must already be claimed, so a write can never invent ownership.
    pub(crate) fn write_payload(
        &mut self,
        point_offset: u64,
        point_capacity: u64,
        payload: &[u8],
    ) -> Result<(), ArenaError> {
        if payload.is_empty() {
            return Ok(());
        }
        let range = self.point_range(point_offset, point_capacity)?;
        let stride = SHADOW_POINT_STRIDE as usize;
        let byte_start = range.start * stride;
        let byte_end = byte_start.saturating_add(payload.len());
        let owned_end = range.end * stride;
        if byte_end > owned_end {
            return Err(ArenaError::InvalidConfiguration {
                name: "point shadow payload exceeds its lease",
            });
        }
        if !payload.len().is_multiple_of(stride) {
            return Err(ArenaError::InvalidConfiguration {
                name: "point shadow payload is not point-aligned",
            });
        }
        let points = &mut self.owners[range.start..range.start + payload.len() / stride];
        if points.contains(&ByteOwner::Unowned) {
            return Err(ArenaError::InvalidConfiguration {
                name: "point shadow payload is not owned",
            });
        }
        self.bytes[byte_start..byte_end].copy_from_slice(payload);
        points.fill(ByteOwner::Payload);
        self.owners[range.start + payload.len() / stride..range.end].fill(ByteOwner::Padding);
        self.note_dirty(byte_start as u64, payload.len() as u64);
        Ok(())
    }

    /// Bytes of one lease's payload as the shadow currently holds them.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn payload(&self, point_offset: u64, point_count: u64) -> Option<&[u8]> {
        let start = usize::try_from(point_offset.checked_mul(SHADOW_POINT_STRIDE)?).ok()?;
        let len = usize::try_from(point_count.checked_mul(SHADOW_POINT_STRIDE)?).ok()?;
        self.bytes.get(start..start.checked_add(len)?)
    }

    /// Owner of one point.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn owner(&self, point: u64) -> Option<ByteOwner> {
        self.owners.get(usize::try_from(point).ok()?).copied()
    }

    /// Record a dirty byte range.
    ///
    /// Windows are kept as they arrive and normalized in
    /// [`Self::merge_dirty`], because request order is not offset order: a
    /// reorder, a released-and-reused lease, or a caller that writes a later
    /// range first all produce descending offsets. Merging against `last` here
    /// would then compute a negative-length window and lose both updates.
    pub(crate) fn note_dirty(&mut self, offset: u64, len: u64) {
        if len == 0 {
            return;
        }
        self.dirty.push(DirtyWindow { offset, len });
    }

    /// Dirty windows recorded since the last take, in write order.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn dirty(&self) -> &[DirtyWindow] {
        &self.dirty
    }

    /// Take the dirty windows and reset the list for the next frame.
    pub(crate) fn take_dirty(&mut self) -> Vec<DirtyWindow> {
        std::mem::take(&mut self.dirty)
    }

    /// Bytes of the shadow that could not be merged because of an unowned gap.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn unowned_gap_bytes(&self) -> u64 {
        self.unowned_gap_bytes
    }

    /// Spans the last merge produced.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn merged_spans(&self) -> u64 {
        self.merged_spans
    }

    /// Merge the current dirty windows into the fewest legal spans.
    ///
    /// Two windows merge only when every byte between them is owned. A gap that
    /// crosses unowned bytes stays a separate span and its size is added to
    /// [`Self::unowned_gap_bytes`], so the report can show why a frame needed
    /// more than one copy.
    ///
    /// The spans stay in the shadow; use [`Self::merged`] to read them. A frame
    /// that merges every frame therefore allocates nothing here.
    pub(crate) fn merge_dirty(&mut self) {
        self.unowned_gap_bytes = 0;
        if self.dirty.is_empty() {
            self.merged_spans = 0;
            return;
        }
        // Normalize in place: sort by offset, then fold overlapping or touching
        // windows into one. Overlap must extend to the furthest end, because a
        // later write inside an earlier range only replaces part of it.
        self.dirty.sort_unstable_by_key(|window| window.offset);
        let mut write = 0;
        for read in 1..self.dirty.len() {
            let window = self.dirty[read];
            let last = self.dirty[write];
            if window.offset <= last.end() {
                self.dirty[write].len = last.end().max(window.end()) - last.offset;
            } else {
                write += 1;
                self.dirty[write] = window;
            }
        }
        self.dirty.truncate(write + 1);

        // Fold touching windows whose gap is fully owned.
        let mut write = 0;
        for read in 1..self.dirty.len() {
            let window = self.dirty[read];
            let last = self.dirty[write];
            if self.gap_is_owned(last.end(), window.offset) {
                self.dirty[write].len = window.end() - last.offset;
            } else {
                self.unowned_gap_bytes = self
                    .unowned_gap_bytes
                    .saturating_add(window.offset.saturating_sub(last.end()));
                write += 1;
                self.dirty[write] = window;
            }
        }
        self.dirty.truncate(write + 1);
        self.merged_spans = self.dirty.len() as u64;
    }

    /// Spans the last [`Self::merge_dirty`] produced.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn merged(&self) -> &[DirtyWindow] {
        &self.dirty
    }

    /// Bytes of one merged span, read from the shadow.
    pub(crate) fn span_bytes(&self, span: &DirtyWindow) -> Option<&[u8]> {
        let start = usize::try_from(span.offset).ok()?;
        let len = usize::try_from(span.len).ok()?;
        self.bytes.get(start..start.checked_add(len)?)
    }

    /// Whether every point in `start..end` is owned.
    fn gap_is_owned(&self, start: u64, end: u64) -> bool {
        if end <= start {
            return true;
        }
        let Ok(start) = usize::try_from(start) else {
            return false;
        };
        let Ok(end) = usize::try_from(end) else {
            return false;
        };
        let stride = SHADOW_POINT_STRIDE as usize;
        if !start.is_multiple_of(stride) || !end.is_multiple_of(stride) {
            return false;
        }
        let first = start / stride;
        let last = end / stride;
        self.owners.get(first..last).is_some_and(|points| {
            points
                .iter()
                .all(|owner| matches!(owner, ByteOwner::Payload | ByteOwner::Padding))
        })
    }

    /// Point range of one lease, checked against the mirrored capacity.
    fn point_range(
        &self,
        point_offset: u64,
        point_capacity: u64,
    ) -> Result<std::ops::Range<usize>, ArenaError> {
        let end = point_offset.saturating_add(point_capacity);
        if end > self.capacity_points {
            return Err(ArenaError::LimitExceeded {
                resource: "point shadow range",
                required: end,
                limit: self.capacity_points,
            });
        }
        let start = usize::try_from(point_offset).map_err(|_| ArenaError::LimitExceeded {
            resource: "point shadow offset",
            required: point_offset,
            limit: usize::MAX as u64,
        })?;
        let end = usize::try_from(end).map_err(|_| ArenaError::LimitExceeded {
            resource: "point shadow offset",
            required: end,
            limit: usize::MAX as u64,
        })?;
        Ok(start..end)
    }
}

#[cfg(test)]
#[path = "shadow/tests.rs"]
mod tests;
