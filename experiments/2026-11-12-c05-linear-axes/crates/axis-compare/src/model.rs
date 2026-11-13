//! Typed views of the neutral scene file, the official oracle output and the
//! candidate output. The scene types are the executable schema; the comparator
//! treats unknown output fields as forward-compatible additions.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Input schema version accepted by this tool.
pub(crate) const SCHEMA_VERSION: u32 = 1;
/// Suite identifier shared by input, oracle and candidate files.
pub(crate) const SUITE_ID: &str = "c05-linear-axes";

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
    pub(crate) x_axis_direction: String,
    pub(crate) y_axis_direction: String,
    pub(crate) device_pixel_ratio_applied: bool,
    pub(crate) points_to_pixels: String,
    pub(crate) axes_rect_convention: String,
    pub(crate) spine_sides: Vec<String>,
    pub(crate) spine_position: String,
    pub(crate) major_tick_sides: Vec<String>,
    pub(crate) major_label_sides: Vec<String>,
    pub(crate) minor_ticks: String,
    pub(crate) grid: String,
    pub(crate) rcparams: RcParams,
    pub(crate) locator: LocatorDefaults,
    pub(crate) formatter: FormatterDefaults,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RcParams {
    #[serde(rename = "axes.unicode_minus")]
    pub(crate) unicode_minus: bool,
    #[serde(rename = "axes.formatter.useoffset")]
    pub(crate) formatter_useoffset: bool,
    #[serde(rename = "axes.formatter.limits")]
    pub(crate) formatter_limits: [i32; 2],
    #[serde(rename = "axes.formatter.offset_threshold")]
    pub(crate) formatter_offset_threshold: u32,
    #[serde(rename = "axes.formatter.use_locale")]
    pub(crate) formatter_use_locale: bool,
    #[serde(rename = "axes.formatter.use_mathtext")]
    pub(crate) formatter_use_mathtext: bool,
    #[serde(rename = "text.usetex")]
    pub(crate) text_usetex: bool,
    #[serde(rename = "axes.autolimit_mode")]
    pub(crate) autolimit_mode: String,
    #[serde(rename = "axes.grid")]
    pub(crate) grid: bool,
    #[serde(rename = "axes.linewidth")]
    pub(crate) axes_linewidth: f64,
    #[serde(rename = "axes.spines.bottom")]
    pub(crate) spine_bottom: bool,
    #[serde(rename = "axes.spines.top")]
    pub(crate) spine_top: bool,
    #[serde(rename = "axes.spines.left")]
    pub(crate) spine_left: bool,
    #[serde(rename = "axes.spines.right")]
    pub(crate) spine_right: bool,
    #[serde(rename = "xtick.alignment")]
    pub(crate) xtick_alignment: String,
    #[serde(rename = "ytick.alignment")]
    pub(crate) ytick_alignment: String,
    #[serde(rename = "font.family")]
    pub(crate) font_family: Vec<String>,
    #[serde(rename = "font.sans-serif")]
    pub(crate) font_sans_serif: Vec<String>,
    #[serde(rename = "font.size")]
    pub(crate) font_size: f64,
}

impl RcParams {
    /// The single frozen rcParams block from `schema.md`.
    pub(crate) fn expected() -> Self {
        Self {
            unicode_minus: true,
            formatter_useoffset: true,
            formatter_limits: [-5, 6],
            formatter_offset_threshold: 4,
            formatter_use_locale: false,
            formatter_use_mathtext: false,
            text_usetex: false,
            autolimit_mode: "data".to_owned(),
            grid: false,
            axes_linewidth: 0.8,
            spine_bottom: true,
            spine_top: true,
            spine_left: true,
            spine_right: true,
            xtick_alignment: "center".to_owned(),
            ytick_alignment: "center_baseline".to_owned(),
            font_family: vec!["sans-serif".to_owned()],
            font_sans_serif: vec!["DejaVu Sans".to_owned()],
            font_size: 10.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LocatorDefaults {
    pub(crate) kind: String,
    pub(crate) steps: Option<Vec<f64>>,
    pub(crate) integer: bool,
    pub(crate) symmetric: bool,
    pub(crate) prune: String,
    pub(crate) min_n_ticks: u32,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FormatterDefaults {
    pub(crate) use_math_text: bool,
    pub(crate) use_locale: bool,
    pub(crate) usetex: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scene {
    pub(crate) id: String,
    pub(crate) canvas: Canvas,
    pub(crate) axes_rect_px: [f64; 4],
    pub(crate) x: AxisSpec,
    pub(crate) y: AxisSpec,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Canvas {
    pub(crate) width_px: u32,
    pub(crate) height_px: u32,
    pub(crate) dpi: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AxisSpec {
    pub(crate) limits: [f64; 2],
    pub(crate) locator: LocatorSpec,
    pub(crate) formatter: FormatterSpec,
    pub(crate) tick: TickStyle,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LocatorSpec {
    pub(crate) kind: String,
    pub(crate) nbins: u32,
    pub(crate) steps: Option<Vec<f64>>,
    pub(crate) integer: bool,
    pub(crate) symmetric: bool,
    pub(crate) prune: String,
    pub(crate) min_n_ticks: u32,
}

impl LocatorSpec {
    pub(crate) fn matches_defaults(&self, defaults: &LocatorDefaults) -> bool {
        self.kind == defaults.kind
            && self.steps == defaults.steps
            && self.integer == defaults.integer
            && self.symmetric == defaults.symmetric
            && self.prune == defaults.prune
            && self.min_n_ticks == defaults.min_n_ticks
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FormatterSpec {
    pub(crate) use_offset: UseOffset,
    pub(crate) scientific: bool,
    pub(crate) power_limits: [i32; 2],
    pub(crate) offset_threshold: u32,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub(crate) enum UseOffset {
    Auto,
    Disabled,
    Fixed { value: f64 },
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TickStyle {
    pub(crate) direction: String,
    pub(crate) length_pt: f64,
    pub(crate) width_pt: f64,
    pub(crate) pad_pt: f64,
    pub(crate) labelsize_pt: f64,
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
    pub(crate) scenes: Vec<SceneOutput>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct OracleIdentity {
    pub(crate) suite_id: String,
    pub(crate) scenes_sha256: String,
    pub(crate) scenes_path: String,
    pub(crate) reference: ReferenceIdentity,
    pub(crate) font: FontIdentity,
    pub(crate) rcparams: RcParams,
    pub(crate) source_reference: SourceReference,
    pub(crate) installed_sources_sha256: BTreeMap<String, String>,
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
    pub(crate) scenes: Vec<SceneOutput>,
    #[serde(default)]
    pub(crate) rejections: Vec<RejectOutcome>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct CandidateIdentity {
    pub(crate) suite_id: String,
    pub(crate) scenes_sha256: String,
    pub(crate) implementation: Implementation,
    pub(crate) product: ProductIdentity,
    pub(crate) adapter: AdapterIdentity,
    pub(crate) lock_sha256: String,
    pub(crate) executable_sha256: String,
    pub(crate) provenance: Provenance,
    pub(crate) runtime_checks: RuntimeChecks,
    pub(crate) units: BTreeMap<String, String>,
}

/// Before and after captures of the four content inputs.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct Provenance {
    pub(crate) product_sha256: ProvenancePair,
    pub(crate) adapter_sha256: ProvenancePair,
    pub(crate) input_sha256: ProvenancePair,
    pub(crate) lock_sha256: ProvenancePair,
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
    pub(crate) solved_scenes: u32,
    pub(crate) rejections: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct Implementation {
    pub(crate) name: String,
    pub(crate) revision: String,
    #[serde(default)]
    pub(crate) notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct SceneOutput {
    pub(crate) id: String,
    pub(crate) status: String,
    #[serde(default)]
    pub(crate) reject: Option<RejectOutcome>,
    #[serde(default)]
    pub(crate) canvas_px: Option<[f64; 2]>,
    #[serde(default)]
    pub(crate) dpi: Option<f64>,
    #[serde(default)]
    pub(crate) figure_bbox_px: Option<[f64; 4]>,
    #[serde(default)]
    pub(crate) axes_rect_requested_px: Option<[f64; 4]>,
    #[serde(default)]
    pub(crate) axes_rect_actual_px: Option<[f64; 4]>,
    #[serde(default)]
    pub(crate) axes_bbox_px: Option<[f64; 4]>,
    #[serde(default)]
    pub(crate) spines: Option<BTreeMap<String, SpineOutput>>,
    #[serde(default)]
    pub(crate) x: Option<AxisOutput>,
    #[serde(default)]
    pub(crate) y: Option<AxisOutput>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct SpineOutput {
    pub(crate) visible: bool,
    pub(crate) position: SpinePosition,
    pub(crate) endpoints_px: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct SpinePosition {
    pub(crate) kind: String,
    pub(crate) amount_pt: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct AxisOutput {
    pub(crate) axis: String,
    pub(crate) requested_limits: [f64; 2],
    pub(crate) effective_limits: [f64; 2],
    pub(crate) locator: LocatorSpec,
    pub(crate) tick_style: TickStyle,
    pub(crate) formatter: FormatterOutput,
    pub(crate) ticks: Vec<TickOutput>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct FormatterOutput {
    pub(crate) use_offset: UseOffset,
    pub(crate) scientific: bool,
    pub(crate) power_limits: [i32; 2],
    pub(crate) offset_threshold: u32,
    pub(crate) offset: String,
    pub(crate) offset_value: f64,
    pub(crate) order_of_magnitude: i32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct TickOutput {
    pub(crate) loc: f64,
    #[serde(default)]
    pub(crate) loc_hex: Option<String>,
    pub(crate) drawn: bool,
    pub(crate) tick1_visible: bool,
    pub(crate) label1_visible: bool,
    #[serde(default)]
    pub(crate) anchor_px: Option<[f64; 2]>,
    #[serde(default)]
    pub(crate) segment_px: Option<Vec<[f64; 2]>>,
    #[serde(default)]
    pub(crate) label_text: Option<String>,
    #[serde(default)]
    pub(crate) label_anchor_px: Option<[f64; 2]>,
    #[serde(default)]
    pub(crate) label_ha: Option<String>,
    #[serde(default)]
    pub(crate) label_va: Option<String>,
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
