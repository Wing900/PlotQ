//! Typed views of the neutral scene file, the official oracle output and the
//! candidate output. The scene types are the executable schema; the comparator
//! treats unknown output fields as forward-compatible additions.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Input schema version accepted by this tool.
pub(crate) const SCHEMA_VERSION: u32 = 1;
/// Suite identifier shared by input, oracle and candidate files.
pub(crate) const SUITE_ID: &str = "c06-text-labels";

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SceneFile {
    pub(crate) schema_version: u32,
    pub(crate) suite_id: String,
    pub(crate) frozen: Frozen,
    pub(crate) scenes: Vec<Scene>,
    pub(crate) rejects: Vec<RejectCase>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Frozen {
    pub(crate) display_units: String,
    pub(crate) origin: String,
    pub(crate) device_pixel_ratio_applied: bool,
    pub(crate) points_to_pixels: String,
    pub(crate) label_path: String,
    pub(crate) font_manifest_path: String,
    pub(crate) font_manifest_sha256: String,
    pub(crate) font_dir: String,
    pub(crate) rcparams: RcParams,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RcParams {
    #[serde(rename = "font.family")]
    pub(crate) font_family: Vec<String>,
    #[serde(rename = "font.sans-serif")]
    pub(crate) font_sans_serif: Vec<String>,
    #[serde(rename = "axes.unicode_minus")]
    pub(crate) unicode_minus: bool,
}

impl RcParams {
    /// The single frozen rcParams block from `schema.md`.
    pub(crate) fn expected() -> Self {
        Self {
            font_family: vec!["sans-serif".to_owned()],
            font_sans_serif: vec!["DejaVu Sans".to_owned()],
            unicode_minus: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scene {
    pub(crate) id: String,
    pub(crate) role: String,
    pub(crate) text: String,
    pub(crate) style: StyleSpec,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StyleSpec {
    pub(crate) font_size_pt: f64,
    pub(crate) dpi: f64,
    pub(crate) weight: u16,
    pub(crate) italic: bool,
    pub(crate) wrap: WrapSpec,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub(crate) enum WrapSpec {
    None,
    Width { width_px: f64 },
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RejectCase {
    pub(crate) id: String,
    pub(crate) reject: String,
    pub(crate) base_scene_id: String,
    pub(crate) overrides: Vec<Override>,
    pub(crate) description: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Override {
    pub(crate) path: String,
    pub(crate) value: serde_json::Value,
}

// ---------------------------------------------------------------------------
// Oracle and candidate output types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct OracleFile {
    pub(crate) schema_version: u32,
    pub(crate) suite_id: String,
    pub(crate) generated_by: String,
    #[serde(default)]
    pub(crate) generated_at: Option<String>,
    pub(crate) identity: OracleIdentity,
    #[serde(default)]
    pub(crate) skipped_rejects: Vec<String>,
    pub(crate) scenes: Vec<LabelOutput>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct OracleIdentity {
    pub(crate) suite_id: String,
    pub(crate) scenes_sha256: String,
    pub(crate) manifest_sha256: String,
    pub(crate) reference: ReferenceIdentity,
    pub(crate) font: FontIdentity,
    pub(crate) rcparams: RcParams,
    pub(crate) source_reference: SourceReference,
    pub(crate) oracle_source_sha256: String,
    pub(crate) oracle_sources_sha256: BTreeMap<String, String>,
    pub(crate) units: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct ReferenceIdentity {
    pub(crate) python: String,
    pub(crate) python_executable: String,
    pub(crate) matplotlib_version: String,
    pub(crate) matplotlib_file: String,
    pub(crate) backend: String,
    pub(crate) numpy_version: String,
    pub(crate) freetype_version: String,
    pub(crate) freetype_build_type: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct FontIdentity {
    pub(crate) family: Vec<String>,
    pub(crate) sans_serif: Vec<String>,
    pub(crate) resolved_file: String,
    pub(crate) resolved_file_sha256: String,
    pub(crate) default_size_pt: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct SourceReference {
    pub(crate) tree: String,
    pub(crate) commit: String,
    pub(crate) describe: String,
    pub(crate) head_matches_arg: bool,
    pub(crate) dirty: bool,
    pub(crate) files_sha256: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct CandidateFile {
    pub(crate) schema_version: u32,
    pub(crate) suite_id: String,
    pub(crate) generated_by: String,
    pub(crate) identity: CandidateIdentity,
    pub(crate) scenes: Vec<LabelOutput>,
    #[serde(default)]
    pub(crate) rejections: Vec<RejectOutcome>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct CandidateIdentity {
    pub(crate) suite_id: String,
    pub(crate) scenes_sha256: String,
    pub(crate) manifest_sha256: String,
    pub(crate) implementation: Implementation,
    pub(crate) product: ProductIdentity,
    pub(crate) adapter: AdapterIdentity,
    pub(crate) lock_sha256: String,
    pub(crate) executable_sha256: String,
    pub(crate) provenance: Provenance,
    pub(crate) runtime_checks: RuntimeChecks,
    pub(crate) units: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct Provenance {
    pub(crate) product_sha256: ProvenancePair,
    pub(crate) adapter_sha256: ProvenancePair,
    pub(crate) input_sha256: ProvenancePair,
    pub(crate) lock_sha256: ProvenancePair,
    pub(crate) manifest_sha256: ProvenancePair,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct ProvenancePair {
    pub(crate) before: String,
    pub(crate) after: String,
    pub(crate) changed: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct ProductIdentity {
    pub(crate) name: String,
    pub(crate) version: String,
    #[serde(default)]
    pub(crate) git_revision: Option<String>,
    #[serde(default)]
    pub(crate) git_dirty: Option<bool>,
    pub(crate) manifest_scope: String,
    pub(crate) source_files_sha256: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct AdapterIdentity {
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) source_sha256: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct RuntimeChecks {
    pub(crate) measured_labels: u32,
    pub(crate) rejections: u32,
    #[serde(default)]
    pub(crate) shape_cache_hits: u64,
    #[serde(default)]
    pub(crate) shape_cache_misses: u64,
    #[serde(default)]
    pub(crate) shape_cache_evictions: u64,
    #[serde(default)]
    pub(crate) raster_cache_hits: u64,
    #[serde(default)]
    pub(crate) raster_cache_misses: u64,
    #[serde(default)]
    pub(crate) raster_cache_evictions: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct Implementation {
    pub(crate) name: String,
    pub(crate) revision: String,
    #[serde(default)]
    pub(crate) notes: Option<String>,
}

/// One label measurement output (shared by oracle and candidate).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct LabelOutput {
    pub(crate) id: String,
    pub(crate) status: String,
    #[serde(default)]
    pub(crate) role: Option<String>,
    #[serde(default)]
    pub(crate) text: Option<String>,
    #[serde(default)]
    pub(crate) style: Option<StyleSpec>,
    #[serde(default)]
    pub(crate) font_revision: Option<u64>,
    #[serde(default)]
    pub(crate) style_key: Option<StyleKeyOutput>,
    #[serde(default)]
    pub(crate) shape_cache_status: Option<String>,
    #[serde(default)]
    pub(crate) shaping_calls_before: Option<u64>,
    #[serde(default)]
    pub(crate) shaping_calls_after: Option<u64>,
    #[serde(default)]
    pub(crate) used_fallback: Option<bool>,
    #[serde(default)]
    pub(crate) faces: Option<Vec<u8>>,
    #[serde(default)]
    pub(crate) glyphs: Option<Vec<GlyphOutput>>,
    #[serde(default)]
    pub(crate) metrics: Option<MetricsOutput>,
    #[serde(default)]
    pub(crate) ink_bounds: Option<InkOutput>,
    /// Whether every measured font file matched its declared digest.
    #[serde(default)]
    pub(crate) face_sha_matches: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct StyleKeyOutput {
    #[serde(default)]
    pub(crate) font_revision: Option<u64>,
    pub(crate) font_size_px_bits: u64,
    pub(crate) weight: u16,
    pub(crate) italic: bool,
    pub(crate) wrap: (u8, u64),
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct GlyphOutput {
    pub(crate) face_index: u8,
    pub(crate) glyph_id: u16,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) advance_px: f64,
    pub(crate) x_bucket: String,
    pub(crate) y_bucket: String,
    #[serde(default)]
    pub(crate) ink: Option<InkOutput>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct InkOutput {
    pub(crate) min_x: f64,
    pub(crate) min_y: f64,
    pub(crate) max_x: f64,
    pub(crate) max_y: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct MetricsOutput {
    pub(crate) advance_px: f64,
    pub(crate) ascent_px: f64,
    pub(crate) descent_px: f64,
    pub(crate) line_height_px: f64,
    pub(crate) baseline_px: f64,
    pub(crate) glyph_count: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct RejectOutcome {
    pub(crate) id: String,
    pub(crate) category: String,
    #[serde(default)]
    pub(crate) detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct Issue {
    pub(crate) severity: Severity,
    pub(crate) code: String,
    pub(crate) location: String,
    pub(crate) message: String,
}

impl Issue {
    pub(crate) fn error(
        code: impl Into<String>,
        location: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Error,
            code: code.into(),
            location: location.into(),
            message: message.into(),
        }
    }

    pub(crate) fn warning(
        code: impl Into<String>,
        location: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            code: code.into(),
            location: location.into(),
            message: message.into(),
        }
    }
}
