//! Trace input: the experiment's own format, plus the product's recording.
//!
//! The experiment can plan from its own lease model, or from a trace recorded
//! by the product. A trace is authoritative: it carries the buffer identity, the
//! generation, the destination range, and the payload bytes the product
//! actually wrote. Planning from a trace removes the last modelling assumption
//! in the experiment.
//!
//! Two formats are read:
//!
//! - the experiment's own format ([`TraceFile`]), written by `--emit-trace`;
//! - the product's recording (`upload-trace-<scene>-<arm>.json`), written by
//!   `short-line-instancing --trace`. [`from_product_trace`] converts it.
//!
//! The product trace does not carry lease ranges, so the converter rebuilds
//! them from the recorded geometry: a lease is the aligned span that starts at
//! a point write and covers the run-id write of the same line. Hole ownership
//! is then derived from those leases, which is the only way the experiment can
//! claim a gap without a GPU readback.
//!
//! Recording rules for A (also in `tmp/c04-update-batching/b/notes-for-a.md`):
//! - record outside the timed endpoints, never a GPU readback inside a frame;
//! - one entry per `FrameUploads::write`, in issue order;
//! - `buffer_id` is stable per target buffer instance and `generation` bumps
//!   whenever that buffer is recreated;
//! - `payload_sha256` is the digest of the exact bytes passed to `write`;
//! - `owned` lists ranges this frame may overwrite outside its writes, with the
//!   byte source spelled out. A range that is not listed is not fillable.

use serde::{Deserialize, Serialize};

#[cfg(not(test))]
use crate::input::UNIFORM_SLOT_BYTES;
use crate::input::{POINT_ALIGN, POINT_STRIDE_BYTES, RUN_ID_STRIDE_BYTES, Target, Write};
#[cfg(test)]
use crate::input::{UNIFORM_PAYLOAD_BYTES, UNIFORM_SLOT_BYTES};

/// Digest of one payload, as recorded by the product.
///
/// The experiment stores the payload itself when it can reproduce it, and the
/// digest when it cannot. A mismatch is a hard error, so a trace can never
/// silently drive the wrong bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Payload {
    /// Exact bytes, hex encoded.
    Bytes { hex: String },
    /// Deterministic filler, so a large trace stays small.
    Seeded { seed: u64 },
    /// Only a digest is known. Planning is allowed; byte comparison is not.
    Digest { sha256: String },
}

impl Payload {
    pub fn is_comparable(&self) -> bool {
        !matches!(self, Payload::Digest { .. })
    }

    /// Seed that `Write::payload` needs to reproduce these bytes.
    ///
    /// Synthetic and digest-only payloads can provide a deterministic seed.
    /// Replay preserves `Bytes` verbatim through `Write::from_bytes`; hashing
    /// exact bytes into a seed cannot establish byte-for-byte correctness.
    pub fn seed(&self) -> u64 {
        match self {
            Payload::Seeded { seed } => *seed,
            Payload::Bytes { hex } => decode_hex(hex)
                .map(|bytes| digest_seed(&bytes))
                .unwrap_or(1),
            Payload::Digest { sha256 } => digest_seed(sha256.as_bytes()),
        }
    }
}

fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(hex.len() / 2);
    let digit = |byte: u8| -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    };
    for pair in bytes.chunks(2) {
        out.push(digit(pair[0])? << 4 | digit(pair[1])?);
    }
    Some(out)
}

/// One recorded upload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceWrite {
    /// Issue order inside the frame. Must be strictly increasing.
    pub seq: u64,
    pub target: Target,
    /// Stable identity of the target buffer instance.
    pub buffer_id: u64,
    /// Bumped whenever the product recreates that buffer.
    pub generation: u64,
    pub offset: u64,
    pub len: u64,
    /// Lease range this write belongs to, when it belongs to one.
    #[serde(default)]
    pub lease: Option<LeaseRange>,
    pub payload: Payload,
}

/// Arena lease that produced a write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseRange {
    /// First point index.
    pub point_offset: u64,
    /// Reserved points.
    pub point_capacity: u64,
    /// Uniform slot index, when the write is a uniform upload.
    #[serde(default)]
    pub uniform_slot: Option<u32>,
}

/// A range the frame may overwrite outside its writes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceOwned {
    pub target: Target,
    pub offset: u64,
    pub len: u64,
    /// Where the bytes come from. `prior_frame` means the caller supplies the
    /// buffer's current content; `zero` means the range is known zero.
    pub source: OwnedSource,
}

/// Byte source for an owned range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnedSource {
    /// The buffer already holds these bytes and they must survive the copy.
    PriorFrame,
    /// The range is reserved by this frame and known zero.
    Zero,
}

/// One frame's trace.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameTrace {
    pub frame_id: u64,
    /// Target buffer capacities at record time.
    pub capacities: [u64; 4],
    pub writes: Vec<TraceWrite>,
    #[serde(default)]
    pub owned: Vec<TraceOwned>,
}

/// A whole recording session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceFile {
    pub product_head: String,
    pub upload_mod_sha256: String,
    pub adapter: String,
    pub frames: Vec<FrameTrace>,
}

impl TraceFile {
    /// Parse either format: the experiment's own, or the product's recording.
    ///
    /// The product format is a single frame with `entries`; the experiment's
    /// format has `frames`. Detection is by document shape, so a caller never
    /// has to say which one it holds.
    pub fn parse_any(json: &str) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|error| format!("trace parse failed: {error}"))?;
        if value.get("frames").is_some() {
            serde_json::from_value(value).map_err(|error| format!("trace parse failed: {error}"))
        } else if value.get("entries").is_some() {
            from_product_trace(&value)
        } else {
            Err("trace has neither `frames` nor `entries`".to_string())
        }
    }
}

/// A frame trace validated and converted into the experiment's write list.
#[derive(Debug, Clone)]
pub struct PreparedTrace {
    pub frame_id: u64,
    pub capacities: [u64; 4],
    pub writes: Vec<Write>,
    /// Owned ranges with their bytes resolved, ready for `plan_u2`.
    pub owned: Vec<(Target, u64, Vec<u8>)>,
    /// False when any payload was digest-only, so byte comparison is skipped.
    pub comparable: bool,
}

impl FrameTrace {
    /// Validate ordering and alignment, then resolve payloads.
    pub fn prepare(&self) -> Result<PreparedTrace, String> {
        let mut last_seq = None;
        let mut writes = Vec::with_capacity(self.writes.len());
        let mut comparable = true;
        let mut targets = [None; 4];
        for entry in &self.writes {
            let identity = (entry.buffer_id, entry.generation);
            let known = &mut targets[entry.target.index()];
            if known.is_some_and(|value| value != identity) {
                return Err("multiple buffer identities share one target category; split the trace before replay".into());
            }
            *known = Some(identity);
            if entry
                .offset
                .checked_add(entry.len)
                .is_none_or(|end| end > self.capacities[entry.target.index()])
            {
                return Err(format!(
                    "write {} exceeds recorded target capacity",
                    entry.seq
                ));
            }
            if let Some(previous) = last_seq
                && entry.seq <= previous
            {
                return Err(format!(
                    "frame {}: seq {} does not follow {}",
                    self.frame_id, entry.seq, previous
                ));
            }
            last_seq = Some(entry.seq);
            if entry.offset % crate::span::COPY_ALIGN != 0
                || entry.len % crate::span::COPY_ALIGN != 0
            {
                return Err(format!(
                    "frame {}: write {} is not {}-aligned",
                    self.frame_id,
                    entry.seq,
                    crate::span::COPY_ALIGN
                ));
            }
            if !entry.payload.is_comparable() {
                comparable = false;
            }
            let write = match &entry.payload {
                Payload::Bytes { hex } => {
                    let bytes = decode_hex(hex)
                        .ok_or_else(|| format!("write {} has invalid payload hex", entry.seq))?;
                    if bytes.len() as u64 != entry.len {
                        return Err(format!(
                            "write {} payload length differs from its recorded length",
                            entry.seq
                        ));
                    }
                    Write::from_bytes(entry.target, entry.offset, bytes)
                }
                _ => Write::new(entry.target, entry.offset, entry.len, entry.payload.seed()),
            };
            writes.push(write);
        }

        let mut owned = Vec::with_capacity(self.owned.len());
        for range in &self.owned {
            let bytes = match range.source {
                OwnedSource::Zero => vec![0u8; range.len as usize],
                OwnedSource::PriorFrame => {
                    comparable = false;
                    Vec::new()
                }
            };
            owned.push((range.target, range.offset, bytes));
        }

        Ok(PreparedTrace {
            frame_id: self.frame_id,
            capacities: self.capacities,
            writes,
            owned,
            comparable,
        })
    }
}

/// The product's recording of one frame.
///
/// Field names and the `source` strings come from
/// `experiments/2026-11-13-short-line-instancing/src/main.rs::write_upload_trace`.
#[derive(Debug, Deserialize)]
struct ProductTrace {
    #[serde(default)]
    scene: String,
    #[serde(default)]
    arm: String,
    entries: Vec<ProductEntry>,
}

/// One entry of the product's recording.
#[derive(Debug, Deserialize)]
struct ProductEntry {
    #[serde(default)]
    sequence: u64,
    target_id: u64,
    #[serde(default)]
    generation: u64,
    offset: u64,
    len: u64,
    #[serde(default)]
    capacity: u64,
    source: String,
    #[serde(default)]
    payload_hex: String,
}

/// Convert the product's recording into the experiment's trace format.
///
/// The product does not record lease ranges, so they are rebuilt from the
/// recorded geometry. Hole ownership is derived from the same leases: a lease
/// tail belongs to the line that holds the lease, so covering it is legal and
/// its bytes are the prior frame's content.
///
/// Entries whose `source` the experiment does not model are skipped and
/// counted, because a source outside the four shared buffers has no target
/// buffer to plan against.
pub fn from_product_trace(value: &serde_json::Value) -> Result<TraceFile, String> {
    let product: ProductTrace = serde_json::from_value(value.clone())
        .map_err(|error| format!("product trace parse failed: {error}"))?;
    let mut writes = Vec::with_capacity(product.entries.len());
    let mut capacities = [0u64; 4];
    let mut skipped = Vec::new();

    for entry in &product.entries {
        let Some(target) = product_target(&entry.source) else {
            skipped.push(entry.source.clone());
            continue;
        };
        if entry.len == 0 {
            continue;
        }
        if entry.payload_hex.is_empty() {
            return Err(format!(
                "entry {}: source {} carries no payload bytes",
                entry.sequence, entry.source
            ));
        }
        capacities[target.index()] = capacities[target.index()].max(entry.capacity);
        writes.push(TraceWrite {
            seq: entry.sequence,
            target,
            buffer_id: entry.target_id,
            generation: entry.generation,
            offset: entry.offset,
            len: entry.len,
            lease: None,
            payload: Payload::Bytes {
                hex: entry.payload_hex.clone(),
            },
        });
    }

    if writes.is_empty() {
        return Err("product trace has no modelled writes".to_string());
    }

    let leases = rebuild_leases(&writes);
    for write in writes.iter_mut() {
        write.lease = leases.iter().find_map(|lease| {
            let (start, capacity) = lease_bytes(write.target, *lease)?;
            (write.offset >= start && write.offset < start + capacity).then_some(*lease)
        });
    }

    let owned = lease_tail_ownership(&writes, &leases);
    let mut notes = Vec::new();
    if !skipped.is_empty() {
        skipped.sort_unstable();
        skipped.dedup();
        notes.push(format!(
            "skipped unmodelled sources: {}",
            skipped.join(", ")
        ));
    }

    Ok(TraceFile {
        product_head: format!("product-trace:{}:{}", product.scene, product.arm),
        upload_mod_sha256: "product-trace".to_string(),
        adapter: format!("product-trace ({})", notes.join("; ")),
        frames: vec![FrameTrace {
            frame_id: 0,
            capacities,
            writes,
            owned,
        }],
    })
}

/// Map a product `UploadSource` name onto an experiment target buffer.
fn product_target(source: &str) -> Option<Target> {
    match source {
        "arena_points" => Some(Target::Points),
        "arena_run_ids" => Some(Target::RunIds),
        "uniform" => Some(Target::Uniforms),
        "instance_descriptors" => Some(Target::Descriptors),
        _ => None,
    }
}

/// Rebuild the arena leases the product used but did not record.
///
/// A lease is identified by its point write: the point index is aligned down to
/// `POINT_ALIGN`, and the capacity is the smallest aligned span that also
/// covers the run-id write of the same line. A point write without a matching
/// run-id write yields no lease, so its tail is never claimed.
fn rebuild_leases(writes: &[TraceWrite]) -> Vec<LeaseRange> {
    let point_offsets: Vec<u64> = writes
        .iter()
        .filter(|write| write.target == Target::Points)
        .map(|write| write.offset / POINT_STRIDE_BYTES)
        .collect();
    let run_offsets: Vec<u64> = writes
        .iter()
        .filter(|write| write.target == Target::RunIds)
        .map(|write| write.offset / RUN_ID_STRIDE_BYTES)
        .collect();

    let mut leases: Vec<LeaseRange> = Vec::with_capacity(point_offsets.len());
    for point_index in point_offsets {
        let base = point_index - point_index % POINT_ALIGN;
        let capacity = (point_index - base + 1).next_multiple_of(POINT_ALIGN);
        let run_present = run_offsets
            .iter()
            .any(|run| *run >= base && *run < base + capacity);
        if !run_present {
            continue;
        }
        leases.push(LeaseRange {
            point_offset: base,
            point_capacity: capacity,
            uniform_slot: None,
        });
    }
    leases.sort_unstable_by_key(|lease| lease.point_offset);
    leases.dedup_by_key(|lease| lease.point_offset);
    leases
}

/// Byte range one lease reserves in `target`, or `None` for buffers without
/// per-line leases.
fn lease_bytes(target: Target, lease: LeaseRange) -> Option<(u64, u64)> {
    match target {
        Target::Points => Some((
            lease.point_offset * POINT_STRIDE_BYTES,
            lease.point_capacity * POINT_STRIDE_BYTES,
        )),
        Target::RunIds => Some((
            lease.point_offset * RUN_ID_STRIDE_BYTES,
            lease.point_capacity * RUN_ID_STRIDE_BYTES,
        )),
        _ => None,
    }
}

/// Lease tails this frame owns, with the bytes they already hold.
///
/// The tail of a lease is padding the line reserved for itself, so covering it
/// is legal. Its bytes are the prior frame's content: the product trace does
/// not carry them, so the range is declared `prior_frame` and the caller
/// supplies the buffer. Declaring it as zero would change the image.
fn lease_tail_ownership(writes: &[TraceWrite], leases: &[LeaseRange]) -> Vec<TraceOwned> {
    let mut owned = Vec::new();
    for lease in leases {
        for target in [Target::Points, Target::RunIds] {
            let Some((start, capacity)) = lease_bytes(target, *lease) else {
                continue;
            };
            let payload_end = writes
                .iter()
                .filter(|write| write.target == target)
                .filter(|write| write.offset >= start && write.offset < start + capacity)
                .map(|write| write.offset + write.len)
                .max();
            let Some(payload_end) = payload_end else {
                continue;
            };
            let end = start + capacity;
            if end <= payload_end {
                continue;
            }
            owned.push(TraceOwned {
                target,
                offset: payload_end,
                len: end - payload_end,
                source: OwnedSource::PriorFrame,
            });
        }
    }
    owned
}

/// Lease that produced a write, when one can be identified.
fn lease_of(scene: &crate::input::SceneSpec, write: &Write) -> Option<LeaseRange> {
    let leases = crate::input::leases_for(scene);
    leases
        .iter()
        .find(|lease| {
            let start = match write.target {
                Target::Points => lease.point_offset * POINT_STRIDE_BYTES,
                Target::RunIds => lease.point_offset * RUN_ID_STRIDE_BYTES,
                Target::Uniforms => u64::from(lease.uniform_slot) * UNIFORM_SLOT_BYTES,
                Target::Descriptors => return false,
            };
            write.offset >= start
                && write.offset
                    < start + UNIFORM_SLOT_BYTES.max(lease.point_capacity * POINT_STRIDE_BYTES)
        })
        .map(|lease| LeaseRange {
            point_offset: lease.point_offset,
            point_capacity: lease.point_capacity,
            uniform_slot: Some(lease.uniform_slot),
        })
}

/// Stable seed derived from payload bytes, so `Write::payload` reproduces them.
fn digest_seed(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash | 1
}

/// Build a synthetic trace that exercises the same shape as a real one.
///
/// Used by the tests and by `--emit-trace`, so the loader is proven before A's
/// recording arrives. It declares no owned range, so the optimistic padding
/// claim stays out of the default and A's real trace has to state it explicitly.
/// The lease ranges are recorded so the owned-range shape is visible.
pub fn synthetic_trace(scene: &crate::input::SceneSpec, frame: u64) -> TraceFile {
    let writes = crate::input::frame_writes(scene, frame);
    let trace_writes: Vec<TraceWrite> = writes
        .iter()
        .enumerate()
        .map(|(index, write)| TraceWrite {
            seq: index as u64,
            target: write.target,
            buffer_id: write.target.index() as u64,
            generation: 0,
            offset: write.offset,
            len: write.len,
            lease: lease_of(scene, write),
            payload: Payload::Seeded { seed: write.seed },
        })
        .collect();
    TraceFile {
        product_head: "synthetic".to_string(),
        upload_mod_sha256: "synthetic".to_string(),
        adapter: "synthetic".to_string(),
        frames: vec![FrameTrace {
            frame_id: frame,
            capacities: [
                crate::input::buffer_size(Target::Points, scene),
                crate::input::buffer_size(Target::RunIds, scene),
                crate::input::buffer_size(Target::Uniforms, scene),
                crate::input::buffer_size(Target::Descriptors, scene),
            ],
            writes: trace_writes,
            owned: Vec::new(),
        }],
    }
}

/// Build the product's recording shape for a synthetic frame.
///
/// This is the fixture the converter tests use, and it mirrors what A's driver
/// writes: one entry per write, a `source` string, and hex payload bytes.
#[cfg(test)]
pub fn synthetic_product_trace(scene: &crate::input::SceneSpec, frame: u64) -> serde_json::Value {
    let writes = crate::input::frame_writes(scene, frame);
    let entries: Vec<serde_json::Value> = writes
        .iter()
        .enumerate()
        .map(|(index, write)| {
            let source = match write.target {
                Target::Points => "arena_points",
                Target::RunIds => "arena_run_ids",
                Target::Uniforms => "uniform",
                Target::Descriptors => "instance_descriptors",
            };
            serde_json::json!({
                "sequence": index,
                "target_id": write.target.index() + 1,
                "generation": 0,
                "offset": write.offset,
                "len": write.len,
                "capacity": crate::input::buffer_size(write.target, scene),
                "source": source,
                "payload_sha256": "",
                "payload_hex": hex(&write.payload()),
            })
        })
        .collect();
    serde_json::json!({
        "scene": scene.name(),
        "arm": "c0-instanced",
        "alternate": false,
        "writes": entries.len(),
        "total_bytes": writes.iter().map(|write| write.len).sum::<u64>(),
        "entries": entries,
    })
}

#[cfg(test)]
fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Uniform slot bytes this frame does not own.
///
/// A uniform slot is `UNIFORM_SLOT_BYTES` wide and the product writes
/// `UNIFORM_PAYLOAD_BYTES` of it, so the trailing bytes belong to whichever
/// frame wrote them last. The product trace carries only the payload, so the
/// interior stays unowned and splits a merged uniform range.
#[cfg(test)]
pub const UNIFORM_INTERIOR_BYTES: u64 = UNIFORM_SLOT_BYTES - UNIFORM_PAYLOAD_BYTES;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{Layout, LeaseLayout, SceneSpec, UpdateMode};

    fn scene() -> SceneSpec {
        SceneSpec {
            lines: 32,
            mode: UpdateMode::Dense,
            layout: Layout::Sequential,
            leases: LeaseLayout::Contiguous,
        }
    }

    #[test]
    fn hex_decodes() {
        assert_eq!(decode_hex("00ff10"), Some(vec![0x00, 0xff, 0x10]));
        assert_eq!(decode_hex("0"), None);
        assert_eq!(decode_hex("zz"), None);
    }

    #[test]
    fn synthetic_trace_round_trips_through_json() {
        let trace = synthetic_trace(&scene(), 0);
        let json = serde_json::to_string(&trace).expect("serialize");
        let parsed = TraceFile::parse_any(&json).expect("parse");
        assert_eq!(parsed.frames.len(), 1);
        assert_eq!(parsed.frames[0].writes.len(), trace.frames[0].writes.len());
    }

    #[test]
    fn prepared_trace_matches_direct_writes() {
        let scene = scene();
        let trace = synthetic_trace(&scene, 0);
        let prepared = trace.frames[0].prepare().expect("prepare");
        let direct = crate::input::frame_writes(&scene, 0);
        assert_eq!(prepared.writes.len(), direct.len());
        for (from_trace, from_input) in prepared.writes.iter().zip(direct.iter()) {
            assert_eq!(from_trace.target, from_input.target);
            assert_eq!(from_trace.offset, from_input.offset);
            assert_eq!(from_trace.len, from_input.len);
        }
        assert!(prepared.comparable);
    }

    #[test]
    fn out_of_order_seq_is_rejected() {
        let mut trace = synthetic_trace(&scene(), 0);
        trace.frames[0].writes[1].seq = 0;
        assert!(trace.frames[0].prepare().is_err());
    }

    #[test]
    fn unaligned_write_is_rejected() {
        let mut trace = synthetic_trace(&scene(), 0);
        trace.frames[0].writes[0].offset = 2;
        assert!(trace.frames[0].prepare().is_err());
    }

    #[test]
    fn digest_only_payload_disables_comparison() {
        let mut trace = synthetic_trace(&scene(), 0);
        trace.frames[0].writes[0].payload = Payload::Digest {
            sha256: "0".repeat(64),
        };
        let prepared = trace.frames[0].prepare().expect("prepare");
        assert!(!prepared.comparable);
    }

    #[test]
    fn prior_frame_ownership_disables_comparison() {
        let mut trace = synthetic_trace(&scene(), 0);
        trace.frames[0].owned.push(TraceOwned {
            target: Target::Points,
            offset: 0,
            len: 16,
            source: OwnedSource::PriorFrame,
        });
        let prepared = trace.frames[0].prepare().expect("prepare");
        assert!(!prepared.comparable);
    }

    #[test]
    fn zero_ownership_resolves_to_zero_bytes() {
        let mut trace = synthetic_trace(&scene(), 0);
        trace.frames[0].owned.push(TraceOwned {
            target: Target::Points,
            offset: 16,
            len: 16,
            source: OwnedSource::Zero,
        });
        let prepared = trace.frames[0].prepare().expect("prepare");
        assert_eq!(prepared.owned[0].2, vec![0u8; 16]);
        assert!(prepared.comparable);
    }

    #[test]
    fn hex_payload_resolves_to_its_bytes() {
        let mut trace = synthetic_trace(&scene(), 0);
        trace.frames[0].writes[0].len = 4;
        trace.frames[0].writes[0].payload = Payload::Bytes {
            hex: "deadbeef".to_string(),
        };
        let prepared = trace.frames[0].prepare().expect("prepare");
        assert!(prepared.comparable);
    }

    #[test]
    fn product_sources_map_to_targets() {
        assert_eq!(product_target("arena_points"), Some(Target::Points));
        assert_eq!(product_target("arena_run_ids"), Some(Target::RunIds));
        assert_eq!(product_target("uniform"), Some(Target::Uniforms));
        assert_eq!(
            product_target("instance_descriptors"),
            Some(Target::Descriptors)
        );
        assert_eq!(product_target("line_points"), None);
        assert_eq!(product_target("compute"), None);
    }

    #[test]
    fn product_trace_converts_to_the_same_write_list() {
        let scene = scene();
        let value = synthetic_product_trace(&scene, 0);
        let trace = from_product_trace(&value).expect("convert");
        let prepared = trace.frames[0].prepare().expect("prepare");
        let direct = crate::input::frame_writes(&scene, 0);
        assert_eq!(prepared.writes.len(), direct.len());
        for (from_trace, from_input) in prepared.writes.iter().zip(direct.iter()) {
            assert_eq!(from_trace.target, from_input.target);
            assert_eq!(from_trace.offset, from_input.offset);
            assert_eq!(from_trace.len, from_input.len);
        }
    }

    #[test]
    fn product_trace_capacities_come_from_the_entries() {
        let scene = scene();
        let value = synthetic_product_trace(&scene, 0);
        let trace = from_product_trace(&value).expect("convert");
        assert_eq!(
            trace.frames[0].capacities[Target::Points.index()],
            crate::input::buffer_size(Target::Points, &scene)
        );
        assert_eq!(
            trace.frames[0].capacities[Target::Descriptors.index()],
            crate::input::buffer_size(Target::Descriptors, &scene)
        );
    }

    #[test]
    fn rebuilt_leases_match_the_lease_model() {
        let scene = scene();
        let value = synthetic_product_trace(&scene, 0);
        let trace = from_product_trace(&value).expect("convert");
        let model = crate::input::leases_for(&scene);
        let rebuilt: Vec<(u64, u64)> = trace.frames[0]
            .writes
            .iter()
            .filter_map(|write| write.lease)
            .map(|lease| (lease.point_offset, lease.point_capacity))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let expected: Vec<(u64, u64)> = model
            .iter()
            .map(|lease| (lease.point_offset, lease.point_capacity))
            .collect();
        assert_eq!(rebuilt, expected);
    }

    #[test]
    fn lease_tails_are_declared_as_prior_frame() {
        let scene = scene();
        let value = synthetic_product_trace(&scene, 0);
        let trace = from_product_trace(&value).expect("convert");
        let owned = &trace.frames[0].owned;
        assert!(!owned.is_empty());
        assert!(
            owned
                .iter()
                .all(|range| range.source == OwnedSource::PriorFrame)
        );
        let points: u64 = owned
            .iter()
            .filter(|range| range.target == Target::Points)
            .map(|range| range.len)
            .sum();
        assert_eq!(points, scene.lines as u64 * 16);
        let run_ids: u64 = owned
            .iter()
            .filter(|range| range.target == Target::RunIds)
            .map(|range| range.len)
            .sum();
        assert_eq!(run_ids, scene.lines as u64 * 8);
    }

    #[test]
    fn uniform_interior_stays_unowned() {
        let scene = scene();
        let value = synthetic_product_trace(&scene, 0);
        let trace = from_product_trace(&value).expect("convert");
        assert!(
            trace.frames[0]
                .owned
                .iter()
                .all(|range| range.target != Target::Uniforms)
        );
        assert_eq!(UNIFORM_INTERIOR_BYTES, 176);
    }

    #[test]
    fn unmodelled_source_is_skipped() {
        let scene = scene();
        let mut value = synthetic_product_trace(&scene, 0);
        let entries = value["entries"].as_array_mut().expect("entries");
        let sequence = entries.len();
        entries.push(serde_json::json!({
            "sequence": sequence,
            "target_id": 9,
            "generation": 0,
            "offset": 0,
            "len": 4,
            "capacity": 16,
            "source": "compute",
            "payload_sha256": "",
            "payload_hex": "00000000",
        }));
        let trace = from_product_trace(&value).expect("convert");
        let direct = crate::input::frame_writes(&scene, 0);
        assert_eq!(trace.frames[0].writes.len(), direct.len());
    }

    #[test]
    fn parse_any_detects_both_formats() {
        let scene = scene();
        let own = serde_json::to_string(&synthetic_trace(&scene, 0)).expect("serialize");
        assert_eq!(TraceFile::parse_any(&own).expect("own").frames.len(), 1);
        let product = synthetic_product_trace(&scene, 0).to_string();
        assert_eq!(
            TraceFile::parse_any(&product)
                .expect("product")
                .frames
                .len(),
            1
        );
        assert!(TraceFile::parse_any("{}").is_err());
    }
}
