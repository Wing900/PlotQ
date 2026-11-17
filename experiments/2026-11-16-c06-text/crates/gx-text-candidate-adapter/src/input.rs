//! Neutral scene input: schema decode, override replay and the single
//! conversion into [`matplotlib_gx_core::text`] requests.
//!
//! The adapter owns no font system, shaper or metric logic. `TextService::new`
//! and `TextService::measure` are the gates; this module only decodes the
//! frozen input, replays reject overrides on a JSON document, and translates a
//! product [`TextError`] back into the reject category named by `scenes.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use matplotlib_gx_core::text::{
    FontFaceRecord, FontManifest, FontRole, TextError, TextLimits, TextService, TextStyle, TextWrap,
};
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;

/// Input schema version the adapter understands.
pub(crate) const SCHEMA_VERSION: u32 = 1;
/// Suite identifier shared by the neutral input, the oracle and the candidate.
pub(crate) const SUITE_ID: &str = "c06-text-labels";

/// A finite or deliberately non-finite number spelled as a JSON number or as
/// the strings the reject fixtures use.
#[derive(Debug, Clone, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub(crate) enum LooseNumber {
    /// Plain JSON number.
    Number(f64),
    /// `"nan"`, `"inf"` or `"-inf"`.
    Text(String),
}

impl LooseNumber {
    /// Reject text spellings the schema does not define.
    pub(crate) fn as_f64(&self, label: &str) -> Result<f64, AdapterError> {
        match self {
            Self::Number(value) => Ok(*value),
            Self::Text(text) => match text.as_str() {
                "nan" => Ok(f64::NAN),
                "inf" => Ok(f64::INFINITY),
                "-inf" => Ok(f64::NEG_INFINITY),
                other => Err(AdapterError::unsupported(format!(
                    "{label}: unsupported numeric text {other:?}"
                ))),
            },
        }
    }
}

/// A failure while decoding or executing one scene.
#[derive(Debug)]
pub(crate) struct AdapterError {
    /// Reject category produced by the product, when the failure is one.
    pub(crate) category: Option<&'static str>,
    /// Human-readable reason.
    pub(crate) message: String,
}

impl AdapterError {
    /// A schema or execution gap that no reject category describes.
    pub(crate) fn unsupported(message: impl Into<String>) -> Self {
        Self {
            category: None,
            message: message.into(),
        }
    }

    /// A product rejection that maps onto a named input category.
    pub(crate) fn reject(category: &'static str, message: impl Into<String>) -> Self {
        Self {
            category: Some(category),
            message: message.into(),
        }
    }
}

/// Complete neutral input document.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SceneFile {
    pub(crate) schema_version: u32,
    pub(crate) suite_id: String,
    pub(crate) frozen: Frozen,
    pub(crate) scenes: Vec<SceneInput>,
    pub(crate) rejects: Vec<RejectCase>,
}

/// Frozen units, font identity and rcParams from `schema.md`.
#[derive(Debug, Clone, Deserialize)]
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

/// Frozen rcParams block.
#[derive(Debug, Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RcParams {
    #[serde(rename = "font.family")]
    pub(crate) font_family: Vec<String>,
    #[serde(rename = "font.sans-serif")]
    pub(crate) font_sans_serif: Vec<String>,
    #[serde(rename = "axes.unicode_minus")]
    pub(crate) unicode_minus: bool,
}

/// One solved scene: a single label to measure.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SceneInput {
    pub(crate) id: String,
    pub(crate) role: String,
    pub(crate) text: String,
    pub(crate) style: StyleInput,
}

/// Style fields, using `LooseNumber` so reject overrides can carry non-finite
/// values.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StyleInput {
    pub(crate) font_size_pt: LooseNumber,
    pub(crate) dpi: LooseNumber,
    pub(crate) weight: u16,
    pub(crate) italic: bool,
    pub(crate) wrap: WrapInput,
}

/// Wrap policy input.
#[derive(Debug, Clone, Deserialize, PartialEq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum WrapInput {
    /// No wrapping.
    None,
    /// Wrap at `width_px` physical pixels.
    Width {
        /// Wrap width in physical pixels.
        width_px: LooseNumber,
    },
}

/// One reject fixture.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RejectCase {
    pub(crate) id: String,
    pub(crate) reject: String,
    pub(crate) base_scene_id: String,
    pub(crate) overrides: Vec<OverrideInput>,
    /// Design note; decoded so schema drift fails, never forwarded.
    #[allow(dead_code)]
    pub(crate) description: String,
}

/// One JSON Pointer replacement applied to a copy of the base scene.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OverrideInput {
    pub(crate) path: String,
    pub(crate) value: Value,
}

/// JSON manifest file format (mirrors `tests/fixtures/gx-t1-text/manifest.json`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub(crate) struct ManifestFile {
    pub(crate) schema: String,
    #[serde(default)]
    pub(crate) note: String,
    pub(crate) fallback_order: Vec<String>,
    pub(crate) faces: Vec<ManifestFace>,
}

/// One face entry in the JSON manifest.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ManifestFace {
    pub(crate) role: String,
    pub(crate) family: String,
    pub(crate) file: String,
    pub(crate) sha256: String,
    pub(crate) face_index: u32,
    pub(crate) weight: u16,
    pub(crate) covers_han: bool,
    pub(crate) license: String,
    #[serde(default)]
    pub(crate) license_file: Option<String>,
    #[serde(default)]
    pub(crate) license_sha256: Option<String>,
    #[serde(default)]
    pub(crate) source: Option<String>,
}

/// Apply every override to a clone of the base scene document.
pub(crate) fn apply_overrides(
    base: &Value,
    overrides: &[OverrideInput],
) -> Result<Value, AdapterError> {
    let mut document = base.clone();
    for item in overrides {
        let slot = document.pointer_mut(&item.path).ok_or_else(|| {
            AdapterError::unsupported(format!(
                "override path {} does not exist in the base scene",
                item.path
            ))
        })?;
        *slot = item.value.clone();
    }
    Ok(document)
}

/// Split the input document into per-scene raw documents for override replay.
pub(crate) fn raw_scenes(root: &Value) -> Result<BTreeMap<String, Value>, AdapterError> {
    let array = root
        .get("scenes")
        .and_then(Value::as_array)
        .ok_or_else(|| AdapterError::unsupported("input has no scenes array"))?;
    let mut scenes = BTreeMap::new();
    for scene in array {
        let id = scene
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| AdapterError::unsupported("a scene has no string id"))?;
        scenes.insert(id.to_owned(), scene.clone());
    }
    Ok(scenes)
}

/// Load the font manifest JSON, verify its digest, and build a product
/// [`FontManifest`].
pub(crate) fn build_font_manifest(
    repo_root: &Path,
    frozen: &Frozen,
) -> Result<(FontManifest, Vec<u8>), AdapterError> {
    let manifest_path = repo_root.join(&frozen.font_manifest_path);
    let manifest_bytes = std::fs::read(&manifest_path).map_err(|error| {
        AdapterError::unsupported(format!(
            "failed to read font manifest {}: {error}",
            manifest_path.display()
        ))
    })?;

    let actual_sha = crate::hash::sha256_hex(&manifest_bytes);
    if actual_sha != frozen.font_manifest_sha256 {
        return Err(AdapterError::unsupported(format!(
            "font manifest SHA-256 mismatch: expected {}, got {actual_sha}",
            frozen.font_manifest_sha256
        )));
    }

    let file: ManifestFile = serde_json::from_slice(&manifest_bytes).map_err(|error| {
        AdapterError::unsupported(format!("font manifest decode failed: {error}"))
    })?;

    let font_dir = repo_root.join(&frozen.font_dir);
    let mut manifest = FontManifest::new();
    for face in &file.faces {
        let record = FontFaceRecord {
            role: match face.role.as_str() {
                "primary" => FontRole::Primary,
                "fallback" => FontRole::Fallback,
                "forbidden" => FontRole::Forbidden,
                other => {
                    return Err(AdapterError::unsupported(format!(
                        "unknown font role {other:?}"
                    )));
                }
            },
            family: face.family.clone(),
            path: font_dir.join(&face.file),
            sha256: face.sha256.clone(),
            face_index: face.face_index,
            weight: face.weight,
            license: face.license.clone(),
            covers_han: face.covers_han,
        };
        manifest = manifest.with_face(record).map_err(|error| match error {
            TextError::InvalidManifest { reason } => {
                AdapterError::reject("invalid_manifest", reason)
            }
            other => AdapterError::unsupported(format!("manifest entry error: {other}")),
        })?;
    }
    Ok((manifest, manifest_bytes))
}

/// Create the [`TextService`] from a verified manifest.
pub(crate) fn build_text_service(manifest: &FontManifest) -> Result<TextService, AdapterError> {
    TextService::new(manifest, TextLimits::default()).map_err(|error| {
        let mapped = text_error_to_adapter(error);
        if mapped.category.is_some() {
            mapped
        } else {
            AdapterError::unsupported(format!("TextService::new failed: {}", mapped.message))
        }
    })
}

/// Build a [`TextStyle`] from a scene's style input.
pub(crate) fn build_style(scene: &SceneInput, frozen: &Frozen) -> Result<TextStyle, AdapterError> {
    frozen.check_executable()?;

    let font_size_pt = scene.style.font_size_pt.as_f64("style.font_size_pt")?;
    let dpi = scene.style.dpi.as_f64("style.dpi")?;

    let wrap = match &scene.style.wrap {
        WrapInput::None => TextWrap::None,
        WrapInput::Width { width_px } => {
            let width = width_px.as_f64("style.wrap.width_px")?;
            TextWrap::Width { width_px: width }
        }
    };

    let style = TextStyle {
        font_size_pt,
        dpi,
        weight: scene.style.weight,
        italic: scene.style.italic,
        wrap,
    };

    if !style.is_valid() {
        return Err(AdapterError::reject(
            "invalid_font_size",
            format!("font size {font_size_pt} pt at {dpi} dpi is not finite and positive"),
        ));
    }

    if let TextWrap::Width { width_px } = wrap
        && (!width_px.is_finite() || width_px <= 0.0)
    {
        return Err(AdapterError::reject(
            "invalid_wrap_width",
            format!("wrap width {width_px} is not finite and positive"),
        ));
    }

    Ok(style)
}

/// Run one reject fixture and report the category the product produced, or
/// `None` when the product accepted the mutated scene.
pub(crate) fn reject_outcome(
    scene: &SceneInput,
    frozen: &Frozen,
    service: &mut TextService,
) -> Result<Option<&'static str>, AdapterError> {
    let style = match build_style(scene, frozen) {
        Ok(style) => style,
        Err(error) => {
            return error.category.map(Some).ok_or(error);
        }
    };
    match service.measure(&scene.text, style) {
        Ok(_) => Ok(None),
        Err(error) => {
            let mapped = text_error_to_adapter(error);
            mapped.category.map(Some).ok_or(mapped)
        }
    }
}

/// Map a [`TextError`] to an [`AdapterError`] with its reject category.
pub(crate) fn text_error_to_adapter(error: TextError) -> AdapterError {
    match &error {
        TextError::InvalidFontSize { .. } => {
            AdapterError::reject("invalid_font_size", format!("{error}"))
        }
        TextError::InvalidWrapWidth { .. } => {
            AdapterError::reject("invalid_wrap_width", format!("{error}"))
        }
        TextError::MultiLineText { .. } => {
            AdapterError::reject("multiline_text", format!("{error}"))
        }
        TextError::MissingGlyph { .. } => AdapterError::reject("missing_glyph", format!("{error}")),
        TextError::InvalidManifest { .. } => {
            AdapterError::reject("invalid_manifest", format!("{error}"))
        }
        TextError::FontUnreadable { .. } => {
            AdapterError::reject("font_unreadable", format!("{error}"))
        }
        TextError::FontHashMismatch { .. } => {
            AdapterError::reject("font_hash_mismatch", format!("{error}"))
        }
        TextError::FontFaceMissing { .. } => {
            AdapterError::reject("font_face_missing", format!("{error}"))
        }
        TextError::CacheCapacity { .. } => {
            AdapterError::reject("cache_capacity", format!("{error}"))
        }
        TextError::RasterBudget { .. } => AdapterError::reject("raster_budget", format!("{error}")),
        TextError::UnknownGlyph { .. } => AdapterError::reject("unknown_glyph", format!("{error}")),
    }
}

impl Frozen {
    /// Refuse a frozen block whose declared conventions differ from what this
    /// adapter executes.
    fn check_executable(&self) -> Result<(), AdapterError> {
        for (label, actual, expected) in [
            (
                "frozen.display_units",
                self.display_units.as_str(),
                "physical_pixels",
            ),
            ("frozen.origin", self.origin.as_str(), "bottom_left"),
            ("frozen.label_path", self.label_path.as_str(), "single_line"),
            (
                "frozen.points_to_pixels",
                self.points_to_pixels.as_str(),
                "pt * dpi / 72, applied once",
            ),
        ] {
            if actual != expected {
                return Err(AdapterError::unsupported(format!(
                    "{label} must be {expected:?}, got {actual:?}"
                )));
            }
        }
        if self.device_pixel_ratio_applied {
            return Err(AdapterError::unsupported(
                "frozen.device_pixel_ratio_applied must be false",
            ));
        }
        if self.rcparams.font_family != vec!["sans-serif".to_owned()] {
            return Err(AdapterError::unsupported(
                "frozen.rcparams.font.family must be [\"sans-serif\"]",
            ));
        }
        if self.rcparams.font_sans_serif != vec!["DejaVu Sans".to_owned()] {
            return Err(AdapterError::unsupported(
                "frozen.rcparams.font.sans-serif must be [\"DejaVu Sans\"]",
            ));
        }
        if !self.rcparams.unicode_minus {
            return Err(AdapterError::unsupported(
                "frozen.rcparams.axes.unicode_minus must be true",
            ));
        }
        Ok(())
    }
}

/// Resolve the font manifest path relative to the repository root.
pub(crate) fn manifest_path(repo_root: &Path, frozen: &Frozen) -> PathBuf {
    repo_root.join(&frozen.font_manifest_path)
}
