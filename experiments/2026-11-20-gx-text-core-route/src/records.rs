//! JSONL records: one schema, one writer, no dropped rows.
//!
//! Every experiment writes through here so the audit script can read one shape.
//! A field the run did not observe is `null`, never `0`: a zero means "measured
//! zero", and conflating the two is how a missing measurement becomes a
//! performance claim.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Schema version of every record this crate writes.
pub const SCHEMA_VERSION: u32 = 1;

/// One performance sample: one frame of one arm in one pair.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerfRecord {
    pub schema_version: u32,
    pub run_id: String,
    pub source_fingerprint: String,
    /// `oracle`, `indirect`, `capacity`, `updates`, `lifecycle`, `product`.
    pub experiment: String,
    /// `b0`..`b5`, `n5`, or an experiment-specific scene name.
    pub scene: String,
    /// `product-resident`, `product-t3`, `prototype-expanded`,
    /// `prototype-indirect`.
    pub arm: String,
    pub pair: usize,
    /// `ab` or `ba`: which arm ran first in this pair.
    pub order: String,
    pub frame: u32,
    pub seed: u64,
    pub input_hash: String,
    pub labels: usize,
    pub glyphs: usize,
    pub unique_families: Option<usize>,
    pub changed_labels: usize,
    pub changed_glyphs: usize,
    /// Frame input construction through `queue.submit` returning.
    pub cpu_us: Option<f64>,
    /// Same start through the frame's confirmed GPU completion.
    pub completion_us: Option<f64>,
    /// Render-pass GPU time from timestamp queries, when supported.
    pub gpu_render_us: Option<f64>,
    /// Upload + render GPU time from timestamp queries, when supported.
    pub gpu_total_us: Option<f64>,
    /// Any GPU timing that could not be taken, and why.
    pub gpu_unsupported_reason: Option<String>,
    /// CPU phases, all optional so an arm that has no phase split writes null.
    pub build_us: Option<f64>,
    pub measure_us: Option<f64>,
    pub format_us: Option<f64>,
    pub cpu_state_us: Option<f64>,
    pub instance_build_us: Option<f64>,
    pub prepare_us: Option<f64>,
    pub upload_prepare_us: Option<f64>,
    pub encode_us: Option<f64>,
    pub submit_us: Option<f64>,
    /// Instance rows whose bytes changed this frame, counted at the build entry.
    pub instance_rebuilds: Option<u64>,
    pub instance_upload_bytes: Option<u64>,
    pub label_upload_bytes: Option<u64>,
    pub descriptor_upload_bytes: Option<u64>,
    pub order_upload_bytes: Option<u64>,
    pub mask_upload_bytes: Option<u64>,
    pub upload_calls: Option<u64>,
    /// Dirty ranges coalesced into uploads this frame.
    pub dirty_ranges: Option<u64>,
    /// Bytes the arm's buffers occupy.
    pub effective_bytes: Option<u64>,
    pub capacity_rows: Option<u64>,
    pub atlas_budget_bytes: Option<u64>,
    pub atlas_used_bytes: Option<u64>,
    pub atlas_evictions: Option<u64>,
    pub atlas_grows: Option<u64>,
    pub in_flight: Option<usize>,
    /// Set when the arm could not take a field: a capability statement, not a
    /// measurement, and the audit checks it is used that way.
    pub note: Option<String>,
}

impl PerfRecord {
    /// A record with every unobserved field explicitly `null`.
    pub fn skeleton(
        run_id: &str,
        source_fingerprint: &str,
        experiment: &str,
        scene: &str,
        arm: &str,
        pair: usize,
        order: &str,
        frame: u32,
    ) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            run_id: run_id.to_string(),
            source_fingerprint: source_fingerprint.to_string(),
            experiment: experiment.to_string(),
            scene: scene.to_string(),
            arm: arm.to_string(),
            pair,
            order: order.to_string(),
            frame,
            seed: crate::config::SEED,
            input_hash: String::new(),
            labels: 0,
            glyphs: 0,
            unique_families: None,
            changed_labels: 0,
            changed_glyphs: 0,
            cpu_us: None,
            completion_us: None,
            gpu_render_us: None,
            gpu_total_us: None,
            gpu_unsupported_reason: None,
            build_us: None,
            measure_us: None,
            format_us: None,
            cpu_state_us: None,
            instance_build_us: None,
            prepare_us: None,
            upload_prepare_us: None,
            encode_us: None,
            submit_us: None,
            instance_rebuilds: None,
            instance_upload_bytes: None,
            label_upload_bytes: None,
            descriptor_upload_bytes: None,
            order_upload_bytes: None,
            mask_upload_bytes: None,
            upload_calls: None,
            dirty_ranges: None,
            effective_bytes: None,
            capacity_rows: None,
            atlas_budget_bytes: None,
            atlas_used_bytes: None,
            atlas_evictions: None,
            atlas_grows: None,
            in_flight: None,
            note: None,
        }
    }
}

/// One oracle row: either a numeric comparison or a named failure.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleRecord {
    pub schema_version: u32,
    pub run_id: String,
    pub kind: String,
    /// `cpu` or the GPU implementation name (`wgsl-fma`, `wgsl-mul-add`).
    pub implementation: String,
    pub index: u64,
    /// Raw `f32` bits of every input, so a disagreement is exactly reproducible.
    pub glyph_x_bits: u32,
    pub glyph_y_bits: u32,
    pub x_offset_bits: u32,
    pub y_offset_bits: u32,
    pub font_size_bits: u32,
    pub scale_bits: u32,
    pub origin_x_bits: u32,
    pub origin_y_bits: u32,
    pub cpu_x: i32,
    pub cpu_y: i32,
    pub cpu_x_bin: u32,
    pub cpu_y_bin: u32,
    pub gpu_x: i32,
    pub gpu_y: i32,
    pub gpu_x_bin: u32,
    pub gpu_y_bin: u32,
    pub agrees: bool,
    pub note: Option<String>,
}

/// One capacity observation: a phase count against one input class.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapacityRecord {
    pub schema_version: u32,
    pub run_id: String,
    pub source_fingerprint: String,
    pub input_class: String,
    pub phase_mode: String,
    pub phases: u32,
    pub labels: usize,
    pub glyph_instances: usize,
    /// Distinct full family keys, the `U` of the analysis.
    pub unique_families: usize,
    /// Distinct layout strings, observed only.
    pub unique_layouts: usize,
    pub inserted: u64,
    pub evicted: u64,
    pub refused: u64,
    pub blocked_evictions: u64,
    pub grows: u64,
    pub bitmap_pixels: u64,
    pub atlas_pixels: u64,
    pub occupancy_ppm: u64,
    pub budget_bytes: u64,
    pub peak_resident_bytes: u64,
    pub blank_glyphs: u64,
    pub color_glyphs_unsupported: u64,
    pub missing_glyphs: u64,
    pub warmup_pixels_uploaded: u64,
    /// Per-frame resident bytes during the C4 alternation, if this row has one.
    pub alternation_frames: Option<u32>,
    pub steady_state_evictions_per_frame: Option<f64>,
    pub note: Option<String>,
}

/// Append-only JSONL writer. A write failure is returned, never swallowed.
pub struct Recorder {
    path: PathBuf,
    file: std::fs::File,
    rows: u64,
}

impl Recorder {
    /// Open (or create) a JSONL file for appending.
    pub fn open(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        Ok(Self {
            path,
            file,
            rows: 0,
        })
    }

    /// Write one record as a single line.
    pub fn write<T: Serialize>(&mut self, record: &T) -> std::io::Result<()> {
        let line = serde_json::to_string(record).map_err(std::io::Error::other)?;
        self.file.write_all(line.as_bytes())?;
        self.file.write_all(b"\n")?;
        self.rows += 1;
        Ok(())
    }

    /// Rows written so far.
    pub fn rows(&self) -> u64 {
        self.rows
    }

    /// Path this recorder appends to.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Flush to disk. Called before any timing-adjacent work resumes.
    pub fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

/// SHA-256 of a file's bytes, as lowercase hex.
pub fn sha256_file(path: impl AsRef<Path>) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(sha256_bytes(&bytes))
}

/// SHA-256 of a byte slice, as lowercase hex.
pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// Key for the input hash: everything that changes a pixel of the frame.
///
/// Text, style, position, colour, clip, turn, painter order and target size all
/// enter the hash. A hash over positions and text alone would report two
/// different images as the same input.
pub fn input_hash(
    entries: impl IntoIterator<Item = InputEntry>,
    target: (u32, u32),
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(target.0.to_le_bytes());
    hasher.update(target.1.to_le_bytes());
    for entry in entries {
        hasher.update(entry.text.as_bytes());
        hasher.update(b"\0");
        hasher.update(entry.font_size_pt.to_bits().to_le_bytes());
        hasher.update(entry.dpi.to_bits().to_le_bytes());
        hasher.update(entry.weight.to_le_bytes());
        hasher.update([u8::from(entry.italic)]);
        hasher.update(entry.pen_x.to_bits().to_le_bytes());
        hasher.update(entry.baseline_y.to_bits().to_le_bytes());
        hasher.update(entry.color);
        match entry.clip {
            Some(clip) => {
                hasher.update([1u8]);
                for value in clip {
                    hasher.update(value.to_bits().to_le_bytes());
                }
            }
            None => hasher.update([0u8]),
        }
        hasher.update([entry.turn]);
        hasher.update(entry.painter_rank.to_le_bytes());
    }
    format!("{:x}", hasher.finalize())
}

/// One label as it enters the input hash.
#[derive(Debug, Clone)]
pub struct InputEntry {
    pub text: String,
    pub font_size_pt: f64,
    pub dpi: f64,
    pub weight: u16,
    pub italic: bool,
    pub pen_x: f64,
    pub baseline_y: f64,
    pub color: [u8; 4],
    pub clip: Option<[f64; 4]>,
    pub turn: u8,
    pub painter_rank: u32,
}
