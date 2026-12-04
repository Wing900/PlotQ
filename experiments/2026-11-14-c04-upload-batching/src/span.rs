//! Span planning: the three arms of the upload experiment.
//!
//! A *span* is one `copy_buffer_to_buffer` command: a source range in the
//! staging arena and a destination range in one target buffer. The product
//! records one span per `FrameUploads::write` and encodes one copy per span
//! (`src-core/plotq-core/src/render/upload/mod.rs:516-525`).
//!
//! - **U0** reproduces that exactly: one span per write, in write order.
//! - **U1** only *analyses* how many neighbouring spans could legally merge.
//!   It plans nothing and runs nothing.
//! - **U2** resolves the writes per target buffer into final, non-overlapping
//!   segments (last write wins), then packs neighbouring segments into ranges.
//!   A gap is covered only when the caller declares the range owned by this
//!   frame and supplies the bytes to write there. Gaps with unknown ownership
//!   split the range.
//!
//! Byte accounting is kept in four separate numbers, because collapsing them
//! hides exactly the behaviour under test:
//!
//! | field | meaning |
//! |---|---|
//! | `requested_bytes` | sum of the original write lengths |
//! | `effective_bytes` | size of the union of the written destination ranges |
//! | `fill_bytes` | bytes a copy covers that no write asked for |
//! | `arena_bytes` | bytes actually staged |
//!
//! For U0 `arena_bytes == requested_bytes` and `fill_bytes == 0`. For U2
//! `arena_bytes == effective_bytes + fill_bytes`.

use serde::{Deserialize, Serialize};

use crate::input::{Target, Write};

/// Copy alignment enforced by the product. Offsets and sizes must be
/// multiples of this (`mod.rs:59`).
pub const COPY_ALIGN: u64 = 4;

/// One copy command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub target: Target,
    /// Offset in the staging arena.
    pub start: u64,
    /// Offset in the target buffer.
    pub offset: u64,
    pub len: u64,
}

/// A destination range whose bytes this frame owns and may write.
///
/// Ownership is declared by the caller. Two producers are possible and they are
/// different claims:
/// - `AllocationPadding`: the range is reserved by this frame's own lease and
///   nothing else reads it, so zeroing it is legal.
/// - `KnownContent`: the caller supplies the exact bytes, for example a prior
///   frame's payload that the new copy must preserve.
///
/// Every arm in this experiment uses `KnownContent`, because a lease tail holds
/// the previous frame's bytes and zeroing it changes the image.
///
/// A range that is not declared is not fillable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedRange {
    pub target: Target,
    pub offset: u64,
    pub len: u64,
    pub kind: Ownership,
    /// Exact bytes for `KnownContent`. Empty for `AllocationPadding`.
    pub content: Vec<u8>,
}

impl OwnedRange {
    /// A range whose existing bytes must survive the copy.
    pub fn known(target: Target, offset: u64, content: Vec<u8>) -> Self {
        Self {
            target,
            offset,
            len: content.len() as u64,
            kind: Ownership::KnownContent,
            content,
        }
    }
}

/// Why the frame is allowed to write a range it did not request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ownership {
    /// Reserved by this frame's lease, no other consumer.
    AllocationPadding,
    /// Exact bytes are supplied by the caller.
    KnownContent,
}

/// Staged arena plus the copy list for one frame.
#[derive(Debug, Default, Clone)]
pub struct Plan {
    /// Contiguous staging bytes. `Span::start` indexes into this.
    pub arena: Vec<u8>,
    pub spans: Vec<Span>,
    /// Bytes the frame's writes asked for.
    pub requested_bytes: u64,
    /// Size of the union of written destination ranges.
    pub effective_bytes: u64,
    /// Bytes a copy covers that no write asked for.
    pub fill_bytes: u64,
    /// Writes that recorded no span because their payload was empty.
    pub empty_writes: u64,
}

impl Plan {
    pub fn copy_count(&self) -> u64 {
        self.spans.len() as u64
    }

    pub fn arena_bytes(&self) -> u64 {
        self.arena.len() as u64
    }

    fn push(&mut self, target: Target, offset: u64, bytes: &[u8]) {
        if bytes.is_empty() {
            self.empty_writes += 1;
            return;
        }
        let start = align_up(self.arena.len() as u64);
        if start as usize > self.arena.len() {
            self.arena.resize(start as usize, 0);
        }
        self.arena.extend_from_slice(bytes);
        self.spans.push(Span {
            target,
            start,
            offset,
            len: bytes.len() as u64,
        });
    }
}

/// U0: one span per write, in write order. Mirrors `FrameUploads::write` +
/// `encode_slot` without the staging pool.
pub fn plan_u0(writes: &[Write]) -> Plan {
    let mut plan = Plan::default();
    let mut per_target: [Vec<(u64, u64)>; 4] = Default::default();
    for write in writes {
        debug_assert_eq!(write.offset % COPY_ALIGN, 0);
        debug_assert_eq!(write.len % COPY_ALIGN, 0);
        if write.len == 0 {
            plan.empty_writes += 1;
            continue;
        }
        plan.requested_bytes += write.len;
        per_target[write.target.index()].push((write.offset, write.len));
        let payload = write.payload();
        plan.push(write.target, write.offset, &payload);
    }
    for ranges in per_target {
        plan.effective_bytes += union_bytes(&ranges);
    }
    plan
}

/// Size of the union of `(offset, len)` ranges.
fn union_bytes(ranges: &[(u64, u64)]) -> u64 {
    if ranges.is_empty() {
        return 0;
    }
    let mut sorted = ranges.to_vec();
    sorted.sort_unstable_by_key(|(offset, _)| *offset);
    let mut total = 0u64;
    let mut cursor = sorted[0].0;
    let mut end = sorted[0].0 + sorted[0].1;
    for (offset, len) in &sorted[1..] {
        if *offset > end {
            total += end - cursor;
            cursor = *offset;
            end = *offset + *len;
        } else {
            end = end.max(*offset + *len);
        }
    }
    total + (end - cursor)
}

/// One legal merge candidate found by U1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergeCandidate {
    pub target: Target,
    /// Index of the first span in the U0 plan.
    pub first: usize,
    /// Number of spans merged.
    pub count: usize,
    /// Destination offset of the merged range.
    pub offset: u64,
    pub len: u64,
}

/// Why two adjacent spans cannot merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockReason {
    /// Different target buffer.
    Target,
    /// Destination ranges are not adjacent.
    DestGap,
    /// Source ranges are not adjacent in the arena.
    SourceGap,
    /// Destination ranges overlap, so ordering matters.
    Overlap,
}

/// U1 analysis result. Nothing is planned or executed.
#[derive(Debug, Default, Clone)]
pub struct MergeAnalysis {
    pub candidates: Vec<MergeCandidate>,
    /// Spans that would be folded into a candidate.
    pub merged_spans: u64,
    pub blocked: Vec<(BlockReason, u64)>,
}

impl MergeAnalysis {
    pub fn reason_count(&self, reason: BlockReason) -> u64 {
        self.blocked
            .iter()
            .filter(|(r, _)| *r == reason)
            .map(|(_, n)| *n)
            .sum()
    }

    pub fn max_merge(&self) -> usize {
        self.candidates.iter().map(|c| c.count).max().unwrap_or(0)
    }
}

/// U1: walk consecutive U0 spans and record which pairs could legally merge.
///
/// A merge is legal when both spans target the same buffer, the destination
/// ranges are adjacent and in order, and the source ranges are adjacent in the
/// arena. Overlapping destinations are reported, never merged: the last write
/// must win.
pub fn analyse_u1(u0: &Plan) -> MergeAnalysis {
    let mut analysis = MergeAnalysis::default();
    let mut run: Option<MergeCandidate> = None;
    for (index, pair) in u0.spans.windows(2).enumerate() {
        let (prev, next) = (&pair[0], &pair[1]);
        let reason = if prev.target != next.target {
            Some(BlockReason::Target)
        } else if prev.offset + prev.len == next.offset && prev.start + prev.len == next.start {
            None
        } else if next.offset < prev.offset + prev.len {
            Some(BlockReason::Overlap)
        } else if prev.offset + prev.len != next.offset {
            Some(BlockReason::DestGap)
        } else {
            Some(BlockReason::SourceGap)
        };
        match reason {
            None => match run.as_mut() {
                Some(candidate) => {
                    candidate.count += 1;
                    candidate.len += next.len;
                }
                None => {
                    run = Some(MergeCandidate {
                        target: prev.target,
                        first: index,
                        count: 2,
                        offset: prev.offset,
                        len: prev.len + next.len,
                    })
                }
            },
            Some(reason) => {
                if let Some(candidate) = run.take() {
                    analysis.merged_spans += candidate.count as u64;
                    analysis.candidates.push(candidate);
                }
                analysis.blocked.push((reason, 1));
            }
        }
    }
    if let Some(candidate) = run {
        analysis.merged_spans += candidate.count as u64;
        analysis.candidates.push(candidate);
    }
    analysis
}

/// U2: resolve writes into final segments, then pack them into ranges.
///
/// Step 1, per target buffer, applies the writes **in issue order** to a
/// segment list. A later write overwrites every byte it covers, including a
/// write that starts before an earlier one. This is the only place ordering
/// matters; nothing is sorted before this step.
///
/// Step 2 sorts the resulting non-overlapping segments by destination offset
/// and joins neighbours when the gap between them is covered by an owned range.
/// Gap bytes come from the owned range's content, never from an implicit zero.
pub fn plan_u2(writes: &[Write], owned: &[OwnedRange]) -> Plan {
    let mut plan = Plan::default();
    for target in Target::ALL {
        let mut segments: Vec<(u64, Vec<u8>)> = Vec::new();
        for write in writes.iter().filter(|w| w.target == target) {
            if write.len == 0 {
                plan.empty_writes += 1;
                continue;
            }
            plan.requested_bytes += write.len;
            apply_write(&mut segments, write.offset, &write.payload());
        }
        if segments.is_empty() {
            continue;
        }
        plan.effective_bytes += segments
            .iter()
            .map(|(_, bytes)| bytes.len() as u64)
            .sum::<u64>();
        segments.sort_by_key(|(offset, _)| *offset);

        let mut range_start = segments[0].0;
        let mut range_bytes = segments[0].1.clone();
        for (offset, bytes) in &segments[1..] {
            let range_end = range_start + range_bytes.len() as u64;
            match fillable_gap(owned, target, range_end, *offset) {
                Some(fill) => {
                    range_bytes.extend_from_slice(&fill);
                    range_bytes.extend_from_slice(bytes);
                }
                None => {
                    plan.push(target, range_start, &range_bytes);
                    range_start = *offset;
                    range_bytes = bytes.clone();
                }
            }
        }
        plan.push(target, range_start, &range_bytes);
    }
    plan.fill_bytes = plan.arena_bytes().saturating_sub(plan.effective_bytes);
    plan
}

/// Bytes that may fill `[start, end)` on `target`, or `None` when the gap is
/// not fully owned.
fn fillable_gap(owned: &[OwnedRange], target: Target, start: u64, end: u64) -> Option<Vec<u8>> {
    if start >= end {
        return Some(Vec::new());
    }
    let mut candidates: Vec<&OwnedRange> = owned
        .iter()
        .filter(|range| {
            range.target == target && range.offset <= start && range.offset + range.len >= start
        })
        .collect();
    candidates.sort_by_key(|range| range.offset);
    let mut cursor = start;
    let mut out = Vec::with_capacity((end - start) as usize);
    while cursor < end {
        let range = candidates
            .iter()
            .find(|range| range.offset <= cursor && range.offset + range.len > cursor)?;
        let take = (range.offset + range.len).min(end) - cursor;
        match range.kind {
            Ownership::KnownContent => {
                let from = (cursor - range.offset) as usize;
                out.extend_from_slice(&range.content[from..from + take as usize]);
            }
            Ownership::AllocationPadding => {
                out.resize(out.len() + take as usize, 0);
            }
        }
        cursor += take;
    }
    Some(out)
}

/// Insert `payload` at `offset`, letting later writes overwrite earlier ones.
///
/// The new write wins over every byte it covers, on both sides of any existing
/// segment. A write inside an existing segment splits it into a left part and
/// a right part, so the right-hand remainder survives.
fn apply_write(segments: &mut Vec<(u64, Vec<u8>)>, offset: u64, payload: &[u8]) {
    let end = offset + payload.len() as u64;
    let mut next: Vec<(u64, Vec<u8>)> = Vec::with_capacity(segments.len() + 1);
    for (seg_offset, seg_bytes) in segments.drain(..) {
        let seg_end = seg_offset + seg_bytes.len() as u64;
        if seg_end <= offset || seg_offset >= end {
            next.push((seg_offset, seg_bytes));
            continue;
        }
        if seg_offset < offset {
            next.push((
                seg_offset,
                seg_bytes[..(offset - seg_offset) as usize].to_vec(),
            ));
        }
        if seg_end > end {
            let from = (end - seg_offset) as usize;
            next.push((end, seg_bytes[from..].to_vec()));
        }
    }
    next.push((offset, payload.to_vec()));
    next.sort_by_key(|(seg_offset, _)| *seg_offset);
    *segments = next;
}

pub fn align_up(value: u64) -> u64 {
    value.div_ceil(COPY_ALIGN) * COPY_ALIGN
}

/// Apply a plan to a set of starting buffers and return the final bytes.
///
/// Copies are applied in plan order, so overlapping spans resolve to the last
/// one written, exactly as the GPU would. Starting buffers carry a prior
/// frame's content so a silently zero-filled hole is visible.
pub fn simulate(plan: &Plan, initial: &[Vec<u8>; 4]) -> [Vec<u8>; 4] {
    let mut out = initial.clone();
    for span in &plan.spans {
        let bytes = &plan.arena[span.start as usize..(span.start + span.len) as usize];
        let slot = &mut out[span.target.index()];
        let end = (span.offset + span.len) as usize;
        if slot.len() < end {
            slot.resize(end, 0);
        }
        slot[span.offset as usize..end].copy_from_slice(bytes);
    }
    out
}

/// Build a non-zero prior-frame buffer set of the given sizes.
pub fn prior_frame(sizes: [u64; 4]) -> [Vec<u8>; 4] {
    let mut out: [Vec<u8>; 4] = Default::default();
    for (index, size) in sizes.iter().enumerate() {
        out[index] = crate::input::seeded_bytes(0x5EED_0000 + index as u64, *size);
    }
    out
}

#[cfg(test)]
#[path = "span_tests.rs"]
mod tests;
